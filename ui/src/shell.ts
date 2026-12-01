// The Leptos UI components (shell/ crate), loaded at runtime from /vendor/shell.
import type { Prepared, Settings } from './vm'
import type { Interface } from './desk'

type KeyState = Prepared['menu']['vault']
/** What the boot menu's Key section asks the page to do (each gives the key's new state). */
export interface KeyActions {
  unlock(text: string): Promise<KeyState>
  unlockFile(): Promise<KeyState>
  unlockPasskey(): Promise<KeyState>
  newKey(): Promise<KeyState & { key: string }>
  toServer(): Promise<KeyState>
  keep(on: boolean): Promise<KeyState>
}

export interface WhoActions {
  login(username: string, password: string): Promise<void>
  register(username: string, password: string): Promise<void>
  guest(): Promise<void>
}

export interface SplashHandle {
  /** Show a resume's steps instead of a boot's. */
  resuming(): void
  /** The boot menu: resolves when the countdown ends or the user boots. */
  configure(opts: Prepared['menu'] & { seconds: number; ui: Interface }, actions: KeyActions): Promise<Settings & { remember: boolean; ui: Interface }>
  /** Who is there, before the boot menu: "continue" or "settings" (the boot menu). */
  who(opts: { username: string | null; machine?: { cpus: unknown; memoryMiB: unknown; keep: boolean; resume: boolean } }, actions: WhoActions): Promise<'continue' | 'settings' | 'fresh'>
  step(id: string): void
  log(bytes: Uint8Array): void
  done(): void
  fail(message: string): void
}
export interface AgentViewHandle { dispose(): void }
/** The Bureau (shell/src/desk.rs). */
export interface DeskViewHandle {
  /** Réglages at a section; with `module`, Connexions at that module (e.g. "mail"). */
  showSettings(section: SettingsSection, module?: string): void
  showHome(): void
}
export type SettingsSection = 'me' | 'machine' | 'assistant' | 'connections'
export interface Bridge {
  call(method: string, params: unknown): Promise<unknown>
  onEvent(cb: (kind: string, data: unknown) => void): () => void
}
export interface Shell {
  /** "en" or "fr": the components' strings (before mounting them). */
  setLanguage(lang: string): void
  Splash: new (parent: HTMLElement) => SplashHandle
  AgentView: new (parent: HTMLElement, bridge: Bridge) => AgentViewHandle
  /** The user interface (Bureau): see desk.ts for its bridge. */
  DeskView: new (parent: HTMLElement, bridge: unknown) => DeskViewHandle
}

export async function loadShell(): Promise<Shell> {
  const url = new URL('vendor/shell/nixontab_shell.js', document.baseURI).href
  const mod = await import(/* @vite-ignore */ url)
  await mod.default() // fetches and instantiates nixontab_shell_bg.wasm next to it
  return mod as Shell
}
