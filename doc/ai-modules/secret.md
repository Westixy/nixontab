# Secret

**Status:** working
**Type:** `secret`
**Scope:** user (session: a value given for one session only, planned)
**Code:** `server/src/secrets.rs`, `ui/src/vault.ts`, `nix/secrets.nix`

## Index
<!-- index -->
- L22: TL;DR
- L29: Parameters
- L38: Technical documentation
- L47: Dependencies
- L51: Known problems
- L55: TODO
- L60: Tests
  - L62: Covered
  - L68: Not covered

<!-- /index -->

## TL;DR

The building block of the other modules: one value (a password, a token, a
key) kept in the user's vault, encrypted to their age key, and delivered in
the VM only to the programs declared for it, when they ask. A module that
needs a password has a parameter of type `secret`.

## Parameters

| Parameter | Kind | Required | Description |
|---|---|---|---|
| `name` | value | yes | Where it lives in the vault: `mail/perso`, `llm/anthropic`… (`a-z 0-9 . _ -`, `/`) |
| `value` | secret | yes | The value; never shown again, replaced or deleted only |
| `programs` | value (packages) | no | The guest programs that may read it (empty: any); set by the module that uses it |
| `file` | value (bool) | no | Also written to `/run/secrets/<name>` (tmpfs) at boot |

## Technical documentation

- Stored: `users/<id>/secrets/<name>.age` (nixontabd), encrypted to the
  user's recipient; who holds the key: doc/functionnalities/vault.md.
- In the VM: `nixontab-secret get <name>` through `nixontab-secretd`, which
  checks the asking program against `nixontab.secrets` (doc/functionnalities/guest-secrets.md).
- The page: `vault.put/reveal/list/remove`; the Bureau's secret fields
  ("Garder") write here.

## Dependencies

- Functionalities: **Vault**, **Guest secrets**, **Accounts**.

## Known problems

- No per-secret history or expiry; no "session" scope yet.

## TODO

- Session-scoped secrets (given for one session, never stored).
- Orga-scoped secrets (shared, encrypted to several recipients).

## Tests

### Covered

- `cargo test`: encrypted at rest, revealed, bad names refused; modes.
- Chromium: a secret field in the Bureau stores and shows "saved"; git's
  helper gets a declared secret, bash does not.

### Not covered

- `file = true` secrets; deleting a secret from the Bureau (no UI yet).
