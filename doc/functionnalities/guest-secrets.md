# Guest secrets

**Status:** working
**Code:** `nix/secrets.nix`, `ui/src/vm.ts` (`serveSecrets`)

## Index
<!-- index -->
- L19: TL;DR
- L27: Technical documentation
- L52: Dependencies
- L57: Known problems
- L64: TODO
- L69: Tests
  - L71: Covered (ad-hoc Chromium)
  - L79: Not covered

<!-- /index -->

## TL;DR

Programs in the VM get secrets **when they use them**, never from disk:
`nixontab-secret get <name>`. A root daemon checks **which program asks**
against the secrets the configuration **declares** (`nixontab.secrets`, by
name or pattern, with the allowed packages), then asks the page over vsock;
the page reads the vault. git uses it as its credential helper.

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
- The page (`serveSecrets`, vsock 6420): `{name, program}` → `vault.reveal(name,
  "guest uid …: <exe>")` → `{value: base64}` or `{error}`. nixontabd's access
  log names the program.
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
- The process walk trusts `/proc` of the guest (root inside the VM could lie).
- `/run/secrets` files are restored by a resume (they are in the snapshot,
  which is encrypted).

## TODO

- Declarations from the modules (mail → himalaya, compta → doli).
- Show the access log in the Bureau: the secrets page, see [vault.md](vault.md#todo).

## Tests

### Covered (ad-hoc Chromium)

- `git credential fill` for `example.com` gets the token.
- The same secret from a bash launched by kwtty: refused (`/usr/bin/kwbox may
  not read …`).
- An undeclared secret: refused.
- The token is on no disk of the guest; the access log names git's binary.

### Not covered

- `file = true` secrets (none declared yet).
- A locked vault (mode "user") while the guest asks.
