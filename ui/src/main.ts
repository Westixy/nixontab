// nixontab: Leptos splash over the boot log, then the VS Code workbench on
// the VM (unkernel running NixOS), with the Leptos agent view in the sidebar.
import './splash.css'
import './agent.css'
import { createHost } from './rpc.js'
import { prepareVm, rememberSettings, startVm, type Settings } from './vm'
import { startWorkbench } from './workbench'
import { loadShell } from './shell'

const shell = await loadShell()
const splash = new shell.Splash(document.body)

// The boot menu: a short countdown, then boot; any key opens the machine's
// settings. ?boot=now skips it (tests), ?boot=menu opens the settings at once.
const prepared = await prepareVm().catch((e) => { splash.fail(`Cannot start the VM: ${e.message}`); throw e })
const param = new URLSearchParams(location.search).get('boot')
let settings: Settings = { cpus: prepared.menu.cpus.value, memoryMiB: prepared.menu.memoryMiB.value }
if (param !== 'now') {
  const choice = await splash.configure({ ...prepared.menu, seconds: param === 'menu' ? 0 : 3 })
  settings = { cpus: choice.cpus, memoryMiB: choice.memoryMiB }
  rememberSettings(choice.remember ? settings : null)
}
splash.step('emulator')

const vm = await startVm(prepared, settings, { onStep: (id) => splash.step(id) })
  .catch((e) => { splash.fail(`Cannot start the VM: ${e.message}`); throw e })
const host = createHost(vm) // RPC for the agent worker and apps (fs.*, vm.exec, agent.*)
;(window as any).nixontab = { vm, host, settings } // devtools

splash.log(vm.history())
vm.onConsole((bytes) => splash.log(bytes))
void vm.kernel.exited.then((e) => splash.fail(`The VM stopped: ${e.reason ?? `code ${e.code}`}`))
if (vm.persistence === 'memory') console.warn('nixontab is open in another tab: changes in this one are not kept')

// The workbench loads behind the splash while the guest boots.
const workbench = startWorkbench(document.getElementById('workbench')!, vm, {
  mountAgent: (el) => new shell.AgentView(el, {
    call: (method: string, params: unknown) => host.handle(method, params),
    onEvent: (cb: (kind: string, data: unknown) => void) => host.onAgentEvent(cb)
  })
}).catch((e) => { splash.fail(`Workbench failed: ${e.message}`); throw e })

await Promise.all([vm.booted, workbench])
splash.done()
