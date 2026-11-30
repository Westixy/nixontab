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

export type BootMode = 'scratch' | 'snapshot'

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

export async function startVm(_mode: BootMode, hooks: { onStep?: (id: string) => void } = {}): Promise<Vm> {
  const url = new URL('vendor/unkernel/dist/web.mjs', document.baseURI).href
  const unkernel = await import(/* @vite-ignore */ url)
  const support = await unkernel.checkSupport()
  if (!support.ok) throw new Error(`this browser cannot run unkernel: ${support.problems.join(', ')}`)

  // The data disk (the root's changes) is one tab's at a time: hold a lock
  // for the page's life; without it, run on a throwaway copy in memory.
  const persistence = await holdLock(DISK_LOCK) ? 'opfs' : 'memory'
  const wisp = `${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/wisp/`
  // Several CPUs need shared memory, so a cross-origin isolated page
  // (nixontabd sends COOP/COEP).
  const cpus = crossOriginIsolated ? Math.max(1, Math.min(4, navigator.hardwareConcurrency - 1)) : 1

  hooks.onStep?.('linux')
  const kernel: Kernel = await unkernel.createKernel({
    worker: true,
    cpus,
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
