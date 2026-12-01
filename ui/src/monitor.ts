// The Monitor window: what the machine uses, live — CPU (overall and per
// vCPU), memory, disk, network and the busiest guest processes, with ~60 s
// of history drawn on <canvas>.
//
// Two sources (resource-monitor.md has the table):
// - the host: unkernel's counters, `vm.kernel.stats()` (no round trip: the
//   worker posts them every 500 ms), read every second — disk I/O (bytes
//   and requests of every disk), network packets and TCP flows, uptime, the
//   JIT, the wasm memory allocated;
// - the guest: one `vm.exec` every 2 s that `cat`s /proc (stat, meminfo,
//   loadavg, net/dev, every /proc/<pid>/stat; `df` of /data now and then) —
//   CPU per vCPU, memory used/cached, load average, network bytes and the
//   processes (CPU from their utime+stime deltas, as top does).
// Nothing runs while the window is closed (its frame hidden) or the tab is
// hidden; the charts scroll at ~12 frames per second while it is shown.
import './monitor.css'
import { lang } from './i18n'
import type { Vm } from './vm'

const HOST_MS = 1000
const GUEST_MS = 2000
const SPAN_MS = 60_000
const KEEP_MS = SPAN_MS + 8000
const FRAME_MS = 80
/** How far behind "now" the right edge of a chart is: the line reaches it while the samples come on time. */
const HOST_DELAY = 1300
const GUEST_DELAY = 2600
const TOP = 8

const TONE = { cpu: '#52a8ff', mem: '#b28cff', disk: '#3fcfb4', net: '#ff8ac6', gpu: '#e6c84f', ok: '#45d483', warn: '#f5a524', err: '#ff6166' }
const TONE2 = { cache: 'rgba(178,140,255,0.45)', write: '#e6c84f', tx: '#e6c84f' }

const T = {
  en: {
    cpu: 'CPU', mem: 'Memory', disk: 'Disk', net: 'Network', top: 'Processes',
    vcpus: (n: number) => `${n} vCPU${n > 1 ? 's' : ''}`, load: 'load', uptime: 'up',
    used: 'used', cached: 'cache', free: 'free', total: 'total', wasm: 'wasm memory', jit: 'JIT code',
    read: 'read', write: 'write', rx: 'in', tx: 'out', ops: 'req/s', packets: 'packets/s', flows: 'TCP flows',
    dataDisk: 'data disk', kept: 'kept (OPFS)', throwaway: 'throwaway (memory)',
    proc: 'Process', pid: 'PID', cpuCol: 'CPU', memCol: 'Mem',
    waiting: 'waiting for the machine…', paused: 'paused', guestLate: 'the guest does not answer',
    jitRate: (blocks: string, ms: string) => `JIT: ${blocks} blocks/s, ${ms} ms/s compiling`,
    note: 'CPU, memory, network bytes and processes: the guest (/proc, every 2 s). Disk, packets, wasm and JIT: unkernel (every second).',
    units: ['B', 'KiB', 'MiB', 'GiB', 'TiB']
  },
  fr: {
    cpu: 'Processeur', mem: 'Mémoire', disk: 'Disque', net: 'Réseau', top: 'Processus',
    vcpus: (n: number) => `${n} vCPU`, load: 'charge', uptime: 'depuis',
    used: 'utilisée', cached: 'cache', free: 'libre', total: 'total', wasm: 'mémoire wasm', jit: 'code JIT',
    read: 'lecture', write: 'écriture', rx: 'reçu', tx: 'envoyé', ops: 'req/s', packets: 'paquets/s', flows: 'flux TCP',
    dataDisk: 'disque de données', kept: 'conservé (OPFS)', throwaway: 'jetable (mémoire)',
    proc: 'Processus', pid: 'PID', cpuCol: 'CPU', memCol: 'Mém',
    waiting: 'en attente de la machine…', paused: 'en pause', guestLate: 'l’invité ne répond pas',
    jitRate: (blocks: string, ms: string) => `JIT : ${blocks} blocs/s, ${ms} ms/s de compilation`,
    note: 'Processeur, mémoire, octets réseau et processus : l’invité (/proc, toutes les 2 s). Disque, paquets, wasm et JIT : unkernel (chaque seconde).',
    units: ['o', 'Kio', 'Mio', 'Gio', 'Tio']
  }
}

