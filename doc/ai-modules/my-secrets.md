# My secrets

**Status:** working
**Type:** `secret` (manifest `mowgli/secrets`, `kind: provider`, `runs: page`)
**Scope:** user
**Code:** `ui/public/modules/mowgli/secrets/module.json`, `ui/src/customsecrets.ts`, `ui/src/desk.ts` (`refreshSession` → `applyCustomSecrets`), `server/src/catalog.rs` (`is_file_path`, the `file-path` type), `core/nix/guest.nix` (`environment.extraInit` sources the variables)

## Index
<!-- index -->
- L22: TL;DR
- L31: Parameters
- L44: Technical documentation
- L68: Dependencies
- L73: Known problems
- L81: TODO
- L85: Tests
  - L87: Covered
  - L97: Not covered

<!-- /index -->

## TL;DR

"My secrets" / « Mes secrets » (Réglages › Connexions › Services): the
user's **own** secrets, put **into** the machine because they asked: each one
a **file** (a path, octal permissions, owned by `user`) or an **environment
variable** of every login shell, its value kept in the vault as
`custom/<id>`. Unlike the modules' secrets (read on demand by declared
programs: secret.md, guest-secrets.md), these are meant to be in the VM.

## Parameters

One instance per secret (`instances.idParam: id`, shown by `target`):

| Parameter | Kind | Required | Description |
|---|---|---|---|
| `id` | value (`slug`, `^[a-z0-9-]{1,32}$`) | yes | short name; the vault name is `custom/<id>` |
| `as` | value (`select`: `file` / `env`) | no (default `file`) | how it is put in the machine |
| `target` | value (`file-path`) | when `as = file` | absolute path; not under /nix, /proc, /sys, /dev; no `.` / `..` |
| `mode` | value (`text`, `^0?[0-7]{3}$`) | no (default `600`), when `as = file` | octal permissions |
| `variable` | value (`text`, `^[A-Za-z_][A-Za-z0-9_]{0,63}$`) | when `as = env` | the variable's name |
| `value` | secret (`custom/{id}`, no guest consumers) | yes | the value, in the vault |

## Technical documentation

- Applied at each session start (boot, resume) and after each save in the
  Bureau: `refreshSession` (desk.ts) calls `applyCustomSecrets(vm, vault,
  modules)` (customsecrets.ts).
- `customSecrets(config)` keeps only well-formed entries (the same rules as
  the server's checks); a malformed one is skipped, never written.
- A locked vault (key held by the user, not unlocked) writes nothing; an
  entry whose `custom/<id>` is missing is skipped (logged to the console).
- A file: written as root through stdin (never on a command line), to a
  temporary file then renamed; its directory made (`user`, 0700) if missing;
  `chown user:users`, `chmod <mode>`. Under `/home` it stays on the disk;
  under `/run` or `/tmp` it is gone at the next start.
- The variables: `/run/nixontab/user-env` (tmpfs, `user`'s, 0600), `export
  NAME='value'` lines (single-quoted: quotes, newlines, `$`, backticks stay
  literal), sourced by every login shell (`environment.extraInit`).
- Removed entries: the files written last time are listed in
  `/run/nixontab/custom-files` (root's); those no longer configured are
  deleted.
- The page's allowlist for the guest never serves `custom/*` to
  `nixontab-secret` (no consumers): they reach the VM only this way.
- The details: [guest-secrets.md](../functionnalities/guest-secrets.md)
  ("My secrets: files and environment variables").

## Dependencies

- Functionalities: **Vault**, **Guest secrets**, **User interface**
  (Connexions), **Modules** (the `file-path` type), **VM runtime** (exec as root).

## Known problems

- The values are in the machine in clear (that is the point): any process
  running as `user` reads them, and a suspended session's memory holds them
  (encrypted at rest, suspend-resume.md).
- A file under `/home` survives removal of the vault entry until the next
  session refresh deletes it.

## TODO

- Session-scoped values (given for one session, not stored), as secret.md.

## Tests

### Covered

- `tests/custom-secrets.mjs` (Node, no VM): which entries are written, the
  file-path rule, the variables' file read back by a real shell.
- `tests/custom-secrets-vm.mjs` (Chromium, the VM, the real nixontabd): a
  file with its permissions and owner, another under the home (its directory
  made), a variable seen by a login shell; an entry removed: its file deleted
  at the next refresh.
- `cargo test` (`checks_configurations`): bad `file-path` targets refused.

### Not covered

- A locked vault (key held by the user) at session start; a resume (only a
  boot and a refresh are tested).
