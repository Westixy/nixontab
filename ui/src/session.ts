// Suspend and resume: the running machine, saved in this browser (OPFS) when
// the tab is hidden, resumed from the boot menu at the next visit instead
// of a boot.
//
// A snapshot is only good with the very disks it was taken with: the data
// disk must not have changed since (unkernel checks its identity and write
// generation, and refuses otherwise; we then boot). With the root's own
// changes in memory (nix/persist.nix), an idle machine does not write to it,
// so the last snapshot taken when the tab was hidden usually still holds
// when the tab is closed.
//
// The machine's memory holds whatever secrets its programs read: the file is
// an age file, encrypted to the user's key (vault.ts). Resuming decrypts it
// here, the server unwrapping only the header's file key (default mode).
//
// The snapshot is gzip'd before it is encrypted (the browser's
// CompressionStream): about 6× smaller (lean image: 180 → 28 MiB; full:
// 201 → 32 MiB, measured 2026-12-01), for 2 to 3 s more at the save. An
// older, uncompressed one still resumes (no gzip magic: read as it is).
import type { Vault } from './vault'

/** gzip's magic bytes: a compressed snapshot (unkernel's own MAGIC otherwise). */
const isGzip = (b: Uint8Array) => b.length > 2 && b[0] === 0x1f && b[1] === 0x8b

/** The snapshot's bytes, uncompressed if they were compressed. */
export async function gunzipSnapshot(bytes: Uint8Array): Promise<Uint8Array> {
  if (!isGzip(bytes)) return bytes
  return new Uint8Array(await new Response(new Blob([bytes as BlobPart]).stream().pipeThrough(new DecompressionStream('gzip'))).arrayBuffer())
}

const DIR = 'nixontab'
/** Each user's saved session in their own directory (set by prepareVm). */
let owner = 'default'
export function sessionOwner(id: string) { owner = id }
const SNAP = 'session.snap'
const META = 'session.json'

/** What resuming needs to match, and what the boot menu shows. */
export interface SessionMeta {
  /** The image and unkernel the machine ran (a restore needs the same). */
  image: string
  unkernel: string
  cpus: number
  memoryMiB: number
  /** The data disk's size: given again unchanged (a size change grows it). */
  diskGiB?: number
  savedAt: number
  /** The file's size (encrypted). */
  bytes: number
  /** The age public key it is encrypted to (a new key: it cannot resume). */
  recipient: string
}

async function dir(): Promise<FileSystemDirectoryHandle> {
  const root = await (await navigator.storage.getDirectory()).getDirectoryHandle(DIR, { create: true })
  return root.getDirectoryHandle(owner, { create: true })
}

/** The saved session, if there is one (and its file is complete). */
export async function savedSession(): Promise<SessionMeta | null> {
  try {
    const d = await dir()
    const meta = JSON.parse(await (await (await d.getFileHandle(META)).getFile()).text()) as SessionMeta
    const snap = await (await d.getFileHandle(SNAP)).getFile()
    return snap.size === meta.bytes ? meta : null
  } catch {
    return null
  }
}

/** The snapshot, decrypted (in memory: unkernel decodes it as one buffer). */
export async function loadSession(vault: Vault): Promise<Uint8Array> {
  const file = await (await (await dir()).getFileHandle(SNAP)).getFile()
  const plain = await vault.decrypt(file.stream(), 'session snapshot')
  return gunzipSnapshot(new Uint8Array(await new Response(plain).arrayBuffer()))
}

/** Forget the saved session (a fresh boot, or one that did not resume). */
export async function dropSession(): Promise<void> {
  const d = await dir().catch(() => null)
  for (const name of [META, SNAP, `${SNAP}.tmp`]) await d?.removeEntry(name).catch(() => {})
}

/** Save the machine as it runs now (it goes on running). */
export async function saveSession(
  kernel: { snapshot(opts?: { dropCaches?: boolean }): Promise<unknown> },
  encode: (s: unknown) => Uint8Array,
  vault: Vault,
  meta: Omit<SessionMeta, 'savedAt' | 'bytes' | 'recipient'>
): Promise<SessionMeta> {
  // Drop the guest's file cache on the way: smaller, and it reads again what it needs.
  const bytes = encode(await kernel.snapshot({ dropCaches: true }))
  const d = await dir()
  // Encrypted as it is written, aside, then moved over: a tab closed
  // mid-write leaves the old one.
  const tmp = await d.getFileHandle(`${SNAP}.tmp`, { create: true })
  const gz = new Blob([bytes as BlobPart]).stream().pipeThrough(new CompressionStream('gzip'))
  await (await vault.encrypt(gz)).pipeTo(await tmp.createWritable())
  await d.removeEntry(META).catch(() => {})
  await (tmp as any).move(SNAP)
  const size = (await (await d.getFileHandle(SNAP)).getFile()).size
  const full: SessionMeta = { ...meta, savedAt: Date.now(), bytes: size, recipient: vault.account.recipient }
  const m = await (await d.getFileHandle(META, { create: true })).createWritable()
  await m.write(JSON.stringify(full))
  await m.close()
  return full
}

/**
 * Save the session whenever the tab is hidden (switching tabs, minimising,
 * closing: the save then only finishes if the browser lets it). One save
 * at a time; `save` again from devtools or tests.
 */
export function autoSave(save: () => Promise<SessionMeta>, ready: Promise<void>): { save: () => Promise<SessionMeta | null> } {
  let running: Promise<SessionMeta | null> | null = null
  let up = false
  void ready.then(() => { up = true })
  const once = () => {
    if (!up) return Promise.resolve(null) // not before the machine is up
    running ??= save()
      .then((m) => { console.info(`session saved: ${(m.bytes / 2 ** 20).toFixed(0)} MiB`); return m })
      .catch((e) => { console.warn('session save failed:', e); return null })
      .finally(() => { running = null })
    return running
  }
  document.addEventListener('visibilitychange', () => { if (document.visibilityState === 'hidden') void once() })
  return { save: once }
}

/** "3 min ago" */
export function ago(ms: number): string {
  const s = Math.max(0, (Date.now() - ms) / 1000)
  if (s < 60) return 'just now'
  if (s < 3600) return `${Math.round(s / 60)} min ago`
  if (s < 86400) return `${Math.round(s / 3600)} h ago`
  return `${Math.round(s / 86400)} days ago`
}
