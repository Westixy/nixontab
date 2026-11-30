# Modules

**Status:** partial (catalogue and configuration; no image built from them yet)
**Code:** `ui/public/modules/catalog.json`, `server/src/secrets.rs` (`modules`, `set_modules`), `server/src/api.rs` (`/api/modules`), `shell/src/desk.rs` (Modules page)

## Index
<!-- index -->
- L22: TL;DR
- L31: Technical documentation
  - L33: Catalogue (`ui/public/modules/catalog.json`)
  - L50: Configuration (per user, `GET|PUT /api/modules`)
  - L60: Status of a module (Bureau)
- L65: Dependencies
- L71: Known problems
- L77: TODO
- L85: Tests
  - L87: Covered
  - L94: Not covered

<!-- /index -->

## TL;DR

A module is something the user's machine can do: the **assistant**, **mail**
accounts, **compta** (Dolibarr via doli), **websites** (GitHub, FTP, SSH).
Each declares its **fields** (configuration, saved on the server, no
secrets) and its **secrets** (saved in the vault). The plan: the server
builds the user's image from this configuration; secrets are delivered at
session start (guest-secrets.md).

## Technical documentation

### Catalogue (`ui/public/modules/catalog.json`)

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

Stored as `users/<id>/modules.json` (0600, ≤ 256 KiB, an object). Secrets are
never part of it: the page writes them to the vault under the declared names.

### Status of a module (Bureau)

Off (not enabled), **to complete** (a required field empty or a declared
secret missing), **ready**.

## Dependencies

- **Accounts** (per user), **Vault** (secret fields), **User interface**
  (the Modules page), planned: **Guest secrets** (declarations), the image
  build.

## Known problems

- The configuration changes nothing in the machine yet: no NixOS modules,
  no image built from it.
- The catalogue is static in the site; field patterns are not validated.

## TODO

- NixOS modules per catalogue module (mail → himalaya + its secrets, compta
  → doli, sites → git/lftp/rsync, assistant → Baloo / IronClaw).
- The server builds and caches an image per configuration hash; the page
  boots it (the data disk follows: persistence.md handles image changes).
- IronClaw as an assistant engine; MCP servers declared by modules.

## Tests

### Covered

- `cargo test` `modules_are_kept_per_user`: empty by default, saved and read
  back, a non-object refused.
- Chromium (ad-hoc, see ui-user.md): enable a module, fill it, save a
  secret, status chips.

### Not covered

- Catalogue/config schema validation; several browsers editing at once.
