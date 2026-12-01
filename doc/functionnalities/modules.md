# Module system

**Status:** partial (catalogue and configuration; no image built from them yet)
**Code:** `ui/public/modules/` (`index.json`, `<publisher>/<name>/module.json`, `module.schema.json`), `ui/src/catalog.ts` (loader), `server/src/catalog.rs` (catalogue, checks, migration), `server/src/secrets.rs` (`modules`, `set_modules`), `server/src/api.rs` (`/api/catalog`, `/api/modules`, `/api/modules/v2`), `shell/src/desk.rs` (Réglages › Connexions: `view_connections`, `view_module`)

## Index
<!-- index -->
- L22: TL;DR
- L32: Technical documentation
  - L34: Catalogue (`ui/public/modules/`)
  - L75: Configuration (per user, `GET|PUT /api/modules`)
  - L91: Status of a module (Bureau)
- L96: Dependencies
- L106: Known problems
- L117: TODO
- L129: Tests
  - L131: Covered
  - L146: Not covered

<!-- /index -->

## TL;DR

The system the modules run on (each module has its own page: doc/ai-modules/,
with its type, parameters and scope). A module is something the user's machine can do: the **assistant**, **mail**
accounts, **compta** (Dolibarr via doli), **websites** (GitHub, FTP, SSH).
Each declares its **fields** (configuration, saved on the server, no
secrets) and its **secrets** (saved in the vault). The plan: the server
builds the user's image from this configuration; secrets are delivered at
session start (guest-secrets.md).

## Technical documentation

### Catalogue (`ui/public/modules/`)

One manifest per module, `ui/public/modules/<publisher>/<name>/module.json`
(**format 2** since 2026-12-01, schema `module.schema.json`: namespaced id,
`kind`, `type`, typed `params`, `runs`, `network`, secrets' `consumers`),
listed in order by `index.json`. Five built-ins today: `mowgli/assistant`,
`mowgli/himalaya`, `mowgli/dolibarr`, `mowgli/website`, `mowgli/secrets`
("My secrets", [guest-secrets.md](guest-secrets.md)). nixontabd loads them
at start from `<site>/modules/` (`Catalog::load`, server/src/catalog.rs) and
serves them at `GET /api/catalog`; the page's loader (`loadCatalog`,
`ui/src/catalog.ts`) reads `/api/catalog` and falls back to the static files.
The loader keeps the manifests (`Catalog.manifests`: what the Bureau draws
since step A, `ModuleDef` from `ManifestDef` in desk.rs) and also adapts them
to the former format 1 (`{ version, modules }` keyed by their `legacyId`,
what `catalog.json` held until 2026-12-01; still read by
`ui/src/sessionconfig.ts`, checked against `tests/fixtures/catalog-v1.json`).
The overhaul (format 2, types, the server as source of truth) and the
marketplace: [module-marketplace.md](module-marketplace.md).

```json
{ "name": "address", "kind": "value", "type": "email", "required": true,
  "label": { "en": "Address", "fr": "Adresse" } }
{ "name": "password", "kind": "secret", "secret": "mail/{id}", "consumers": ["himalaya"],
  "label": { "en": "Password", "fr": "Mot de passe" } }
```

- Value types (`check_value` in server/src/catalog.rs, mirrored by
  `field_problem` in desk.rs): `text`, `slug` (a-z 0-9 -, ≤ 32), `email`,
  `email-list`, `url` (http/https), `hostport`, `path`, `file-path` (absolute,
  no `..`, not under /nix, /proc, /sys, /dev), `model`, `select`
  (`options`); with `default`, `placeholder`, `required`, `pattern` (checked
  by the server and by the Bureau).
- `instances` (`idParam`, `labelParam`): the module has several (mailboxes,
  sites, my secrets); `{id}` in a secret name is the instance's `idParam`;
  an instance is shown by its `labelParam` (the mailbox's address).
- `when`: a param shown and needed only when a select has a value (the
  website's FTP password only when `publish` is `ftp`; My secrets' path or
  variable by `as`).
- `space`: the module has a space in the Bureau (courrier, compta, sites).
- `test.command` (himalaya): "Test the connection" in Réglages › Connexions.

### Configuration (per user, `GET|PUT /api/modules`)

```json
{ "assistant": { "enabled": true, "values": { "engine": "claude", "model": "…" } },
  "mail": { "enabled": true, "instances": [ { "id": "perso", "address": "…" } ] } }
```

The Bureau's view (version 1, keyed by legacy ids). Stored as **version 2**
in `users/<id>/modules.json` (0600, ≤ 256 KiB): `{ "version": 2, "modules": {
"mowgli/himalaya": { … } } }`, migrated from version 1 when first read (the
original kept as `modules.v1.json`; ids no manifest knows under `unknown`).
`/api/modules/v2` reads and writes version 2. Every save is checked against
the manifests (server/src/catalog.rs): known modules and params, typed values,
no secret. Secrets are never part of it: the page writes them to the vault
under the declared names.

### Status of a module (Bureau)

Off (not enabled), **to complete** (a required field empty or a declared
secret missing), **ready**.

## Dependencies

- **Accounts** (per user), **Vault** (secret fields), **User interface**
  (Réglages › Connexions), **Guest secrets** (the page's allowlist and
  `nix/secrets.nix` read the same manifests); planned: the image build.

- Fields are checked as they are typed: an instance's short name is
  normalised (`Perso É` → `perso-e`, the vault's a-z 0-9 -), an email or URL
  that is not one is flagged under the field (`field_problem`).

## Known problems

- No image is built from the configuration yet (module-protocol.md: rebuilding
  the VM): the base image pre-installs every catalogue module's packages
  (himalaya) and the page writes their files live; a module needing anything
  else cannot work yet.
- The catalogue is fixed at build time (the site's `modules/`, read once when
  nixontabd starts): no module can be added at run time (module-marketplace.md).
- Without a catalogue (no `<site>/modules/`) nixontabd starts anyway but
  refuses every module save (logged at start).

## TODO

- Typed modules (doc/ai-modules/index.md): a `type` per module, parameters that are
  other modules (`module<git-forge>`), a scope (user / session / orga); split today's
  catalogue (e.g. `sites` → `website` + `deploy-target` + `git-provider`).
- NixOS modules per catalogue module (mail → himalaya + its secrets, compta
  → doli, sites → git/lftp/rsync, assistant → Baloo / IronClaw).
- An image per configuration hash, built and cached by the server: see
  [module-protocol.md](module-protocol.md#todo).
- IronClaw as an assistant engine; MCP servers declared by modules: see
  [assistant.md](assistant.md#todo).

## Tests

### Covered

- `tests/catalog.mjs` (Node): the manifests against their schema, and the
  loader's catalogue equal to the frozen `tests/fixtures/catalog-v1.json`.
- `cargo test` `modules_are_kept_per_user`: empty by default, saved and read
  back, a non-object refused.
- `tests/modules-api.mjs` (Node, the real nixontabd): `/api/catalog`, a
  version 1 configuration migrated to version 2, saves checked.
- `cargo test` (catalog.rs): the built-ins load, v1 ⇄ v2, typed checks
  (`checks_configurations`).
- `tests/ui-connections.mjs` (Chromium, the VM): Connexions from the
  manifests, `when`, names by meaning, "Test the connection".
- Chromium (ad-hoc, see ui-user.md): enable a module, fill it, save a
  secret, status chips.

### Not covered

- Config schema validation (the catalogue's is covered); several browsers editing at once.
