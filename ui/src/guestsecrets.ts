// Which vault secrets the page gives to the guest (vsock 6420, serveSecrets in vm.ts).
//
// nixontab-secretd (nix/secrets.nix) checks the asking program inside the VM,
// but any process of the VM can open the vsock port itself and skip it (the
// user also has sudo there). So the page decides too: only the names the guest
// declares (nixontab.secrets in nix/secrets.nix, keep both lists in step:
// tests/guest-secrets.mjs checks it), and never the ones that must stay out of
// the VM whatever is declared: the LLM keys (llm.internal adds them on the
// server) and the SSH private keys (the page is the SSH agent).

/** nixontab.secrets patterns (fnmatch-like: `*` matches anything, `/` included). */
export const GUEST_SECRETS: readonly string[] = ['git/*', 'mail/*']

/** Never given to the guest, even if a pattern above matched. */
export const NEVER_IN_GUEST: readonly string[] = ['llm/*', 'ssh/*']

function glob(pattern: string, name: string): boolean {
  const re = pattern.split('*').map((p) => p.replace(/[.+?^${}()|[\]\\]/g, '\\$&')).join('.*')
  return new RegExp(`^${re}$`).test(name)
}

/** May the guest read this secret? A well-formed name, declared, not reserved. */
export function guestMayRead(name: string): boolean {
  if (!/^[A-Za-z0-9._-]+(\/[A-Za-z0-9._@:-]+)*$/.test(name) || name.split('/').some((p) => p === '.' || p === '..')) return false
  if (NEVER_IN_GUEST.some((p) => glob(p, name))) return false
  return GUEST_SECRETS.some((p) => glob(p, name))
}
