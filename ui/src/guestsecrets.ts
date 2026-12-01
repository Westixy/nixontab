// Which vault secrets the page gives to the guest (vsock 6420, serveSecrets in vm.ts).
//
// nixontab-secretd (nix/secrets.nix) checks the asking program inside the VM,
// but any process of the VM can open the vsock port itself and skip it (the
// user also has sudo there). So the page decides too, from the modules
// (doc/functionnalities/module-marketplace.md, A7): a secret param with
// `consumers` (guest programs) in the manifest of an **enabled** module, plus
// the base ones below; never the names that must stay out of the VM whatever
// a manifest says: the LLM keys (llm.internal adds them on the server) and the
// SSH private keys (the page is the SSH agent). nix/secrets.nix declares the
// same patterns from the same manifests (tests/guest-secrets.mjs).
import type { Manifest } from './catalog'

/** Not from a module yet: git's credential helper (the GitHub connection, github.md). */
export const BASE_GUEST_SECRETS: readonly string[] = ['git/*']

/** Never given to the guest, even if a manifest or a pattern above says so. */
export const NEVER_IN_GUEST: readonly string[] = ['llm/*', 'ssh/*']

/** A manifest's secret name as a pattern: `mail/{id}` → `mail/*`. */
export const secretPattern = (secret: string) => secret.replace(/\{[^}]+\}/g, '*')

/**
 * The patterns the guest may read: the base ones, and those of the enabled
 * modules' secrets that have guest consumers. `enabled(m)`: whether the user
 * has that module on (all of them when omitted: what the image declares).
 */
export function guestPatterns(manifests: readonly Manifest[], enabled: (m: Manifest) => boolean = () => true): string[] {
  const out = new Set(BASE_GUEST_SECRETS)
  for (const m of manifests) {
    if (!enabled(m)) continue
    for (const p of m.params) if (p.kind === 'secret' && p.consumers.length) out.add(secretPattern(p.secret))
  }
  return [...out]
}

function glob(pattern: string, name: string): boolean {
  const re = pattern.split('*').map((p) => p.replace(/[.+?^${}()|[\]\\]/g, '\\$&')).join('.*')
  return new RegExp(`^${re}$`).test(name)
}

/** May the guest read this secret? A well-formed name, matching one of `patterns`, not reserved. */
export function guestMayRead(name: string, patterns: readonly string[]): boolean {
  if (!/^[A-Za-z0-9._-]+(\/[A-Za-z0-9._@:-]+)*$/.test(name) || name.split('/').some((p) => p === '.' || p === '..')) return false
  if (NEVER_IN_GUEST.some((p) => glob(p, name))) return false
  return patterns.some((p) => glob(p, name))
}
