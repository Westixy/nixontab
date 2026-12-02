// The user interface ("Bureau", shell/src/desk.rs): what it asks of the page.
// The other interface, "code", is the VS Code workbench (workbench.ts).
// Both get ~/.session-config/ (sessionconfig.ts), kept in sync from here.
import type { DeskViewHandle, SettingsSection, Shell } from './shell'
import { PENDING_KEY, preparedMachine, rememberSettings, type Settings, type Vm } from './vm'
import type { Vault } from './vault'
import { lang, setLang, type Lang } from './i18n'
import { PERSONALITIES } from './personas'
import {
  agentInstructions, buildSessionConfig, homeFiles, sessionDirectives, setSessionDirectives, writeSessionConfig,
  type Directive, type Profile, type SessionConfigInput
} from './sessionconfig'
import { loadCatalog as loadModuleCatalog, type Catalog } from './catalog'
import { settingsChanged } from './settings'
import { applyCustomSecrets } from './customsecrets'

const UI_KEY = 'nixontab.ui'
const ONBOARDED_KEY = 'nixontab.onboarded'
const onboarded = () => { try { return localStorage.getItem(ONBOARDED_KEY) === 'true' } catch { return true } }
export type Interface = 'user' | 'code'

/** The interface chosen last (the boot menu changes it). */
export function savedInterface(): Interface {
  try { return localStorage.getItem(UI_KEY) === 'code' ? 'code' : 'user' } catch { return 'user' }
}
export function rememberInterface(ui: Interface) {
  try { localStorage.setItem(UI_KEY, ui) } catch {}
  settingsChanged()
}

let catalog: Promise<Catalog> | null = null
const loadCatalog = () => (catalog ??= loadModuleCatalog())
let assistant: unknown = null
/** Kept for the page's life (see mountAssistant). */
let desk: DeskViewHandle | null = null

/**
 * Open the Bureau on Réglages at a section (and, for Connexions, at a module),
 * e.g. openSettings('machine') or openSettings('connections', 'mail').
 * Before the Bureau is mounted, use `SessionCtx.startSettings` instead. False when there is no Bureau.
 */
export function openSettings(section: SettingsSection = 'me', module?: string): boolean {
  if (!desk) return false
  desk.showSettings(section, module)
  return true
}

export interface SessionCtx {
  vm: Vm
  vault: Vault
  settings: Settings
  ui: Interface
  image?: string
  agentBridge: { call(m: string, p: unknown): Promise<unknown>; onEvent(cb: (k: string, d: unknown) => void): () => void }
  /** Why the changes are not kept although they were meant to be (shown as a banner). */
  keepBlocked?: string
  /** Switch to the other interface in place (same VM, no reload). */
  switchUi?: (ui: Interface) => void
  /** In the window manager: Baloo has his own window, the Bureau mounts no panel for him. */
  inWindowManager?: boolean
  /** Open the Bureau on Réglages at this section (and module) instead of Accueil. */
  startSettings?: { section: SettingsSection; module?: string }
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
  // The user's own secrets (files, environment variables): customsecrets.ts.
  await applyCustomSecrets(ctx.vm, ctx.vault, input.modules)
    .then((r) => { if (r.skipped.length) console.info('my secrets: not written (no value, or the vault is locked):', r.skipped.join(', ')) })
    .catch((e) => console.warn('my secrets:', e))
  const a = input.modules.assistant
  if (!a?.enabled || !ctx.vault.unlocked) return
  const names = new Set((await ctx.vault.list().catch(() => [])).map((s) => s.name))
  if (!names.has('llm/anthropic')) return
  const apiKey = new TextDecoder().decode(await ctx.vault.reveal('llm/anthropic', 'the page\'s assistant')).trim()
  await ctx.agentBridge.call('agent.init', {
    config: { type: 'anthropic-key', apiKey, model: a.values?.model || undefined, persona: agentInstructions(input) }
  }).catch((e) => console.warn('assistant:', e))
}

