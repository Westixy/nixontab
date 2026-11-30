// "Keep my key on this device": the user's age key (mode "user"), encrypted
// with a key that only a passkey of this device can give back (WebAuthn's
// PRF extension: the authenticator derives a secret from our salt). Stored
// in localStorage: without the passkey, it is useless.

const STORE = 'nixontab.keyring'
const INFO = new TextEncoder().encode('nixontab: the user\'s age key')

interface Kept {
  recipient: string
  credentialId: string
  salt: string
  iv: string
  wrapped: string
}

const b64u = (b: ArrayBuffer | Uint8Array) =>
  btoa(String.fromCharCode(...new Uint8Array(b instanceof Uint8Array ? b : new Uint8Array(b)))).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '')
const unb64u = (s: string) => Uint8Array.from(atob(s.replace(/-/g, '+').replace(/_/g, '/').padEnd(Math.ceil(s.length / 4) * 4, '=')), (c) => c.charCodeAt(0))

function read(): Kept | null {
  try { return JSON.parse(localStorage.getItem(STORE) ?? 'null') } catch { return null }
}

/** A key kept on this device for this public key. */
export function keptFor(recipient: string): boolean {
  return read()?.recipient === recipient
}

/** Passkeys can do it here (WebAuthn in a secure context; PRF is only known when tried). */
export function passkeysAvailable(): boolean {
  return typeof PublicKeyCredential !== 'undefined' && isSecureContext
}

async function aesKey(prf: ArrayBuffer): Promise<CryptoKey> {
  const base = await crypto.subtle.importKey('raw', prf, 'HKDF', false, ['deriveKey'])
  return crypto.subtle.deriveKey({ name: 'HKDF', hash: 'SHA-256', salt: new Uint8Array(32), info: INFO }, base,
    { name: 'AES-GCM', length: 256 }, false, ['encrypt', 'decrypt'])
}

/** The PRF output of a passkey of this device for `salt` (one user verification). */
async function prf(credentialId: Uint8Array, salt: Uint8Array): Promise<ArrayBuffer> {
  const cred = await navigator.credentials.get({
    publicKey: {
      challenge: crypto.getRandomValues(new Uint8Array(32)),
      allowCredentials: [{ type: 'public-key', id: credentialId as BufferSource }],
      userVerification: 'required',
      extensions: { prf: { eval: { first: salt as BufferSource } } } as AuthenticationExtensionsClientInputs
    }
  }) as PublicKeyCredential | null
  const out = (cred?.getClientExtensionResults() as any)?.prf?.results?.first as ArrayBuffer | undefined
  if (!out) throw new Error('this passkey cannot keep a key (no PRF support)')
  return out
}

/** Make a passkey on this device and keep `key` (an AGE-SECRET-KEY-1…) behind it. */
export async function keep(key: string, recipient: string): Promise<void> {
  const salt = crypto.getRandomValues(new Uint8Array(32))
  const cred = await navigator.credentials.create({
    publicKey: {
      challenge: crypto.getRandomValues(new Uint8Array(32)),
      rp: { name: 'nixontab' },
      user: { id: crypto.getRandomValues(new Uint8Array(16)), name: 'nixontab', displayName: 'nixontab: my age key' },
      pubKeyCredParams: [{ type: 'public-key', alg: -7 }, { type: 'public-key', alg: -257 }],
      authenticatorSelection: { residentKey: 'preferred', userVerification: 'required' },
      extensions: { prf: { eval: { first: salt } } } as AuthenticationExtensionsClientInputs
    }
  }) as PublicKeyCredential | null
  if (!cred) throw new Error('no passkey made')
  const id = new Uint8Array(cred.rawId)
  // Some authenticators give the PRF output at creation, others only on use.
  let secret = (cred.getClientExtensionResults() as any)?.prf?.results?.first as ArrayBuffer | undefined
  if (!secret) secret = await prf(id, salt)
  const iv = crypto.getRandomValues(new Uint8Array(12))
  const wrapped = await crypto.subtle.encrypt({ name: 'AES-GCM', iv }, await aesKey(secret), new TextEncoder().encode(key))
  const kept: Kept = { recipient, credentialId: b64u(id), salt: b64u(salt), iv: b64u(iv), wrapped: b64u(wrapped) }
  localStorage.setItem(STORE, JSON.stringify(kept))
}

/** The kept key, given back by the passkey (one user verification). */
export async function unlockKept(): Promise<string> {
  const k = read()
  if (!k) throw new Error('no key kept on this device')
  const secret = await prf(unb64u(k.credentialId), unb64u(k.salt))
  const plain = await crypto.subtle.decrypt({ name: 'AES-GCM', iv: unb64u(k.iv) as BufferSource }, await aesKey(secret), unb64u(k.wrapped) as BufferSource)
  return new TextDecoder().decode(plain)
}

/** Stop keeping the key here (the passkey itself stays in the authenticator). */
export function forget(): void {
  try { localStorage.removeItem(STORE) } catch {}
}
