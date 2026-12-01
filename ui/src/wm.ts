// The window manager: a top bar (workspaces, the open windows, the layout,
// the command palette, the machine's state) over windows that tile (a main
// window and a stack, split by draggable gutters) or float (moved by their
// title, resized by any edge or corner, snapped to a half or maximised when
// dragged to an edge). It only owns the frames: each window's content is
// mounted by its spec (the Bureau, the code editor, Baloo…).
// Spec: doc/functionnalities/window-manager.md.
import { lang } from './i18n'
import { mountForest } from './forest'
import { settingsChanged } from './settings'

export interface WindowSpec {
  id: string
  title: string
  /** false: no close button (none today: every window can be closed). */
  closable?: boolean
  /** The home window (the Bureau): the brand reopens it, the empty desktop points to it. */
  home?: boolean
  /** Docked on the right, outside the tiling (Baloo). */
  dock?: boolean
  /** A translucent, blurred window (the terminal): the desktop shows through. */
  glass?: boolean
  /** Mount the content into the window's body (once, the first time it opens). */
  mount: (body: HTMLElement) => void | Promise<void>
}

interface Rect { x: number; y: number; w: number; h: number }
interface Win {
  spec: WindowSpec
  el: HTMLElement
  body: HTMLElement
  floating: boolean
  maximized: boolean
  rect?: Rect // where it floats
  mounted?: Promise<void>
}
type Layout = 'tile' | 'float'
type Snap = 'left' | 'right' | 'max' | null
interface Saved {
  layout: Layout; open: string[]; focus?: string; floats: Record<string, Rect>; floating: string[]
  maximized?: string[]; mainRatio?: number; weights?: Record<string, number>; dockW?: number
}

const STORE_KEY = 'nixontab.wm'
const PHONE_MAX = 720
const GAP = 8
const MIN_W = 280, MIN_H = 160

const T = {
  en: { home: 'Open the Wizard', empty: 'No window open. Ctrl K opens one.', search: 'Search', layoutTile: 'Tiling', layoutFloat: 'Floating', ready: 'Machine ready', starting: 'Starting…', throwaway: 'Throwaway session', personal: 'Personal', float: 'Float or tile', max: 'Maximise', restore: 'Restore', close: 'Close', open: 'Open', placeholder: 'Open a window, switch the layout…', tileAll: 'Tile the windows', floatAll: 'Float the windows', windows: 'Windows', resize: 'Resize' },
  fr: { home: 'Ouvrir le Wizard', empty: 'Aucune fenêtre ouverte. Ctrl K en ouvre une.', search: 'Rechercher', layoutTile: 'Mosaïque', layoutFloat: 'Flottant', ready: 'Machine prête', starting: 'Démarrage…', throwaway: 'Session jetable', personal: 'Perso', float: 'Faire flotter ou ranger', max: 'Agrandir', restore: 'Rétablir', close: 'Fermer', open: 'Ouvrir', placeholder: 'Ouvrir une fenêtre, changer la disposition…', tileAll: 'Ranger les fenêtres en mosaïque', floatAll: 'Faire flotter les fenêtres', windows: 'Fenêtres', resize: 'Redimensionner' }
}

// Small stroke icons (currentColor).
const ICON = {
  float: '<svg viewBox="0 0 16 16" aria-hidden="true"><rect x="2.5" y="4.5" width="8" height="8" rx="1.5"/><path d="M5.5 4.5V3a1.5 1.5 0 0 1 1.5-1.5h6A1.5 1.5 0 0 1 14.5 3v6A1.5 1.5 0 0 1 13 10.5h-2.5"/></svg>',
  max: '<svg viewBox="0 0 16 16" aria-hidden="true"><rect x="2.5" y="2.5" width="11" height="11" rx="1.5"/></svg>',
  close: '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 4l8 8M12 4l-8 8"/></svg>',
  tile: '<svg viewBox="0 0 16 16" aria-hidden="true"><rect x="1.5" y="2.5" width="7" height="11" rx="1.2"/><rect x="10" y="2.5" width="4.5" height="5" rx="1.2"/><rect x="10" y="8.5" width="4.5" height="5" rx="1.2"/></svg>',
  floating: '<svg viewBox="0 0 16 16" aria-hidden="true"><rect x="1.5" y="2.5" width="9" height="7" rx="1.2"/><rect x="5.5" y="6.5" width="9" height="7" rx="1.2"/></svg>',
  search: '<svg viewBox="0 0 16 16" aria-hidden="true"><circle cx="7" cy="7" r="4.5"/><path d="M10.5 10.5 14 14"/></svg>'
}

