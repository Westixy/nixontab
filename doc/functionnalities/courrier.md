# Courrier space

**Status:** partial (list and read; no drafts, replies, folders, search nor attachments)
**Code:** `shell/src/desk.rs` (`view_courrier` L2094, `Envelope` L2078, routed from `view_space` L2218), `ui/src/desk.ts` (`mailList`, `mailRead`, the `himalaya` helper), `ui/src/desk.css` (`.courrier`, `.mail-*`), the mail module `ui/public/modules/mowgli/himalaya/module.json`

## Index
<!-- index -->
- L21: TL;DR
- L29: Technical documentation
  - L31: The page
  - L47: Talking to himalaya
- L63: Dependencies
- L69: Known problems
- L77: TODO
- L82: Tests
  - L84: Covered
  - L92: Not covered

<!-- /index -->

## TL;DR

The Bureau's first real space (ux-overhaul.md, step E): the Mail module's
mailboxes, one tab each (by address), their 25 latest messages (unread ones
marked, "More" for the next page) and reading one. Everything goes through
**himalaya in the VM**, as `user`, on the session's configuration; its
password comes from the vault through `nixontab-secret`, never through the page.

## Technical documentation

### The page

- Shown in the sidebar when the Mail module (`mowgli/himalaya`, legacy id
  `mail`, `space: "courrier"`) is enabled; `view_space("courrier")` renders
  `view_courrier`, the other spaces stay placeholders.
- The accounts are the module's instances (`id`, shown by `address`); tabs
  only when there are several. No instance: "No mailbox yet" and "Add a
  mailbox" (Réglages › Connexions at the module).
- The list: `mailList(account, page)`; 25 per page; a full page shows
  "More" (the next page is appended). A row: sender (name, else address),
  subject ("(no subject)"), the date's first word; unread = no `Seen` flag.
- Reading: `mailRead(account, id)`, shown as plain text (`<pre>`); the row
  loses its unread dot. "Back" closes the reader.
- An error: "The mailbox did not answer." with himalaya's last lines and
  "Check its settings" (Connexions at the module). "Refresh" reloads page 1.

### Talking to himalaya

`desk.ts`, in `startDesk`: `himalaya(args)` runs
`NO_COLOR=1 TERM=dumb himalaya '<arg>'…` with `vm.exec` (as `user`, 60 s,
400 KB of output at most), strips ANSI escapes, and on a non-zero exit
throws the last three non-empty lines.

| Bridge | Command |
|---|---|
| `mailList(account, page)` | `himalaya envelope list -a <account> -p <page> -s 25 -o json` (parsed JSON: `id`, `flags`, `subject`, `from {name, addr}`, `date`) |
| `mailRead(account, id)` | `himalaya message read -a <account> <id>` (text) |

himalaya's configuration (`~/.config/himalaya/config.toml`) is written by
`homeFiles` (ui/src/sessionconfig.ts) from the module's instances; it gets
each password with `nixontab-secret get mail/<id>` (guest-secrets.md).

## Dependencies

- Module **Mail account** (doc/ai-modules/mail-account.md), **Guest
  secrets** (the password), **Network (WISP)** (IMAP from the VM), **VM
  runtime** (`vm.exec`), **User interface**.

## Known problems

- A message is shown as himalaya's plain-text rendering: no HTML, no
  attachments.
- Each list or read spawns himalaya in the slow guest CPU: seconds per
  action.
- Only the default folder (the inbox).

## TODO

- Drafts and replies (Baloo drafts, the user's yes sends), "ask Baloo about
  this message", attachments, folders, search (ux-overhaul.md, step E: left).

## Tests

### Covered

- `tests/ui-courrier.mjs` (Chromium, the VM, the real nixontabd with
  `--wisp-allow-private`, a real dovecot IMAP server started by the test with
  two messages; 5 checks): boot; the latest messages listed, the unread one
  marked; a message read (its text); then marked read in the list; a mailbox
  that does not answer says so with "Check its settings".

### Not covered

- "More" (paging), several mailboxes (the tabs), the empty state, SMTP.
