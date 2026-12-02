import { ago, autoSave, dropSession, loadSession, saveSession, savedSession, sessionOwner, PLAIN, type SessionCrypto, type SessionMeta } from './session'

// The VM: unkernel (Linux compiled to WebAssembly) running a NixOS image,
// in a worker, loaded at runtime (not bundled) from vendor/unkernel.
//
// - console (hvc0): the boot log, fanned out to subscribers
// - terminals and exec: unkernel's spawn()/exec(), served in the guest by
//   kwtty (`kwbox tty serve`, see nix/guest.nix)
// - root changes: kept on unkernel's data disk (OPFS), across reloads
// - suspend/resume: the running machine saved when the tab is hidden (session.ts)
// - network: unkernel's user-mode TCP/IP, TCP out through a WISP relay (relay/)
//
// A distribution (Mowgli) builds on this: its own image and manifests, an
// account per user, the saved session encrypted (SessionCrypto), and hooks
// at start (onKernel: vsock services; beforeNetwork: the relay's grant).

/** The parts of unkernel's WorkerKernel we use (see its index.d.mts). */
export interface Kernel {
  onOutput(cb: (bytes: Uint8Array) => void): () => void
  exec(file: string, args?: readonly string[], opts?: ExecOptions): Promise<{ stdout: string; stderr: string; exitCode: number | null; signal: number | null }>
  exec(file: string, args: readonly string[] | undefined, opts: ExecOptions & { encoding: 'buffer' }): Promise<{ stdout: Uint8Array; stderr: Uint8Array; exitCode: number | null; signal: number | null }>
  spawn(file?: string, args?: readonly string[], opts?: PtyOptions): Promise<Pty>
  /** A byte stream to TCP `port` on the guest's 127.0.0.1 (kwtty's CONNECT): rejects with ECONNREFUSED when nothing listens. */
  connect(port: number, opts?: { timeout?: number; signal?: AbortSignal }): Promise<GuestSocket>
  sync(opts?: { timeout?: number }): Promise<boolean>
  snapshot(opts?: { dropCaches?: boolean }): Promise<unknown>
  stop(): Promise<unknown>
  readonly exited: Promise<{ code: number; reason?: string }>
}
export interface GuestSocket {
  readonly readable: ReadableStream<Uint8Array>
  readonly writable: WritableStream<Uint8Array>
  close(): Promise<void>
  readonly closed: Promise<'closed' | 'reset'>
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
  /** Where the user's changes live: "opfs" (kept), or "memory" (a throwaway session). */
  persistence: 'opfs' | 'memory'
  /** It resumed a saved session (no boot). */
  resumed: boolean
  /** Save the session now (it is also saved whenever the tab is hidden); null: not kept here. */
  save(): Promise<SessionMeta | null>
  /** A login shell in a pty, or `command` run by one (`bash -lc`). */
  openPty(opts: { cols: number; rows: number; cwd?: string; command?: string }): Promise<Pty>
  /** `bash -c command` as the user, stdout and stderr merged (as the agent's tools expect). */
  exec(command: string, opts?: { cwd?: string; timeoutMs?: number; maxOutput?: number }): Promise<ExecResult>
}

const HISTORY_MAX = 512 * 1024
// Every worker the page starts (unkernel's CPUs, the agent…), so that leaving
// the page can end them at once: Worker.terminate() is synchronous, while
// kernel.stop() is not and the page is gone before it finishes. Left to the
// browser, their memory (gigabytes of shared memory) was freed late, and the
// next page's machine could crash the tab (out of memory). Wrapped before
// unkernel is imported (prepareVm).
const workers = new Set<Worker>()
const NativeWorker = globalThis.Worker
if (NativeWorker) {
  globalThis.Worker = class extends NativeWorker {
    constructor(url: string | URL, opts?: WorkerOptions) { super(url, opts); workers.add(this) }
  } as typeof Worker
}

const BASH = '/run/current-system/sw/bin/bash'
/** The guest's user: terminals, files and the assistant (root through sudo). */
export const USER = 'user'
export const HOME = `/home/${USER}`
/**
 * How the host runs things in the guest: as the user, with NixOS's PATH
 * (kwtty's default PATH is a FHS one, empty on NixOS; login shells set their
 * own). AS_ROOT: for the host's own chores only. A distribution adds its
 * own variables (VmOptions.userEnv).
 */
export const PATH = [
  '/run/wrappers/bin', `${HOME}/.nix-profile/bin`, `/etc/profiles/per-user/${USER}/bin`,
  '/nix/var/nix/profiles/default/bin', '/run/current-system/sw/bin'
].join(':')
export const AS_USER = { user: USER, env: { PATH } } as const
export const AS_ROOT = { user: 'root', env: { PATH } } as const
const DISK_LOCK = 'nixontab-kwdata'
const SETTINGS_KEY = 'nixontab.vm.settings'
/** The kernel's memory is wasm32: 4 GiB at most (a memory64 build would lift it). */
const MEMORY_MAX_MIB = 4096