/** Réglages › Machine: what the next start uses (size, disk, kept); `reset` erases the changes at that start only. */
interface MachineChoice { cpus: number; memoryMiB: number; diskGiB?: number | null; keep: boolean; reset?: boolean }

/** The machine's bounds on this device and the choice for the next start (remembered, else the defaults). */
function nextStart() {
  const p = preparedMachine()
  if (!p) return null
  const { cpus, memoryMiB, diskGiB, keep, keepBlocked } = p.menu
  return { cpus, memoryMiB, diskGiB: diskGiB ?? null, keep, keepBlocked: keepBlocked ?? null, canKeep: p.canKeep, ui: savedInterface() }
}

/** Remember the choice for the next starts (as the boot menu's "Remember"). */
function saveNext(c: MachineChoice) {
  const p = preparedMachine()
  const kept: Settings = { cpus: c.cpus, memoryMiB: c.memoryMiB, diskGiB: c.diskGiB ?? undefined, keep: c.keep }
  rememberSettings(kept)
  if (!p) return
  p.menu.cpus.value = c.cpus
  p.menu.memoryMiB.value = c.memoryMiB
  if (p.menu.diskGiB && c.diskGiB != null) p.menu.diskGiB.value = c.diskGiB
  p.menu.keep = c.keep && p.canKeep
}

