# SSH agent

**Status:** working
**Code:** `ui/src/sshagent.ts`, `nix/secrets.nix` (socat relay), `ui/src/vm.ts` (`AS_USER`)

## Index
<!-- index -->
- L19: TL;DR
- L26: Technical documentation
- L41: Dependencies
- L45: Known problems
- L50: TODO
- L55: Tests
  - L57: Covered (ad-hoc Chromium)
  - L63: Not covered

<!-- /index -->

## TL;DR

The VM's `SSH_AUTH_SOCK` leads to an agent **in the page**: an Ed25519 key
made with WebCrypto, kept in the vault (`ssh/id_ed25519`, the same on every
device), imported as **non-extractable** each session. git and ssh sign
through it; the private key never enters the VM.

## Technical documentation

- Guest: `nixontab-ssh-agent` (User=user) runs `socat
  UNIX-LISTEN:/run/nixontab-ssh/agent.sock,fork,mode=0600 VSOCK-CONNECT:2:6421`;
  `SSH_AUTH_SOCK` is set system-wide (login shells) and passed by the page to
  its own exec.
- Page (`SshAgent.serve`, vsock 6421): the agent protocol
  (draft-miller-ssh-agent): `REQUEST_IDENTITIES` → one `ssh-ed25519` key;
  `SIGN_REQUEST` (for that key) → `crypto.subtle.sign('Ed25519')`; anything
  else → FAILURE. Locked vault: no identities.
- First use: `generateKey('Ed25519', extractable)`, PKCS#8 + raw public key
  stored in the vault, then imported non-extractable.
- The public key (authorized_keys format): `vm.ssh.publicKey()`, shown in
  the Bureau's Réglages › Moi page (*Clé SSH*).

## Dependencies

- **Vault**, **VM runtime** (vsock), **User interface** (shows the key).

## Known problems

- Any process of `user` can ask for signatures (not for the key).
- One key per user; no confirmation prompt per signature.

## TODO

- Ask before signing for unknown hosts (a confirmation per signature); several
  keys; RSA for old servers (Gaston's pushes, gaston-parity.md).

## Tests

### Covered (ad-hoc Chromium)

- `ssh-add -L` in the VM shows the page's key.
- `ssh-keygen -Y sign` through the agent, `-Y verify`: "Good signature".
- The PKCS#8 key is in no file of the guest.

### Not covered

- A real `git push` over SSH; agent forwarding.