// --- formatting ------------------------------------------------------------------

const L = lang()
const t = T[L]
const LOCALE = L === 'fr' ? 'fr-FR' : 'en-US'
const nf0 = new Intl.NumberFormat(LOCALE, { maximumFractionDigits: 0 })
const nf1 = new Intl.NumberFormat(LOCALE, { maximumFractionDigits: 1, minimumFractionDigits: 1 })
const pf = new Intl.NumberFormat(LOCALE, { style: 'percent', maximumFractionDigits: 0 })

const num = (v: number) => (Math.abs(v) < 10 && v % 1 !== 0 ? nf1 : nf0).format(v)
const pct = (ratio: number) => pf.format(Number.isFinite(ratio) ? Math.max(0, ratio) : 0)
function bytes(v: number): string {
  if (!Number.isFinite(v)) return '–'
  let i = 0
  while (Math.abs(v) >= 1024 && i < t.units.length - 1) { v /= 1024; i++ }
  return `${i && v < 100 ? nf1.format(v) : nf0.format(v)} ${t.units[i]}`
}
const rate = (v: number) => `${bytes(v)}/s`
function duration(ms: number): string {
  const s = Math.floor(ms / 1000), h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60)
  return h ? `${h} h ${String(m).padStart(2, '0')}` : m ? `${m} min` : `${s} s`
}

// --- history ---------------------------------------------------------------------

/** A time series: (time, value), NaN marks a gap (the monitor was paused). */
class Series {
  t: number[] = []
  v: number[] = []
  push(time: number, value: number) {
    this.t.push(time); this.v.push(value)
    let drop = 0
    while (drop < this.t.length - 2 && this.t[drop + 1] < time - KEEP_MS) drop++
    if (drop) { this.t.splice(0, drop); this.v.splice(0, drop) }
  }
  gap(time: number) { if (this.v.length && !Number.isNaN(this.v[this.v.length - 1])) this.push(time, NaN) }
  last() { for (let i = this.v.length - 1; i >= 0; i--) if (!Number.isNaN(this.v[i])) return this.v[i]; return NaN }
  /** The largest value shown between `from` and `to`. */
  max(from: number, to: number) {
    let m = 0
    for (let i = 0; i < this.t.length; i++) if (this.t[i] >= from - 3000 && this.t[i] <= to + 3000 && this.v[i] > m) m = this.v[i]
    return m
  }
}

interface Line { s: Series; color: string; fill?: boolean; dash?: boolean }

/** A canvas that follows its box at the device's pixel ratio. */
class Chart {
  canvas = document.createElement('canvas')
  private ctx = this.canvas.getContext('2d')!
  private w = 0
  private h = 0
  private dpr = 1
  constructor(public lines: Line[], public opts: { delay: number; max?: number; floor?: number; grid?: boolean }) {
    this.canvas.className = 'mon-chart'
    new ResizeObserver(() => this.fit()).observe(this.canvas)
  }
  private fit() {
    this.dpr = Math.min(window.devicePixelRatio || 1, 3)
    this.w = this.canvas.clientWidth; this.h = this.canvas.clientHeight
    const W = Math.round(this.w * this.dpr), H = Math.round(this.h * this.dpr)
    if (this.canvas.width !== W || this.canvas.height !== H) { this.canvas.width = W; this.canvas.height = H }
  }
  /** The scale's top: fixed, or rounded up from what is shown (at least `floor`). */
  top(now: number) {
    if (this.opts.max) return this.opts.max
    const to = now - this.opts.delay, from = to - SPAN_MS
    let m = this.opts.floor ?? 1
    for (const l of this.lines) m = Math.max(m, l.s.max(from, to))
    return niceCeil(m * 1.1)
  }
  draw(now: number) {
    const { ctx, w, h, dpr } = this
    if (!w || !h) return
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
    ctx.clearRect(0, 0, w, h)
    const to = now - this.opts.delay, from = to - SPAN_MS
    const top = this.top(now)
    const X = (time: number) => ((time - from) / SPAN_MS) * w
    const Y = (v: number) => h - 1 - (Math.min(v, top) / top) * (h - 3)
    if (this.opts.grid !== false) {
      ctx.strokeStyle = 'rgba(255,255,255,0.06)'; ctx.lineWidth = 1
      ctx.beginPath()
      for (const f of [0.25, 0.5, 0.75]) { const y = Math.round(h * f) + 0.5; ctx.moveTo(0, y); ctx.lineTo(w, y) }
      ctx.stroke()
    }
    for (const l of this.lines) {
      const pts = visible(l.s, from, to)
      // one path per run between gaps
      let run: [number, number][] = []
      const flush = () => {
        if (run.length > 1) {
          ctx.beginPath()
          run.forEach(([x, y], i) => i ? ctx.lineTo(x, y) : ctx.moveTo(x, y))
          if (l.fill) {
            const g = ctx.createLinearGradient(0, 0, 0, h)
            g.addColorStop(0, hexA(l.color, 0.32)); g.addColorStop(1, hexA(l.color, 0.02))
            ctx.save()
            ctx.lineTo(run[run.length - 1][0], h); ctx.lineTo(run[0][0], h); ctx.closePath()
            ctx.fillStyle = g; ctx.fill()
            ctx.restore()
            ctx.beginPath(); run.forEach(([x, y], i) => i ? ctx.lineTo(x, y) : ctx.moveTo(x, y))
          }
          ctx.strokeStyle = l.color; ctx.lineWidth = 1.5; ctx.lineJoin = 'round'
          ctx.setLineDash(l.dash ? [3, 3] : [])
          ctx.stroke()
        }
        run = []
      }
      for (const [time, v] of pts) {
        if (Number.isNaN(v)) { flush(); continue }
        run.push([X(time), Y(v)])
      }
      flush()
    }
    ctx.setLineDash([])
  }
}

