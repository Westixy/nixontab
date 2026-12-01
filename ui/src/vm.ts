import { ago, autoSave, dropSession, loadSession, saveSession, savedSession, sessionOwner, type SessionMeta } from './session'
import { Vault } from './vault'
import { SshAgent } from './sshagent'
import { guestMayRead, guestPatterns } from './guestsecrets'
import { loadCatalog } from './catalog'
import { pullSettings, settingsChanged } from './settings'
import { lang } from './i18n'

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
  /** The SSH agent the guest uses (its key never enters the VM). */
  ssh: SshAgent
  /** Save the session now (it is also saved whenever the tab is hidden); null: not kept here. */
  save(): Promise<SessionMeta | null>
  /** A login shell on a fresh pty, as the user. */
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
 * own). AS_ROOT: for the host's own chores only.
 */
const PATH = [
  '/run/wrappers/bin', `${HOME}/.nix-profile/bin`, `/etc/profiles/per-user/${USER}/bin`,
  '/nix/var/nix/profiles/default/bin', '/run/current-system/sw/bin'
].join(':')
export const AS_USER = { user: USER, env: { PATH, SSH_AUTH_SOCK: '/run/nixontab-ssh/agent.sock' } } as const
export const AS_ROOT = { user: 'root', env: { PATH } } as const
const DISK_LOCK = 'nixontab-kwdata'
const SETTINGS_KEY = 'nixontab.vm.settings'
/**
 * A choice the next load starts with (sessionStorage, read once by main.ts):
 * who is already decided, the machine's settings (no question, no menu).
 * Set by the startup screen and by the Bureau's "Restart to apply".
 */
export const PENDING_KEY = 'nixontab.boot.pending'
/** The kernel's memory is wasm32: 4 GiB at most (a memory64 build would lift it). */
const MEMORY_MAX_MIB = 4096

/** The disk never grows past this in the menu (it is sparse: only what is written is stored). */
const DISK_MAX_GIB = 64
const GiB = 2 ** 30

/** The machine the boot menu configures. */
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

export interface Prepared {
  unkernel: any
  /** The kernel command line the image wants (its manifest). */
  cmdline?: string
  /** This image and unkernel: what a saved session must have run. */
  image?: string
  /** Where the image is (the site's guest/), and which kind: lean (no module enabled) or full. */
  distro: string
  variant: 'lean' | 'full'
  unkernelVersion?: string
  /** A saved session this machine can resume. */
  session: SessionMeta | null
  /** The user's secrets and key (the saved session is encrypted to it). */
  vault: Vault
  /** The data disk can be kept here: OPFS works and no other tab has it. */
  canKeep: boolean
  /** What the boot menu offers (Splash.configure()). */
  menu: {
    cpus: Knob; memoryMiB: Knob; diskGiB?: Knob; keep: boolean; keepBlocked?: string; remember: boolean; label: string; resume?: string
    vault: ReturnType<Vault['state']> & { resumable: boolean }
  }
}

/**
 * Load unkernel and work out what this device can give the VM: CPUs (shared
 * memory needs a cross-origin isolated page) and memory (what the device
 * reports, at most half of it; wasm32's 4 GiB) and disk (what is saved,
 * what the browser's storage has left). Starts from the choice remembered
 * last time, if any.
 */