/** The disk never grows past this in the menu (it is sparse: only what is written is stored). */
const DISK_MAX_GIB = 64
const GiB = 2 ** 30

/** The machine a boot menu configures. */
export interface Settings {
  cpus: number
  memoryMiB: number
  /** The data disk's size (it only grows), when the changes are kept. */
  diskGiB?: number
  /** Keep the root's changes on the data disk (OPFS), else a throwaway copy. */
  keep: boolean
  /** Erase the kept changes before this boot (never remembered). */
  reset?: boolean
  /** Resume the saved session instead of booting (never remembered). */
  resume?: boolean
}
/** One knob of the boot menu: its bounds on this device, and why. */
export interface Knob { min: number; max: number; step: number; value: number; default: number; note: string }

/** What a distribution tells prepareVm. Every field has a default: a bare NixOS from the site's guest/. */
export interface VmOptions {
  /** Whose machine: names the data disk, its lock and the saved session's directory (default "local"). */
  account?: string
  /** The image manifests to try, in order (default ["guest/manifest.json"]): the first one found is booted. */
  manifests?: string[]
  /** How the saved session is encrypted (default: not at all). */
  crypto?: SessionCrypto
  /** unkernel's browser entry (default vendor/unkernel/dist/web.mjs, from the page). */
  unkernelUrl?: string
  /** The WISP relay (default ws(s)://<this host>/wisp/). */
  wisp?: string
  /** More environment for what the host runs as the user (exec, terminals). */
  userEnv?: Record<string, string>
  /** The OPFS directory of saved sessions (default "nixontab"). */
  sessionDir?: string
}

export interface Prepared {
  unkernel: any
  options: VmOptions
  account: string
  crypto: SessionCrypto
  /** The kernel command line the image wants (its manifest). */
  cmdline?: string
  /** This image and unkernel: what a saved session must have run. */
  image?: string
  /** Where the image is (from its manifest). */
  distro: string
  unkernelVersion?: string
  /** A saved session this machine can resume. */
  session: SessionMeta | null
  /** The data disk can be kept here: OPFS works and no other tab has it. */
  canKeep: boolean
  /** What a boot menu offers. */
  menu: {
    cpus: Knob; memoryMiB: Knob; diskGiB?: Knob; keep: boolean; keepBlocked?: string; remember: boolean; label: string; resume?: string
  }
}

/**
 * Load unkernel and work out what this device can give the VM: CPUs (shared
 * memory needs a cross-origin isolated page) and memory (what the device
 * reports, at most half of it; wasm32's 4 GiB) and disk (what is saved,
 * what the browser's storage has left). Starts from the choice remembered
 * last time, if any.
 */