export function startDesk(el: HTMLElement, shell: Shell, ctx: SessionCtx) {
  const { vm, vault, settings } = ctx
  let github: Promise<void> | null = null
  // Leaving this machine (sign-in, sign-out, code mode, language): save it first, it resumes after.
  const leave = async () => { await vm.save().catch(() => null); location.reload() }
  const refresh = () => refreshSession(ctx).catch((e) => console.warn('refresh:', e))
  void refresh()

  /** himalaya's output, or its error (colours off, in plain words). */
  const himalaya = async (args: string[]): Promise<string> => {
    const q = (s: string) => `'${s.replace(/'/g, `'\\''`)}'`
    const r = await vm.exec(`NO_COLOR=1 TERM=dumb himalaya ${args.map(q).join(' ')}`, { timeoutMs: 60_000, maxOutput: 400_000 })
    const out = r.output.replace(/\x1b\[[0-9;]*[A-Za-z]/g, '')
    if (r.exitCode !== 0) throw new Error(out.trim().split('\n').filter(Boolean).slice(-3).join(' · ') || `himalaya: exit ${r.exitCode}`)
    return out
  }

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
        machine: { cpus: settings.cpus, memoryMiB: settings.memoryMiB, diskGiB: settings.diskGiB ?? null, persistence: vm.persistence, resumed: vm.resumed, keepBlocked: ctx.keepBlocked ?? null },
        // The Bureau reads the format 2 manifests (shell/src/desk.rs, ModuleDef from ManifestDef).
        catalog: cat.manifests,
        // The first steps: not for a user who had already set things up (a module on).
        onboarded: onboarded() || Object.values(modules as Record<string, any>).some((m) => m?.enabled === true),
        modules,
        secrets,
        sshPublicKey: ssh,
        lang: lang(),
        key: vault.state(),
        next: nextStart()
      }
    },
    saveModules: async (config: unknown) => { await vault.saveModules(config); void refresh() },
    putSecret: async (name: string, value: string) => { await vault.put(name, value); void refresh() },
    register: (u: string, p: string) => vault.register(u, p),
    login: async (u: string, p: string) => { await vault.login(u, p); await leave() },
    logout: async () => { await vault.logout(); await leave() },
    changePassword: (current: string, next: string) => vault.changePassword(current, next),
    githubStart: () => new Promise<{ code: string; url: string }>((resolve, reject) => {
      github = vault.connectGitHub((code, url) => resolve({ code, url }))
      github.catch(reject)
    }),
    githubWait: () => github ?? Promise.reject(new Error('not started')),
    copy: (text: string) => { void navigator.clipboard?.writeText(text) },
    codeMode: () => { ctx.switchUi ? ctx.switchUi('code') : (rememberInterface('code'), void leave()) },
    setLanguage: (l: Lang) => { setLang(l); void leave() },
    // Admin: users, act as one (their machine boots in this tab), and back.
    adminUsers: () => vault.adminUsers(),
    setNetwork: (id: string, allowed: boolean) => vault.setNetwork(id, allowed),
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
    // Réglages › Machine: boot-time settings, for the next start (or now: restart).
    saveMachine: (c: MachineChoice) => { saveNext(c) },
    restartMachine: async (c: MachineChoice) => {
      saveNext(c)
      const next: Settings = { cpus: c.cpus, memoryMiB: c.memoryMiB, diskGiB: c.diskGiB ?? undefined, keep: c.keep, reset: !!c.reset, resume: false }
      sessionStorage.setItem(PENDING_KEY, JSON.stringify({ who: 'done', settings: next }))
      // A boot follows (a saved session would not match the new machine): flush the disk, no session to save.
      await vm.kernel.sync({ timeout: 2000 }).catch(() => false)
      location.reload()
    },
    setStartInterface: (ui: Interface) => rememberInterface(ui),
    // The Courrier space (desk.rs, view_courrier): himalaya in the VM, as the
    // user, on the session's configuration (its password through nixontab-secret).
    mailList: async (account: string, page: number) => {
      const r = await himalaya(['envelope', 'list', '-a', account, '-p', String(Math.max(1, page | 0)), '-s', '25', '-o', 'json'])
      return JSON.parse(r)
    },
    mailRead: async (account: string, id: string) => himalaya(['message', 'read', '-a', account, id]),
    finishOnboarding: () => {
      try { localStorage.setItem(ONBOARDED_KEY, 'true') } catch {}
      settingsChanged(0)
    },
    // Réglages › Connexions › "Test the connection": a module's test command
    // (its manifest's `test.command`, `{param}` from the instance's values), as
    // the user in the VM, on the saved settings (the session's files).
    testConnection: async (command: string[], values: Record<string, unknown>) => {
      const q = (s: string) => `'${s.replace(/'/g, `'\\''`)}'`
      const args = command.map((a) => a.replace(/\{([a-zA-Z][a-zA-Z0-9]*)\}/g, (_, k) => String(values?.[k] ?? '')))
      const r = await vm.exec(`NO_COLOR=1 TERM=dumb ${args.map(q).join(' ')}`, { timeoutMs: 30_000, maxOutput: 4000 })
      const plain = r.output.replace(/\x1b\[[0-9;]*[A-Za-z]/g, '').trim()
      return { ok: r.exitCode === 0, output: plain.split('\n').slice(-8).join('\n') }
    },
    // Réglages › Moi › Sécurité: who holds the key (as the boot menu's Key section).
    keyAction: async (name: string, arg?: unknown) => {
      let key: string | undefined
      if (name === 'newKey') key = await vault.newKeyHeldByMe()
      else if (name === 'toServer') await vault.giveKeyToServer()
      else if (name === 'keep') await vault.keepOnDevice(!!arg)
      else if (name === 'unlock') await vault.unlock(String(arg ?? ''))
      else if (name === 'unlockPasskey') await vault.unlockWithPasskey()
      else throw new Error(`unknown key action ${name}`)
      void refresh()
      return { ...vault.state(), key }
    },
    // Kept: a dropped wasm-bindgen object may be freed, and its view unmounted.
    mountAssistant: (host: HTMLElement) => { if (!ctx.inWindowManager) assistant ??= new shell.AgentView(host, ctx.agentBridge) }
  }
  el.classList.add('desk-host')
  if (!desk) {
    desk = new shell.DeskView(el, bridge)
    if (ctx.startSettings) desk.showSettings(ctx.startSettings.section, ctx.startSettings.module)
    const w = window as any
    if (w.nixontab) w.nixontab.openSettings = openSettings // devtools and tests
  }
  return desk
}
