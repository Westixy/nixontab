// Baloo's window: the assistant is a real tool running in the user's
// machine, shown with its own interface, in a frame Mowgli draws around it
// (doc/functionnalities/baloo-window.md):
//
// - IronClaw: its WebUI (`ironclaw serve`, ironclaw.ts) through the port
//   proxy, on its own origin;
// - Claude Code: its terminal interface (`claude`), in xterm, on a pty.
//
// The frame: who (Baloo), the engine (a switch, saved in the assistant
// module's `engine`), the state (starting, ready, stopped, a problem),
// Restart, Open in a new tab (IronClaw). Before starting it checks what the
// tool needs: the full image (the tools are in it) and the LLM key in the
// vault (llm/anthropic: the server adds it, the machine never sees it).
// A problem says what to do, with a button.
import './baloo.css'
import { lang } from './i18n'
import { startIronClaw, stopIronClaw } from './ironclaw'
import type { PortProxy } from './portproxy'
import type { Vault } from './vault'
import type { Vm } from './vm'

export type Engine = 'ironclaw' | 'claude-code'
export const ENGINES: Engine[] = ['ironclaw', 'claude-code']

/** A saved engine, read safely: an older value (the page's agent, "claude") is IronClaw. */
export function engineOf(modules: unknown): Engine {
  const v = (modules as any)?.assistant?.values?.engine
  return v === 'claude-code' ? 'claude-code' : 'ironclaw'
}

export interface BalooCtx {
  vm: Vm
  vault: Vault
  ports: PortProxy
  /** Open Réglages at a section (the Wizard). */
  openSettings: (section: 'me' | 'machine' | 'assistant' | 'connections') => void
}

type State = 'checking' | 'starting' | 'ready' | 'stopped' | 'problem'

const T = {
  en: {
    tagline: 'your assistant', starting: 'Starting', ready: 'Ready', stopped: 'Stopped', problem: 'Problem', checking: 'Checking',
    restart: 'Restart', tab: 'Open in a new tab', engine: 'Engine',
    ironclaw: 'IronClaw', claude: 'Claude Code',
    ironclawHint: 'Chat, memory, routines, approvals', claudeHint: 'In a terminal, for code and files',
    bootWait: 'Your machine is starting…',
    startIron: 'Starting IronClaw in your machine…', startIronMore: 'The first time takes up to a minute.',
    startClaude: 'Starting Claude Code…', startClaudeMore: 'It takes 10 to 30 seconds in your machine.',
    needImageTitle: 'Baloo is not in this machine yet',
    needImage: 'Turn the assistant on: your machine gets its tools at the next start.',
    needKeyTitle: 'Baloo needs your Anthropic key',
    needKey: 'Add it once in Réglages › Assistant. It stays encrypted in your vault; the machine never sees it, the server adds it to each request.',
    openAssistant: 'Open Réglages › Assistant',
    failed: 'Baloo could not start', retry: 'Try again', log: 'Details',
    ended: 'Claude Code stopped · Enter or Restart to start it again',
  },
  fr: {
    tagline: 'ton assistant', starting: 'Démarrage', ready: 'Prêt', stopped: 'Arrêté', problem: 'Problème', checking: 'Vérification',
    restart: 'Relancer', tab: 'Ouvrir dans un nouvel onglet', engine: 'Moteur',
    ironclaw: 'IronClaw', claude: 'Claude Code',
    ironclawHint: 'Discussion, mémoire, routines, validations', claudeHint: 'Dans un terminal, pour le code et les fichiers',
    bootWait: 'Ta machine démarre…',
    startIron: 'IronClaw démarre dans ta machine…', startIronMore: 'La première fois prend jusqu’à une minute.',
    startClaude: 'Claude Code démarre…', startClaudeMore: 'Cela prend 10 à 30 secondes dans ta machine.',
    needImageTitle: 'Baloo n’est pas encore dans cette machine',
    needImage: 'Active l’assistant : ta machine reçoit ses outils au prochain démarrage.',
    needKeyTitle: 'Baloo a besoin de ta clé Anthropic',
    needKey: 'Ajoute-la une fois dans Réglages › Assistant. Elle reste chiffrée dans ton coffre ; la machine ne la voit jamais, le serveur l’ajoute à chaque requête.',
    openAssistant: 'Ouvrir Réglages › Assistant',
    failed: 'Baloo n’a pas pu démarrer', retry: 'Réessayer', log: 'Détails',
    ended: 'Claude Code s’est arrêté · Entrée ou Relancer pour le redémarrer',
  }
}

