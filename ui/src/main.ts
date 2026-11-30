// nixontab: Leptos splash (boot from scratch or resume a snapshot), then the
// VS Code workbench on the VM, with the Leptos agent view in the sidebar.
import './splash.css'
import './agent.css'
import { createHost } from './rpc.js'
import { startVm, type BootMode } from './vm'
import { startWorkbench } from './workbench'
import { loadShell, type SplashHandle } from './shell'

const shell = await loadShell()
const splash = new shell.Splash(document.body)

const mode = await chooseBootMode(splash)
splash.set_mode(mode)
splash.step('emulator')

const vm = await startVm(mode).catch((e) => { splash.fail(`Cannot start the VM: ${e.message}`); throw e })
const host = createHost(vm.emulator, vm.guestd) // RPC for the agent worker and apps (fs.*, vm.exec, agent.*)
;(window as any).nixontab = { vm, host, mode } // devtools

splash.log(vm.history())
vm.onSerial((bytes) => splash.log(bytes))
vm.emulator.add_listener('download-progress', (e: any) => {
  const name = String(e.file_name ?? '').split('/').pop() ?? ''
  if (/bzImage|initrd/.test(name)) splash.step('kernel')
  if (/state\.bin/.test(name)) splash.step('snapshot')
  if (e.lengthComputable && e.total) {
    splash.progress(e.loaded / e.total, `${name} ${(e.loaded / 1e6).toFixed(1)} / ${(e.total / 1e6).toFixed(1)} MB`)
  } else {
    splash.progress(0, `${name} ${(e.loaded / 1e6).toFixed(1)} MB`)
  }
})
vm.emulator.add_listener('download-error', (e: any) => splash.fail(`Download failed: ${e.file_name ?? 'unknown file'}`))
vm.emulator.add_listener('emulator-ready', () => splash.step(mode === 'snapshot' ? 'restore' : 'linux'))
if (mode === 'snapshot') vm.emulator.add_listener('emulator-started', () => splash.step('reconnect'))

// The workbench loads behind the splash while the guest boots.
const workbench = startWorkbench(document.getElementById('workbench')!, vm, {
  mountAgent: (el) => new shell.AgentView(el, {
    call: (method: string, params: unknown) => host.handle(method, params),
    onEvent: (cb: (kind: string, data: unknown) => void) => host.onAgentEvent(cb)
  })
}).catch((e) => { splash.fail(`Workbench failed: ${e.message}`); throw e })

await Promise.all([vm.booted, workbench])
splash.done()

/**
 * Boot from scratch or resume the published snapshot.
 * Order: ?boot=scratch|snapshot|ask, then the remembered choice, then ask.
 * The snapshot is only offered if it was taken of this very system.
 */
async function chooseBootMode(splash: SplashHandle): Promise<BootMode> {
  const KEY = 'nixontab.boot.mode'
  const snapshot = await snapshotInfo()
  const param = new URLSearchParams(location.search).get('boot')
  let remembered: string | null = null
  try { remembered = localStorage.getItem(KEY) } catch {}

  const wanted = param ?? remembered
  if (wanted === 'scratch') return 'scratch'
  if (wanted === 'snapshot' && snapshot.mb != null) return 'snapshot'

  const choice = await splash.choose(snapshot.mb ?? undefined, snapshot.reason)
  if (choice.remember) { try { localStorage.setItem(KEY, choice.mode) } catch {} }
  return choice.mode
}

async function snapshotInfo(): Promise<{ mb: number | null; reason?: string }> {
  try {
    const [manifest, boot] = await Promise.all([
      fetch('snapshot/manifest.json').then((r) => (r.ok ? r.json() : null)),
      fetch('guest/boot.json').then((r) => r.json())
    ])
    if (!manifest) return { mb: null, reason: 'No snapshot published for this system' }
    if (manifest.toplevel !== boot.toplevel) return { mb: null, reason: 'The snapshot is from another system build' }
    return { mb: manifest.size / 1e6 }
  } catch {
    return { mb: null, reason: 'No snapshot published for this system' }
  }
}