export async function prepareVm(options: VmOptions = {}): Promise<Prepared> {
  const account = options.account ?? 'local'
  const crypto = options.crypto ?? PLAIN
  const url = new URL(options.unkernelUrl ?? 'vendor/unkernel/dist/web.mjs', document.baseURI).href
  const unkernel = await import(/* @vite-ignore */ url)
  const getManifest = (p: string) => fetch(p).then((r) => (r.ok ? r.json() : null)).catch(() => null)
  let manifest: any = null
  for (const m of options.manifests ?? ['guest/manifest.json']) if ((manifest = await getManifest(m))) break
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

  // The data disk: each account's own, one tab at a time (a Web Lock, held for
  // the page's life), in OPFS (not in a private window, for one).
  sessionOwner(account, options.sessionDir)
  const locked = await holdLock(`${DISK_LOCK}-${account}`)
  const opfs = unkernel.opfsBlocker() == null && await unkernel.opfsAvailable().catch(() => false)
  const canKeep = locked && opfs
  const keepBlocked = !locked ? 'this machine is open in another tab, which keeps the changes: this one is a throwaway copy'
    : !opfs ? 'this browser gives no persistent storage here (a private window?): throwaway only'
    : undefined
  let diskGiB: Knob | undefined
  if (canKeep) {
    const [info, est] = await Promise.all([
      unkernel.dataDiskInfo({ backend: 'opfs', bytes: true, name: diskName(account) }).catch(() => null),
      navigator.storage?.estimate?.().catch(() => null)
    ])
    const size = info?.exists && info.size ? info.size / GiB : 0
    const stored = (info?.bytes ?? 0) / GiB
    const free = est?.quota != null ? (est.quota - (est.usage ?? 0)) / GiB : DISK_MAX_GIB
    const min = Math.max(1, Math.ceil(size))
    const max = Math.max(min, Math.min(DISK_MAX_GIB, Math.floor(free + stored)))
    const gib = (n: number) => n < 1 ? `${Math.round(n * 1024)} MiB` : `${n.toFixed(1)} GiB`
    diskGiB = {
      min, max, step: 1, value: 0, default: Math.min(max, Math.max(min, 8)),
      note: info?.exists
        ? `${gib(stored)} of changes stored, ${gib(free)} free in this browser · it only grows`
        : `new disk · ${gib(free)} free in this browser · it only grows`
    }
  }

  let saved: Partial<Settings> | null = null
  try { saved = JSON.parse(localStorage.getItem(SETTINGS_KEY) ?? 'null') } catch {}
  const pick = (k: Knob, v: number | undefined) =>
    Math.min(k.max, Math.max(k.min, Math.round((v ?? k.default) / k.step) * k.step))
  cpus.value = pick(cpus, saved?.cpus)
  memoryMiB.value = pick(memoryMiB, saved?.memoryMiB)
  if (diskGiB) diskGiB.value = pick(diskGiB, saved?.diskGiB)

  const version = /nixos-system-[^-]+-(\d+\.\d+)/.exec(manifest?.toplevel ?? '')?.[1]

  // A saved session resumes only on the same image and unkernel, with the
  // data disk it was saved with (here, and not in use by another tab).
  let session = canKeep ? await savedSession() : null
  // (One saved while the key is locked is kept: the boot menu asks for the key.)
  if (session && (session.image !== manifest?.image || session.unkernel !== manifest?.unkernel
    || session.recipient !== crypto.recipient)) {
    console.info('the saved session is from another image, unkernel or key: dropped')
    await dropSession()
    session = null
  }
  const fmtMem = (m: number) => m >= 1024 ? `${+(m / 1024).toFixed(2)} GiB` : `${m} MiB`
  return {
    unkernel,
    options,
    account,
    crypto,
    canKeep,
    cmdline: manifest?.cmdline,
    image: manifest?.image,
    distro: manifest?.distro ?? 'guest/nixos.erofs',
    unkernelVersion: manifest?.unkernel,
    session,
    menu: {
      cpus, memoryMiB, diskGiB, keepBlocked,
      keep: canKeep && (saved?.keep ?? true),
      remember: saved != null,
      label: `NixOS${version ? ` ${version}` : ''} · aarch64`,
      resume: session ? `saved ${ago(session.savedAt)} · ${session.cpus} CPUs · ${fmtMem(session.memoryMiB)}` : undefined
    }
  }
}

/** Keep (or forget) the boot menu's choice for the next boots. */
export function rememberSettings(settings: Settings | null) {
  try {
    if (settings) {
      const { reset: _r, resume: _s, ...kept } = settings // one boot only
      localStorage.setItem(SETTINGS_KEY, JSON.stringify(kept))
    }
    else localStorage.removeItem(SETTINGS_KEY)
  } catch {}
}

export interface StartHooks {
  onStep?: (id: string) => void
  /** The saved session did not resume (why): booting instead. */
  onResumeFailed?: (why: string) => void
  /** Before the network starts (a relay's grant, a cookie…). */
  beforeNetwork?: () => Promise<void>
  /** The kernel exists (booting or resumed): serve the guest's vsock ports here. */
  onKernel?: (kernel: Kernel) => void
}

