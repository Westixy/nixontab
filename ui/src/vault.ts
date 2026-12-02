// The user's secrets, in age (server side: server/src/secrets.rs).
//
// Until there are accounts, the user is anonymous and bound to this browser:
// nixontabd gives a bearer token on the first visit (kept in localStorage).
// Every secret, and the saved session, is encrypted to the user's age public
// key. Who holds the private key:
//   - "server" (default): nixontabd, encrypted to its own key. The page asks
//     for single secrets (reveal), or for the file key of an age file's
//     header (unwrap): payloads are decrypted here, never sent.
//   - "user": the user; the page needs it in memory (given, or kept on the
//     device behind a passkey) and decrypts itself.
import * as age from 'age-encryption'
import * as keyring from './keyring'

const TOKEN_KEY = 'nixontab.token'

export interface Account {
  id: string
  recipient: string
  mode: 'server' | 'user'
  /** Null: anonymous, bound to this browser. */
  username: string | null
  /** An admin (they can act as other users). */
  admin?: boolean
  /** Set while an admin acts as this user: the admin's name. */
  impersonatedBy?: string | null
}

const ADMIN_TOKEN_KEY = "nixontab.admin.token"

export class VaultLocked extends Error {
  constructor() { super('the key is held by the user: unlock the vault first') }
}

const b64 = (bytes: Uint8Array) => btoa(String.fromCharCode(...bytes)).replace(/=+$/, '')
const unb64 = (s: string) => Uint8Array.from(atob(s.padEnd(Math.ceil(s.length / 4) * 4, '=')), (c) => c.charCodeAt(0))

export class Vault {
  /** The user's own key, in memory, when they hold it and unlocked it. */
  private held: string | null = null

  private constructor(private token: string, public account: Account) {}

  /** The user of this browser (made on the first visit). */
  static async open(): Promise<Vault> {
    let token: string | null = null
    try { token = localStorage.getItem(TOKEN_KEY) } catch {}
    const r = await fetch('api/session', { method: 'POST', headers: token ? { Authorization: `Bearer ${token}` } : {} })
    if (!r.ok) throw new Error(`api/session: ${r.status}`)
    const a = await r.json()
    if (a.token) {
      token = a.token as string
      try { localStorage.setItem(TOKEN_KEY, token) } catch {}
    }
    return new Vault(token!, { id: a.id, recipient: a.recipient, mode: a.mode, username: a.username ?? null, admin: !!a.admin, impersonatedBy: a.impersonatedBy ?? null })
  }

  private async api(path: string, init: RequestInit = {}, what?: string): Promise<Response> {
    const headers = new Headers(init.headers)
    headers.set('Authorization', `Bearer ${this.token}`)
    if (what) headers.set('X-Nixontab-For', what)
    const r = await fetch(`api/${path}`, { ...init, headers, cache: 'no-store' })
    if (!r.ok) {
      const msg = await r.json().then((j) => j.error).catch(() => r.statusText)
      console.warn(`api/${path}: ${msg}`)
      throw new Error(msg) // shown to the user (translated by the interface when known)
    }
    return r
  }

  /** Can decrypt now (the server holds the key, or the user unlocked it). */
  get unlocked(): boolean { return this.account.mode === 'server' || this.held != null }

  /** The user's key (mode "user"): checked against the account's public key. */
  async unlock(key: string): Promise<void> {
    const recipient = await age.identityToRecipient(key.trim()).catch(() => {
      throw new Error('not an age key (it starts with AGE-SECRET-KEY-1)')
    })
    if (recipient !== this.account.recipient) throw new Error('this is not this account\'s key')
    this.held = key.trim()
  }

