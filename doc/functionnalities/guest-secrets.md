# Guest secrets

**Status:** working
**Code:** `nix/secrets.nix`, `ui/src/vm.ts` (`serveSecrets`)

## Index
<!-- index -->
- L20: TL;DR
- L30: Technical documentation
- L69: Dependencies
- L74: Known problems
- L85: TODO
- L90: Tests
  - L92: Covered
  - L106: Covered (ad-hoc Chromium)
  - L114: Not covered

<!-- /index -->

## TL;DR

Programs in the VM get secrets **when they use them**, never from disk:
`nixontab-secret get <name>`. A root daemon checks **which program asks**
against the secrets the configuration **declares** (`nixontab.secrets`, by
name or pattern, with the allowed packages), then asks the page over vsock;
the page reads the vault, **only for names on its own allowlist** (the
daemon's check can be skipped from inside the VM). git uses it as its
credential helper.

## Technical documentation

```
program ──unix socket── nixontab-secretd ──vsock 2:6420── page (vault) ── nixontabd
```

- `nixontab.secrets."<name or fnmatch pattern>" = { programs = [ pkgs.x ];
  file = false; description = …; }`. `programs = []`: any program. Undeclared
  names are refused.
- `nixontab-secretd` (root, `/run/nixontab/secret.sock` 0666): `SO_PEERCRED`
  gives the client's pid; it walks up the parents, skipping shells (bash, sh,
  dash, zsh, fish, env, nu) and our own tools (`nixontab-secret`,
  `git-credential-nixontab`, compared after resolving symlinks), to find the
  program that asks; its exe must be under one of the declared packages'
  store paths.
- The page (`serveSecrets`, vsock 6420): `{name, program}` → `guestMayRead(name)`
  (`ui/src/guestsecrets.ts`) → `vault.reveal(name, "guest uid …: <exe>")` →
  `{value: base64}` or `{error}`. nixontabd's access log names the program.
- **The page's allowlist is the boundary**, not the daemon: any process of
  the VM can open vsock 6420 itself (no privilege needed; the SSH relay does
  it as `user`), and `user` has sudo. **From the modules** (A7,
  module-marketplace.md): the allowlist is `git/*` (git's credential helper,
  not a module yet) plus, for each **enabled** module, its manifest's secret
  params that have guest `consumers` (`mail/{id}` → `mail/*`), recomputed
  every few seconds from the catalogue and the user's configuration.
  `NEVER_IN_GUEST` refuses `llm/*` (llm.internal adds the key on the server)
  and `ssh/*` (the page is the SSH agent) whatever a manifest says. Malformed
  names (`..`, empty parts) are refused.
- **The image's declarations come from the same manifests**: `nix/secrets.nix`
  reads `ui/public/modules/` and declares each pattern with its consumers as
  packages (a consumer is a nixpkgs attribute name: `himalaya`, `lftp`);
  today `git/*` (git), `mail/*` (himalaya), `ftp/*` (lftp).
- `nixontab-secret get NAME`: the value on stdout, exit 1 with the reason.
- `git-credential-nixontab` (`credential.helper = nixontab`): `git/<host>`;
  a bare token becomes `username=x-access-token`, or the secret holds
  `username=…\npassword=…`. Declared: `"git/*" = { programs = [ git ]; }`.
- `file = true`: written at boot to `/run/secrets/<name>` (tmpfs, 0400,
  `user`) by `nixontab-secret-files`.

## Dependencies

- **Vault**, **VM runtime** (vsock), **Modules** (they are meant to declare
  their secrets and programs).

## Known problems

- A program allowed for a secret can do anything with it once it has it.
- The process walk trusts `/proc` of the guest (root inside the VM could lie);
  it only narrows which program gets a guest secret, the page's allowlist
  decides which secrets can reach the VM at all.
- Fixed 2026-12-01: before the page's allowlist, a process could ask the page
  directly over vsock for any vault name (`llm/anthropic`, `ssh/id_ed25519`).
- `/run/secrets` files are restored by a resume (they are in the snapshot,
  which is encrypted).

## TODO

- `git/*` from the `gitforge` provider's manifest once it exists.
- Show the access log in the Bureau: the secrets page, see [vault.md](vault.md#todo).

## Tests

### Covered

- `tests/guest-secrets.mjs` (`node --experimental-strip-types`, `--nix` to
  also eval the image): the allowlist from the manifests (every module on:
  `git/*`, `mail/*`, `ftp/*`); a disabled module's secrets refused; `llm/*`,
  `ssh/*` refused even if a manifest gives them consumers; undeclared and
  malformed names refused; the image's `nixontab.secrets` has the same
  patterns.

- `tests/vm-features.mjs` (Chromium, the VM): a guest process asking vsock
  6420 directly (bypassing secretd) for `llm/anthropic`, `ssh/id_ed25519` and
  a disabled module's `mail/perso` is refused by the page; `git/github.com`
  passes the allowlist (then: no such secret).

### Covered (ad-hoc Chromium)

- `git credential fill` for `example.com` gets the token.
- The same secret from a bash launched by kwtty: refused (`/usr/bin/kwbox may
  not read …`).
- An undeclared secret: refused.
- The token is on no disk of the guest; the access log names git's binary.

### Not covered

- `file = true` secrets (none declared yet).
- A locked vault (mode "user") while the guest asks.
