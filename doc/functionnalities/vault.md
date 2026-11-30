# Vault and secrets

**Status:** working
**Code:** `server/src/secrets.rs`, `server/src/api.rs`, `ui/src/vault.ts`, `ui/src/keyring.ts`, `shell/src/splash.rs` (Key section)

## Index
<!-- index -->
- L21: TL;DR
- L30: Technical documentation
  - L32: Server (nixontabd, `--state`, default `nixontab-state/`)
  - L50: Page
- L61: Dependencies
- L67: Known problems
- L75: TODO
- L80: Tests
  - L82: Covered
  - L91: Not covered

<!-- /index -->

## TL;DR

Each user has an **age key pair**; every secret (and the saved session) is
encrypted to their public key. By default the **server holds the private
key**, encrypted to the server's own age key (`server-key.txt`). Optionally
the **user holds it**: made in the browser, shown once, kept on the device
behind a **passkey** (PRF) or given again on each new device. Secrets never
go into the Nix configuration or the image.

## Technical documentation

### Server (nixontabd, `--state`, default `nixontab-state/`)

- `server-key.txt` (0600): the server's age identity, made on first start.
- `users/<id>/identity.age`: the user's identity encrypted to the server
  (mode "server" only); `secrets/<name>.age`; `access.log` (puts, reveals
  with the asking program, unwraps, mode changes; never values).
- API (bearer token): `GET /api/secrets` (names); `PUT /api/secrets/{name}`
  (a value, encrypted here; or `Content-Type: application/age`, encrypted by
  the page); `GET /api/secrets/{name}` (the age file); `DELETE`;
  `GET /api/reveal/{name}` (the value, mode "server", `X-Nixontab-For` logged);
  `POST /api/unwrap` (an age header's stanzas → the 16-byte file key, mode
  "server": payloads are decrypted in the page);
  `POST /api/key/export` (hand the key over → mode "user"),
  `/api/key/import` (give it back → "server"),
  `/api/key/rotate {recipient}` (move to a key the user made: every secret
  re-encrypted, the old key forgotten → "user").
- Names: `a-z 0-9 . _ -` segments separated by `/`, no `..`, ≤ 128.

### Page

- `Vault.open()`: the user (accounts.md). `encrypt/decrypt` (typage,
  streaming), with an identity that delegates the file key to `/api/unwrap`
  in mode "server". `put/reveal/list/remove`. `newKeyHeldByMe()` (a key made
  here with typage, then `/api/key/rotate`), `giveKeyToServer()`,
  `unlock(key)`, `keepOnDevice()`, `unlockWithPasskey()`, `state()`.
- `keyring.ts`: the held key encrypted with AES-GCM under a key derived
  (HKDF) from a passkey's PRF output; credential id and salt in localStorage.
- The boot menu's Key section drives the modes and the unlocking.

## Dependencies

- **Accounts** (the user), **Boot menu** (Key section), consumers:
  **Suspend and resume**, **Guest secrets**, **LLM endpoint**, **SSH agent**,
  **GitHub**, **Modules** (secret fields).

## Known problems

- Mode "server": the server can read every secret (by design); it decrypts
  in memory on demand.
- The server key file is the root of everything: no rotation, no HSM.
- The passkey must support PRF (most platform authenticators do in 2026;
  some security keys do not).

## TODO

- Server key rotation; secrets scoped for server sessions only.
- A secrets page in the Bureau (list, delete, see the access log).

## Tests

### Covered

- `cargo test`: the server key made once, 0600; secrets encrypted at rest
  and revealed; bad names refused; unwrap of a header's stanza; export,
  import (a wrong key refused), rotate.
- Chromium (ad-hoc): put/reveal through the API; key held by me (shown once,
  secrets still readable); passkey keep + unlock; paste on a "new device";
  wrong key refused; back to the server.

### Not covered

- A real (non-virtual) passkey.
- Concurrent writes of one secret.