export async function prepareVm(): Promise<Prepared> {
  const url = new URL('vendor/unkernel/dist/web.mjs', document.baseURI).href
  const [unkernel, vault] = await Promise.all([
    import(/* @vite-ignore */ url),
    Vault.open()
  ])
  // The user's settings from the server into the cache (before the machine's
  // choice is read below); a language from another device: reload into it, once.
  const { languageChanged } = await pullSettings(vault, lang())
  if (languageChanged && !sessionStorage.getItem('nixontab.settings.reloaded')) {
    sessionStorage.setItem('nixontab.settings.reloaded', '1')
    location.reload()
    await new Promise(() => {})
  }
  // Which machine: the lean one (NixOS's essentials and Nix) for a user with no
  // module enabled, the full one otherwise (lean-image.md).
  const enabled = await vault.modules()
    .then((m) => Object.values(m as Record<string, any>).some((x) => x?.enabled === true))
    .catch(() => false)
  const variant: 'lean' | 'full' = enabled ? 'full' : 'lean'
  const getManifest = (p: string) => fetch(p).then((r) => (r.ok ? r.json() : null)).catch(() => null)
  const manifest = (variant === 'lean' ? await getManifest('guest/manifest-lean.json') : null) ?? await getManifest('guest/manifest.json')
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

  // The data disk: each user's own, one tab at a time (a Web Lock, held for
  // the page's life), in OPFS (not in a private window, for one).
  sessionOwner(vault.account.id)
  const locked = await holdLock(`${DISK_LOCK}-${vault.account.id}`)
  const opfs = unkernel.opfsBlocker() == null && await unkernel.opfsAvailable().catch(() => false)
  const canKeep = locked && opfs
  const keepBlocked = !locked ? 'nixontab is open in another tab, which keeps the changes: this one is a throwaway copy'
    : !opfs ? 'this browser gives no persistent storage here (a private window?): throwaway only'
    : undefined
  let diskGiB: Knob | undefined
  if (canKeep) {
    const [info, est] = await Promise.all([
      unkernel.dataDiskInfo({ backend: 'opfs', bytes: true, name: `kwdata-${vault.account.id.slice(0, 16)}` }).catch(() => null),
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
    || session.recipient !== vault.account.recipient)) {
    console.info('the saved session is from another image, unkernel or key: dropped')
    await dropSession()
    session = null
  }
  const fmtMem = (m: number) => m >= 1024 ? `${+(m / 1024).toFixed(2)} GiB` : `${m} MiB`
  return (last = {
    unkernel,
    canKeep,
    cmdline: manifest?.cmdline,
    image: manifest?.image,
    distro: manifest?.distro ?? 'guest/nixos.erofs',
    variant: manifest?.distro === 'guest/lean.erofs' ? 'lean' : 'full',
    unkernelVersion: manifest?.unkernel,
    session,
    vault,
    menu: {
      cpus, memoryMiB, diskGiB, keepBlocked,
      keep: canKeep && (saved?.keep ?? true),
      remember: saved != null,
      label: `NixOS${version ? ` ${version}` : ''} · aarch64`,
      resume: session ? `saved ${ago(session.savedAt)} · ${session.cpus} CPUs · ${fmtMem(session.memoryMiB)}` : undefined,
      vault: { ...vault.state(), resumable: session != null }
    }
  })
}

let last: Prepared | null = null
/** What `prepareVm` found for this page: the bounds and the choice for the next start (the Bureau's Machine settings). */
export function preparedMachine(): Prepared | null { return last }

/** Keep (or forget) the boot menu's choice for the next boots. */
export function rememberSettings(settings: Settings | null) {
  try {
    if (settings) {
      const { reset: _r, resume: _s, ...kept } = settings // one boot only
      localStorage.setItem(SETTINGS_KEY, JSON.stringify(kept))
    }
    else localStorage.removeItem(SETTINGS_KEY)
  } catch {}
  settingsChanged()
}

export interface StartHooks {
  onStep?: (id: string) => void
  /** The saved session did not resume (why): booting instead. */
  onResumeFailed?: (why: string) => void
}

export async function startVm(prepared: Prepared, settings: Settings, hooks: StartHooks = {}): Promise<Vm> {
  const { unkernel } = prepared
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
    await unkernel.resetDataDisk({ backend: 'opfs', name: diskName(prepared) }) // the next open starts again from the template
  }
  // The VM's network. Its grant (a cookie the grant's answer sets, never in the URL) lets
  // nixontabd relay it and opens llm.internal (the user's LLM keys, added by nixontabd).
  await prepared.vault.llmGrant().catch((e) => { console.warn('no network grant for the guest:', e) })
  const wisp = `${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/wisp/`
  // The devices: the same for a boot and a resume (a restore needs the ones it was saved with).
  const devices = {
    distro: new URL(prepared.distro, document.baseURI).href,
    disks: [persistence === 'opfs'
      ? { kind: 'data', template: 'bundled', backend: 'opfs', name: diskName(prepared), ...(settings.diskGiB ? { size: settings.diskGiB * GiB } : {}) }
      : { kind: 'data', template: 'bundled', mode: 'snapshot', snapshotLimit: -1 }], // throwaway: from the template
    net: { kind: 'net', backend: { kind: 'wisp', servers: wisp } },
    onDiskError: (i: number, e: unknown) => console.error(`disk ${i}:`, e)
  }

  let restored: Kernel | null = null
  if (session) {
    try {
      hooks.onStep?.('session')
      const restore = unkernel.decodeSnapshot(await loadSession(prepared.vault))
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

  serveSecrets(kernel, prepared.vault)
  const ssh = new SshAgent(prepared.vault)
  if ((kernel as any).vsock) ssh.serve((kernel as any).vsock)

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
  // Leaving the page (reload, another URL, closing): flush the data disk and
  // stop the machine at once. Left to the browser, its memory (gigabytes of
  // shared memory, its CPU workers) is freed late, and a reload that starts
  // the next machine meanwhile could crash the tab (out of memory). Disk
  // writes are flushed as they come; the save on hide rarely finishes during
  // a reload anyway (the last saved session stays: it is written aside).
  addEventListener('pagehide', (e) => {
    if ((e as PageTransitionEvent).persisted) return // kept in the back/forward cache: it may come back
    // The data disk's writes are flushed as they come: end the machine now.
    // (Terminating the workers here too made reload crashes more frequent in
    // headless Chromium, 4 in 6: kept out; see vm-runtime.md.)
    void kernel.stop?.()
  })

  const exec: Vm['exec'] = async (command, { cwd = HOME, timeoutMs = 120_000, maxOutput = 30_000 } = {}) => {
    const abort = new AbortController()
    const timer = setTimeout(() => abort.abort(), timeoutMs)
    try {
      // The system environment (environment.variables: llm.internal for Claude Code, the SSH agent…),
      // as a login shell would have it; kwtty only passes AS_USER's.
      const r = await kernel.exec(BASH, ['-c', `exec 2>&1\n[ -r /etc/set-environment ] && . /etc/set-environment\n${command}`], { ...AS_USER, cwd, signal: abort.signal })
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
    ? autoSave(() => saveSession(kernel, unkernel.encodeSnapshot, prepared.vault, {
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
    ssh,
    save: () => saver?.save() ?? Promise.resolve(null),
    openPty: ({ cols, rows, cwd = HOME, command }) => kernel.spawn(BASH, command ? ['-lc', command] : ['-l'], { ...AS_USER, cols, rows, cwd }),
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

/** The guest's secrets (nix/secrets.nix): nixontab-secretd asks here, over vsock; only guestMayRead names (guestsecrets.ts). */
const SECRETS_PORT = 6420

/** What the guest may read now: the enabled modules' secrets with guest consumers (a few seconds' cache). */
function guestAllowlist(vault: Vault): () => Promise<string[]> {
  let cached: { at: number; patterns: Promise<string[]> } | null = null
  return () => {
    if (!cached || Date.now() - cached.at > 5_000) {
      const patterns = Promise.all([loadCatalog(), vault.modules()]).then(([cat, cfg]) =>
        guestPatterns(cat.manifests, (m) => !!(cfg[m.legacyId] as { enabled?: boolean } | undefined)?.enabled))
      patterns.catch(() => { cached = null })
      cached = { at: Date.now(), patterns }
    }
    return cached.patterns
  }
}

function serveSecrets(kernel: Kernel, vault: Vault) {
  const allowed = guestAllowlist(vault)
  const vsock = (kernel as any).vsock
  if (!vsock) return console.warn('no vsock: the guest gets no secrets')
  vsock.listen(SECRETS_PORT, async (conn: { readable: ReadableStream<Uint8Array>; writable: WritableStream<Uint8Array | string>; close(): void }) => {
    const w = conn.writable.getWriter()
    try {
      const r = conn.readable.getReader()
      let text = ''
      while (!text.includes('\n')) {
        const { value, done } = await r.read()
        if (done) break
        text += new TextDecoder().decode(value)
      }
      const { name, program } = JSON.parse(text)
      // The guest's own check can be skipped from inside the VM: the page's is the one that counts.
      if (!guestMayRead(String(name), await allowed())) throw new Error(`secret ${JSON.stringify(String(name).slice(0, 80))} is not for the guest`)
      const value = await vault.reveal(String(name), `guest ${String(program).slice(0, 160)}`)
      let bin = ''
      for (const b of value) bin += String.fromCharCode(b)
      await w.write(JSON.stringify({ value: btoa(bin) }) + '\n')
    } catch (e) {
      await w.write(JSON.stringify({ error: (e as Error)?.message ?? String(e) }) + '\n').catch(() => {})
    } finally {
      await w.close().catch(() => {})
    }
  })
}

/** Each user's data disk in OPFS. */
function diskName(prepared: Prepared): string {
  return `kwdata-${prepared.vault.account.id.slice(0, 16)}`
}
