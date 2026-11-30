// The guest's SSH agent, in the page: the private key never enters the VM.
//
// The key is Ed25519, made here with WebCrypto on first use and kept in the
// user's vault (`ssh/id_ed25519`, age: the same key on every device); each
// session imports it as a non-extractable CryptoKey. The guest's
// SSH_AUTH_SOCK is relayed to us over vsock (nix/secrets.nix), and we speak
// the agent protocol: list the key, sign with it.
import type { Vault } from './vault'

const PORT = 6421
const SECRET = 'ssh/id_ed25519'
// draft-miller-ssh-agent
const FAILURE = 5, REQUEST_IDENTITIES = 11, IDENTITIES_ANSWER = 12, SIGN_REQUEST = 13, SIGN_RESPONSE = 14

const enc = new TextEncoder()
const u32 = (n: number) => new Uint8Array([n >>> 24, (n >>> 16) & 255, (n >>> 8) & 255, n & 255])
const concat = (...parts: Uint8Array[]) => {
  const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0))
  let o = 0
  for (const p of parts) { out.set(p, o); o += p.length }
  return out
}
const sshString = (b: Uint8Array | string) => { const v = typeof b === 'string' ? enc.encode(b) : b; return concat(u32(v.length), v) }
const b64 = (b: Uint8Array) => btoa(String.fromCharCode(...b))
const unb64 = (s: string) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0))

export class SshAgent {
  private signer: CryptoKey | null = null
  private blob: Uint8Array | null = null

  constructor(private vault: Vault) {}

  /** The key: from the vault, or made now and kept there. Null: the vault is locked. */
  async load(): Promise<boolean> {
    if (this.signer) return true
    if (!this.vault.unlocked) return false
    let stored: { pkcs8: string; pub: string } | null = null
    const names = new Set((await this.vault.list()).map((s) => s.name))
    if (names.has(SECRET)) {
      stored = JSON.parse(new TextDecoder().decode(await this.vault.reveal(SECRET, 'ssh agent')))
    } else {
      const pair = await crypto.subtle.generateKey({ name: 'Ed25519' }, true, ['sign', 'verify']) as CryptoKeyPair
      stored = {
        pkcs8: b64(new Uint8Array(await crypto.subtle.exportKey('pkcs8', pair.privateKey))),
        pub: b64(new Uint8Array(await crypto.subtle.exportKey('raw', pair.publicKey)))
      }
      await this.vault.put(SECRET, JSON.stringify(stored))
    }
    this.signer = await crypto.subtle.importKey('pkcs8', unb64(stored!.pkcs8) as BufferSource, { name: 'Ed25519' }, false, ['sign'])
    this.blob = concat(sshString('ssh-ed25519'), sshString(unb64(stored!.pub)))
    return true
  }

  /** The public key, as in authorized_keys. */
  async publicKey(): Promise<string | null> {
    return await this.load() ? `ssh-ed25519 ${b64(this.blob!)} nixontab` : null
  }

  private async answer(msg: Uint8Array): Promise<Uint8Array> {
    const type = msg[0]
    if (type === REQUEST_IDENTITIES) {
      if (!await this.load()) return concat(new Uint8Array([IDENTITIES_ANSWER]), u32(0))
      return concat(new Uint8Array([IDENTITIES_ANSWER]), u32(1), sshString(this.blob!), sshString('nixontab'))
    }
    if (type === SIGN_REQUEST && await this.load()) {
      const view = new DataView(msg.buffer, msg.byteOffset, msg.byteLength)
      const keyLen = view.getUint32(1)
      const key = msg.subarray(5, 5 + keyLen)
      const dataLen = view.getUint32(5 + keyLen)
      const data = msg.subarray(9 + keyLen, 9 + keyLen + dataLen)
      if (key.length !== this.blob!.length || key.some((b, i) => b !== this.blob![i])) return new Uint8Array([FAILURE])
      const sig = new Uint8Array(await crypto.subtle.sign({ name: 'Ed25519' }, this.signer!, data as BufferSource))
      return concat(new Uint8Array([SIGN_RESPONSE]), sshString(concat(sshString('ssh-ed25519'), sshString(sig))))
    }
    return new Uint8Array([FAILURE])
  }

  /** Answer the guest's agent connections (one per ssh/git process). */
  serve(vsock: { listen(port: number, cb: (c: any) => void): unknown }) {
    vsock.listen(PORT, async (conn: { readable: ReadableStream<Uint8Array>; writable: WritableStream<Uint8Array> }) => {
      const r = conn.readable.getReader()
      const w = conn.writable.getWriter()
      let buf = new Uint8Array(0)
      try {
        for (;;) {
          while (buf.length >= 4) {
            const len = new DataView(buf.buffer, buf.byteOffset).getUint32(0)
            if (len > 256 * 1024) throw new Error('ssh agent: message too long')
            if (buf.length < 4 + len) break
            const reply = await this.answer(buf.slice(4, 4 + len))
            buf = buf.slice(4 + len)
            await w.write(concat(u32(reply.length), reply))
          }
          const { value, done } = await r.read()
          if (done) break
          buf = concat(buf, value)
        }
      } catch (e) {
        console.warn('ssh agent:', e)
      } finally {
        await w.close().catch(() => {})
      }
    })
  }
}
