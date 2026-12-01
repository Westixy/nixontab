# Mail account (himalaya)

**Status:** working (tested against a local IMAP/SMTP server)
**Type:** `mail-account`
**Scope:** user
**Code:** `ui/public/modules/mowgli/himalaya/module.json` (legacy id `mail`), `shell/src/desk.rs` (`view_courrier`: the Courrier space), `ui/src/desk.ts` (`mailList`, `mailRead`), `ui/src/sessionconfig.ts` (`homeFiles`: himalaya's config), `nix/secrets.nix` (himalaya, `"mail/*"`)

## Index
<!-- index -->
- L22: TL;DR
- L28: Parameters
- L41: Technical documentation
- L52: Dependencies
- L57: Known problems
- L62: TODO
- L68: Tests
  - L70: Covered
  - L77: Not covered

<!-- /index -->

## TL;DR

A mailbox the user and Baloo can read, draft in and (after the user's yes)
send from, through **himalaya**, a real CLI mail client (IMAP/SMTP,
multi-account, JSON output). Several accounts: one module instance each.

## Parameters

| Parameter | Kind | Required | Description |
|---|---|---|---|
| `id` | value | yes | Short name (`perso`): the himalaya account and the secret's name |
| `address` | value | yes | The address |
| `imap` | value | no | `host:port` (993) |
| `smtp` | value | no | `host:port` (587; port 25 is blocked) |
| `login` | value | no | Often the address |
| `sendTo` | value | no | Send only to these addresses (comma separated); empty: anyone, after the user's yes |
| `security` | value: `auto` \| `none` | no | auto: TLS on 993/465, STARTTLS otherwise; none: a local test server only |
| `password` | module<`secret`> (`mail/<id>`) | yes | An app password, read by himalaya only |

## Technical documentation

- NixOS: `himalaya` installed; `nixontab.secrets."mail/*" = { programs = [ himalaya ]; }`.
- The page writes `~/.config/himalaya/config.toml` from the instances at each
  session refresh (`homeFiles`): IMAP and SMTP backends, `auth.cmd =
  "nixontab-secret get mail/<id>"` (the password is never in a file),
  `save-copy = false`.
- The agents' index says how to use it (`envelope list`, `message read`,
  `message send`, ask first, the `sendTo` allowlist).
- Baloo reads directly; sending only after the user confirms (prompt).

## Dependencies

- Functionalities: **Guest secrets**, **Network (WISP)** (IMAP 993, SMTP 587).
- Modules: `secret`.

## Known problems

- Sending rules (allowlist, ask first) are in the prompt, not enforced.
- An account without `smtp` can still draft; sending fails (no backend).

## TODO

- A technical gate for sending (a wrapper checking `sendTo`): see
  [module-protocol.md](../functionnalities/module-protocol.md#todo).
- The Courrier space: list and read done (ux-overhaul.md step E); drafts and replies, folders, search left.

## Tests

### Covered

- Chromium + a local dovecot (IMAP 1143) and SMTP sink (1025), through WISP
  (`--wisp-allow-private`): the config generated; `envelope list` (JSON),
  `message read`; `message send` received by the sink (AUTH PLAIN); the
  password refused to a bash; Baloo summarising the inbox with himalaya.

### Not covered

- TLS servers (real gmail/infomaniak accounts); several accounts at once; drafts.
