// The Leptos UI components (shell/ crate), loaded at runtime from /vendor/shell.
import type { Prepared, Settings } from './vm'

export interface SplashHandle {
  /** Show a resume's steps instead of a boot's. */
  resuming(): void
  /** The boot menu: resolves when the countdown ends or the user boots. */
  configure(opts: Prepared['menu'] & { seconds: number }): Promise<Settings & { remember: boolean }>
  step(id: string): void
  log(bytes: Uint8Array): void
  done(): void
  fail(message: string): void
}
export interface AgentViewHandle { dispose(): void }
export interface Bridge {
  call(method: string, params: unknown): Promise<unknown>
  onEvent(cb: (kind: string, data: unknown) => void): () => void
}
export interface Shell {
  Splash: new (parent: HTMLElement) => SplashHandle
  AgentView: new (parent: HTMLElement, bridge: Bridge) => AgentViewHandle
}

export async function loadShell(): Promise<Shell> {
  const url = new URL('vendor/shell/nixontab_shell.js', document.baseURI).href
  const mod = await import(/* @vite-ignore */ url)
  await mod.default() // fetches and instantiates nixontab_shell_bg.wasm next to it
  return mod as Shell
}
