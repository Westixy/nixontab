// The port proxy, page side: a web server in the VM shown on its own origin
// (p<port>-<token>.<host>, server/src/proxy.rs), never on nixontab's.
//
//   browser ──HTTP── nixontabd ──WebSocket── here ──kernel.connect(port)── guest
//
// One control line per open port; for each connection nixontabd asks for,
// a WebSocket piped to kernel.connect(port). It lives as long as the tab.
// Spec: doc/functionnalities/port-proxy.md.
import type { Kernel } from './vm'
import type { Vault } from './vault'

export interface GuestService {
  port: number
  /** The origin to open (an iframe, a new tab): `http(s)://p<port>-<token>.<host>/`. */
  url: string
  close(): void
}

const wsBase = () => `${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/api/proxy`

export class PortProxy {
  private open = new Map<number, Promise<GuestService>>()
  private kernel: Kernel
  private vault: Pick<Vault, 'proxyOpen'>

  // Plain fields (no parameter properties): tests load this file with Node's type stripping.
  constructor(kernel: Kernel, vault: Pick<Vault, 'proxyOpen'>) {
    this.kernel = kernel
    this.vault = vault
  }

  /** The service for a guest port (opened once per port, reused). */
  service(port: number): Promise<GuestService> {
    let s = this.open.get(port)
    if (!s) {
      s = this.start(port)
      this.open.set(port, s)
      s.catch(() => this.open.delete(port))
    }
    return s
  }

  private async start(port: number): Promise<GuestService> {
    const { url, ticket } = await this.vault.proxyOpen(port)
    const control = new WebSocket(`${wsBase()}/${ticket}/control`)
    await new Promise<void>((resolve, reject) => {
      control.addEventListener('open', () => resolve(), { once: true })
      control.addEventListener('error', () => reject(new Error(`guest port ${port}: no control line`)), { once: true })
    })
    control.addEventListener('message', (e) => {
      try {
        const { open } = JSON.parse(String(e.data))
        if (typeof open === 'string' && /^[0-9a-f]{1,64}$/.test(open)) void this.pipe(port, `${wsBase()}/${ticket}/conn/${open}`)
      } catch {}
    })
    control.addEventListener('close', () => this.open.delete(port))
    return { port, url, close: () => { control.close(); this.open.delete(port) } }
  }

  /** One connection: the WebSocket nixontabd waits for ⇄ the guest's TCP port. */
  private async pipe(port: number, wsUrl: string) {
    const ws = new WebSocket(wsUrl)
    ws.binaryType = 'arraybuffer'
    const sock = this.kernel.connect(port, { timeout: 10_000 })
    sock.catch(() => {}) // handled below, once the WebSocket is open
    let writer: WritableStreamDefaultWriter<Uint8Array> | undefined
    // Bytes from the browser, in order, once the guest connected.
    let chain: Promise<unknown> = sock.then((s) => { writer = s.writable.getWriter() }, () => {}) // a refusal is answered below
    ws.addEventListener('message', (e) => {
      const bytes = new Uint8Array(e.data as ArrayBuffer)
      chain = chain.then(() => writer?.write(bytes)).catch(() => ws.close())
    })
    ws.addEventListener('close', () => {
      chain = chain.then(() => writer?.close()).catch(() => {})
      void sock.then((s) => s.closed).catch(() => {})
    })
    await new Promise((r) => ws.addEventListener('open', r, { once: true }))
    let s
    try {
      s = await sock
    } catch (e) {
      // Nothing listens there (ECONNREFUSED) or the guest refused: nixontabd answers 502.
      ws.close(4000, String((e as Error)?.message ?? e).slice(0, 120))
      return
    }
    // Bytes from the guest, with a little back-pressure on the WebSocket.
    const reader = s.readable.getReader()
    try {
      for (;;) {
        const { value, done } = await reader.read()
        if (done) break
        while (ws.bufferedAmount > 1 << 20) await new Promise((r) => setTimeout(r, 10))
        if (ws.readyState !== WebSocket.OPEN) break
        ws.send(value)
      }
    } catch {}
    if (ws.readyState === WebSocket.OPEN) ws.close(1000)
  }
}

/**
 * A window's content: the guest service in a frame, with its address, reload and
 * "open in a tab". `target`: the service, or the service and the path to open
 * (known once it is started: IronClaw's login).
 */
export function mountGuestService(body: HTMLElement, target: Promise<GuestService | { service: GuestService; path: string }>, path = '/', labels = { reload: 'Reload', tab: 'Open in a new tab' }) {
  body.classList.add('nx-guest')
  const bar = document.createElement('div')
  bar.className = 'nx-guest-bar'
  const addr = document.createElement('code')
  addr.textContent = '…'
  const reload = Object.assign(document.createElement('button'), { type: 'button', textContent: '⟳', title: labels.reload })
  const tab = Object.assign(document.createElement('a'), { textContent: '↗', title: labels.tab, target: '_blank', rel: 'noopener' })
  bar.append(addr, reload, tab)
  const frame = document.createElement('iframe')
  // Its own origin already: allow-same-origin is the guest app's, not nixontab's.
  frame.setAttribute('sandbox', 'allow-scripts allow-same-origin allow-forms allow-popups allow-downloads allow-modals')
  frame.setAttribute('referrerpolicy', 'no-referrer')
  body.append(bar, frame)
  target.then((t) => {
    const s = 'service' in t ? t.service : t
    const src = new URL(('service' in t ? t.path : path).replace(/^\/+/, ''), s.url).href
    addr.textContent = `localhost:${s.port}${new URL(src).pathname}`
    tab.href = src
    frame.src = src
    reload.addEventListener('click', () => { frame.src = src })
  }, (e) => { addr.textContent = String(e?.message ?? e) })
}
