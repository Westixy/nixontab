// The VM: unkernel (Linux compiled to WebAssembly) running the NixOS image,
// in a worker, loaded at runtime (not bundled) from /vendor/unkernel.
//
// - console (hvc0): the boot log, fanned out to the splash
// - terminals and exec: unkernel's spawn()/exec(), served in the guest by
//   kwtty (`kwbox tty serve`, see nix/guest.nix)
// - root changes: kept on unkernel's data disk (OPFS), across reloads
// - network: unkernel's user-mode TCP/IP, TCP out through nixontabd's /wisp/

/** The parts of unkernel's WorkerKernel we use (see its index.d.mts). */
export interface Kernel {
  onOutput(cb: (bytes: Uint8Array) => void): () => void
  exec(file: string, args?: readonly string[], opts?: ExecOptions): Promise<{ stdout: string; stderr: string; exitCode: number | null; signal: number | null }>
  exec(file: string, args: readonly string[] | undefined, opts: ExecOptions & { encoding: 'buffer' }): Promise<{ stdout: Uint8Array; stderr: Uint8Array; exitCode: number | null; signal: number | null }>
  spawn(file?: string, args?: readonly string[], opts?: PtyOptions): Promise<Pty>
  sync(opts?: { timeout?: number }): Promise<boolean>
  stop(): Promise<unknown>
  readonly exited: Promise<{ code: number; reason?: string }>
}
interface SpawnOptions { cwd?: string; user?: string | number; env?: Record<string, string>; timeout?: number; signal?: AbortSignal }
interface ExecOptions extends SpawnOptions { input?: Uint8Array | string; encoding?: 'utf8' | 'buffer'; maxBuffer?: number }
interface PtyOptions extends SpawnOptions { cols?: number; rows?: number; term?: string }
export interface Pty {
  readonly output: ReadableStream<Uint8Array>
  readonly ended: Promise<{ type: 'exit'; code: number } | { type: 'signal'; signal: number } | { type: 'closed' } | { type: 'lost' }>
  write(data: Uint8Array | string): Promise<void>
  resize(cols: number, rows: number): void
  kill(signal?: string): void
  close(): Promise<void>
}

export interface ExecResult { exitCode: number; output: string }

export interface Vm {
  kernel: Kernel
  /** Everything the console printed so far (for late subscribers). */
  history(): Uint8Array
  onConsole(cb: (bytes: Uint8Array) => void): () => void
  /** kwtty answers: the system is up, terminals and exec work. */
  booted: Promise<void>
  /** Where the root's changes live: "opfs" (kept), or "memory" (another tab has the disk). */
  persistence: 'opfs' | 'memory'
  /** A login shell on a fresh pty, as root. */
  openPty(opts: { cols: number; rows: number; cwd?: string }): Promise<Pty>
  /** `bash -c command` as root, stdout and stderr merged (as the agent's tools expect). */
  exec(command: string, opts?: { cwd?: string; timeoutMs?: number; maxOutput?: number }): Promise<ExecResult>
}

const HISTORY_MAX = 512 * 1024
const BASH = '/run/current-system/sw/bin/bash'
/**
 * How the host runs things in the guest: as root, with NixOS's PATH (kwtty's
 * default PATH is a FHS one, empty on NixOS; login shells set their own).
 */
export const AS_ROOT = {
  user: 'root',
  env: { PATH: '/run/wrappers/bin:/root/.nix-profile/bin:/nix/var/nix/profiles/default/bin:/run/current-system/sw/bin' }
} as const
const DISK_LOCK = 'nixontab-kwdata'
const SETTINGS_KEY = 'nixontab.vm.settings'
/** The kernel's memory is wasm32: 4 GiB at most (a memory64 build would lift it). */
const MEMORY_MAX_MIB = 4096

/** The machine the boot menu configures. */
export interface Settings { cpus: number; memoryMiB: number }
/** One knob of the boot menu: its bounds on this device, and why. */
export interface Knob { min: number; max: number; step: number; value: number; default: number; note: string }

export interface Prepared {
  unkernel: any
  /** What the boot menu offers (Splash.configure()). */
  menu: { cpus: Knob; memoryMiB: Knob; remember: boolean; label: string }
}

/**
 * Load unkernel and work out what this device can give the VM: CPUs (shared
 * memory needs a cross-origin isolated page) and memory (what the device
 * reports, at most half of it; wasm32's 4 GiB). Starts from the choice
 * remembered last time, if any.
 */
