// Mowgli's machine: nixontab's VM (@nixontab/web/vm) with what Mowgli adds —
// the user's vault (account, the saved session encrypted to their key, the
// relay's grant), the guest's secrets and SSH agent over vsock, the image
// chosen from the user's modules (lean or full), and the settings synced
// with the server. The rest of the UI imports the machine from here.
import * as core from '@nixontab/web/vm'
import type { Kernel, Settings, Vm as CoreVm } from '@nixontab/web/vm'
import { Vault } from './vault'
import { SshAgent } from './sshagent'
import { guestMayRead, guestPatterns } from './guestsecrets'
import { loadCatalog } from './catalog'
import { pullSettings, settingsChanged } from './settings'
import { lang } from './i18n'

export { HOME, USER, AS_ROOT } from '@nixontab/web/vm'
export type { Kernel, Pty, GuestSocket, ExecResult, Knob, Settings, StartHooks } from '@nixontab/web/vm'

/** The guest's SSH agent socket (nix/secrets.nix), relayed to the page's SshAgent. */
const SSH_AUTH_SOCK = '/run/nixontab-ssh/agent.sock'
export const AS_USER = { user: core.USER, env: { PATH: core.PATH, SSH_AUTH_SOCK } } as const

/**
 * A choice the next load starts with (sessionStorage, read once by main.ts):
 * who is already decided, the machine's settings (no question, no menu).
 * Set by the startup screen and by the Bureau's "Restart to apply".
 */
export const PENDING_KEY = 'nixontab.boot.pending'

export interface Vm extends CoreVm {
  /** The SSH agent the guest uses (its key never enters the VM). */
  ssh: SshAgent
}

export interface Prepared extends core.Prepared {
  /** The user's secrets and key (the saved session is encrypted to it). */
  vault: Vault
  /** Which image: lean (no module enabled) or full. */
  variant: 'lean' | 'full'
  menu: core.Prepared['menu'] & { vault: ReturnType<Vault['state']> & { resumable: boolean } }
}

let last: Prepared | null = null
/** What `prepareVm` found for this page: the bounds and the choice for the next start (the Bureau's Machine settings). */
export function preparedMachine(): Prepared | null { return last }

/** The vault as nixontab's SessionCrypto: the saved session in age, to the user's key. */
function sessionCrypto(vault: Vault) {
  return {
    get recipient() { return vault.account.recipient },
    encrypt: (s: ReadableStream<Uint8Array>) => vault.encrypt(s),
    decrypt: (s: ReadableStream<Uint8Array>, why: string) => vault.decrypt(s, why)
  }
}

export async function prepareVm(): Promise<Prepared> {
  // unkernel loads meanwhile (the core imports it again: from the module cache).
  void import(/* @vite-ignore */ new URL('vendor/unkernel/dist/web.mjs', document.baseURI).href).catch(() => {})
  const vault = await Vault.open()
  // The user's settings from the server into the cache (before the machine's
  // choice is read below); a language from another device: reload into it, once.
  const { languageChanged } = await pullSettings(vault, lang())
  if (languageChanged && !sessionStorage.getItem('nixontab.settings.reloaded')) {
    sessionStorage.setItem('nixontab.settings.reloaded', '1')
    location.reload()
    await new Promise(() => {})
  }
  // Which machine: the lean one (NixOS's essentials and Nix) for a user with no
  // module enabled, the full one otherwise (lean-image.md).
  const enabled = await vault.modules()
    .then((m) => Object.values(m as Record<string, any>).some((x) => x?.enabled === true))
    .catch(() => false)
  const p = await core.prepareVm({
    account: vault.account.id,
    manifests: enabled ? ['guest/manifest.json'] : ['guest/manifest-lean.json', 'guest/manifest.json'],
    crypto: sessionCrypto(vault),
    userEnv: { SSH_AUTH_SOCK }
  })
  return (last = {
    ...p,
    vault,
    variant: p.distro === 'guest/lean.erofs' ? 'lean' : 'full',
    menu: { ...p.menu, vault: { ...vault.state(), resumable: p.session != null } }
  })
}

/** Keep (or forget) the boot menu's choice for the next boots (and sync it). */
export function rememberSettings(settings: Settings | null) {
  core.rememberSettings(settings)
  settingsChanged()
}

export async function startVm(prepared: Prepared, settings: Settings, hooks: core.StartHooks = {}): Promise<Vm> {
  const { vault } = prepared
  const ssh = new SshAgent(vault)
  const vm = await core.startVm(prepared, settings, {
    ...hooks,
    // The VM's network. Its grant (a cookie the grant's answer sets, never in the URL) lets
    // nixontabd relay it and opens llm.internal (the user's LLM keys, added by nixontabd).
    beforeNetwork: () => vault.llmGrant().then(() => {}, (e) => { console.warn('no network grant for the guest:', e) }),
    onKernel: (kernel) => {
      serveSecrets(kernel, vault)
      if ((kernel as any).vsock) ssh.serve((kernel as any).vsock)
      hooks.onKernel?.(kernel)
    }
  })
  return { ...vm, ssh }
}

/** The guest's secrets (nix/secrets.nix): nixontab-secretd asks here, over vsock; only guestMayRead names (guestsecrets.ts). */
const SECRETS_PORT = 6420

/** What the guest may read now: the enabled modules' secrets with guest consumers (a few seconds' cache). */
function guestAllowlist(vault: Vault): () => Promise<string[]> {
  let cached: { at: number; patterns: Promise<string[]> } | null = null
  return () => {
    if (!cached || Date.now() - cached.at > 5_000) {
      const patterns = Promise.all([loadCatalog(), vault.modules()]).then(([cat, cfg]) =>
        guestPatterns(cat.manifests, (m) => !!(cfg[m.legacyId] as { enabled?: boolean } | undefined)?.enabled))
      patterns.catch(() => { cached = null })
      cached = { at: Date.now(), patterns }
    }
    return cached.patterns
  }
}

function serveSecrets(kernel: Kernel, vault: Vault) {
  const allowed = guestAllowlist(vault)
  const vsock = (kernel as any).vsock
  if (!vsock) return console.warn('no vsock: the guest gets no secrets')
  vsock.listen(SECRETS_PORT, async (conn: { readable: ReadableStream<Uint8Array>; writable: WritableStream<Uint8Array | string>; close(): void }) => {
    const w = conn.writable.getWriter()
    try {
      const r = conn.readable.getReader()
      let text = ''
      while (!text.includes('\n')) {
        const { value, done } = await r.read()
        if (done) break
        text += new TextDecoder().decode(value)
      }
      const { name, program } = JSON.parse(text)
      // The guest's own check can be skipped from inside the VM: the page's is the one that counts.
      if (!guestMayRead(String(name), await allowed())) throw new Error(`secret ${JSON.stringify(String(name).slice(0, 80))} is not for the guest`)
      const value = await vault.reveal(String(name), `guest ${String(program).slice(0, 160)}`)
      let bin = ''
      for (const b of value) bin += String.fromCharCode(b)
      await w.write(JSON.stringify({ value: btoa(bin) }) + '\n')
    } catch (e) {
      await w.write(JSON.stringify({ error: (e as Error)?.message ?? String(e) }) + '\n').catch(() => {})
    } finally {
      await w.close().catch(() => {})
    }
  })
}