// Claude Code's colours: GitHub's dark terminal (its TUI is drawn for a dark theme).
const CLAUDE_THEME = {
  background: '#0d1117', foreground: '#e6edf3', cursor: '#4493f8', cursorAccent: '#0d1117', selectionBackground: '#388bfd55',
  black: '#484f58', red: '#ff7b72', green: '#3fb950', yellow: '#d29922', blue: '#58a6ff', magenta: '#bc8cff', cyan: '#39c5cf', white: '#b1bac4',
  brightBlack: '#6e7681', brightRed: '#ffa198', brightGreen: '#56d364', brightYellow: '#e3b341', brightBlue: '#79c0ff', brightMagenta: '#d2a8ff', brightCyan: '#56d4dd', brightWhite: '#ffffff'
}

// Claude Code reads ~/.claude/CLAUDE.md: Baloo's character and the house rules, from
// ~/.session-config/ (imports). Written only if it is ours (or absent): a user's own stays.
const CLAUDE_MD = `<!-- Mowgli: Baloo for Claude Code. Edit ~/.session-config/ (Réglages › Assistant), not this file; delete this line to keep your own. -->
# Baloo

@~/.session-config/directives/base/protocol.md
@~/.session-config/personality.md
@~/.session-config/directives/house-rules.md
@~/.session-config/agent.md

Also follow the directives in ~/.session-config/directives/user/ and ~/.session-config/directives/session/ (the session's win).
`
/** Claude Code has drawn its screen: this much output, or this long at most. */
const DRAWN = 1024
const DRAWN_MAX_MS = 45_000

const CLAUDE_CMD = [
  'mkdir -p ~/.claude',
  'f=~/.claude/CLAUDE.md',
  `if [ ! -e "$f" ] || head -1 "$f" | grep -q '^<!-- Mowgli:'; then cat > "$f" <<'MOWGLI_EOF'\n${CLAUDE_MD}MOWGLI_EOF\nfi`,
  'cd ~ && exec claude'
].join('\n')