/** The points between `from` and `to`, with the ends cut where the line crosses them. */
function visible(s: Series, from: number, to: number): [number, number][] {
  const out: [number, number][] = []
  const n = s.t.length
  for (let i = 0; i < n; i++) {
    const ti = s.t[i], vi = s.v[i]
    if (ti < from) {
      if (i + 1 < n && s.t[i + 1] >= from && !Number.isNaN(vi) && !Number.isNaN(s.v[i + 1])) out.push([from, lerp(s, i, from)])
      continue
    }
    if (ti > to) {
      if (i > 0 && s.t[i - 1] <= to && !Number.isNaN(vi) && !Number.isNaN(s.v[i - 1])) out.push([to, lerp(s, i - 1, to)])
      break
    }
    out.push([ti, vi])
  }
  return out
}
const lerp = (s: Series, i: number, at: number) => s.v[i] + (s.v[i + 1] - s.v[i]) * (at - s.t[i]) / (s.t[i + 1] - s.t[i])
function niceCeil(v: number) {
  const p = Math.pow(10, Math.floor(Math.log10(v)))
  for (const m of [1, 1.5, 2, 2.5, 4, 5, 8, 10]) if (v <= m * p) return m * p
  return 10 * p
}
function hexA(hex: string, a: number) {
  if (!hex.startsWith('#')) return hex
  const n = parseInt(hex.slice(1), 16)
  return `rgba(${n >> 16},${(n >> 8) & 255},${n & 255},${a})`
}

// --- the guest's /proc -----------------------------------------------------------

interface CpuTimes { busy: number; total: number }
interface Proc { key: string; pid: number; comm: string; ticks: number; rss: number; kthread: boolean }
interface GuestSample {
  cpus: CpuTimes[]            // [0]: all of them, then cpu0…
  mem: Record<string, number> // kB, as /proc/meminfo
  load: [number, number, number]
  netRx: number; netTx: number
  procs: Proc[]
  df?: { size: number; used: number }
  pageSize?: number
}

