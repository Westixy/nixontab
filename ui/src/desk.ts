// The user interface ("Bureau", shell/src/desk.rs): what it asks of the page.
// The other interface, "code", is the VS Code workbench (workbench.ts).
import type { Shell } from './shell'
import type { Settings, Vm } from './vm'
import type { Vault } from './vault'

const UI_KEY = 'nixontab.ui'
export type Interface = 'user' | 'code'

/** The interface chosen last (the boot menu changes it). */
export function savedInterface(): Interface {
  try { return localStorage.getItem(UI_KEY) === 'code' ? 'code' : 'user' } catch { return 'user' }
}
export function rememberInterface(ui: Interface) {
  try { localStorage.setItem(UI_KEY, ui) } catch {}
}

let catalog: Promise<{ modules: unknown[] }> | null = null
let assistant: unknown = null
/** Kept for the page's life (see mountAssistant). */
let desk: unknown = null

export function startDesk(
  el: HTMLElement,
  shell: Shell,
  ctx: { vm: Vm; vault: Vault; settings: Settings; agentBridge: { call(m: string, p: unknown): Promise<unknown>; onEvent(cb: (k: string, d: unknown) => void): () => void } }
) {
  const { vm, vault, settings } = ctx
  let github: Promise<void> | null = null
  // Leaving this machine (sign-in, sign-out, code mode): save it first, it resumes after.
  const leave = async () => { await vm.save().catch(() => null); location.reload() }

  const bridge = {
    info: async () => {
      catalog ??= fetch('modules/catalog.json').then((r) => r.json())
      const [cat, modules, secrets, ssh] = await Promise.all([
        catalog,
        vault.modules().catch(() => ({})),
        vault.list().then((l) => l.map((s) => s.name)).catch(() => []),
        vm.ssh.publicKey().catch(() => null)
      ])
      return {
        user: { username: vault.account.username, mode: vault.account.mode },
        machine: { cpus: settings.cpus, memoryMiB: settings.memoryMiB, diskGiB: settings.diskGiB ?? null, persistence: vm.persistence, resumed: vm.resumed },
        catalog: cat.modules,
        modules,
        secrets,
        sshPublicKey: ssh
      }
    },
    saveModules: (config: unknown) => vault.saveModules(config),
    putSecret: (name: string, value: string) => vault.put(name, value),
    register: (u: string, p: string) => vault.register(u, p),
    login: async (u: string, p: string) => { await vault.login(u, p); await leave() },
    logout: async () => { await vault.logout(); await leave() },
    githubStart: () => new Promise<{ code: string; url: string }>((resolve, reject) => {
      github = vault.connectGitHub((code, url) => resolve({ code, url }))
      github.catch(reject)
    }),
    githubWait: () => github ?? Promise.reject(new Error('not started')),
    copy: (text: string) => { void navigator.clipboard?.writeText(text) },
    codeMode: () => { rememberInterface('code'); void leave() },
    // Kept: a dropped wasm-bindgen object may be freed, and its view unmounted.
    mountAssistant: (host: HTMLElement) => { assistant ??= new shell.AgentView(host, ctx.agentBridge) }
  }
  el.classList.add('desk-host')
  desk ??= new shell.DeskView(el, bridge)
  return desk
}
