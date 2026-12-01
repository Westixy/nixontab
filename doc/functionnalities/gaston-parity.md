# Gaston parity

**Status:** partial (mail done; the rest mapped)
**Code:** `.secret.gaston-modules.json` (git-ignored preset), `tools/apply-modules.mjs`

## Index
<!-- index -->
- L21: TL;DR
- L30: Technical documentation
  - L32: Capabilities
  - L47: Importing the preset
- L58: Dependencies
- L63: Known problems
- L68: TODO
- L72: Tests
  - L74: Covered
  - L79: Not covered

<!-- /index -->

## TL;DR

The goal: what Gaston does on the user's Raspberry Pi (`~/nixos`,
`hosts/pi-runner`: Claude Code with a persona, mail, Telegram, git, SSH to the
user's servers, accounting), done by nixontab's modules and its assistant
(Baloo). This page tracks each capability. Gaston's non-secret configuration
is imported as a preset; his secrets (sops) are not copied: the user enters
app passwords and keys in the Bureau (the vault).

## Technical documentation

### Capabilities

| Gaston | nixontab | Status |
|---|---|---|
| Mail: gmail (`imap.gmail.com:993`, read only), sotil (`mail.infomaniak.com` IMAP 993, SMTP 465, send only to the user's two addresses) | `mail-account` (himalaya), with the `sendTo` allowlist | **done**: tested against a local IMAP/SMTP; real accounts need their app passwords in the vault |
| Reads mail headers first, body after the user's go | Baloo reads directly (looser rule, decided) | done (persona/rules) |
| Drafts, sends reports to the user only | himalaya drafts; send after a yes, `sendTo` in the index | done (by prompt); a technical gate is TODO ([module-protocol.md](module-protocol.md#todo)) |
| Telegram (telethon, MTProto: read, send in handed-over chats) | a `messaging` module (to design) | todo |
| git as "Westixy's Gaston", pushes with the user's GitHub key, `gh` | `git-provider` + `ssh-identity` (+ a git identity param) | partial: credentials yes; identity todo; several keys (RSA): [ssh-agent.md](ssh-agent.md#todo) |
| SSH aliases to the user's servers (hhh, ecov-demo/prod, quizz-vps) | an `ssh-host` module (to add) | todo |
| Accounting (gaston-compta: Dolibarr, QR-bills, payments) | `accounting-dolibarr` (a fresh client inspired by doli) | todo |
| Infomaniak token (kDrive backups) | a `storage` module (to design) | todo |
| Persona (gaston.md) + the user's profile (whoami.md) | personality + user directives | done (the profile goes in user directives) |
| Always on (systemd + tmux), Remote Control | the page agent; later IronClaw / a server session | todo |

### Importing the preset

```sh
node tools/apply-modules.mjs http://localhost:8080 <username> .secret.gaston-modules.json
```

Signs in, merges the modules into the account's configuration, then lists
the secrets still missing (`mail/gmail`, `mail/sotil`, `llm/anthropic`): enter
them in the Bureau (Modules). The preset contains the user's addresses: it is
git-ignored.

## Dependencies

- Modules: `mail-account`, `agent` (Baloo), `git-provider`, `ssh-identity`,
  planned `ssh-host`, `messaging`, `accounting`, `storage`.

## Known problems

- Sending rules (allowlist, ask first) are prompt-level only.
- Gmail needs an app password (2FA account) — as on the Pi.

## TODO

- Telegram, SSH hosts, git identity, accounting, storage; an always-on agent.

## Tests

### Covered

- The mail scenario (Chromium, local dovecot + SMTP sink): config generated,
  list/read/send, password refused to bash, Baloo summarising the inbox.

### Not covered

- The real gmail/sotil accounts (need the app passwords).
- `tools/apply-modules.mjs` end to end.