function parseGuest(out: string): GuestSample {
  const s: GuestSample = { cpus: [], mem: {}, load: [NaN, NaN, NaN], netRx: 0, netTx: 0, procs: [] }
  let part = 'stat'
  for (const line of out.split('\n')) {
    if (line.startsWith('@')) { part = line.slice(1).trim(); continue }
    if (part === 'stat') {
      if (line.startsWith('cpu')) {
        const f = line.trim().split(/\s+/)
        const n = f.slice(1, 9).map(Number) // user nice system idle iowait irq softirq steal
        const total = n.reduce((a, b) => a + b, 0)
        const idle = n[3] + n[4]
        const i = f[0] === 'cpu' ? 0 : Number(f[0].slice(3)) + 1
        s.cpus[i] = { busy: total - idle, total }
      } else {
        const m = /^(\w+):\s+(\d+)/.exec(line)
        if (m) s.mem[m[1]] = Number(m[2])
        else {
          const l = /^([\d.]+) ([\d.]+) ([\d.]+) /.exec(line)
          if (l) s.load = [Number(l[1]), Number(l[2]), Number(l[3])]
        }
      }
    } else if (part === 'net') {
      const m = /^\s*([^:\s]+):\s*(.*)$/.exec(line)
      if (m && m[1] !== 'lo' && !line.includes('|')) {
        const f = m[2].trim().split(/\s+/).map(Number)
        s.netRx += f[0] || 0; s.netTx += f[8] || 0
      }
    } else if (part === 'proc') {
      const close = line.lastIndexOf(')')
      const open = line.indexOf(' (')
      if (close < 0 || open < 0) continue
      const pid = Number(line.slice(0, open))
      const f = line.slice(close + 2).split(' ')
      // after the command: state(0) ppid(1) … flags(6) … utime(11) stime(12) … starttime(19) vsize(20) rss(21)
      s.procs.push({
        key: `${pid}:${f[19]}`, pid, comm: line.slice(open + 2, close),
        ticks: Number(f[11]) + Number(f[12]), rss: Number(f[21]),
        kthread: (Number(f[6]) & 0x00200000) !== 0
      })
    } else if (part === 'df') {
      const f = line.trim().split(/\s+/)
      if (f.length >= 6 && /^\d+$/.test(f[1])) s.df = { size: Number(f[1]), used: Number(f[2]) }
    } else if (part === 'page') {
      if (/^\d+$/.test(line.trim())) s.pageSize = Number(line.trim())
    }
  }
  return s
}

// --- the window ------------------------------------------------------------------

/** Only the parts of unkernel's InstanceStats the monitor reads (index.d.mts). */
interface HostStats {
  uptimeMs: number; cpus: number
  block: { reads: number; writes: number; bytesRead: number; bytesWritten: number }
  net?: { rx: number; tx: number; tcpOpened: number }
  jit: { compiled: number; compileMs: number; bytes: number }
}

const el = <K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string) => {
  const e = document.createElement(tag)
  if (cls) e.className = cls
  if (text != null) e.textContent = text
  return e
}

function card(tone: string, title: string) {
  const c = el('section', 'mon-card')
  c.style.setProperty('--tone', tone)
  const head = el('header', 'mon-head')
  const name = el('h3', 'mon-title', title)
  const big = el('span', 'mon-big', '–')
  head.append(name, big)
  c.append(head)
  return { c, big }
}

function legend(items: [string, string][]) {
  const box = el('div', 'mon-legend')
  const vals = items.map(([color, label]) => {
    const i = el('span', 'mon-key')
    i.style.setProperty('--key', color)
    const v = el('b', undefined, '–')
    i.append(el('i'), document.createTextNode(label + ' '), v)
    box.append(i)
    return v
  })
  return { box, vals }
}

