// The desktop's wallpaper: forest scenes drawn here (SVG, no image files):
// layers of conifers in the distance, leafy canopy in front (Mowgli's
// jungle), mist, the sun or the moon. Four moments of the day; it starts
// with the one of the hour and fades to the next every minute, with a very
// slow zoom. Still with prefers-reduced-motion.

interface Scene {
  name: string
  sky: [string, string, string]
  layers: string[] // far → near
  mist: string
  light?: { x: number; y: number; r: number; color: string; glow: string }
  stars?: boolean
  dim: number // how much the scene is darkened under the windows (0–1)
}

const SCENES: Scene[] = [
  { name: 'dawn', sky: ['#f7b48d', '#8b74a8', '#2d3558'], layers: ['#8a7fa3', '#6a6390', '#4a4870', '#2e3050', '#1b1d33'], mist: '#f6c6b0',
    light: { x: 1180, y: 560, r: 70, color: '#ffd9b0', glow: '#ffb38a' }, dim: 0.28 },
  { name: 'day', sky: ['#cfe9ff', '#8fc3f2', '#4f86c6'], layers: ['#9cbfb8', '#77a395', '#4f7f6a', '#2f5a45', '#1a3a2b'], mist: '#eaf6ff',
    light: { x: 300, y: 170, r: 60, color: '#fffbe8', glow: '#fff3c2' }, dim: 0.34 },
  { name: 'dusk', sky: ['#ffa15e', '#b0506f', '#2a2142'], layers: ['#9a5a78', '#74406a', '#4f2d55', '#30203d', '#170f22'], mist: '#ffb38a',
    light: { x: 420, y: 600, r: 90, color: '#ffcf8a', glow: '#ff7f50' }, dim: 0.3 },
  { name: 'night', sky: ['#13254a', '#0b1530', '#04060d'], layers: ['#24365a', '#1b2a48', '#142036', '#0d1626', '#070b14'], mist: '#3a5078',
    light: { x: 1260, y: 170, r: 38, color: '#eef3ff', glow: '#9fb6ff' }, stars: true, dim: 0.18 }
]

/** A small deterministic random (the same forest every time). */
function rng(seed: number) {
  let s = seed >>> 0
  return () => { s = (s * 1664525 + 1013904223) >>> 0; return s / 2 ** 32 }
}

/** A ridge of conifers: a jagged skyline of triangles, filled to the bottom. */
function conifers(r: () => number, base: number, minH: number, maxH: number, minW: number, maxW: number): string {
  let d = `M0 900 L0 ${base}`
  let x = -20
  while (x < 1640) {
    const w = minW + r() * (maxW - minW), h = minH + r() * (maxH - minH)
    const b = base + (r() - 0.5) * 18
    d += ` L${x.toFixed(1)} ${b.toFixed(1)} L${(x + w / 2).toFixed(1)} ${(b - h).toFixed(1)} L${(x + w).toFixed(1)} ${b.toFixed(1)}`
    x += w * (0.45 + r() * 0.35)
  }
  return d + ' L1600 900 Z'
}

/** Leafy canopy: overlapping round crowns along a line, filled to the bottom. */
function canopy(r: () => number, base: number, minR: number, maxR: number): string {
  let shapes = `<rect x="0" y="${base}" width="1600" height="${900 - base}"/>`
  let x = -40
  while (x < 1660) {
    const rad = minR + r() * (maxR - minR)
    const y = base - rad * (0.3 + r() * 0.5)
    shapes += `<circle cx="${x.toFixed(1)}" cy="${y.toFixed(1)}" r="${rad.toFixed(1)}"/>`
    if (r() > 0.55) shapes += `<circle cx="${(x + rad * 0.6).toFixed(1)}" cy="${(y - rad * 0.55).toFixed(1)}" r="${(rad * 0.62).toFixed(1)}"/>`
    x += rad * (0.9 + r() * 0.6)
  }
  return shapes
}

function sceneSvg(s: Scene, seed: number): string {
  const r = rng(seed)
  const [top, mid, bottom] = s.sky
  let stars = ''
  if (s.stars) for (let i = 0; i < 140; i++) stars += `<circle cx="${(r() * 1600).toFixed(0)}" cy="${(r() * 480).toFixed(0)}" r="${(0.4 + r() * 1.3).toFixed(2)}" fill="#fff" opacity="${(0.3 + r() * 0.7).toFixed(2)}"/>`
  const l = s.light
  const sun = l ? `<circle cx="${l.x}" cy="${l.y}" r="${l.r * 4}" fill="url(#glow)"/><circle cx="${l.x}" cy="${l.y}" r="${l.r}" fill="${l.color}"/>` : ''
  const [l0, l1, l2, l3, l4] = s.layers
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1600 900" preserveAspectRatio="xMidYMid slice">
<defs>
<linearGradient id="sky" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${bottom}"/><stop offset=".55" stop-color="${mid}"/><stop offset="1" stop-color="${top}"/></linearGradient>
<radialGradient id="glow"><stop offset="0" stop-color="${s.light?.glow ?? '#fff'}" stop-opacity=".55"/><stop offset="1" stop-color="${s.light?.glow ?? '#fff'}" stop-opacity="0"/></radialGradient>
<linearGradient id="mist" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${s.mist}" stop-opacity="0"/><stop offset=".6" stop-color="${s.mist}" stop-opacity=".38"/><stop offset="1" stop-color="${s.mist}" stop-opacity="0"/></linearGradient>
</defs>
<rect width="1600" height="900" fill="url(#sky)"/>${stars}${sun}
<path d="${conifers(r, 560, 50, 120, 26, 46)}" fill="${l0}"/>
<rect y="470" width="1600" height="200" fill="url(#mist)"/>
<path d="${conifers(r, 640, 70, 160, 34, 60)}" fill="${l1}"/>
<rect y="560" width="1600" height="180" fill="url(#mist)" opacity=".7"/>
<path d="${conifers(r, 720, 90, 210, 44, 78)}" fill="${l2}"/>
<g fill="${l3}">${canopy(r, 800, 44, 90)}</g>
<g fill="${l4}">${canopy(r, 880, 60, 120)}</g>
</svg>`
}

/** Mount the wallpaper as the first layer of `root`. */
export function mountForest(root: HTMLElement): void {
  const wall = document.createElement('div')
  wall.className = 'wm-wall'
  wall.setAttribute('aria-hidden', 'true')
  const layers = SCENES.map((s, i) => {
    const d = document.createElement('div')
    d.className = 'wm-wall-scene'
    d.style.backgroundImage = `url("data:image/svg+xml;charset=utf-8,${encodeURIComponent(sceneSvg(s, 7 + i * 101))}")`
    d.style.setProperty('--dim', String(s.dim))
    wall.append(d)
    return d
  })
  root.prepend(wall)
  const h = new Date().getHours()
  let i = h >= 6 && h < 10 ? 0 : h >= 10 && h < 17 ? 1 : h >= 17 && h < 21 ? 2 : 3
  const show = () => layers.forEach((d, k) => d.classList.toggle('on', k === i))
  show()
  if (matchMedia('(prefers-reduced-motion: reduce)').matches) return
  setInterval(() => { i = (i + 1) % layers.length; show() }, 60_000)
}
