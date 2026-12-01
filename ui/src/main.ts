// nixontab: Leptos splash over the boot log (and its boot menu), then one of
// two interfaces on the VM (unkernel running NixOS): "user", the Bureau
// (spaces, modules, account, the assistant), or "code", the VS Code workbench.
import './splash.css'
import './agent.css'
import './desk.css'
import { refreshSession, rememberInterface, savedInterface, startDesk, type Interface } from './desk'
import { lang } from './i18n'
import { createHost } from './rpc.js'
import { PENDING_KEY, prepareVm, rememberSettings, startVm, type Settings, type Vm } from './vm'
import { loadShell } from './shell'
import { WindowManager } from './wm'
import { mountForest } from './forest'
import { PortProxy, mountGuestService } from './portproxy'
import { startIronClaw } from './ironclaw'
import './wm.css'

const shell = await loadShell()
shell.setLanguage(lang()) // the components' strings (shell/src/i18n.rs)
const splash = new shell.Splash(document.body)
// The splash sits on the desktop's forest: the same scene the desktop shows after it.
{ const el = document.getElementById('splash'); if (el) mountForest(el) }

// First the splash asks who is there; meanwhile the machine of the user this
// browser knows starts behind it (their saved session, else a boot, as the
// boot menu would by default). Signing in as someone else, a new guest, or
// other machine settings: the page reloads into that choice (PENDING_KEY).
// ?boot=now skips the questions (the default entry); ?boot=menu opens the
// machine's settings at once.
type Pending = { who: 'done'; settings?: Settings; ui?: Interface }
let pending: Pending | null = null
try { pending = JSON.parse(sessionStorage.getItem(PENDING_KEY) ?? 'null'); sessionStorage.removeItem(PENDING_KEY) } catch {}

const prepared = await prepareVm().catch((e) => { splash.fail(`Cannot start the VM: ${e.message}`); throw e })
const vault = prepared.vault
const param = new URLSearchParams(location.search).get('boot')
let settings: Settings = pending?.settings ?? {
  cpus: prepared.menu.cpus.value, memoryMiB: prepared.menu.memoryMiB.value,
  diskGiB: prepared.menu.diskGiB?.value, keep: prepared.menu.keep,
  resume: prepared.session != null && vault.unlocked
}
// ?ui=code|user overrides the remembered interface (tests, links).
const uiParam = new URLSearchParams(location.search).get('ui')
let ui: Interface = uiParam === 'code' || uiParam === 'user' ? uiParam : pending?.ui ?? savedInterface()

/** Start the machine and show its boot on the splash. */
function launch(s: Settings): Promise<Vm> {
  if (s.resume) splash.resuming()
  splash.step('emulator')
  return startVm(prepared, s, {
    onStep: (id) => splash.step(id),
    onResumeFailed: (why) => console.warn(`booting instead: ${why}`)
  }).then((vm) => {
    splash.log(vm.history())
    vm.onConsole((bytes) => splash.log(bytes))
    void vm.kernel.exited.then((e) => { if (!leaving) splash.fail(`The VM stopped: ${e.reason ?? `code ${e.code}`}`) })
    return vm
  }).catch((e) => { splash.fail(`Cannot start the VM: ${e.message}`); throw e })
}
let leaving = false
/** Reload into another choice (the machine started behind is dropped, not saved). */
function reloadInto(p: Pending, early: Promise<Vm> | null): Promise<never> {
  leaving = true
  sessionStorage.setItem(PENDING_KEY, JSON.stringify(p))
  // Ask the machine started behind to stop, without waiting for it: a machine
  // still resuming a session may not answer, and the reload would never come.
  void early?.then((vm) => { void (vm.kernel as any).stop?.() }).catch(() => {}).finally(() => location.reload())
  setTimeout(() => location.reload(), 1500) // whatever the machine does
  if (!early) location.reload()
  return new Promise<never>(() => {}) // the page goes away
}

// The boot menu (the machine's settings, the key).
async function bootMenu(seconds: number): Promise<Settings> {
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
  const choice = await splash.configure({ ...prepared.menu, vault: state(), seconds, ui }, actions)
  const { remember, ui: chosenUi, ...chosen } = choice
  ui = chosenUi === 'code' ? 'code' : 'user'
  rememberInterface(ui)
  rememberSettings(remember ? chosen : null)
  return chosen
}
const same = (a: Settings, b: Settings) => a.cpus === b.cpus && a.memoryMiB === b.memoryMiB && a.diskGiB === b.diskGiB
  && a.keep === b.keep && !!a.resume === !!b.resume && !b.reset

