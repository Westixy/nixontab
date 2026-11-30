// The Leptos UI components (shell/ crate), loaded at runtime from /vendor/shell.
import type { Knob } from './vm'

export interface SplashHandle {
  /** The boot menu: resolves when the countdown ends or the user boots. */
  configure(opts: { cpus: Knob; memoryMiB: Knob; seconds: number; remember: boolean; label: string }):
    Promise<{ cpus: number; memoryMiB: number; remember: boolean }>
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
