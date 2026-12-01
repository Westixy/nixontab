# Module system

**Status:** partial (catalogue and configuration; no image built from them yet)
**Code:** `ui/public/modules/` (`index.json`, `<publisher>/<name>/module.json`, `module.schema.json`), `ui/src/catalog.ts` (loader), `server/src/catalog.rs` (catalogue, checks, migration), `server/src/secrets.rs` (`modules`, `set_modules`), `server/src/api.rs` (`/api/catalog`, `/api/modules`, `/api/modules/v2`), `shell/src/desk.rs` (Modules page)

## Index
<!-- index -->
- L22: TL;DR
- L32: Technical documentation
  - L34: Catalogue (`ui/public/modules/`)
  - L61: Configuration (per user, `GET|PUT /api/modules`)
  - L77: Status of a module (Bureau)
- L82: Dependencies
- L92: Known problems
- L100: TODO
- L112: Tests
  - L114: Covered
  - L123: Not covered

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
listed in order by `index.json`. The loader (`ui/src/catalog.ts`) keeps the
manifests and adapts them for the Bureau to `{ version, modules }` keyed by
their `legacyId`, the entries below (what `catalog.json` held until
2026-12-01). The overhaul (format 2,
types, the server as source of truth) and the marketplace:
[module-marketplace.md](module-marketplace.md).

```json
{ "id": "mail", "name": "Courrier", "icon": "mail", "summary": "…", "space": "courrier",
  "instances": { "label": "Boîte", "add": "Ajouter une boîte", "idField": "id" },
  "fields": [ { "key": "address", "label": "Adresse", "type": "email", "required": true } ],
  "secrets": [ { "name": "mail/{instance}", "label": "Mot de passe", "help": "…" } ] }
```

- Field types: `text`, `email`, `url`, `select` (`options`), with `default`,
  `placeholder`, `required`, `pattern` (not enforced yet).
- `instances`: the module has several (mailboxes, sites); `{instance}` in a
  secret name is the instance's `idField`.
- `space`: the module has a space in the Bureau (courrier, compta, sites).
- `sites`: the FTP password secret applies only when `publish` is `ftp`
  (a special case in desk.rs).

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
  (the Modules page), planned: **Guest secrets** (declarations), the image
  build.

- Fields are checked as they are typed: an instance's short name is
  normalised (`Perso É` → `perso-e`, the vault's a-z 0-9 -), an email or URL
  that is not one is flagged under the field (`field_problem`).

## Known problems

- No image is built from the configuration yet (module-protocol.md: rebuilding
  the VM): the base image pre-installs every catalogue module's packages
  (himalaya) and the page writes their files live; a module needing anything
  else cannot work yet.
- The catalogue is static in the site (served from `ui/public/modules/`); field patterns are not validated.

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
- Chromium (ad-hoc, see ui-user.md): enable a module, fill it, save a
  secret, status chips.

### Not covered

- Config schema validation (the catalogue's is covered); several browsers editing at once.
