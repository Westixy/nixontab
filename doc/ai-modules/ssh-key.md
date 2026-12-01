# SSH key

**Status:** working
**Type:** `ssh-identity`
**Scope:** user
**Code:** `ui/src/sshagent.ts`, `nix/secrets.nix` (socat relay)

## Index
<!-- index -->
- L22: TL;DR
- L29: Parameters
- L35: Technical documentation
- L40: Dependencies
- L45: Known problems
- L49: TODO
- L54: Tests
  - L56: Covered
  - L61: Not covered

<!-- /index -->

## TL;DR

The user's SSH key: Ed25519, made in the page on first use, kept in the vault
(`ssh/id_ed25519`), used by the VM's `ssh`/`git` through an agent in the page.
The private key never enters the VM. Its public key is in the Bureau's
Réglages › Moi page (*Clé SSH*), to add at a host or a forge.

## Parameters

| Parameter | Kind | Required | Description |
|---|---|---|---|
| `key` | module<`secret`> (`ssh/id_ed25519`) | made automatically | PKCS#8 + public key |

## Technical documentation

See doc/functionnalities/ssh-agent.md (agent protocol over vsock 6421,
WebCrypto Ed25519, non-extractable per session).

## Dependencies

- Functionalities: **SSH agent**, **Vault**.
- Modules: `secret`.

## Known problems

- One key per user; any process of `user` can request signatures.

## TODO

- Several keys, a confirmation per signature for unknown hosts: see
  [ssh-agent.md](../functionnalities/ssh-agent.md#todo).

## Tests

### Covered

- Chromium: `ssh-add -L` shows the key; `ssh-keygen -Y sign/verify` through
  the agent; the private key on no guest disk.

### Not covered

- A real `git push` over SSH.