export function mountMonitor(body: HTMLElement, vm: Vm): void {
  const kernel = vm.kernel as unknown as { stats(): HostStats; memoryMiB?: number }
  const settings = (window as any).nixontab?.settings as { cpus?: number; memoryMiB?: number; diskGiB?: number } | undefined
  let ncpu = kernel.stats?.().cpus || settings?.cpus || 1

  const root = el('div', 'mon')
  body.classList.add('mon-body')
  body.append(root)

  // the strip: vCPUs, uptime, load, the state of the sampling
  const strip = el('div', 'mon-strip')
  const sCpus = el('span', 'mon-chip', t.vcpus(ncpu))
  const sUp = el('span', 'mon-chip', '–')
  const sLoad = el('span', 'mon-chip', '–')
  const sState = el('span', 'mon-chip mon-state', t.waiting)
  strip.append(sCpus, sUp, sLoad, sState)
  root.append(strip)

  const grid = el('div', 'mon-grid')
  root.append(grid)

  // CPU: the whole machine, then each vCPU
  const cpu = new Series()
  const cpuChart = new Chart([{ s: cpu, color: TONE.cpu, fill: true }], { delay: GUEST_DELAY, max: 1 })
  const cpuCard = card(TONE.cpu, t.cpu)
  const vcpuBox = el('div', 'mon-vcpus')
  const jitLine = el('div', 'mon-foot', '')
  cpuCard.c.append(cpuChart.canvas, vcpuBox, jitLine)
  const vcpus: { s: Series; chart: Chart; val: HTMLElement }[] = []
  const buildVcpus = (n: number) => {
    vcpuBox.replaceChildren(); vcpus.length = 0
    for (let i = 0; i < n; i++) {
      const s = new Series()
      const chart = new Chart([{ s, color: TONE.cpu, fill: true }], { delay: GUEST_DELAY, max: 1, grid: false })
      const row = el('div', 'mon-vcpu')
      const val = el('b', undefined, '–')
      const label = el('span', 'mon-vcpu-name', `cpu${i}`)
      row.append(label, chart.canvas, val)
      vcpuBox.append(row)
      vcpus.push({ s, chart, val })
    }
  }
  buildVcpus(ncpu)
  grid.append(cpuCard.c)

  // Memory: the guest's used and cache, the wasm memory under it
  const memUsed = new Series(), memCache = new Series()
  const memCard = card(TONE.mem, t.mem)
  const memChart = new Chart([{ s: memCache, color: TONE2.cache, dash: true }, { s: memUsed, color: TONE.mem, fill: true }], { delay: GUEST_DELAY, floor: 1 })
  const memBar = el('div', 'mon-bar')
  const barUsed = el('i', 'mon-bar-used'), barCache = el('i', 'mon-bar-cache')
  memBar.append(barUsed, barCache)
  const memLegend = legend([[TONE.mem, t.used], [TONE2.cache, t.cached], ['#3a3a3a', t.free]])
  const memFoot = el('div', 'mon-foot', '')
  memCard.c.append(memChart.canvas, memBar, memLegend.box, memFoot)
  grid.append(memCard.c)

  // Disk: unkernel's block counters (every disk), the data disk's size
  const dRead = new Series(), dWrite = new Series()
  const diskCard = card(TONE.disk, t.disk)
  const diskChart = new Chart([{ s: dRead, color: TONE.disk, fill: true }, { s: dWrite, color: TONE2.write }], { delay: HOST_DELAY, floor: 64 * 1024 })
  const diskLegend = legend([[TONE.disk, t.read], [TONE2.write, t.write], ['#7d7d7d', t.ops]])
  const diskFoot = el('div', 'mon-foot', '')
  diskCard.c.append(diskChart.canvas, diskLegend.box, diskFoot)
  grid.append(diskCard.c)

  // Network: the guest's bytes (/proc/net/dev), unkernel's packets and flows
  const nRx = new Series(), nTx = new Series()
  const netCard = card(TONE.net, t.net)
  const netChart = new Chart([{ s: nRx, color: TONE.net, fill: true }, { s: nTx, color: TONE2.tx }], { delay: GUEST_DELAY, floor: 16 * 1024 })
  const netLegend = legend([[TONE.net, t.rx], [TONE2.tx, t.tx]])
  const netFoot = el('div', 'mon-foot', '')
  netCard.c.append(netChart.canvas, netLegend.box, netFoot)
  grid.append(netCard.c)

  // Processes: the busiest, by CPU then memory
  const topCard = card(TONE.cpu, t.top)
  topCard.c.classList.add('mon-topcard')
  topCard.big.remove()
  const table = el('table', 'mon-top')
  const thead = el('thead'); const hr = el('tr')
  for (const [h, cls] of [[t.proc, ''], [t.pid, 'n'], [t.cpuCol, 'n'], [t.memCol, 'n']]) hr.append(el('th', cls, h))
  thead.append(hr)
  const tbody = el('tbody')
  table.append(thead, tbody)
  topCard.c.append(table)
  grid.append(topCard.c)

  root.append(el('p', 'mon-note', t.note))

  const charts = () => [cpuChart, memChart, diskChart, netChart, ...vcpus.map((v) => v.chart)]

  // --- the host: every second ---------------------------------------------------
  let prevHost: { at: number; s: HostStats } | null = null
  const sampleHost = () => {
    let s: HostStats
    try { s = kernel.stats() } catch { return }
    const now = performance.now()
    sUp.textContent = `${t.uptime} ${duration(s.uptimeMs)}`
    if (s.cpus && s.cpus !== ncpu) { ncpu = s.cpus; sCpus.textContent = t.vcpus(ncpu) }
    if (prevHost) {
      const dt = (now - prevHost.at) / 1000, p = prevHost.s
      const rd = Math.max(0, s.block.bytesRead - p.block.bytesRead) / dt
      const wr = Math.max(0, s.block.bytesWritten - p.block.bytesWritten) / dt
      const ops = Math.max(0, s.block.reads + s.block.writes - p.block.reads - p.block.writes) / dt
      dRead.push(now, rd); dWrite.push(now, wr)
      diskLegend.vals[0].textContent = rate(rd)
      diskLegend.vals[1].textContent = rate(wr)
      diskLegend.vals[2].textContent = num(ops)
      diskCard.big.textContent = rate(rd + wr)
      if (s.net && p.net) {
        const pk = Math.max(0, s.net.rx + s.net.tx - p.net.rx - p.net.tx) / dt
        netFoot.textContent = `${num(pk)} ${t.packets} · ${nf0.format(s.net.tcpOpened)} ${t.flows}`
      }
      const blocks = Math.max(0, s.jit.compiled - p.jit.compiled) / dt
      const jms = Math.max(0, s.jit.compileMs - p.jit.compileMs) / dt
      jitLine.textContent = t.jitRate(num(blocks), num(jms))
    }
    const wasm = (kernel.memoryMiB ?? settings?.memoryMiB ?? 0) * 1024 * 1024
    memFootHost = `${t.wasm} ${bytes(wasm)} · ${t.jit} ${bytes(s.jit.bytes)}`
    renderMemFoot()
    prevHost = { at: now, s }
  }

  // --- the guest: every 2 s, one exec ---------------------------------------------
  let prevGuest: { at: number; s: GuestSample } | null = null
  let guestBusy = false
  let guestN = 0
  let pageSize = 4096
  let dataDisk: GuestSample['df'] | undefined
  let memFootHost = ''
  const renderMemFoot = () => { memFoot.textContent = memFootHost }
  const persistence = vm.persistence === 'opfs' ? t.kept : t.throwaway
  const renderDiskFoot = () => {
    const size = dataDisk ? `${bytes(dataDisk.used)} / ${bytes(dataDisk.size)}` : settings?.diskGiB ? bytes(settings.diskGiB * 2 ** 30) : '–'
    diskFoot.textContent = `${t.dataDisk} ${size} · ${persistence}`
  }
  renderDiskFoot()

  const sampleGuest = async () => {
    if (guestBusy || !booted) return
    guestBusy = true
    const first = guestN === 0, withDf = guestN % 15 === 0
    guestN++
    const cmd = 'cat /proc/stat /proc/meminfo /proc/loadavg; echo @net; cat /proc/net/dev; echo @proc; cd /proc && cat [0-9]*/stat 2>/dev/null'
      + (withDf ? '; echo @df; df -B1 -P /data 2>/dev/null' : '')
      + (first ? '; echo @page; getconf PAGESIZE' : '')
    try {
      const r = await vm.exec(cmd, { timeoutMs: 10_000, maxOutput: 400_000, cwd: '/' })
      const now = performance.now()
      const s = parseGuest(r.output)
      if (!s.cpus.length) throw new Error('no /proc/stat')
      if (s.pageSize) pageSize = s.pageSize
      if (s.df) { dataDisk = s.df; renderDiskFoot() }
      applyGuest(now, s)
      sState.textContent = ''; sState.hidden = true
    } catch (e) {
      sState.hidden = false; sState.textContent = t.guestLate
      console.info('monitor: guest sample failed', e)
    } finally {
      guestBusy = false
    }
  }

  const applyGuest = (now: number, s: GuestSample) => {
    // memory: no delta needed
    const m = s.mem
    const total = (m.MemTotal ?? 0) * 1024
    const cache = ((m.Buffers ?? 0) + (m.Cached ?? 0) + (m.SReclaimable ?? 0)) * 1024
    const used = Math.max(0, total - (m.MemFree ?? 0) * 1024 - cache)
    memUsed.push(now, used); memCache.push(now, used + cache)
    memChart.opts.max = total || undefined
    memCard.big.textContent = `${bytes(used)} / ${bytes(total)}`
    barUsed.style.width = `${total ? (used / total) * 100 : 0}%`
    barCache.style.width = `${total ? (cache / total) * 100 : 0}%`
    memLegend.vals[0].textContent = bytes(used)
    memLegend.vals[1].textContent = bytes(cache)
    memLegend.vals[2].textContent = bytes((m.MemFree ?? 0) * 1024)
    if (!Number.isNaN(s.load[0])) sLoad.textContent = `${t.load} ${s.load.map((v) => nf1.format(v)).join(' · ')}`

    const p = prevGuest
    prevGuest = { at: now, s }
    if (!p) return
    const dt = (now - p.at) / 1000
    // CPU
    if (s.cpus.length - 1 !== vcpus.length && s.cpus.length > 1) buildVcpus(s.cpus.length - 1)
    s.cpus.forEach((c, i) => {
      const q = p.s.cpus[i]
      if (!c || !q) return
      const dT = c.total - q.total
      const u = dT > 0 ? Math.min(1, Math.max(0, (c.busy - q.busy) / dT)) : 0
      if (i === 0) { cpu.push(now, u); cpuCard.big.textContent = pct(u) }
      else { const v = vcpus[i - 1]; if (v) { v.s.push(now, u); v.val.textContent = pct(u) } }
    })
    // network bytes
    const rx = Math.max(0, s.netRx - p.s.netRx) / dt, tx = Math.max(0, s.netTx - p.s.netTx) / dt
    nRx.push(now, rx); nTx.push(now, tx)
    netLegend.vals[0].textContent = rate(rx); netLegend.vals[1].textContent = rate(tx)
    netCard.big.textContent = rate(rx + tx)
    // processes: CPU from the ticks since the last sample, over one CPU's elapsed ticks (as top: 100 % = one CPU)
    const tickSpan = s.cpus[0] && p.s.cpus[0] ? (s.cpus[0].total - p.s.cpus[0].total) / Math.max(1, s.cpus.length - 1) : 0
    const before = new Map(p.s.procs.map((x) => [x.key, x.ticks]))
    const rows = s.procs
      .filter((x) => before.has(x.key))
      .map((x) => ({ ...x, cpu: tickSpan > 0 ? (x.ticks - before.get(x.key)!) / tickSpan : 0 }))
      .sort((a, b) => b.cpu - a.cpu || b.rss - a.rss)
      .slice(0, TOP)
    tbody.replaceChildren(...rows.map((x) => {
      const tr = el('tr')
      const name = el('td', x.kthread ? 'k' : '', x.comm)
      name.title = x.comm
      const c = el('td', 'n', pct(x.cpu))
      if (x.cpu > 0.5) c.classList.add('hot')
      tr.append(name, el('td', 'n', String(x.pid)), c, el('td', 'n', x.rss ? bytes(x.rss * pageSize) : '–'))
      return tr
    }))
  }

  // --- running only while seen ------------------------------------------------------
  let booted = false
  void vm.booted.then(() => { booted = true; sState.hidden = true; if (running) void sampleGuest() })
  let shown = false
  let running = false
  let hostTimer = 0, guestTimer = 0, raf = 0, lastFrame = 0
  const frame = (ts: number) => {
    raf = requestAnimationFrame(frame)
    if (ts - lastFrame < FRAME_MS) return
    lastFrame = ts
    const now = performance.now()
    for (const c of charts()) c.draw(now)
  }
  const start = () => {
    if (running) return
    running = true
    root.classList.remove('paused')
    // after a pause the deltas would average over it: start again from fresh baselines
    prevHost = null; prevGuest = null
    sampleHost()
    void sampleGuest()
    hostTimer = window.setInterval(sampleHost, HOST_MS)
    guestTimer = window.setInterval(() => void sampleGuest(), GUEST_MS)
    raf = requestAnimationFrame(frame)
  }
  const stop = () => {
    if (!running) return
    running = false
    root.classList.add('paused')
    clearInterval(hostTimer); clearInterval(guestTimer); cancelAnimationFrame(raf)
    const now = performance.now()
    for (const s of [cpu, memUsed, memCache, dRead, dWrite, nRx, nTx, ...vcpus.map((v) => v.s)]) s.gap(now)
  }
  const update = () => (shown && document.visibilityState === 'visible' ? start() : stop())
  // a closed window's frame is hidden (display: none): not intersecting
  new IntersectionObserver((entries) => { shown = entries.some((e) => e.isIntersecting); update() }).observe(root)
  document.addEventListener('visibilitychange', update)
}
