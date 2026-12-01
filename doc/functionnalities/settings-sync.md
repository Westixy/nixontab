# Settings on the server

**Status:** working (one set of settings per user, on nixontabd, cached in localStorage; no per-device exceptions, last write wins)
**Code:** `server/src/settings.rs` (schema, `migrate`, `check`), `server/src/api.rs` (`get_settings`, `put_settings`), `server/src/secrets.rs` (`settings`, `set_settings`: `users/<id>/settings.json`), `ui/src/settings.ts` (the cache, `pullSettings`, `settingsChanged`), the writers: `ui/src/i18n.ts`, `ui/src/desk.ts`, `ui/src/vm.ts`, `ui/src/wm.ts`

## Index
<!-- index -->
- L22: TL;DR
- L31: Technical documentation
  - L33: The document
  - L53: On the server
  - L64: In the page
- L85: Dependencies
- L92: Known problems
- L101: TODO
- L107: Tests
  - L109: Covered
  - L121: Not covered

<!-- /index -->

## TL;DR

The user's preferences follow them to another device: language, interface
at startup, the machine's size and persistence, the window layout and
whether they went through the onboarding. One versioned JSON document per
user on nixontabd (`GET|PUT /api/settings`), checked there; the page keeps
using localStorage as a synchronous cache and sends the whole set up after
any change. No secret is ever part of it. (ux-overhaul.md, step C.)

## Technical documentation

### The document

```json
{ "version": 1, "language": "fr", "interface": "user",
  "machine": { "cpus": 4, "memoryMiB": 2048, "diskGiB": 8, "keep": true },
  "layout": { "…": "the window manager's state" }, "onboarded": true }
```

| Key | Values (server/src/settings.rs `check`) | localStorage key (cache) |
|---|---|---|
| `version` | `1` (`VERSION`); required when the document is not empty | — |
| `language` | `en` / `fr` | `nixontab.lang` |
| `interface` | `user` / `code` | `nixontab.ui` |
| `machine` | `cpus` 1–64, `memoryMiB` 64–4096, `diskGiB` 1–1024, `keep` bool; no other key | `nixontab.vm.settings` (JSON) |
| `layout` | an object, ≤ 32 KiB serialised (wm.ts's own state) | `nixontab.wm` (JSON) |
| `onboarded` | bool | `nixontab.onboarded` (JSON) |

Any other key is refused (`<key>: not allowed`): a token, say, cannot be
stored there by mistake.

### On the server

- `GET /api/settings` (Bearer): the stored document passed through
  `migrate` (a document without `version` gets `version: 1`), `{}` when
  none; `Cache-Control: no-store`.
- `PUT /api/settings`: the whole document, `migrate`d then `check`ed (400
  with the reason), written to `users/<id>/settings.json` (the store's
  `set_document`: a private file, as `modules.json` and `profile.json`);
  `204`.
- No merge: the last `PUT` wins.

### In the page

- `KEYS` (settings.ts) maps each setting to its localStorage key. Every
  reader (i18n.ts, desk.ts, vm.ts, wm.ts) keeps reading localStorage
  synchronously, as before step C.
- `pullSettings(api, shownLanguage)` runs in `prepareVm` (vm.ts), once the
  user is known (the vault is open) and **before** the machine's choice is
  read: the server's document is written into the cache. If the server has
  none and this device has local settings, this device's become the user's
  (`settingsChanged(0)`). If the server's language differs from the one the
  page is shown in, the page reloads once into it
  (`nixontab.settings.reloaded` in sessionStorage prevents a loop).
- `settingsChanged(delay = 1500)`: after any write to the cache, the whole
  set (`localSettings()`: the known keys, invalid values dropped) is `PUT`,
  debounced. Callers: `rememberInterface` (desk.ts), `setLang` (i18n.ts,
  delay 0: the page reloads right after), `rememberSettings` (vm.ts: the boot
  menu's "Remember" and Réglages › Machine), the window manager's save
  (wm.ts), `finishOnboarding` (desk.ts, delay 0).
- A failure to load or save is a console warning; the page works on the
  cache alone (a static server without nixontabd, an offline start).

## Dependencies

- **Accounts** / **Vault** (the authenticated fetch: `vault.getSettings`,
  `vault.putSettings`), **Boot menu** and **User interface** (Réglages ›
  Machine: the machine choice), **Window manager** (the layout),
  **i18n** (the language), **Onboarding** (`onboarded`).

## Known problems

- One set for every device: a phone gets the laptop's machine size (clamped
  to the phone's bounds at start by `prepareVm`) and its window layout.
- Last write wins: two devices open at once overwrite each other's changes
  without warning.
- The debounce (1.5 s) can lose a change made just before the tab closes
  (no `sendBeacon` on `pagehide`).

## TODO

- Per-device exceptions (a phone's smaller machine, its own layout).
- Conflict handling (a revision number, or per-key timestamps).
- Flush pending settings on `pagehide`.

## Tests

### Covered

- `cargo test` (`settings::tests::checks_and_migrates`): a good document,
  `{}`, migration of a version-less document; refused: version 2, an unknown
  language or interface, CPUs 0, memory out of range, an unknown machine key,
  a non-object layout, a layout over 32 KiB, an unknown key, an array.
- `tests/settings-sync.mjs` (Chromium, the VM, the real nixontabd; two
  devices of one user, 7 checks): nothing on the server at first; device A's
  settings go up; device B gets language, interface and machine and reloads
  once into French; device A boots on its machine choice; a window opened on
  A changes the layout on the server; a bad document is refused (400).

### Not covered

- Two devices writing at once; the debounce losing a change on close.
