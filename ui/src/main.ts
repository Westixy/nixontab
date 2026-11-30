// nixontab: Leptos splash over the boot log (and its boot menu), then one of
// two interfaces on the VM (unkernel running NixOS): "user", the Bureau
// (spaces, modules, account, the assistant), or "code", the VS Code workbench.
import './splash.css'
import './agent.css'
import './desk.css'
import { rememberInterface, savedInterface, startDesk, type Interface } from './desk'
import { createHost } from './rpc.js'
import { prepareVm, rememberSettings, startVm, type Settings } from './vm'
import { loadShell } from './shell'

const shell = await loadShell()
const splash = new shell.Splash(document.body)

// The boot menu: a short countdown, then boot; any key opens the machine's
// settings. ?boot=now skips it with the default entry (resume a saved session,
// else boot), ?boot=menu opens the settings at once.
const prepared = await prepareVm().catch((e) => { splash.fail(`Cannot start the VM: ${e.message}`); throw e })
const param = new URLSearchParams(location.search).get('boot')
let settings: Settings = {
  cpus: prepared.menu.cpus.value, memoryMiB: prepared.menu.memoryMiB.value,
  diskGiB: prepared.menu.diskGiB?.value, keep: prepared.menu.keep,
  resume: prepared.session != null && prepared.vault.unlocked
}
// ?ui=code|user overrides the remembered interface (tests, links).
const uiParam = new URLSearchParams(location.search).get('ui')
let ui: Interface = uiParam === 'code' || uiParam === 'user' ? uiParam : savedInterface()
if (param !== 'now') {
  const vault = prepared.vault
  // What the menu's Key section does; each gives back the key's new state.
  const state = () => ({ ...vault.state(), resumable: prepared.session?.recipient === vault.account.recipient })
  const step = async (f: () => Promise<unknown>) => { await f(); return state() }
  const actions = {
    unlock: (text: string) => step(() => vault.unlock(text)),
    unlockFile: () => step(async () => vault.unlock(await pickTextFile())),
    unlockPasskey: () => step(() => vault.unlockWithPasskey()),
    newKey: async () => {
      if (!confirm('Move to a new key that only you will hold?\n\nYour secrets are encrypted again to it, and the server forgets the old one. Without this key, nobody can read them, you included.')) {
        throw new Error('cancelled')
      }
      const key = await vault.newKeyHeldByMe()
      return { ...state(), key }
    },
    toServer: () => step(() => vault.giveKeyToServer()),
    keep: (on: boolean) => step(() => vault.keepOnDevice(on))
  }
  const choice = await splash.configure({ ...prepared.menu, seconds: param === 'menu' ? 0 : 3, ui }, actions)
  const { remember, ui: chosenUi, ...chosen } = choice
  settings = chosen
  ui = chosenUi === 'code' ? 'code' : 'user'
  rememberInterface(ui)
  rememberSettings(remember ? settings : null)
}
if (settings.resume) splash.resuming()
splash.step('emulator')

const vm = await startVm(prepared, settings, {
  onStep: (id) => splash.step(id),
  onResumeFailed: (why) => console.warn(`booting instead: ${why}`)
})
  .catch((e) => { splash.fail(`Cannot start the VM: ${e.message}`); throw e })
const host = createHost(vm) // RPC for the agent worker and apps (fs.*, vm.exec, agent.*)
;(window as any).nixontab = { vm, host, settings, vault: prepared.vault } // devtools

splash.log(vm.history())
vm.onConsole((bytes) => splash.log(bytes))
void vm.kernel.exited.then((e) => splash.fail(`The VM stopped: ${e.reason ?? `code ${e.code}`}`))
if (vm.persistence === 'memory') console.warn('throwaway disk: changes in this tab are not kept')

// The interface loads behind the splash while the guest boots.
const agentBridge = {
  call: (method: string, params: unknown) => host.handle(method, params),
  onEvent: (cb: (kind: string, data: unknown) => void) => host.onAgentEvent(cb)
}
const container = document.getElementById('workbench')!
const workbench = ui === 'code'
  ? import('./workbench').then(({ startWorkbench }) => startWorkbench(container, vm, { mountAgent: (el) => new shell.AgentView(el, agentBridge) }))
    .catch((e) => { splash.fail(`Workbench failed: ${e.message}`); throw e })
  : Promise.resolve(startDesk(container, shell, { vm, vault: prepared.vault, settings, agentBridge }))

await Promise.all([vm.booted, workbench])
splash.done()

/** A text file the user picks (their age key). */
function pickTextFile(): Promise<string> {
  return new Promise((resolve, reject) => {
    const input = Object.assign(document.createElement('input'), { type: 'file', accept: '.txt,.key,.age,text/plain' })
    input.addEventListener('change', () => {
      const file = input.files?.[0]
      if (!file) return reject(new Error('no file'))
      file.text().then((t) => resolve(t.split('\n').find((l) => l.startsWith('AGE-SECRET-KEY-')) ?? t), reject)
    })
    input.addEventListener('cancel', () => reject(new Error('cancelled')))
    input.click()
  })
}
