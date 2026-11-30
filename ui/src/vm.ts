// The v86 VM: emulator setup, the boot console (ttyS0) fan-out, and guestd
// (PTYs + exec over the virtio console). v86 is loaded at runtime (not
// bundled) from /vendor/v86.
import { createGuestd } from './guestd.js'
import { machineOptions } from './vmconfig.js'

export interface V86 {
  add_listener(event: string, cb: (arg: any) => void): void
  serial0_send(data: string): void
  read_file(path: string): Promise<Uint8Array>
  create_file(path: string, data: Uint8Array): Promise<void>
}

export interface Vm {
  emulator: V86
  /** Everything the serial console printed so far (for late terminals). */
  history(): Uint8Array
  onSerial(cb: (bytes: Uint8Array) => void): () => void
  guestd: ReturnType<typeof createGuestd>
  /** guestd said HELLO: the system is up and terminals can open. */
  booted: Promise<void>
}

const HISTORY_MAX = 512 * 1024

export type BootMode = 'scratch' | 'snapshot'

export const SNAPSHOT_STATE = 'snapshot/state.bin.zst'

export async function startVm(mode: BootMode): Promise<Vm> {
  const boot = await (await fetch('guest/boot.json')).json()
  const v86url = new URL('vendor/v86/libv86.mjs', document.baseURI).href
  const { V86 } = await import(/* @vite-ignore */ v86url)

  const emulator: V86 = new V86(machineOptions((p: string) => p, {
    cmdline: boot.cmdline,
    initialState: mode === 'snapshot' ? SNAPSHOT_STATE : undefined,
    relayUrl: `${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/wisp/`
  }))
  ;(window as any).emulator = emulator // handy from devtools

  // Serial output arrives byte by byte: batch per animation frame.
  let history = new Uint8Array(0)
  const subs = new Set<(b: Uint8Array) => void>()
  let pending: number[] = []
  emulator.add_listener('serial0-output-byte', (b: number) => {
    if (pending.length === 0) requestAnimationFrame(() => {
      const chunk = new Uint8Array(pending)
      pending = []
      const merged = new Uint8Array(Math.min(history.length + chunk.length, HISTORY_MAX))
      const keep = merged.length - chunk.length
      merged.set(history.subarray(history.length - keep), 0)
      merged.set(chunk, keep)
      history = merged
      for (const cb of subs) cb(chunk)
    })
    pending.push(b)
  })

  const guestd = createGuestd(emulator)
  const booted = guestd.ready.then(async () => {
    if (mode === 'snapshot') await afterRestore(guestd)
  })

  return {
    emulator,
    history: () => history,
    onSerial: (cb) => { subs.add(cb); return () => subs.delete(cb) },
    guestd,
    booted
  }
}

/** A restored machine wakes up with the snapshot's clock and entropy pool. */
async function afterRestore(guestd: ReturnType<typeof createGuestd>) {
  const seed = btoa(String.fromCharCode(...crypto.getRandomValues(new Uint8Array(512))))
  const now = Math.floor(Date.now() / 1000)
  await guestd.exec(`date -s @${now} >/dev/null; echo ${seed} | base64 -d > /dev/urandom`, { timeoutMs: 30_000 })
    .catch((e: Error) => console.warn('post-restore fixups failed:', e.message))
}