export function mountBaloo(body: HTMLElement, ctx: BalooCtx, initial: Engine): void {
  const t = T[lang()]
  body.classList.add('bl')
  body.innerHTML = ''

  // --- the bar -----------------------------------------------------------------
  const bar = el('header', 'bl-bar')
  const who = el('div', 'bl-who')
  who.append(el('span', 'bl-avatar', 'B'), Object.assign(el('div', 'bl-name'), {}))
  who.lastElementChild!.append(el('b', '', 'Baloo'), el('small', '', t.tagline))
  const seg = el('div', 'bl-seg')
  seg.setAttribute('role', 'tablist')
  seg.setAttribute('aria-label', t.engine)
  const segBtn = (e: Engine) => {
    const b = el('button', '', e === 'ironclaw' ? t.ironclaw : t.claude) as HTMLButtonElement
    b.type = 'button'
    b.setAttribute('role', 'tab')
    b.title = e === 'ironclaw' ? t.ironclawHint : t.claudeHint
    b.dataset.engine = e
    b.addEventListener('click', () => void choose(e))
    return b
  }
  ENGINES.forEach((e) => seg.append(segBtn(e)))
  const pill = el('span', 'bl-state')
  const actions = el('div', 'bl-actions')
  const restartBtn = iconButton('↻', t.restart)
  const tabLink = Object.assign(el('a', 'bl-icon', '↗') as HTMLAnchorElement, { target: '_blank', rel: 'noopener', title: t.tab })
  tabLink.setAttribute('aria-label', t.tab)
  actions.append(restartBtn, tabLink)
  bar.append(who, seg, pill, actions)
  const stage = el('div', 'bl-stage')
  body.append(bar, stage)

  let engine: Engine = initial
  let run = 0 // the current mount: an older one's late results are dropped
  let restart: () => void = () => {}

  const setState = (s: State) => {
    pill.className = `bl-state ${s}`
    pill.textContent = ({ checking: t.checking, starting: t.starting, ready: t.ready, stopped: t.stopped, problem: t.problem } as const)[s]
  }
  const setEngineUi = () => {
    for (const b of seg.querySelectorAll<HTMLButtonElement>('button')) {
      const on = b.dataset.engine === engine
      b.classList.toggle('on', on)
      b.setAttribute('aria-selected', String(on))
    }
    tabLink.hidden = true // until IronClaw's frame is there
  }
  restartBtn.addEventListener('click', () => restart())

  // --- panels ------------------------------------------------------------------
  const panel = (kind: 'wait' | 'need' | 'bad', title: string, text?: string, action?: { label: string; run: () => void }, details?: string) => {
    stage.innerHTML = ''
    const p = el('div', `bl-panel ${kind}`)
    if (kind === 'wait') p.append(el('span', 'bl-spinner'))
    else p.append(el('span', 'bl-mark', kind === 'need' ? '!' : '×'))
    p.append(el('h2', '', title))
    if (text) p.append(el('p', '', text))
    if (action) {
      const b = el('button', 'bl-primary', action.label) as HTMLButtonElement
      b.type = 'button'
      b.addEventListener('click', action.run)
      p.append(b)
    }
    if (details) {
      const d = el('details', 'bl-details')
      d.append(el('summary', '', t.log), el('pre', '', details))
      p.append(d)
    }
    stage.append(p)
    return p
  }

  // --- what a tool needs ---------------------------------------------------------
  /** The problem to show, or null when the tool can start. */
  const missing = async (bin: string): Promise<'image' | 'key' | null> => {
    const has = await ctx.vm.exec(`command -v ${bin} >/dev/null`, { timeoutMs: 5000 }).then((r) => r.exitCode === 0, () => false)
    if (!has) return 'image'
    const names = await ctx.vault.list().then((l) => l.map((s) => s.name), () => null)
    if (names && !names.includes('llm/anthropic')) return 'key'
    return null
  }
  const showMissing = (what: 'image' | 'key') => {
    setState('problem')
    panel('need', what === 'image' ? t.needImageTitle : t.needKeyTitle, what === 'image' ? t.needImage : t.needKey,
      { label: t.openAssistant, run: () => ctx.openSettings('assistant') })
  }

  // --- IronClaw ----------------------------------------------------------------
  const mountIronClaw = async (mine: number) => {
    setState('starting')
    const wait = panel('wait', t.startIron, t.startIronMore)
    const since = Date.now()
    const clock = el('small', 'bl-clock')
    wait.append(clock)
    const tick = setInterval(() => { clock.textContent = `${Math.round((Date.now() - since) / 1000)} s` }, 1000)
    try {
      const { service, path } = await startIronClaw(ctx.vm, ctx.ports)
      if (mine !== run) return
      const src = new URL(path.replace(/^\/+/, ''), service.url).href
      const frame = document.createElement('iframe')
      frame.className = 'bl-frame'
      frame.title = 'IronClaw'
      // Its own origin already: allow-same-origin is IronClaw's, not Mowgli's.
      frame.setAttribute('sandbox', 'allow-scripts allow-same-origin allow-forms allow-popups allow-downloads allow-modals')
      frame.setAttribute('referrerpolicy', 'no-referrer')
      frame.src = src
      tabLink.href = src
      tabLink.hidden = false
      stage.innerHTML = ''
      stage.append(frame)
      setState('ready')
    } catch (e) {
      if (mine !== run) return
      setState('problem')
      const log = await ctx.vm.exec(`tail -20 ~/.cache/ironclaw-serve.log 2>/dev/null | sed 's/\\x1b\\[[0-9;]*m//g'`, { timeoutMs: 5000 }).then((r) => r.output.trim(), () => '')
      panel('bad', t.failed, String((e as Error)?.message ?? e), { label: t.retry, run: () => restart() }, log || undefined)
    } finally {
      clearInterval(tick)
    }
  }

  // --- Claude Code ---------------------------------------------------------------
  const mountClaude = async (mine: number) => {
    setState('starting')
    panel('wait', t.startClaude)
    const { mountTerminal } = await import('@nixontab/web/term')
    if (mine !== run) return
    stage.innerHTML = ''
    const box = el('div', 'bl-term-box')
    // Over the terminal until Claude Code draws (its start takes 10 to 30 s on the machine's CPU).
    const wait = panel('wait', t.startClaude, t.startClaudeMore)
    wait.classList.add('over')
    stage.append(box, wait)
    const since = Date.now()
    const clock = el('small', 'bl-clock')
    wait.append(clock)
    const tick = setInterval(() => { clock.textContent = `${Math.round((Date.now() - since) / 1000)} s` }, 1000)
    const showWait = (on: boolean) => { wait.hidden = !on }
    const handle = mountTerminal(box, ctx.vm, {
      command: CLAUDE_CMD, theme: CLAUDE_THEME, bodyClass: 'bl-term-body', hostClass: 'bl-term', endText: t.ended,
      // Drawn: its first screen is a few kilobytes (the first bytes are only the cursor).
      onOutput: (total) => { if (total >= DRAWN && mine === run && !wait.hidden) drawn() },
      onEnd: () => { if (mine === run) { showWait(false); setState('stopped') } }
    })
    let fallback = 0
    const drawn = () => {
      clearInterval(tick)
      clearTimeout(fallback)
      showWait(false)
      setState('ready')
      handle.focus()
    }
    const waitDrawn = () => { fallback = window.setTimeout(() => { if (mine === run && !wait.hidden) drawn() }, DRAWN_MAX_MS) }
    waitDrawn()
    restart = () => { setState('starting'); showWait(true); clearTimeout(fallback); waitDrawn(); handle.restart() }
  }

  // --- mount, switch, restart ----------------------------------------------------
  const mount = async () => {
    const mine = ++run
    restart = () => void mount()
    setEngineUi()
    setState('checking')
    const booted = await Promise.race([ctx.vm.booted.then(() => true), new Promise<boolean>((r) => setTimeout(() => r(false), 300))])
    if (!booted) {
      panel('wait', t.bootWait)
      await ctx.vm.booted
    }
    if (mine !== run) return
    const need = await missing(engine === 'ironclaw' ? 'ironclaw' : 'claude')
    if (mine !== run) return
    if (need) return showMissing(need)
    if (engine === 'ironclaw') {
      restart = () => { void (async () => { setState('starting'); await stopIronClaw(ctx.vm); void mount() })() }
      await mountIronClaw(mine)
    } else {
      await mountClaude(mine)
    }
  }

  const choose = async (e: Engine) => {
    if (e === engine) return
    engine = e
    void mount()
    // Saved with the assistant module: the next start opens the same one.
    try {
      const m = await ctx.vault.modules() as Record<string, any>
      const a = m.assistant ?? { enabled: true }
      m.assistant = { ...a, values: { ...(a.values ?? {}), engine: e } }
      await ctx.vault.saveModules(m)
    } catch (err) {
      console.warn('baloo: engine not saved', err)
    }
  }

  void mount()
}

function el(tag: string, cls = '', text?: string): HTMLElement {
  const e = document.createElement(tag)
  if (cls) e.className = cls
  if (text != null) e.textContent = text
  return e
}

function iconButton(glyph: string, label: string): HTMLButtonElement {
  const b = el('button', 'bl-icon', glyph) as HTMLButtonElement
  b.type = 'button'
  b.title = label
  b.setAttribute('aria-label', label)
  return b
}