let early: Promise<Vm> | null = null
if (param !== 'now' && !pending?.settings) {
  // The known user's machine starts now, unless the key must be given first
  // (a saved session to decrypt) or the settings are asked for.
  if (param !== 'menu' && vault.unlocked) early = launch(settings)
  // ?boot=menu: the machine's settings at once (who is there is not asked).
  let next = param === 'menu' ? 'settings' : pending?.who === 'done' ? 'continue' : 'ask'
  if (next === 'ask') {
    // One line tells the machine that starts ("Machine: normal · kept · Change").
    const machine = {
      cpus: { ...prepared.menu.cpus, value: settings.cpus },
      memoryMiB: { ...prepared.menu.memoryMiB, value: settings.memoryMiB },
      keep: settings.keep && prepared.canKeep,
      resume: !!settings.resume
    }
    next = await splash.who({ username: vault.account.username, machine }, {
      login: async (u: string, p: string) => { await vault.login(u, p); await reloadInto({ who: 'done', ui }, early) },
      register: (u: string, p: string) => vault.register(u, p), // the same user, named: their machine goes on
      guest: async () => { await vault.logout(); await reloadInto({ who: 'done', ui }, early) }
    })
  }
  // "Fresh start": boot instead of resuming the saved session (the files stay).
  if (next === 'fresh') {
    const fresh = { ...settings, resume: false }
    if (early && settings.resume) await reloadInto({ who: 'done', settings: fresh, ui }, early)
    settings = fresh
  } else if (next === 'settings' || !early) {
    const chosen = await bootMenu(next === 'settings' || param === 'menu' ? 0 : 3)
    if (early && !same(settings, chosen)) await reloadInto({ who: 'done', settings: chosen, ui }, early)
    settings = chosen
  }
}
const vm = await (early ?? launch(settings))
const host = createHost(vm) // RPC for the agent worker and apps (fs.*, vm.exec, agent.*)
;(window as any).nixontab = { vm, host, settings, vault: prepared.vault } // devtools

if (vm.persistence === 'memory') console.warn('throwaway disk: changes in this tab are not kept')

// The interface loads behind the splash while the guest boots.
const agentBridge = {
  call: (method: string, params: unknown) => host.handle(method, params),
  onEvent: (cb: (kind: string, data: unknown) => void) => host.onAgentEvent(cb)
}
// The window manager (wm.ts): the Bureau is the default window; the code
// editor and Baloo are windows too, on the same VM (nothing reloads).
const container = document.getElementById('workbench')!
const wm = new WindowManager(container)
// Why the changes are not kept although they were meant to be (another tab, a private window).
const keepBlocked = vm.persistence === 'memory' && settings.keep ? prepared.menu.keepBlocked : undefined
const ctx = {
  vm, vault: prepared.vault, settings, ui, image: prepared.image, agentBridge, keepBlocked,
  // The Bureau's "Code" button and its Baloo panel are windows here.
  switchUi: (u: 'user' | 'code') => void wm.open(u === 'code' ? 'code' : 'bureau'),
  inWindowManager: true
}
const fr = lang() === 'fr'
wm.register({
  id: 'bureau', title: 'Wizard', closable: false,
  // A lean machine (no module enabled yet): the Wizard opens on Réglages ›
  // Connexions, where the user adds what they need (lean-image.md).
  mount: (body) => { startDesk(body, shell, { ...ctx, ui: 'user', ...(prepared.variant === 'lean' ? { startSettings: { section: 'connections' as const } } : {}) }) }
}, true)
// The guest's web servers, each on its own origin, in a window (port-proxy.md).
const ports = new PortProxy(vm.kernel, prepared.vault)
const guestLabels = fr ? { reload: 'Recharger', tab: 'Ouvrir dans un nouvel onglet' } : undefined
// Baloo: IronClaw's WebUI in the VM when the assistant's engine is IronClaw
// (module-architecture.md, "agent engines"), else the page's agent (to retire).
const balooEngine = prepared.vault.modules()
  .then((m) => String(((m as any)?.assistant?.values?.engine) ?? 'claude')).catch(() => 'claude')
wm.register({
  id: 'baloo', title: 'Baloo', dock: true,
  mount: async (body) => {
    if (await balooEngine === 'ironclaw') {
      mountGuestService(body, startIronClaw(vm, ports), '/', guestLabels)
      return
    }
    body.classList.add('nx-agent-host')
    // Kept reachable for the page's life: wasm-bindgen frees (and unmounts) a view JS drops.
    ;(window as any).nixontab.balooView = new shell.AgentView(body, agentBridge)
  }
}, true)
wm.register({
  id: 'terminal', title: fr ? 'Terminal' : 'Terminal', glass: true,
  mount: (body) => import('./term').then(({ mountTerminal }) => mountTerminal(body, vm))
})
wm.register({
  id: 'monitor', title: fr ? 'Moniteur' : 'Monitor', glass: true,
  mount: (body) => import('./monitor').then(({ mountMonitor }) => mountMonitor(body, vm))
})
wm.register({
  id: 'code', title: fr ? 'Code' : 'Code',
  mount: (body) => import('./workbench')
    .then(({ startWorkbench }) => startWorkbench(body, vm, { mountAgent: (el) => new shell.AgentView(el, agentBridge) }))
    .then(() => { ctx.ui = 'code'; rememberInterface('code'); void refreshSession(ctx).catch(() => {}) })
}, ui === 'code')
void vm.booted.then(() => wm.setState(vm.persistence === 'memory' ? 'throwaway' : 'ready'))
;(window as any).nixontab.wm = wm
// Devtools and tests: write the session again (its files, the user's secrets) as after a save.
;(window as any).nixontab.refreshSession = () => refreshSession(ctx)
const openGuestPort = (port: number, opts: { title?: string; path?: string } = {}) => {
  const id = `guest:${port}`
  wm.register({
    id, title: opts.title ?? `localhost:${port}`,
    mount: (body) => mountGuestService(body, ports.service(port), opts.path, guestLabels)
  })
  return wm.open(id)
}
Object.assign((window as any).nixontab, { ports, openGuestPort })
const workbench = ui === 'code' ? wm.open('code') : Promise.resolve()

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
