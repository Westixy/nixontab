// The UI language: English or French, chosen once (localStorage), else the
// browser's. The Leptos components get it through `setLanguage` (shell/src/i18n.rs);
// changing it reloads the page.
import { settingsChanged } from './settings'

export type Lang = 'en' | 'fr'

const KEY = 'nixontab.lang'

export function lang(): Lang {
  let saved: string | null = null
  try { saved = localStorage.getItem(KEY) } catch {}
  const l = saved ?? navigator.language ?? 'en'
  return l.startsWith('fr') ? 'fr' : 'en'
}

export function setLang(l: Lang) {
  try { localStorage.setItem(KEY, l) } catch {}
  settingsChanged(0) // the page reloads right after
}
