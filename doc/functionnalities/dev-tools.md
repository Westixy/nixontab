# Developer tools

**Status:** working (three Node scripts; none wired into a CI yet)
**Code:** `tools/doc-index.mjs`, `tools/i18n-check.mjs`, `tools/apply-modules.mjs`

## Index
<!-- index -->
- L20: TL;DR
- L27: Technical documentation
  - L29: doc-index.mjs
  - L40: i18n-check.mjs
  - L49: apply-modules.mjs
- L61: Dependencies
- L66: Known problems
- L73: TODO
- L77: Tests

<!-- /index -->

## TL;DR

Small scripts for the repository's own upkeep, run with Node (in the flake's
dev shell: `nix develop -c node tools/<script>`): regenerate the docs' line
indexes, check the French translations, and apply a module configuration to
an account from the command line.

## Technical documentation

### doc-index.mjs

`node tools/doc-index.mjs [--check]`: for every `doc/functionnalities/*.md`
and `doc/ai-modules/*.md` that has an `<!-- index -->` … `<!-- /index -->`
block, rewrites the block with one line per `##` / `###` heading outside code
fences: `- L<n>: <title>` (`###` indented), where `<n>` is the heading's line
once the block itself is in place (one pass: the block's size does not depend
on the numbers). `--check` writes nothing and exits 1 listing the stale
pages. Other docs (getting-started.md, the index pages' tables) have no
block and are left alone.

### i18n-check.mjs

`node tools/i18n-check.mjs [--unused]`: every string passed to `tr("…")` /
`trf("…")` in `shell/src/*.rs` (comments ignored) must have a French entry
(`"…" =>`) in `shell/src/i18n.rs`; exit 1 listing the missing ones with
their first `file:line`. It also counts the French entries no call uses
(some are server messages, translated by `tr_msg`); `--unused` lists them.
2026-12-01: 325 strings, 0 missing, 14 unused.

### apply-modules.mjs

`node tools/apply-modules.mjs <server> <username> <config.json>`: signs in
(`/api/account/login`; the password from `NIXONTAB_PASSWORD` or asked),
reads the account's module configuration (`GET /api/modules`, version 1,
legacy ids), merges the file's top-level modules over it (a `_comment` key
is dropped), `PUT`s it back (the server checks it against the manifests),
then says which expected secrets are saved or missing (`mail/<id>` for each
mailbox, `llm/anthropic` when the assistant is on). Secrets are never in the
file: the user enters them in the Bureau. The admin's way to preconfigure an
account (product goal: an admin prepares the user's account).

## Dependencies

- **Modules** (`/api/modules`), **Accounts** (sign-in), **i18n**, the docs'
  conventions (index.md).

## Known problems

- apply-modules.mjs speaks version 1 (legacy ids) and its hints still say
  "Modules → Mail" (now Réglages › Connexions); it cannot apply My secrets'
  values or any secret.
- No CI runs `--check` or i18n-check.

## TODO

- Run `doc-index.mjs --check` and `i18n-check.mjs` in CI (or a pre-commit hook).

## Tests

None of their own; `doc-index.mjs --check` and `i18n-check.mjs` pass on the
tree as of 2026-12-01.