export async function prepareVm(): Promise<Prepared> {
  const url = new URL('vendor/unkernel/dist/web.mjs', document.baseURI).href
  const [unkernel, manifest] = await Promise.all([
    import(/* @vite-ignore */ url),
    fetch('guest/manifest.json').then((r) => r.json()).catch(() => null)
  ])
  const support = await unkernel.checkSupport()
  if (!support.ok) throw new Error(`this browser cannot run unkernel: ${support.problems.join(', ')}`)

  const cores = navigator.hardwareConcurrency || 1
  const cpus: Knob = crossOriginIsolated
    ? { min: 1, max: cores, step: 1, value: 0, default: Math.max(1, Math.min(4, cores - 1)),
        note: `${cores} logical cores here; by default one is left for the page` }
    : { min: 1, max: 1, step: 1, value: 1, default: 1,
        note: 'one CPU: several need a cross-origin isolated page (COOP/COEP)' }

  const deviceGiB: number | undefined = (navigator as any).deviceMemory
  const auto = unkernel.autoMemoryMiB() as { mib: number }
  const max = Math.min(MEMORY_MAX_MIB, deviceGiB ? Math.max(512, deviceGiB * 1024 / 2) : MEMORY_MAX_MIB)
  const memoryMiB: Knob = {
    min: 512, max, step: 256, value: 0, default: Math.min(auto.mib, max),
    note: deviceGiB
      ? `device reports ${deviceGiB} GB: up to half of it, 4 GiB at most (wasm32)`
      : '4 GiB at most (wasm32 kernel)'
  }

  let saved: Partial<Settings> | null = null
  try { saved = JSON.parse(localStorage.getItem(SETTINGS_KEY) ?? 'null') } catch {}
  const pick = (k: Knob, v: number | undefined) =>
    Math.min(k.max, Math.max(k.min, Math.round((v ?? k.default) / k.step) * k.step))
  cpus.value = pick(cpus, saved?.cpus)
  memoryMiB.value = pick(memoryMiB, saved?.memoryMiB)

  const version = /nixos-system-[^-]+-(\d+\.\d+)/.exec(manifest?.toplevel ?? '')?.[1]
  return { unkernel, menu: { cpus, memoryMiB, remember: saved != null, label: `NixOS${version ? ` ${version}` : ''} · aarch64` } }
}

/** Keep (or forget) the boot menu's choice for the next boots. */
export function rememberSettings(settings: Settings | null) {
  try {
    if (settings) localStorage.setItem(SETTINGS_KEY, JSON.stringify(settings))
    else localStorage.removeItem(SETTINGS_KEY)
  } catch {}
}

export async function startVm(prepared: Prepared, settings: Settings, hooks: { onStep?: (id: string) => void } = {}): Promise<Vm> {
  const { unkernel } = prepared
  // The data disk (the root's changes) is one tab's at a time: hold a lock
  // for the page's life; without it, run on a throwaway copy in memory.
  const persistence = await holdLock(DISK_LOCK) ? 'opfs' : 'memory'
  const wisp = `${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/wisp/`

  hooks.onStep?.('linux')
  const kernel: Kernel = await unkernel.createKernel({
    worker: true,
    cpus: settings.cpus,
    memoryMiB: settings.memoryMiB,
    // If the browser cannot allocate that much, smaller sizes, as unkernel's own default.
    memoryFallbackMiB: (unkernel.DEFAULT_MEMORY_FALLBACK_MIB as number[]).filter((m) => m < settings.memoryMiB),
    distro: new URL('guest/nixos.erofs', document.baseURI).href,
    disks: [persistence === 'opfs'
      ? { kind: 'data', template: 'bundled', backend: 'opfs' }
      : { kind: 'data', template: 'bundled', mode: 'snapshot' }],
    net: { kind: 'net', backend: { kind: 'wisp', servers: wisp } },
    onDiskError: (i: number, e: unknown) => console.error(`disk ${i}:`, e)
  })
  ;(window as any).kernel = kernel // handy from devtools

  // Console output: keep the tail for late subscribers.
  let history = new Uint8Array(0)
  const subs = new Set<(b: Uint8Array) => void>()
  kernel.onOutput((chunk) => {
    const merged = new Uint8Array(Math.min(history.length + chunk.length, HISTORY_MAX))
    const keep = merged.length - Math.min(chunk.length, merged.length)
    merged.set(history.subarray(history.length - keep), 0)
    merged.set(chunk.subarray(chunk.length - (merged.length - keep)), keep)
    history = merged
    for (const cb of subs) cb(chunk)
  })
  // Flush the data disk when the tab goes away (writes are also flushed as they come).
  addEventListener('pagehide', () => { void kernel.sync({ timeout: 2000 }) })

  const exec: Vm['exec'] = async (command, { cwd = '/root', timeoutMs = 120_000, maxOutput = 30_000 } = {}) => {
    const abort = new AbortController()
    const timer = setTimeout(() => abort.abort(), timeoutMs)
    try {
      const r = await kernel.exec(BASH, ['-c', `exec 2>&1\n${command}`], { ...AS_ROOT, cwd, signal: abort.signal })
      let output = r.stdout
      if (output.length > maxOutput) {
        const half = Math.floor(maxOutput / 2)
        output = output.slice(0, half) + '\n[... truncated ...]\n' + output.slice(-half)
      }
      return { exitCode: r.exitCode ?? 128 + (r.signal ?? 0), output }
    } catch (e) {
      if (abort.signal.aborted) throw new Error(`timeout after ${timeoutMs / 1000}s`)
      throw e
    } finally {
      clearTimeout(timer)
    }
  }

  // Up once kwtty answers (systemd starts it with multi-user.target).
  const booted = (async () => {
    for (;;) {
      try {
        await kernel.exec('/bin/sh', ['-c', 'true'], { ...AS_ROOT, timeout: 60_000 })
        return
      } catch (e) {
        console.debug('waiting for kwtty:', e)
      }
    }
  })()

  return {
    kernel,
    history: () => history,
    onConsole: (cb) => { subs.add(cb); return () => subs.delete(cb) },
    booted,
    persistence,
    openPty: ({ cols, rows, cwd = '/root' }) => kernel.spawn(BASH, ['-l'], { ...AS_ROOT, cols, rows, cwd }),
    exec
  }
}

/** Take a Web Lock and keep it until the page goes away; false if another tab has it. */
function holdLock(name: string): Promise<boolean> {
  if (!navigator.locks) return Promise.resolve(true)
  return new Promise((resolve) => {
    void navigator.locks.request(name, { ifAvailable: true }, (lock) => {
      resolve(lock != null)
      return lock ? new Promise(() => {}) : undefined
    })
  })
}
