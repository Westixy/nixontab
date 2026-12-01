// The user's settings follow them (ux-overhaul.md, "Settings on the server"):
// kept on nixontabd (`/api/settings`, server/src/settings.rs, one versioned
// schema), with localStorage as the cache every reader keeps using
// synchronously (i18n.ts, desk.ts, vm.ts, wm.ts write it as before).
//
// - `pullSettings` at start (prepareVm, once the user is known): the server's
//   settings into the cache; a first device with local settings and none on
//   the server sends its own up instead.
// - `settingsChanged` after any write: the whole set goes up, debounced.
// No secret is ever part of it.

export const SETTINGS_VERSION = 1

/** The cache: each setting's localStorage key, and whether it is JSON. */
const KEYS = {
  language: { key: 'nixontab.lang', json: false },
  interface: { key: 'nixontab.ui', json: false },
  machine: { key: 'nixontab.vm.settings', json: true },
  layout: { key: 'nixontab.wm', json: true },
  onboarded: { key: 'nixontab.onboarded', json: true }
} as const
type Name = keyof typeof KEYS

export interface Settings {
  version?: number
  language?: 'en' | 'fr'
  interface?: 'user' | 'code'
  machine?: { cpus?: number; memoryMiB?: number; diskGiB?: number; keep?: boolean }
  layout?: Record<string, unknown>
  /** The user went through the onboarding (the Bureau's first steps). */
  onboarded?: boolean
}

/** Talks to nixontabd as the user (the vault's authenticated fetch). */
export interface SettingsApi {
  getSettings(): Promise<Settings>
  putSettings(s: Settings): Promise<void>
}

let api: SettingsApi | null = null
let timer: ReturnType<typeof setTimeout> | null = null

/** What the cache holds now, as a settings document (only the known fields). */
export function localSettings(): Settings {
  const out: Settings = {}
  for (const [name, { key, json }] of Object.entries(KEYS) as [Name, (typeof KEYS)[Name]][]) {
    let raw: string | null = null
    try { raw = localStorage.getItem(key) } catch {}
    if (raw == null) continue
    try { (out as any)[name] = json ? JSON.parse(raw) : raw } catch {}
  }
  if (out.machine) {
    const { cpus, memoryMiB, diskGiB, keep } = out.machine
    out.machine = Object.fromEntries(Object.entries({ cpus, memoryMiB, diskGiB, keep }).filter(([, v]) => v !== undefined))
  }
  if (out.language && out.language !== 'en' && out.language !== 'fr') delete out.language
  if (out.interface && out.interface !== 'user' && out.interface !== 'code') delete out.interface
  return Object.keys(out).length ? { version: SETTINGS_VERSION, ...out } : {}
}

/** Write a settings document into the cache (what the readers see next). */
function toCache(s: Settings) {
  for (const [name, { key, json }] of Object.entries(KEYS) as [Name, (typeof KEYS)[Name]][]) {
    const v = (s as any)[name]
    if (v === undefined) continue
    try { localStorage.setItem(key, json ? JSON.stringify(v) : String(v)) } catch {}
  }
}

/**
 * The server's settings into the cache, at start. Returns what changed that
 * the page already used: `shownLanguage` is the one it is shown in (the
 * caller reloads once into the user's).
 */
export async function pullSettings(a: SettingsApi, shownLanguage: string): Promise<{ languageChanged: boolean }> {
  api = a
  const before = localSettings()
  let remote: Settings
  try { remote = await a.getSettings() } catch (e) { console.warn('settings: not loaded from the server', e); return { languageChanged: false } }
  if (!remote || !Object.keys(remote).length) {
    // None on the server yet: this device's become the user's.
    if (Object.keys(before).length) settingsChanged(0)
    return { languageChanged: false }
  }
  toCache(remote)
  return { languageChanged: !!remote.language && remote.language !== shownLanguage }
}

/** A setting was written to the cache: send the whole set up (after `delay` ms, coalesced). */
export function settingsChanged(delay = 1500) {
  if (!api) return
  if (timer) clearTimeout(timer)
  timer = setTimeout(() => {
    timer = null
    const s = localSettings()
    if (Object.keys(s).length) api?.putSettings(s).catch((e) => console.warn('settings: not saved on the server', e))
  }, delay)
}
