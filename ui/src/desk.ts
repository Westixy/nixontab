// The user interface ("Bureau", shell/src/desk.rs): what it asks of the page.
// The other interface, "code", is the VS Code workbench (workbench.ts).
// Both get ~/.session-config/ (sessionconfig.ts), kept in sync from here.
import type { Shell } from './shell'
import type { Settings, Vm } from './vm'
import type { Vault } from './vault'
import { lang, setLang, type Lang } from './i18n'
import { PERSONALITIES } from './personas'
import {
  agentInstructions, buildSessionConfig, homeFiles, sessionDirectives, setSessionDirectives, writeSessionConfig,
  type Directive, type Profile, type SessionConfigInput
} from './sessionconfig'

const UI_KEY = 'nixontab.ui'
export type Interface = 'user' | 'code'

/** The interface chosen last (the boot menu changes it). */
export function savedInterface(): Interface {
  try { return localStorage.getItem(UI_KEY) === 'code' ? 'code' : 'user' } catch { return 'user' }
}
export function rememberInterface(ui: Interface) {
  try { localStorage.setItem(UI_KEY, ui) } catch {}
}

let catalog: Promise<{ modules: any[] }> | null = null
const loadCatalog = () => (catalog ??= fetch('modules/catalog.json').then((r) => r.json()))
let assistant: unknown = null
/** Kept for the page's life (see mountAssistant). */
let desk: unknown = null

export interface SessionCtx {
  vm: Vm
  vault: Vault
  settings: Settings
  ui: Interface
  image?: string
  agentBridge: { call(m: string, p: unknown): Promise<unknown>; onEvent(cb: (k: string, d: unknown) => void): () => void }
  /** Switch to the other interface in place (same VM, no reload). */
  switchUi?: (ui: Interface) => void
}

async function sessionInput(ctx: SessionCtx): Promise<SessionConfigInput> {
  const { vm, vault, settings } = ctx
  const [cat, modules, profile] = await Promise.all([
    loadCatalog(), vault.modules().catch(() => ({})), vault.profile().catch(() => ({}))
  ])
  return {
    lang: lang(),
    ui: ctx.ui,
    user: { id: vault.account.id, username: vault.account.username, mode: vault.account.mode },
    machine: { cpus: settings.cpus, memoryMiB: settings.memoryMiB, diskGiB: settings.diskGiB, persistence: vm.persistence, image: ctx.image },
    profile: profile as Profile,
    session: sessionDirectives(),
    catalog: cat.modules,
    modules: modules as Record<string, any>
  }
}

/**
 * Bring the session in line with the user's configuration: write
 * ~/.session-config/ into the VM, and (re)configure the assistant when its
 * module is on and its key is in the vault (for now the page's agent gets
 * the key: a test setup; later one key per user or organisation).
 */
export async function refreshSession(ctx: SessionCtx): Promise<void> {
  const input = await sessionInput(ctx)
  await ctx.vm.booted
  await writeSessionConfig(ctx.vm, buildSessionConfig(input), homeFiles(input)).catch((e) => console.warn('session-config:', e))
  const a = input.modules.assistant
  if (!a?.enabled || !ctx.vault.unlocked) return
  const names = new Set((await ctx.vault.list().catch(() => [])).map((s) => s.name))
  if (!names.has('llm/anthropic')) return
  const apiKey = new TextDecoder().decode(await ctx.vault.reveal('llm/anthropic', 'the page\'s assistant')).trim()
  await ctx.agentBridge.call('agent.init', {
    config: { type: 'anthropic-key', apiKey, model: a.values?.model || undefined, persona: agentInstructions(input) }
  }).catch((e) => console.warn('assistant:', e))
}

export function startDesk(el: HTMLElement, shell: Shell, ctx: SessionCtx) {
  const { vm, vault, settings } = ctx
  let github: Promise<void> | null = null
  // Leaving this machine (sign-in, sign-out, code mode, language): save it first, it resumes after.
  const leave = async () => { await vm.save().catch(() => null); location.reload() }
  const refresh = () => refreshSession(ctx).catch((e) => console.warn('refresh:', e))
  void refresh()

  const bridge = {
    info: async () => {
      const [cat, modules, secrets, ssh] = await Promise.all([
        loadCatalog(),
        vault.modules().catch(() => ({})),
        vault.list().then((l) => l.map((s) => s.name)).catch(() => []),
        vm.ssh.publicKey().catch(() => null)
      ])
      return {
        user: { username: vault.account.username, mode: vault.account.mode, admin: !!vault.account.admin, impersonatedBy: vault.account.impersonatedBy ?? null },
        machine: { cpus: settings.cpus, memoryMiB: settings.memoryMiB, diskGiB: settings.diskGiB ?? null, persistence: vm.persistence, resumed: vm.resumed },
        catalog: cat.modules,
        modules,
        secrets,
        sshPublicKey: ssh,
        lang: lang()
      }
    },
    saveModules: async (config: unknown) => { await vault.saveModules(config); void refresh() },
    putSecret: async (name: string, value: string) => { await vault.put(name, value); void refresh() },
    register: (u: string, p: string) => vault.register(u, p),
    login: async (u: string, p: string) => { await vault.login(u, p); await leave() },
    logout: async () => { await vault.logout(); await leave() },
    githubStart: () => new Promise<{ code: string; url: string }>((resolve, reject) => {
      github = vault.connectGitHub((code, url) => resolve({ code, url }))
      github.catch(reject)
    }),
    githubWait: () => github ?? Promise.reject(new Error('not started')),
    copy: (text: string) => { void navigator.clipboard?.writeText(text) },
    codeMode: () => { rememberInterface('code'); ctx.switchUi ? ctx.switchUi('code') : void leave() },
    setLanguage: (l: Lang) => { setLang(l); void leave() },
    // Admin: users, act as one (their machine boots in this tab), and back.
    adminUsers: () => vault.adminUsers(),
    impersonate: async (id: string) => { await vault.impersonate(id); await leave() },
    stopImpersonating: async () => { vault.stopImpersonating(); await leave() },
    // The assistant's page: personalities, and directives by scope.
    profile: async () => {
      const p = await vault.profile().catch(() => ({})) as Profile
      return {
        personality: p.personality ?? 'baloo',
        user: p.directives ?? [],
        session: sessionDirectives(),
        orga: [],
        personalities: PERSONALITIES.map((x) => ({ id: x.id, name: x.name[lang()], summary: x.summary[lang()] }))
      }
    },
    saveProfile: async (personality: string, user: Directive[]) => {
      await vault.saveProfile({ personality, directives: user })
      void refresh()
    },
    saveSession: async (session: Directive[]) => { setSessionDirectives(session); void refresh() },
    // Kept: a dropped wasm-bindgen object may be freed, and its view unmounted.
    mountAssistant: (host: HTMLElement) => { assistant ??= new shell.AgentView(host, ctx.agentBridge) }
  }
  el.classList.add('desk-host')
  desk ??= new shell.DeskView(el, bridge)
  return desk
}