export class WindowManager {
  private t = T[lang()]
  private specs = new Map<string, WindowSpec>()
  private wins = new Map<string, Win>()
  private hidden = new Map<string, Win>()
  /** Open windows, in tiling order (the first is the main one). */
  private order: string[] = []
  private focused?: string
  private layout: Layout = 'tile'
  private mainRatio = 0.56
  private weights: Record<string, number> = {}
  private dockW = 340
  private z = 10
  private area: HTMLElement
  private dockEl: HTMLElement
  private dockGutter: HTMLElement
  private snapEl: HTMLElement
  private chips: HTMLElement
  private phoneBar: HTMLElement
  private emptyEl!: HTMLElement
  private layoutBtn: HTMLButtonElement
  private stateEl: HTMLElement
  private saved: Saved | null = null
  /** A gutter is being dragged: keep the gutters (one of them holds the pointer). */
  private gutterDrag = false

  constructor(private root: HTMLElement) {
    root.classList.add('wm')
    root.innerHTML = ''
    const bar = el('header', 'wm-bar')
    // The brand reopens the home window (the Bureau) once closed.
    const brand = button('wm-brand', 'Mowgli')
    brand.title = this.t.home
    brand.addEventListener('click', () => { const h = this.homeId(); if (h) void this.open(h) })
    const spaces = el('nav', 'wm-spaces')
    spaces.setAttribute('aria-label', 'Workspaces')
    spaces.append(button('wm-space on', this.t.personal))
    this.chips = el('nav', 'wm-chips')
    this.chips.setAttribute('aria-label', this.t.windows)
    this.layoutBtn = button('wm-btn wm-layout', '')
    this.layoutBtn.addEventListener('click', () => this.setLayout(this.layout === 'tile' ? 'float' : 'tile'))
    const search = button('wm-btn wm-search', '')
    search.innerHTML = `${ICON.search}<span>${this.t.search}</span><kbd>Ctrl K</kbd>`
    search.addEventListener('click', () => this.palette())
    this.stateEl = el('span', 'wm-state', this.t.starting)
    this.stateEl.dataset.state = 'starting'
    bar.append(brand, spaces, this.chips, el('span', 'wm-fill'), this.layoutBtn, search, this.stateEl)

    const main = el('div', 'wm-main')
    this.area = el('div', 'wm-area')
    // Every window closed: say how to get one back.
    this.emptyEl = el('div', 'wm-empty')
    this.emptyEl.hidden = true
    this.area.append(this.emptyEl)
    this.snapEl = el('div', 'wm-snap')
    this.snapEl.hidden = true
    this.area.append(this.snapEl)
    this.dockGutter = el('div', 'wm-gutter wm-gutter-v wm-dock-gutter')
    this.dockGutter.setAttribute('role', 'separator')
    this.dockGutter.setAttribute('aria-label', this.t.resize)
    this.dockEl = el('aside', 'wm-dock')
    main.append(this.area, this.dockGutter, this.dockEl)
    this.phoneBar = el('nav', 'wm-phonebar')
    this.phoneBar.setAttribute('aria-label', this.t.windows)
    root.append(bar, main, this.phoneBar)
    mountForest(root)
    this.dragLine(this.dockGutter, 'x', (dx, start) => { this.dockW = clampN(start - dx, 220, Math.max(260, main.clientWidth * 0.5)) }, () => this.dockW)

    try { this.saved = JSON.parse(localStorage.getItem(STORE_KEY) ?? 'null') } catch {}
    this.layout = this.saved?.layout ?? 'tile'
    this.mainRatio = this.saved?.mainRatio ?? 0.56
    this.weights = this.saved?.weights ?? {}
    this.dockW = this.saved?.dockW ?? 340
    new ResizeObserver(() => this.arrange()).observe(this.area)
    // Ctrl+K: the palette, unless the code editor has the focus (its own chords start with Ctrl+K).
    addEventListener('keydown', (e) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k' && !(e.target as Element)?.closest?.('.monaco-workbench')) {
        e.preventDefault()
        this.palette()
      }
    }, true)
    this.renderBar()
  }

  /** Make a window available (the palette lists it); open it now if asked, or if it was open last time. */
  register(spec: WindowSpec, openNow = false) {
    this.specs.set(spec.id, spec)
    // Focus: the one focused last time; else what is opened now, but never the dock (Baloo waits on the side).
    const focus = this.saved?.focus ? this.saved.focus === spec.id : openNow && !spec.dock
    if (openNow || this.saved?.open.includes(spec.id)) void this.open(spec.id, focus)
  }

  /** The machine's state, shown in the bar. */
  setState(kind: 'starting' | 'ready' | 'throwaway') {
    this.stateEl.textContent = kind === 'ready' ? this.t.ready : kind === 'throwaway' ? this.t.throwaway : this.t.starting
    this.stateEl.dataset.state = kind
  }

  isOpen(id: string) { return this.wins.has(id) }

  /** Open (or bring forward) a window; resolves once its content is mounted. */
  open(id: string, focus = true): Promise<void> {
    const spec = this.specs.get(id)
    if (!spec) return Promise.reject(new Error(`no window ${id}`))
    let w = this.wins.get(id)
    const back = this.hidden.get(id)
    if (!w && back) {
      // Closed earlier: its content is still mounted, show its frame again.
      this.hidden.delete(id)
      back.el.hidden = false
      w = back
      this.wins.set(id, w)
      if (!spec.dock) this.order.push(id)
    }
    if (!w) {
      w = this.frame(spec)
      this.wins.set(id, w)
      if (!spec.dock) this.order.push(id)
      const r = this.saved?.floats?.[id]
      if (r) w.rect = r
      if (this.saved?.floating?.includes(id)) w.floating = true
      if (this.saved?.maximized?.includes(id)) w.maximized = true
      const win = w
      w.mounted = Promise.resolve().then(() => spec.mount(win.body)).catch((e) => { win.body.textContent = String(e?.message ?? e); throw e })
    }
    if (focus) this.focus(id)
    this.arrange()
    this.save()
    return w.mounted!
  }

  close(id: string) {
    const w = this.wins.get(id)
    if (!w || w.spec.closable === false) return
    // The content stays mounted (the editor cannot be initialised twice): the frame is only hidden.
    w.el.hidden = true
    this.wins.delete(id)
    this.hidden.set(id, w)
    this.order = this.order.filter((x) => x !== id)
    if (this.focused === id) this.focused = this.order[this.order.length - 1]
    if (this.focused) this.focus(this.focused)
    this.arrange()
    this.save()
  }

  focus(id: string) {
    const w = this.wins.get(id)
    if (!w) return
    this.focused = id
    w.el.style.zIndex = String(++this.z)
    for (const [k, x] of this.wins) x.el.classList.toggle('focused', k === id)
    if (this.isPhone()) this.arrange()
    this.renderChips()
    this.save()
  }

  setLayout(l: Layout) {
    this.layout = l
    for (const w of this.wins.values()) if (!w.spec.dock) { w.floating = l === 'float'; w.maximized = false }
    this.renderBar()
    this.arrange(true)
    this.save()
  }

  private toggleFloat(id: string) {
    const w = this.wins.get(id)
    if (!w || w.spec.dock) return
    w.floating = !w.floating
    w.maximized = false
    this.arrange(true)
    this.save()
  }

  private toggleMax(id: string) {
    const w = this.wins.get(id)
    if (!w || w.spec.dock) return
    w.maximized = !w.maximized
    this.focus(id)
    this.arrange(true)
    this.save()
  }

  private isPhone() { return this.root.clientWidth <= PHONE_MAX }

  // --- placement ----------------------------------------------------------------

  /** Place every window; `animate` for a change the eye should follow (not while dragging). */
  /** The home window's id (the Bureau), if one is registered. */
  private homeId(): string | undefined {
    return [...this.specs.values()].find((s) => s.home)?.id
  }

  private arrange(animate = false) {
    const none = this.order.length === 0
    this.emptyEl.hidden = !none
    if (none) {
      const h = this.homeId()
      this.emptyEl.innerHTML = ''
      const p = el('p', '', this.t.empty)
      this.emptyEl.append(p)
      if (h) {
        const b = button('wm-empty-open', `${this.t.open} · ${this.specs.get(h)!.title}`)
        b.addEventListener('click', () => void this.open(h))
        this.emptyEl.append(b)
      }
    }
    const phone = this.isPhone()
    this.root.classList.toggle('phone', phone)
    this.root.classList.toggle('animate', animate)
    if (animate) setTimeout(() => this.root.classList.remove('animate'), 220)
    const W = this.area.clientWidth, H = this.area.clientHeight
    if (!W || !H) return
    const docked = [...this.wins.values()].filter((w) => w.spec.dock)
    // The dock (Baloo) sits beside the area; on a phone it is a window like the others.
    for (const w of docked) {
      if (phone) { if (w.el.parentElement !== this.area) this.area.append(w.el) }
      else if (w.el.parentElement !== this.dockEl) { this.dockEl.append(w.el); w.el.removeAttribute('style') }
    }
    const showDock = !phone && docked.length > 0
    this.dockEl.hidden = !showDock
    this.dockGutter.hidden = !showDock
    this.dockEl.style.width = `${this.dockW}px`
    const gutters = !this.gutterDrag
    if (gutters) for (const g of this.area.querySelectorAll('.wm-gutter')) g.remove()
    const place = (w: Win, r: Rect) => Object.assign(w.el.style, { left: `${r.x}px`, top: `${r.y}px`, width: `${r.w}px`, height: `${r.h}px` })
    if (phone) {
      // One window at a time: the focused one.
      for (const w of this.wins.values()) {
        w.el.hidden = w.spec.id !== this.focused
        place(w, { x: 0, y: 0, w: W, h: H })
      }
      this.renderChips()
      return
    }
    for (const w of this.wins.values()) if (!w.spec.dock) w.el.hidden = false
    const tiled = this.order.map((id) => this.wins.get(id)!).filter((w) => !w.floating && !w.maximized)
    // A main window on the left, a stack on the right, split by gutters you can drag.
    if (tiled.length === 1) place(tiled[0], { x: 0, y: 0, w: W, h: H })
    else if (tiled.length > 1) {
      const mw = Math.round((W - GAP) * this.mainRatio)
      place(tiled[0], { x: 0, y: 0, w: mw, h: H })
      const stack = tiled.slice(1)
      const total = stack.reduce((s, w) => s + (this.weights[w.spec.id] ?? 1), 0)
      const free = H - GAP * (stack.length - 1)
      let y = 0
      stack.forEach((w, i) => {
        const h = i === stack.length - 1 ? H - y : Math.round(free * (this.weights[w.spec.id] ?? 1) / total)
        place(w, { x: mw + GAP, y, w: W - mw - GAP, h })
        if (gutters && i < stack.length - 1) this.stackGutter(stack, i, mw + GAP, y + h, W - mw - GAP, free)
        y += h + GAP
      })
      if (gutters) this.mainGutter(mw, H, W)
    }
    let k = 0
    for (const id of this.order) {
      const w = this.wins.get(id)!
      w.el.classList.toggle('floating', w.floating && !w.maximized)
      w.el.classList.toggle('maximized', w.maximized)
      const maxBtn = w.el.querySelector<HTMLButtonElement>('.wm-max')
      if (maxBtn) { maxBtn.title = w.maximized ? this.t.restore : this.t.max; maxBtn.setAttribute('aria-label', maxBtn.title) }
      if (w.maximized) { place(w, { x: 0, y: 0, w: W, h: H }); continue }
      if (!w.floating) continue
      w.rect ??= { x: 40 + 32 * k, y: 28 + 28 * k, w: Math.min(820, W - 80), h: Math.min(560, H - 56) }
      k++
      place(w, clampRect(w.rect, W, H))
    }
    this.renderChips()
  }

  /** The gutter between the main window and the stack: drag to share the width. */
  private mainGutter(mw: number, H: number, W: number) {
    const g = el('div', 'wm-gutter wm-gutter-v')
    g.setAttribute('role', 'separator')
    g.setAttribute('aria-label', this.t.resize)
    Object.assign(g.style, { left: `${mw}px`, top: '0px', width: `${GAP}px`, height: `${H}px` })
    this.area.append(g)
    this.dragLine(g, 'x', (dx, start) => { this.mainRatio = clampN((start + dx) / (W - GAP), 0.2, 0.8) }, () => this.mainRatio * (W - GAP))
  }

  /** The gutter between two stacked windows: drag to share their height. */
  private stackGutter(stack: Win[], i: number, x: number, y: number, w: number, free: number) {
    const g = el('div', 'wm-gutter wm-gutter-h')
    g.setAttribute('role', 'separator')
    g.setAttribute('aria-label', this.t.resize)
    Object.assign(g.style, { left: `${x}px`, top: `${y}px`, width: `${w}px`, height: `${GAP}px` })
    this.area.append(g)
    const a = stack[i].spec.id, b = stack[i + 1].spec.id
    const total = stack.reduce((s, x) => s + (this.weights[x.spec.id] ?? 1), 0)
    const unit = free / total
    let wa0 = 0, wb0 = 0
    this.dragLine(g, 'y', (dy) => {
      const ha = clampN(wa0 * unit + dy, MIN_H, (wa0 + wb0) * unit - MIN_H)
      this.weights[a] = ha / unit
      this.weights[b] = wa0 + wb0 - ha / unit
    }, () => { wa0 = this.weights[a] ?? 1; wb0 = this.weights[b] ?? 1; return 0 })
  }

  /** Drag a gutter along one axis; `apply(delta, start)` changes the layout, `start()` reads where it starts. */
  private dragLine(handle: HTMLElement, axis: 'x' | 'y', apply: (d: number, start: number) => void, start: () => number) {
    handle.addEventListener('pointerdown', (e) => {
      if (e.button !== 0) return
      e.preventDefault()
      const o = axis === 'x' ? e.clientX : e.clientY, s0 = start()
      handle.setPointerCapture(e.pointerId)
      this.root.classList.add('dragging')
      this.gutterDrag = true
      const move = (ev: PointerEvent) => { apply((axis === 'x' ? ev.clientX : ev.clientY) - o, s0); this.arrange() }
      const end = () => {
        handle.removeEventListener('pointermove', move)
        handle.removeEventListener('pointerup', end)
        handle.removeEventListener('pointercancel', end)
        this.root.classList.remove('dragging')
        this.gutterDrag = false
        this.arrange()
        this.save()
      }
      handle.addEventListener('pointermove', move)
      handle.addEventListener('pointerup', end)
      handle.addEventListener('pointercancel', end)
    })
  }

  // --- a window's frame -----------------------------------------------------------

  private frame(spec: WindowSpec): Win {
    const el_ = document.createElement('section')
    el_.className = spec.glass ? 'wm-win wm-glass' : 'wm-win'
    el_.setAttribute('aria-label', spec.title)
    const head = document.createElement('header')
    head.className = 'wm-head'
    const title = document.createElement('b')
    title.textContent = spec.title
    head.append(title)
    const w: Win = { spec, el: el_, body: document.createElement('div'), floating: !spec.dock && this.layout === 'float', maximized: false }
    const btn = (cls: string, label: string, icon: string, f: () => void) => {
      const b = button(`wm-icon ${cls}`, '')
      b.innerHTML = icon
      b.setAttribute('aria-label', label)
      b.title = label
      b.addEventListener('click', (e) => { e.stopPropagation(); f() })
      b.addEventListener('pointerdown', (e) => e.stopPropagation())
      head.append(b)
    }
    if (!spec.dock) {
      btn('wm-float', this.t.float, ICON.float, () => this.toggleFloat(spec.id))
      btn('wm-max', this.t.max, ICON.max, () => this.toggleMax(spec.id))
    }
    if (spec.closable !== false) btn('wm-close', this.t.close, ICON.close, () => this.close(spec.id))
    w.body.className = 'wm-body'
    el_.append(head, w.body)
    if (!spec.dock) {
      this.move(w, head)
      // Resize by any edge or corner (a tiled window starts floating).
      for (const dir of ['n', 's', 'e', 'w', 'ne', 'nw', 'se', 'sw']) {
        const h = el('span', `wm-rz wm-rz-${dir}`)
        h.setAttribute('aria-hidden', 'true')
        el_.append(h)
        this.resize(w, h, dir)
      }
    }
    el_.addEventListener('pointerdown', () => { if (this.focused !== spec.id) this.focus(spec.id) }, true)
    // The content learns its size from the window (the code editor lays itself out on resize).
    new ResizeObserver(() => dispatchEvent(new Event('resize'))).observe(w.body)
    this.area.append(el_)
    return w
  }

  /** Where the window is now, as a floating rectangle in the area. */
  private float(w: Win) {
    const area = this.area.getBoundingClientRect(), r = w.el.getBoundingClientRect()
    w.rect = { x: r.left - area.left, y: r.top - area.top, w: r.width, h: r.height }
    w.floating = true
    w.maximized = false
  }

  /** Move by the title bar; dropped on an edge, it snaps (left or right half, or maximised at the top). */
  private move(w: Win, head: HTMLElement) {
    let lastDown = 0
    head.addEventListener('pointerdown', (e) => {
      if ((e.target as Element).closest('button') || this.isPhone() || e.button !== 0) return
      e.preventDefault()
      // A double click on the title maximises or restores (detected here: the drag below would swallow dblclick).
      if (e.timeStamp - lastDown < 350) { lastDown = 0; this.toggleMax(w.spec.id); return }
      lastDown = e.timeStamp
      // The window only starts moving (and floating) once the pointer has really moved:
      // a click on a tiled window's title just focuses it.
      const ox = e.clientX, oy = e.clientY
      let r0: Rect | null = null
      let snap: Snap = null
      head.setPointerCapture(e.pointerId)
      const startMove = (ev: PointerEvent) => {
        const wasMax = w.maximized
        this.float(w)
        if (wasMax) {
          // Out of maximised: back to its size, under the pointer.
          const area = this.area.getBoundingClientRect()
          const prev = this.saved?.floats?.[w.spec.id] ?? { w: Math.min(820, area.width - 80), h: Math.min(560, area.height - 56) }
          w.rect = { x: ev.clientX - area.left - prev.w / 2, y: 0, w: prev.w, h: prev.h }
        }
        this.root.classList.add('dragging')
        r0 = { ...w.rect! }
      }
      const moveTo = (ev: PointerEvent) => {
        if (!r0) {
          if (Math.hypot(ev.clientX - ox, ev.clientY - oy) < 4) return
          startMove(ev)
        }
        w.rect = { ...r0!, x: r0!.x + ev.clientX - ox, y: r0!.y + ev.clientY - oy }
        const a = this.area.getBoundingClientRect()
        snap = ev.clientY < a.top + 6 ? 'max' : ev.clientX < a.left + 12 ? 'left' : ev.clientX > a.right - 12 ? 'right' : null
        this.showSnap(snap)
        this.arrange()
      }
      const end = () => {
        head.removeEventListener('pointermove', moveTo)
        head.removeEventListener('pointerup', end)
        head.removeEventListener('pointercancel', end)
        if (!r0) return // a click, not a move
        this.root.classList.remove('dragging')
        this.showSnap(null)
        const W = this.area.clientWidth, H = this.area.clientHeight
        if (snap === 'max') w.maximized = true
        else if (snap === 'left') w.rect = { x: 0, y: 0, w: Math.round((W - GAP) / 2), h: H }
        else if (snap === 'right') w.rect = { x: Math.round((W + GAP) / 2), y: 0, w: Math.round((W - GAP) / 2), h: H }
        this.arrange(snap != null)
        this.save()
      }
      head.addEventListener('pointermove', moveTo)
      head.addEventListener('pointerup', end)
      head.addEventListener('pointercancel', end)
    })
  }

  /** Resize by an edge or a corner. */
  private resize(w: Win, handle: HTMLElement, dir: string) {
    handle.addEventListener('pointerdown', (e) => {
      if (this.isPhone() || e.button !== 0) return
      e.preventDefault()
      e.stopPropagation()
      this.float(w)
      this.focus(w.spec.id)
      this.arrange()
      const ox = e.clientX, oy = e.clientY, r0 = { ...w.rect! }
      handle.setPointerCapture(e.pointerId)
      this.root.classList.add('dragging')
      const moveTo = (ev: PointerEvent) => {
        const dx = ev.clientX - ox, dy = ev.clientY - oy
        const r = { ...r0 }
        if (dir.includes('e')) r.w = Math.max(MIN_W, r0.w + dx)
        if (dir.includes('s')) r.h = Math.max(MIN_H, r0.h + dy)
        if (dir.includes('w')) { r.w = Math.max(MIN_W, r0.w - dx); r.x = r0.x + r0.w - r.w }
        if (dir.includes('n')) { r.h = Math.max(MIN_H, r0.h - dy); r.y = r0.y + r0.h - r.h }
        w.rect = r
        this.arrange()
      }
      const end = () => {
        handle.removeEventListener('pointermove', moveTo)
        handle.removeEventListener('pointerup', end)
        handle.removeEventListener('pointercancel', end)
        this.root.classList.remove('dragging')
        this.save()
      }
      handle.addEventListener('pointermove', moveTo)
      handle.addEventListener('pointerup', end)
      handle.addEventListener('pointercancel', end)
    })
  }

  private showSnap(snap: Snap) {
    this.snapEl.hidden = !snap
    if (!snap) return
    const W = this.area.clientWidth, H = this.area.clientHeight
    const r = snap === 'max' ? { x: 0, y: 0, w: W, h: H } : snap === 'left' ? { x: 0, y: 0, w: (W - GAP) / 2, h: H } : { x: (W + GAP) / 2, y: 0, w: (W - GAP) / 2, h: H }
    Object.assign(this.snapEl.style, { left: `${r.x}px`, top: `${r.y}px`, width: `${r.w}px`, height: `${r.h}px`, zIndex: String(this.z + 1) })
  }

  // --- the bar, the phone bar, the palette ------------------------------------------

  private renderBar() {
    const tile = this.layout === 'tile'
    this.layoutBtn.innerHTML = `${tile ? ICON.tile : ICON.floating}<span>${tile ? this.t.layoutTile : this.t.layoutFloat}</span>`
    this.layoutBtn.title = tile ? this.t.floatAll : this.t.tileAll
  }

  /** The open windows, in the bar (and on a phone, in the bottom bar): click to bring one forward. */
  private renderChips() {
    const ids = [...this.order, ...[...this.wins.values()].filter((w) => w.spec.dock).map((w) => w.spec.id)]
    const chip = (id: string, cls: string) => {
      const b = button(cls, this.wins.get(id)!.spec.title)
      b.classList.toggle('on', id === this.focused)
      b.addEventListener('click', () => this.focus(id))
      return b
    }
    this.chips.replaceChildren(...ids.map((id) => chip(id, 'wm-chip')))
    if (this.isPhone()) this.phoneBar.replaceChildren(...ids.map((id) => chip(id, '')))
  }

  /** Ctrl+K: open a window, switch the layout. */
  palette() {
    if (this.root.querySelector('.wm-palette')) return
    const veil = el('div', 'wm-palette')
    const box = el('div', 'wm-palette-box')
    box.setAttribute('role', 'dialog')
    box.setAttribute('aria-label', this.t.search)
    const input = document.createElement('input')
    input.type = 'text'
    input.placeholder = this.t.placeholder
    input.setAttribute('aria-label', this.t.search)
    const list = el('div', 'wm-palette-list')
    box.append(input, list)
    veil.append(box)
    this.root.append(veil)
    const done = () => veil.remove()
    const commands = (): { label: string; run: () => void }[] => [
      ...[...this.specs.values()].map((s) => ({ label: `${this.t.open} · ${s.title}`, run: () => void this.open(s.id) })),
      this.layout === 'tile'
        ? { label: this.t.floatAll, run: () => this.setLayout('float') }
        : { label: this.t.tileAll, run: () => this.setLayout('tile') }
    ]
    let sel = 0
    const render = () => {
      const q = input.value.trim().toLowerCase()
      const items = commands().filter((c) => c.label.toLowerCase().includes(q))
      sel = Math.min(sel, Math.max(0, items.length - 1))
      list.replaceChildren(...items.map((c, i) => {
        const b = button(i === sel ? 'on' : '', c.label)
        b.addEventListener('click', () => { done(); c.run() })
        return b
      }))
      return items
    }
    input.addEventListener('input', () => { sel = 0; render() })
    input.addEventListener('keydown', (e) => {
      const items = render()
      if (e.key === 'Escape') done()
      else if (e.key === 'ArrowDown') { sel = Math.min(sel + 1, items.length - 1); render(); e.preventDefault() }
      else if (e.key === 'ArrowUp') { sel = Math.max(sel - 1, 0); render(); e.preventDefault() }
      else if (e.key === 'Enter' && items[sel]) { done(); items[sel].run() }
    })
    veil.addEventListener('pointerdown', (e) => { if (e.target === veil) done() })
    render()
    input.focus()
  }

  private save() {
    const floats: Record<string, Rect> = {}
    for (const [id, w] of this.wins) if (w.rect) floats[id] = w.rect
    const all = [...this.wins.values()]
    const s: Saved = {
      layout: this.layout,
      open: [...this.order, ...all.filter((w) => w.spec.dock).map((w) => w.spec.id)],
      focus: this.focused,
      floats,
      floating: all.filter((w) => w.floating).map((w) => w.spec.id),
      maximized: all.filter((w) => w.maximized).map((w) => w.spec.id),
      mainRatio: this.mainRatio,
      weights: this.weights,
      dockW: this.dockW
    }
    try { localStorage.setItem(STORE_KEY, JSON.stringify(s)) } catch {}
    settingsChanged()
  }
}

function el(tag: string, cls: string, text?: string): HTMLElement {
  const e = document.createElement(tag)
  e.className = cls
  if (text != null) e.textContent = text
  return e
}

function button(cls: string, text: string): HTMLButtonElement {
  const b = el('button', cls, text) as HTMLButtonElement
  b.type = 'button'
  return b
}

const clampN = (v: number, lo: number, hi: number) => Math.min(Math.max(v, lo), hi)

function clampRect(r: Rect, W: number, H: number): Rect {
  const w = Math.min(r.w, W), h = Math.min(r.h, H)
  return { w, h, x: clampN(r.x, -w + 120, W - 120), y: clampN(r.y, 0, H - 40) }
}
