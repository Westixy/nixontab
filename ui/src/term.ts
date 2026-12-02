// The Terminal window: a login shell in the VM (as the user), in xterm.js,
// on a translucent, blurred body (the desktop shows through). Each window is
// its own shell; one that ends offers to start again.
//
// Streaming: the guest's bytes go to xterm as they are (no text decoding;
// xterm handles UTF-8 split across chunks), gathered per animation frame
// (one write, one paint per frame instead of one per vsock packet), with
// back-pressure: past HIGH bytes not yet parsed by xterm, reading from the
// VM pauses until it is back under LOW, so a flood (`cat` of a big file,
// `yes`) never freezes the page. WebGL rendering when the browser has it.
import { Terminal } from '@xterm/xterm'
import { WebglAddon } from '@xterm/addon-webgl'
import '@xterm/xterm/css/xterm.css'
import type { Pty, Vm } from './vm'

const HIGH = 512 * 1024
const LOW = 64 * 1024

const THEME = {
  background: 'rgba(0,0,0,0)', foreground: '#ededed', cursor: '#52a8ff', cursorAccent: '#0a0a0a',
  selectionBackground: 'rgba(82,168,255,0.28)',
  black: '#1a1a1a', red: '#ff6166', green: '#45d483', yellow: '#f5a524', blue: '#52a8ff', magenta: '#b28cff', cyan: '#3fcfb4', white: '#ededed',
  brightBlack: '#7d7d7d', brightRed: '#ff8a8e', brightGreen: '#7be3a6', brightYellow: '#f8c15c', brightBlue: '#86c1ff', brightMagenta: '#c9adff', brightCyan: '#73e0cb', brightWhite: '#ffffff'
}

export interface TerminalOptions {
  /** Run this (`bash -lc`) instead of a login shell. */
  command?: string
  /** xterm's theme (default: the translucent one of the Terminal window). */
  theme?: Record<string, string>
  /** Classes for the body and the host (default: the Terminal window's). */
  bodyClass?: string
  hostClass?: string
  /** Shown when the program ends (Enter starts it again). */
  endText?: string
  /** The program ended (its exit code, or null for a signal or a lost pty). */
  onEnd?: (code: number | null) => void
  /** It started (a pty is open). */
  onStart?: () => void
  /** The program printed: the bytes so far since this start (each chunk). */
  onOutput?: (total: number) => void
}

export interface TerminalHandle {
  /** End the program if it runs, and start it again. */
  restart(): void
  focus(): void
  /** End the program and free the terminal (the element stays, empty). */
  dispose(): void
}

export function mountTerminal(body: HTMLElement, vm: Vm, opts: TerminalOptions = {}): TerminalHandle {
  body.classList.add(opts.bodyClass ?? 'wm-term-body')
  const host = document.createElement('div')
  host.className = opts.hostClass ?? 'wm-term'
  body.append(host)
  const term = new Terminal({
    allowTransparency: !opts.theme,
    fontFamily: '"Geist Mono", ui-monospace, "SF Mono", Menlo, Consolas, monospace',
    fontSize: 13,
    lineHeight: 1.2,
    cursorBlink: true,
    scrollback: 5000,
    theme: opts.theme ?? THEME
  })
  term.open(host)
  try {
    const webgl = new WebglAddon()
    webgl.onContextLoss(() => webgl.dispose()) // back to the DOM renderer
    term.loadAddon(webgl)
  } catch (e) {
    console.info('terminal: no WebGL, DOM rendering', e)
  }

  let pty: Pty | null = null
  let ended = false
  // Fit: as many cells as the window holds (xterm's cell size, measured after rendering).
  const fit = () => {
    const cell = (term as any)._core?._renderService?.dimensions?.css?.cell
    if (!cell?.width || !cell?.height || !host.clientWidth) return
    const cols = Math.max(20, Math.floor((host.clientWidth - 4) / cell.width))
    const rows = Math.max(5, Math.floor(host.clientHeight / cell.height))
    if (cols !== term.cols || rows !== term.rows) {
      term.resize(cols, rows)
      pty?.resize(cols, rows)
    }
  }
  const observer = new ResizeObserver(() => fit())
  observer.observe(host)

  // Keystrokes: gathered within a microtask (a paste or a key repeat is one write).
  let typed = ''
  term.onData((d) => {
    if (ended) { if (d === '\r') void start(); return }
    if (!typed) queueMicrotask(() => { const t = typed; typed = ''; void pty?.write(t) })
    typed += d
  })

  // Output: per frame, with back-pressure.
  let queue: Uint8Array[] = []
  let queued = 0
  let inFlight = 0 // written to xterm, not yet parsed
  let frame = 0
  let resume: (() => void) | null = null
  const flush = () => {
    frame = 0
    if (!queued) return
    const buf = queue.length === 1 ? queue[0] : concat(queue, queued)
    const n = queued
    queue = []
    queued = 0
    inFlight += n
    term.write(buf, () => {
      inFlight -= n
      if (resume && inFlight + queued < LOW) { const r = resume; resume = null; r() }
    })
  }
  const push = (chunk: Uint8Array) => {
    queue.push(chunk)
    queued += chunk.length
    if (!frame) frame = requestAnimationFrame(flush)
  }
  const room = () => inFlight + queued < HIGH ? Promise.resolve() : new Promise<void>((r) => { resume = r })

  const start = async () => {
    ended = false
    fit()
    if (!(await Promise.race([vm.booted.then(() => true), new Promise((r) => setTimeout(() => r(false), 200))]))) {
      term.write('\x1b[2mLa machine démarre…\x1b[0m')
      await vm.booted
      term.write('\r\x1b[K')
    }
    try {
      pty = await vm.openPty({ cols: term.cols, rows: term.rows, command: opts.command })
    } catch (e) {
      term.write(`\r\n\x1b[31m${(e as Error).message}\x1b[0m\r\n`)
      return
    }
    pty.resize(term.cols, term.rows)
    term.focus()
    opts.onStart?.()
    const mine = pty
    let total = 0
    void pty.ended.then((end) => {
      if (pty !== mine) return // restarted: this one was ended on purpose
      ended = true
      pty = null
      push(new TextEncoder().encode(`\r\n\x1b[2m[${opts.endText ?? 'terminé · Entrée pour relancer'}]\x1b[0m\r\n`))
      opts.onEnd?.(end.type === 'exit' ? end.code : null)
    })
    const reader = pty.output.getReader()
    for (;;) {
      await room()
      const { value, done } = await reader.read().catch(() => ({ value: undefined, done: true }))
      if (done) break
      if (value?.length) { total += value.length; opts.onOutput?.(total); push(value) }
    }
  }
  void start()
  return {
    restart: () => {
      const old = pty
      pty = null
      if (old) { old.kill('SIGTERM'); void old.close() }
      term.reset()
      void start()
    },
    focus: () => term.focus(),
    dispose: () => {
      const old = pty
      pty = null
      ended = true
      if (old) { old.kill('SIGTERM'); void old.close() }
      observer.disconnect()
      term.dispose()
    }
  }
}

function concat(parts: Uint8Array[], size: number): Uint8Array {
  const out = new Uint8Array(size)
  let o = 0
  for (const p of parts) { out.set(p, o); o += p.length }
  return out
}