  /** What decrypts this user's age files here. */
  private identity(what: string): age.Identity | string {
    if (this.account.mode === 'user') {
      if (!this.held) throw new VaultLocked()
      return this.held
    }
    // The server unwraps the file key from the header's stanzas; the payload stays here.
    return {
      unwrapFileKey: async (stanzas: age.Stanza[]) => {
        const ours = stanzas.filter((s) => s.args[0] === 'X25519')
        if (ours.length === 0) return null
        const r = await this.api('unwrap', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ what, stanzas: ours.map((s) => ({ type: s.args[0], args: s.args.slice(1), body: b64(s.body) })) })
        }).catch((e) => { if (/no stanza/.test(e.message)) return null; throw e })
        return r ? unb64((await r.json()).fileKey) : null
      }
    }
  }

  /** Encrypt to the user's key (anyone can: no key needed). */
  encrypt(data: ReadableStream<Uint8Array>): Promise<ReadableStream<Uint8Array>> {
    const e = new age.Encrypter()
    e.addRecipient(this.account.recipient)
    return e.encrypt(data)
  }

  async decrypt(data: ReadableStream<Uint8Array>, what: string): Promise<ReadableStream<Uint8Array>> {
    const d = new age.Decrypter()
    d.addIdentity(this.identity(what) as any)
    return d.decrypt(data)
  }

  // --- secrets ---------------------------------------------------------------

  async list(): Promise<{ name: string; updated: number; bytes: number }[]> {
    return (await this.api('secrets')).json()
  }

  /** Store a value: the server encrypts it (mode "server"), or we do (mode "user"). */
  async put(name: string, value: string | Uint8Array): Promise<void> {
    const bytes = typeof value === 'string' ? new TextEncoder().encode(value) : value
    if (this.account.mode === 'server') {
      await this.api(`secrets/${name}`, { method: 'PUT', body: bytes as BodyInit })
    } else {
      const e = new age.Encrypter()
      e.addRecipient(this.account.recipient)
      await this.api(`secrets/${name}`, { method: 'PUT', headers: { 'Content-Type': 'application/age' }, body: await e.encrypt(bytes) as BodyInit })
    }
  }

  /** A secret's value; `who` goes to the access log (e.g. the guest program asking). */
  async reveal(name: string, who = 'page'): Promise<Uint8Array> {
    if (this.account.mode === 'server') {
      return new Uint8Array(await (await this.api(`reveal/${name}`, {}, who)).arrayBuffer())
    }
    const ct = new Uint8Array(await (await this.api(`secrets/${name}`)).arrayBuffer())
    const d = new age.Decrypter()
    d.addIdentity(this.identity(name) as string)
    return d.decrypt(ct)
  }

  async remove(name: string): Promise<void> {
    await this.api(`secrets/${name}`, { method: 'DELETE' })
  }

  /**
   * A grant for this session's WISP connection: the guest's llm.internal,
   * with the user's LLM keys added by the server. Key held by the user: we
   * decrypt the keys here and the grant keeps them (server memory only).
   */
  /** A web server in the VM on its own origin (server/src/proxy.rs): its URL, and the page's ticket. */
  async proxyOpen(port: number): Promise<{ url: string; ticket: string }> {
    const r = await this.api('proxy', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ port }) })
    return r.json()
  }

  async llmGrant(): Promise<string> {
    const keys: Record<string, string> = {}
    if (this.account.mode === 'user' && this.held) {
      const names = new Set((await this.list()).map((s) => s.name))
      for (const p of ['anthropic', 'openai']) {
        if (names.has(`llm/${p}`)) keys[p] = new TextDecoder().decode(await this.reveal(`llm/${p}`)).trim()
      }
    }
    const r = await this.api('llm/grant', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ keys }) })
    return (await r.json()).grant
  }

  /**
   * Connect GitHub (device flow): `show` gets the code to type at the URL;
   * resolves once the token is in the vault (git/github.com).
   */
  async connectGitHub(show: (code: string, url: string) => void, signal?: AbortSignal): Promise<void> {
    const start = await (await this.api('github/device', { method: 'POST' })).json()
    show(start.userCode, start.verificationUri)
    let interval = (start.interval ?? 5) * 1000
    for (;;) {
      await new Promise((r) => setTimeout(r, interval))
      if (signal?.aborted) throw new Error('cancelled')
      const p = await (await this.api('github/poll', {
        method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ flow: start.flow })
      })).json()
      if (p.status === 'connected') return
      if (p.status === 'error') throw new Error(p.error)
      interval = Math.min(interval + 1000, 15_000)
    }
  }

  // --- account and modules ------------------------------------------------------

  /** Name this browser's user (username + password): they can sign in elsewhere. */
  async register(username: string, password: string): Promise<void> {
    const a = await (await this.api('account/register', {
      method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ username, password })
    })).json()
    this.account = { ...this.account, username: a.username }
  }

  /** Sign in as another (named) user: their token replaces this browser's (reload to use it). */
  async login(username: string, password: string): Promise<void> {
    const r = await fetch('api/account/login', {
      method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ username, password })
    })
    const a = await r.json()
    if (!r.ok) throw new Error(a.error ?? 'sign-in failed')
    localStorage.setItem(TOKEN_KEY, a.token)
  }

  /** A new password (the current one checked): the other browsers are signed out, this one stays. */
  async changePassword(current: string, next: string): Promise<void> {
    const r = await fetch('api/account/password', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${this.token}` },
      body: JSON.stringify({ current, new: next })
    })
    if (!r.ok) throw new Error((await r.json().catch(() => ({}))).error ?? `api/account/password: ${r.status}`)
  }

  /** Forget this browser's sign-in (reload: a new guest). */
  async logout(): Promise<void> {
    await this.api('account/logout', { method: 'POST' })
    localStorage.removeItem(TOKEN_KEY)
  }

  // --- admin -------------------------------------------------------------------

  async adminUsers(): Promise<unknown[]> {
    return (await this.api("admin/users")).json()
  }

  /** Let a user's machine reach the Internet, or not (admins; logged on both sides). */
  async setNetwork(id: string, allowed: boolean): Promise<void> {
    await this.api("admin/network", {
      method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ id, allowed })
    })
  }

  /** Act as a user (a 1 h token; logged on both sides). Reload to use it. */
  async impersonate(id: string): Promise<void> {
    const a = await (await this.api("admin/impersonate", {
      method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ id })
    })).json()
    localStorage.setItem(ADMIN_TOKEN_KEY, this.token)
    localStorage.setItem(TOKEN_KEY, a.token)
  }

  /** Back to the admin's own account (reload to use it). */
  stopImpersonating(): void {
    const admin = localStorage.getItem(ADMIN_TOKEN_KEY)
    if (admin) localStorage.setItem(TOKEN_KEY, admin)
    localStorage.removeItem(ADMIN_TOKEN_KEY)
  }

  async modules(): Promise<Record<string, unknown>> {
    const m = await (await this.api('modules')).json()
    // The assistant's engine "claude" (the page's agent, retired from Baloo's window): IronClaw
    // now, so that saving the configuration again passes the server's check (baloo.ts).
    const a = m?.assistant
    if (a?.values && a.values.engine != null && !['ironclaw', 'claude-code'].includes(a.values.engine)) a.values.engine = 'ironclaw'
    return m
  }

  /** Personality and user-scope directives (no secrets). */
  /** The user's settings (ui/src/settings.ts, server/src/settings.rs). */
  async getSettings(): Promise<Record<string, unknown>> {
    return (await this.api('settings')).json()
  }

  async putSettings(settings: unknown): Promise<void> {
    await this.api('settings', { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(settings) })
  }

  async profile(): Promise<{ personality?: string; directives?: { id: string; text: string }[] }> {
    return (await this.api("profile")).json()
  }

  async saveProfile(profile: unknown): Promise<void> {
    await this.api("profile", { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify(profile) })
  }

  async saveModules(config: unknown): Promise<void> {
    await this.api('modules', { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(config) })
  }

  // --- who holds the key --------------------------------------------------------

  /**
   * Move to a key the user holds, made here (it never goes to the server):
   * the server encrypts every secret again to it and forgets the old key.
   * Returns the new key, to show to the user once (and keep, if they want).
   */
  async newKeyHeldByMe(): Promise<string> {
    if (this.account.mode !== 'server') throw new Error('the key is already held by the user')
    const key = await age.generateX25519Identity()
    const recipient = await age.identityToRecipient(key)
    const a = await (await this.api('key/rotate', {
      method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ recipient })
    })).json()
    this.account = { ...this.account, recipient: a.recipient, mode: a.mode }
    this.held = key
    return key
  }

  /** Give the (unlocked) key back to the server, which keeps it encrypted to its own key. */
  async giveKeyToServer(): Promise<void> {
    if (!this.held) throw new VaultLocked()
    const a = await (await this.api('key/import', { method: 'POST', body: this.held })).json()
    this.account = { ...this.account, recipient: a.recipient, mode: a.mode }
    keyring.forget()
  }

  /** Keep the (unlocked) key on this device, behind a passkey; or stop. */
  async keepOnDevice(on: boolean): Promise<void> {
    if (!on) return keyring.forget()
    if (!this.held) throw new VaultLocked()
    await keyring.keep(this.held, this.account.recipient)
  }

  async unlockWithPasskey(): Promise<void> {
    await this.unlock(await keyring.unlockKept())
  }

  /** What the boot menu shows of the key. */
  state(): { mode: 'server' | 'user'; locked: boolean; kept: boolean; passkeys: boolean } {
    return {
      mode: this.account.mode,
      locked: !this.unlocked,
      kept: this.account.mode === 'user' && keyring.keptFor(this.account.recipient),
      passkeys: keyring.passkeysAvailable()
    }
  }
}