export async function startVm(prepared: Prepared, settings: Settings, hooks: StartHooks = {}): Promise<Vm> {
  const { unkernel, options } = prepared
  const session = settings.resume ? prepared.session : null
  if (session) {
    // The machine as it was saved: its CPUs, memory and disk size.
    settings = { ...settings, cpus: session.cpus, memoryMiB: session.memoryMiB, diskGiB: session.diskGiB, keep: true, reset: false }
  } else {
    await dropSession() // a boot: the saved session would not match the disk any more
  }
  const persistence = settings.keep && prepared.canKeep ? 'opfs' : 'memory'
  if (persistence === 'opfs' && settings.reset) {
    hooks.onStep?.('emulator')
    await unkernel.resetDataDisk({ backend: 'opfs', name: diskName(prepared.account) }) // the next open starts again from the template
  }
  await hooks.beforeNetwork?.().catch((e) => { console.warn('before the network:', e) })
  const wisp = options.wisp ?? `${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/wisp/`
  // The devices: the same for a boot and a resume (a restore needs the ones it was saved with).
  const devices = {
    distro: new URL(prepared.distro, document.baseURI).href,
    disks: [persistence === 'opfs'
      ? { kind: 'data', template: 'bundled', backend: 'opfs', name: diskName(prepared.account), ...(settings.diskGiB ? { size: settings.diskGiB * GiB } : {}) }
      : { kind: 'data', template: 'bundled', mode: 'snapshot', snapshotLimit: -1 }], // throwaway: from the template
    net: { kind: 'net', backend: { kind: 'wisp', servers: wisp } },
    onDiskError: (i: number, e: unknown) => console.error(`disk ${i}:`, e)
  }

  let restored: Kernel | null = null
  if (session) {
    try {
      hooks.onStep?.('session')
      const restore = unkernel.decodeSnapshot(await loadSession(prepared.crypto))
      hooks.onStep?.('restore')
      restored = await unkernel.createKernel({ worker: true, transferRestore: true, restore, ...devices })
    } catch (e) {
      const why = (e as Error)?.message ?? String(e)
      console.warn('the saved session did not resume:', why)
      await dropSession()
      hooks.onResumeFailed?.(why)
    }
  }
  const resumed = restored != null
  if (!resumed) hooks.onStep?.('linux')
  const kernel: Kernel = restored ?? await unkernel.createKernel({
      worker: true,
      ...(prepared.cmdline ? { cmdline: prepared.cmdline } : {}),
      cpus: settings.cpus,
      memoryMiB: settings.memoryMiB,
      // If the browser cannot allocate that much, smaller sizes, as unkernel's own default.
      memoryFallbackMiB: (unkernel.DEFAULT_MEMORY_FALLBACK_MIB as number[]).filter((m) => m < settings.memoryMiB),
      ...devices
    })
  ;(window as any).kernel = kernel // handy from devtools
  hooks.onKernel?.(kernel)
  const asUser = { user: USER, env: { ...AS_USER.env, ...options.userEnv } }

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
  // Leaving the page (reload, another URL, closing): stop the machine at
  // once. Left to the browser, its memory (gigabytes of shared memory, its
  // CPU workers) is freed late, and a reload that starts the next machine
  // meanwhile could crash the tab (out of memory). Disk writes are flushed
  // as they come; the save on hide rarely finishes during a reload anyway
  // (the last saved session stays: it is written aside).
  addEventListener('pagehide', (e) => {
    if ((e as PageTransitionEvent).persisted) return // kept in the back/forward cache: it may come back
    // (Terminating the workers here too made reload crashes more frequent in
    // headless Chromium, 4 in 6: kept out; see vm-runtime.md.)
    void kernel.stop?.()
  })

  const exec: Vm['exec'] = async (command, { cwd = HOME, timeoutMs = 120_000, maxOutput = 30_000 } = {}) => {
    const abort = new AbortController()
    const timer = setTimeout(() => abort.abort(), timeoutMs)
    try {
      // The system environment (environment.variables), as a login shell
      // would have it; kwtty only passes asUser's.
      const r = await kernel.exec(BASH, ['-c', `exec 2>&1\n[ -r /etc/set-environment ] && . /etc/set-environment\n${command}`], { ...asUser, cwd, signal: abort.signal })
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

  // Up once kwtty answers (systemd starts it with multi-user.target). A
  // resumed machine answers at once (its wall clock was stepped by unkernel);
  // it gets fresh entropy, or it would replay the saved one.
  const booted = (async () => {
    for (;;) {
      try {
        await kernel.exec('/bin/sh', ['-c', 'true'], { ...AS_ROOT, timeout: 60_000 })
        break
      } catch (e) {
        console.debug('waiting for kwtty:', e)
      }
    }
    if (resumed) {
      hooks.onStep?.('reconnect')
      await kernel.exec('/bin/sh', ['-c', 'cat > /dev/urandom'], { ...AS_ROOT, input: crypto.getRandomValues(new Uint8Array(512)) })
        .catch((e) => console.warn('reseeding the guest failed:', e))
    }
  })()

  // A kept session is saved whenever the tab is hidden, once the machine is up.
  const saver = persistence === 'opfs'
    ? autoSave(() => saveSession(kernel, unkernel.encodeSnapshot, prepared.crypto, {
        image: prepared.image ?? '', unkernel: prepared.unkernelVersion ?? '',
        cpus: settings.cpus, memoryMiB: settings.memoryMiB, diskGiB: settings.diskGiB
      }), booted)
    : null

  return {
    kernel,
    history: () => history,
    onConsole: (cb) => { subs.add(cb); return () => subs.delete(cb) },
    booted,
    persistence,
    resumed,
    save: () => saver?.save() ?? Promise.resolve(null),
    openPty: ({ cols, rows, cwd = HOME, command }) => kernel.spawn(BASH, command ? ['-lc', command] : ['-l'], { ...asUser, cols, rows, cwd }),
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

/** Each account's data disk in OPFS. */
function diskName(account: string): string {
  return `kwdata-${account.slice(0, 16)}`
}
