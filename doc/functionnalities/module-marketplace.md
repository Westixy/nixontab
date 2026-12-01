# Module overhaul and marketplace

**Status:** in progress (M0 done; M1 and M2 done 2026-12-01 except the split of the built-ins into providers/projects; owner decisions taken)
**Code:** `ui/public/modules/` (`index.json`, `<publisher>/<name>/module.json`, `module.schema.json` (format 2), `index.schema.json`), `ui/src/catalog.ts` (the loader and its format 1 adapter), `server/src/catalog.rs` (`/api/catalog`, checks, v1 → v2 migration), `server/src/api.rs` (`/api/modules`, `/api/modules/v2`), `tests/catalog.mjs`, `tests/modules-api.mjs`, `tests/fixtures/catalog-v1.json` (the former `catalog.json`, frozen); to come: `providers.lock`, the Catalogue screen in `shell/src/desk.rs`

## Index
<!-- index -->
- L24: TL;DR
- L40: Technical documentation
  - L42: Where it starts
  - L57: Part A: the module overhaul
  - L222: Part B: the marketplace
  - L364: Phasing
  - L376: Owner decisions (decided 2026-12-01)
- L416: Dependencies
- L427: Known problems
- L436: TODO
- L445: Tests
  - L447: Covered
  - L461: Not covered

<!-- /index -->

## TL;DR

Two things, in this order. **The overhaul**: every module gets its own
manifest (`module.json`, a JSON schema), one vocabulary of types (the
providers of [module-architecture.md](module-architecture.md)), typed
parameters, the server as the source of truth for the catalogue and the
user's configuration, and a one-shot migration of today's catalogue and of
saved configurations. **The marketplace**: modules come from three sources
(built-in, a curated registry, any flake reference or URL), each listing shows
what the module will get (secrets, network hosts, where it runs, its BOM and
audit, its pin and signature), installing pins it in `providers.lock`, and the
Bureau gets a **Catalogue** screen in Réglages › Connexions where a
non-technical user searches by need, in plain words. Step 1 (manifests per
module, same behaviour) is done; everything after it waits on the owner
decisions listed at the end.

## Technical documentation

### Where it starts

- The catalogue was one static file, `ui/public/modules/catalog.json`: four
  untyped modules (assistant, mail, compta, sites), their fields and secrets.
  The Bureau (`shell/src/desk.rs`, `ModuleDef`) and `ui/src/sessionconfig.ts`
  read it through `ui/src/desk.ts`.
- The user's configuration is `users/<id>/modules.json` on nixontabd
  (`GET|PUT /api/modules`), an object per module id (`enabled`, `values` or
  `instances`), never a secret. Secrets go to the vault under the names the
  catalogue declares (`llm/anthropic`, `mail/{instance}`…).
- One base image (full) has every built-in module's packages; the page writes
  their files live (module-protocol.md, "Today (stopgap)"). The page decides
  which secrets reach the guest (`ui/src/guestsecrets.ts`, a static list in
  step with `nix/secrets.nix`).

### Part A: the module overhaul

#### A1. One manifest per module (done, step 1)

`ui/public/modules/index.json` lists the built-in ids in the Bureau's order;
each module is `ui/public/modules/<id>/module.json`, checked against
`module.schema.json` (JSON Schema 2020-12). **Format 1** is today's catalogue
entry as it was, plus `"$schema"` and `"manifest": 1`. The loader
(`ui/src/catalog.ts`, `loadCatalogFrom`) fetches the index and the manifests,
drops those two keys and returns `{ version, modules }`: exactly what
`catalog.json` gave, so the Bureau and `~/.session-config/` do not change.
`tests/catalog.mjs` validates every manifest and checks the loader's output
equals `tests/fixtures/catalog-v1.json` (the frozen `catalog.json`).

Why only this: everything after it (types, parameter kinds, splitting the four
modules into providers and projects) needs the vocabulary decision (D1). Step
1 decides nothing; it gives the later steps one file per module to change and a
test that pins today's behaviour.

#### A2. Manifest format 2

The fields module-protocol.md and module-architecture.md ask for, in one
schema (`module.schema.json` gets a `oneOf` on `manifest: 1 | 2` during the
migration). Proposal, for the mail provider:

```json
{
  "$schema": "../module.schema.json",
  "manifest": 2,
  "id": "himalaya",
  "version": "1.0.0",
  "kind": "provider",
  "type": "mail",
  "name": { "en": "Mail account (IMAP/SMTP)", "fr": "Boîte mail (IMAP/SMTP)" },
  "summary": { "en": "Read, sort and draft your mail; send after your yes.", "fr": "…" },
  "keywords": { "en": ["mail", "email", "inbox", "gmail", "infomaniak"], "fr": ["courrier", "e-mail", "boîte", "messagerie"] },
  "icon": "mail",
  "instances": { "idParam": "id" },
  "params": {
    "id":      { "kind": "value", "type": "slug", "required": true },
    "address": { "kind": "value", "type": "email", "required": true },
    "imap":    { "kind": "value", "type": "hostport", "defaultPort": 993 },
    "smtp":    { "kind": "value", "type": "hostport", "defaultPort": 587 },
    "sendTo":  { "kind": "value", "type": "email-list" },
    "password": { "kind": "secret", "name": "mail/{id}", "required": true, "consumers": ["himalaya"] }
  },
  "runs": "vm",
  "network": ["{imap}", "{smtp}"],
  "persist": ["~/.cache/himalaya"],
  "provides": {
    "nixosModule": "nix/module.nix",
    "files": { "~/.config/himalaya/config.toml": "templates/himalaya.toml" },
    "mcp": [ { "name": "mail", "command": ["nixontab-mail-mcp", "{id}"] } ],
    "tools": [ { "name": "mail.send", "effect": "external", "confirm": true } ],
    "directives": ["directives/mail.md"],
    "index": "index.md"
  }
}
```

- `kind`: `provider` (I/O, an MCP API), `agent` (an engine wrapper: IronClaw,
  Claude Code), `project` (a project template: website, accounting). `type`:
  one id from A3.
- `keywords`: for the plain-words search (B6), per language.
- `runs`: `vm`, `server` or `page` (see D5). `network`: hosts, with
  `{param}` placeholders. `persist`: paths a light snapshot keeps
  (light-snapshots.md). `consumers`: the programs that may read a secret
  (→ `nixontab.secrets` and the page's allowlist, A7).
- Conditional parts: today's `sites` special case (the FTP password only when
  `publish = ftp`, hard-coded in desk.rs) becomes `"when": { "publish": "ftp" }`
  on the param.
- No `scope`: access is chosen (module-architecture.md, decided).
- **Adapter**: until the Bureau reads format 2 natively, the loader maps a
  format 2 manifest to today's `ModuleDef` (params → fields and secrets), so the
  UI keeps working while manifests move one by one.

#### A3. One vocabulary for types

Proposed (prep Q0, owner decision D1): the architecture's types win; the
doc/ai-modules pages become implementations.

| Type id | Was (ai-modules/index.md) | Built-in implementations |
|---|---|---|
| `secret` | `secret` | `vault-age` (today's vault) |
| `ai` | `llm-provider` | `anthropic` |
| `gitforge` | `git-forge` + `git-provider` | `github` (later `gitlab`, `forgejo`) |
| `host` | `deploy-target` | `ftp`, `rsync-ssh` |
| `mail` | `mail-account` | `himalaya` |
| `accounting` | `accounting` | `dolibarr` |
| `storage` | (new) | (kDrive, later) |
| `ssh` | `ssh-identity` | `page-agent` (today's SSH key) |
| `mcp` | `mcp` | `mcp-url` (a remote MCP server by URL) |
| agents (`kind: agent`) | `agent` | `ironclaw`, `claude-code` |
| projects (`kind: project`) | `website` | `website`, `compta` |

#### A4. Typed parameters

One list of value types, validated in one place (the server, from the
manifest; the Bureau shows the same errors): `string`, `slug` (today's
instance id: `a-z0-9-`, ≤ 32), `email`, `email-list`, `url`, `hostport`,
`select`, `bool`, `int`, `path`. A parameter is a `value`, a `secret` (a vault
name template, never in the configuration) or a `provider` of a type
(`{ "kind": "provider", "type": "gitforge" }`: the user picks one of their
instances; module-protocol.md's `module<type>`). Today's `pattern` (not
enforced yet) is enforced by the server.

#### A5. The server as the source of truth

- nixontabd serves the catalogue: `GET /api/catalog` = the built-in manifests
  (shipped with the server, not only the site) plus what the user installed
  (B4). The page reads it instead of the static files; `ui/src/catalog.ts`
  keeps its interface.
- `PUT /api/modules` validates the configuration against the manifests (known
  modules, typed params, no secret values) and rejects the rest; today it
  accepts any object ≤ 256 KiB.
- The VM's `~/.session-config/` stays a generated, read-only view (prep C6).
- Code: a new `server/src/catalog.rs` and routes in `server/src/api.rs`
  (main.rs untouched if the router stays in api.rs).
- **Done 2026-12-01**: nixontabd loads `<site>/modules/` at start (no
  catalogue: saves are refused, 503) and serves `GET /api/catalog` (`{ version,
  manifests }`); the page reads it in one request, the static files when
  there is no nixontabd. Saves are checked: known modules and params only,
  values typed (`slug`, `email`, `email-list`, `url`, `hostport`, `model`,
  `select` options, the manifest's `pattern`; empty allowed, `required` stays
  the Bureau's "to complete"), at most 50 instances with unique ids, **a
  secret param's name in a configuration is refused** (the vault keeps it).
  Built-ins ship with the site, not yet with the server itself.

#### A6. Migration

- **The catalogue**: the four format 1 manifests become format 2 modules:
  `assistant` → the `anthropic` ai provider + agent settings (engine, tier);
  `mail` → `himalaya`; `compta` → `dolibarr` + the `compta` project;
  `sites` → the `website` project + `github` / `ftp` / `rsync-ssh` (by
  `publish`). The fixture `catalog-v1.json` stays as the migration's input.
- **Saved configurations**: one-shot, on the server, at load: `modules.json`
  gets `"version": 2`, the old file is kept as `modules.v1.json`, idempotent,
  with a dry run (`tools/apply-modules.mjs` extended). Vault names are kept
  (`mail/<id>`, `llm/anthropic`, `compta/dolibarr`, `ftp/<id>`), so no secret is
  re-encrypted. Project directories are created by the page at the next boot
  (they live in the VM's disk). Mapping: prep Q9 (the table in
  module-architecture.md's "From what exists").
- Done in the same window as the Mowgli rename (D8), so users migrate once.
- **Done 2026-12-01 (the configuration's keys)**: a version 1 `modules.json`
  is migrated when first read: `{ "version": 2, "modules": { "<namespaced id>":
  … } }` (by the manifests' `legacyId`), ids no manifest knows kept under
  `unknown`, the original kept once as `modules.v1.json`. `GET|PUT
  /api/modules` keep the version 1 shape for the Bureau (converted both ways,
  `unknown` preserved); `GET|PUT /api/modules/v2` is the new one. **Left**:
  the split of the built-ins (the catalogue's part above) and its own
  configuration migration; the Mowgli rename.

#### A7. From manifest to machine

- `provides.nixosModule` (a NixOS module in the module's derivation) and
  packages → the per-user image (module-protocol.md, "Applying a
  configuration": the image built and cached by configuration hash).
- `params.*.consumers` → `nixontab.secrets` in the image **and** the page's
  allowlist (**done 2026-12-01**): `nix/secrets.nix` reads the manifests,
  `ui/src/guestsecrets.ts` computes the patterns of the enabled modules.
  `NEVER_IN_GUEST` (`llm/*`, `ssh/*`) stays absolute, whatever a manifest
  declares.
- `provides.files`, directives, index → written live in the session (as
  today's himalaya config).

### Part B: the marketplace

#### B1. Sources

| Source | What | Trust tier | Pinned by |
|---|---|---|---|
| **Built-in** | the repo's `modules/` (A1), shipped with the server and the image | built-in (reviewed with the code) | the release |
| **Curated registry** | a git repository / flake (proposed `mowgli-modules`) with an `index.json`: one entry per module and version, reviewed by pull request | curated | the registry's rev + the module's `narHash` |
| **Any flake ref or URL** | `github:owner/repo?dir=modules/x`, `git+https://…`, a tarball URL with a hash | unknown (or known publisher, B5) | `rev` + `narHash` |

The **flake contract** (every source, built-in included): a flake exposes

```nix
outputs.nixontabModules.<id> = {
  manifest = ./module.json;      # format 2, checked against the schema
  package = <derivation>;        # the provider's code (MCP server, scripts)
  nixosModule = ./module.nix;    # optional: what the image needs
};
```

The manifest is read without building anything (`nix eval --json` on a
server builder with no secrets, or the registry's copy), so a listing never
runs the module's code.

A registry `index.json` entry:

```json
{ "id": "dolibarr", "publisher": "mowgli", "version": "1.2.0", "kind": "provider", "type": "accounting",
  "flake": "github:westixy/mowgli-modules/3f2c…?dir=dolibarr", "narHash": "sha256-…",
  "manifest": { "...": "a copy, for listing without fetching the flake" },
  "manifestSha256": "…",
  "bom": { "packages": 41, "file": "dolibarr-1.2.0.cdx.json" },
  "audit": { "at": "2026-12-01", "critical": 0, "high": 1, "report": "dolibarr-1.2.0.audit.json" },
  "signature": "…" }
```

#### B2. What a listing shows

| Item | From | Note |
|---|---|---|
| Name, summary, icon, keywords | manifest | in the user's language, English as fallback |
| Kind and type ("a mail account", "an accounting") | manifest | plain words in the Bureau, the type id in details |
| Source and **trust tier** | lock / registry | a badge: Intégré, Vérifié, Éditeur connu, Inconnu |
| Version, pin (`rev`, `narHash`), publisher, licence, homepage | registry / flake metadata | |
| **Secrets** it asks for, and which program reads each | `params` (`kind: secret`) | |
| **Network hosts** it connects to | `network` | each line marked *declared* or *enforced*: per-module egress does not exist yet (prep C5), so today all are *declared* |
| **Where it runs**: the machine (vm), the server, the page | `runs` | |
| **What the assistant may do with it** | `provides.tools` effects | "can send mail after your yes" for `external` |
| What it keeps (`persist`) | manifest | |
| Needs a restart (image module) or applies now (runtime-only) | B4 | |
| **BOM / audit** status | registry (or built at install) | report only in the test phase (module-architecture.md TODO, D6) |
| Signature | registry / publisher | B5 |

#### B3. Install, update, remove

**Install** (a user or an admin, per D2):

1. Browse or search (B6), open the details (B2), press *Ajouter*.
2. The consent screen: the permissions (secrets, hosts, runs, effects), the
   tier; an unknown source asks to type the module's name.
3. nixontabd resolves the source to a `rev` + `narHash`, reads and validates
   the manifest (schema, format 2), and writes the user's lock entry.
4. **Runtime-only** module: enabled at once. **Image** module: the user's
   image is rebuilt (B4); the Bureau says "available at the next start".
5. The module's form opens (params, secrets), as today's Connexions forms.

**`providers.lock`** (per user on the server, `users/<id>/providers.lock`; a
project keeps its own `.nixontab/providers.lock`, module-architecture.md):

```json
{ "version": 1,
  "modules": {
    "dolibarr": { "source": "registry:mowgli", "flake": "github:westixy/mowgli-modules?dir=dolibarr",
                  "rev": "3f2c…", "narHash": "sha256-…", "manifestSha256": "…", "version": "1.2.0",
                  "tier": "curated", "installedAt": "2026-12-01T10:00:00Z", "installedBy": "admin",
                  "consented": { "secrets": ["compta/dolibarr"], "network": ["compta.example.com"], "runs": "server" } } } }
```

**Update**: never automatic for registry or web modules. The Bureau shows
"update available" (registry) or "check for updates" (web). An update shows
the manifest diff: a new secret, host, `runs` or `external` tool asks for
consent again; a BOM diff is shown when both BOMs exist. Built-in modules
follow the server's release. Rolling back = the previous lock entry (kept).

**Remove**: the module leaves the configuration and the lock, the image is
rebuilt without it; its secrets stay in the vault, listed as "no longer used"
with a *Delete* button; a project that used it as a role shows "provider
missing" until another one is chosen.

#### B4. Image modules and runtime-only modules

| | Image module | Runtime-only module |
|---|---|---|
| Has | `nixosModule`, packages, a service, secret consumers in the VM | directives, an index entry, files in the home, a remote MCP URL, a server-side provider (`runs: server`), a project template |
| Applies | at the next start, from the user's image (module-protocol.md: built and cached by configuration hash) | at once (the session refresh, as today's directives) |
| Blocks on | per-user image builds (not implemented) | nothing new |

So the MVP (M3) installs runtime-only modules only; image modules from the
registry wait for per-user images (M4). Until then the base image keeps the
built-ins' packages (today's stopgap). Building a web module's derivation
happens on a server builder with no secrets and no network beyond the
fetch, or in the user's VM; never in nixontabd's own process.

#### B5. Trust tiers and who may install

| Tier | What it means | Friction |
|---|---|---|
| Built-in | in the repo, reviewed with the code | none |
| Curated | in the registry, merged after review, BOM/audit published, signed by the registry | the consent screen |
| Known publisher | signed by a key the admin added | consent + the publisher's name |
| Unknown | any flake ref or URL | consent + typed confirmation; "the risk is yours" (decided) |

Signatures (D4): the registry signs `index.json` (a key whose public part ships
with the server); a publisher signs the manifest's hash. The pin (`narHash`)
is what makes a signature meaningful.

**Who may install** is an owner decision (D2). Proposal: a user installs
built-in and curated modules; known-publisher and unknown sources only by an
admin (for the user's account, matching "an admin preconfigures their
account"), or by the user if the admin allowed it for them.

#### B6. The Bureau: Réglages › Connexions › Ajouter

- **Connexions** (today's cards) gets an *Ajouter* button and an
  *Installés* view (updates, remove).
- **Catalogue screen**:
  - a search box "What do you want to do?" / « Que veux-tu faire ? »:
    plain-words search over the manifests' names, summaries and `keywords` in
    the user's language ("send invoices", « publier mon site », « lire mes
    mails Gmail »), done in the page over the catalogue (small); later Baloo
    answers the same question through a `catalog.search` MCP tool and proposes
    a module (installing still needs the user's click);
  - needs as categories, not types: Courrier, Site web, Compta, Assistant IA,
    Fichiers, Avancé (MCP, agents);
  - cards: icon, name, one line, the tier badge, "Installé" when it is.
- **Details**: what it does (plain words), what it asks for (B2 as
  sentences: "it will read your password `mail/perso`", "it connects to
  imap.gmail.com", "Baloo can send mail after your yes"), restart needed or
  not, the risk box for non-curated tiers, *Ajouter*.
- **Admin**: the registries in use, the tiers allowed per user, install for a
  user (impersonation already exists).

### Phasing

| Phase | Content | Needs |
|---|---|---|
| **M0** (done) | A1: one manifest per built-in module, schema, loader, test; same behaviour | none |
| **M1** (in progress) | A2–A4: format 2, the vocabulary, typed params, the adapter (**done**: the four built-ins as `mowgli/assistant`, `mowgli/himalaya`, `mowgli/dolibarr`, `mowgli/website` (a fifth, `mowgli/secrets` "My secrets", added later on 2026-12-01), each with `kind`, `type`, `keywords`, `runs`, `network`, secrets' `consumers`, `when`); **left**: split the built-ins into providers/projects (assistant → `ai` anthropic + agent; website → project + `host` + `gitforge`) (the server's checks of typed values, A4, are done: `check_value` in server/src/catalog.rs) | D1 |
| **M2** (done, but the split) | A5–A6: `/api/catalog`, server validation, configuration v2 and its migration | M1, D8 (rename window) |
| **M3** (marketplace MVP) | Catalogue screen (browse, search, details), built-in + one curated registry, **runtime-only** modules, `providers.lock`, install/remove | M2, D2, D3 |
| **M4** | image modules from the registry (per-user image builds), BOM/audit shown, the page's allowlist from the lock (A7) | per-user images (module-protocol.md), D6, D7 |
| **M5** | any flake ref/URL (unknown tier), publisher signatures, update diffs and re-consent | M4, D4, D2 |
| Later | organisation registries and sharing, Baloo-assisted install, server-run registry providers (D5), per-module egress enforcement | orgs, network policy |

### Owner decisions (decided 2026-12-01)

- **D1. Vocabulary**: the architecture's types (A3 table: `secret`, `ai`,
  `gitforge`, `host`, `mail`, `accounting`, `storage`, `ssh`, `mcp`) and
  `kind` provider / agent / project; the ai-modules pages become
  implementations.
- **D2. Who may install**: a user installs built-in and curated modules alone;
  known-publisher and unknown sources by an admin for the user's account, or
  by the user if the admin allowed it for them.
- **D3. The registry lives in this repository** (a `modules/` flake with its
  `index.json`): an addition is a reviewed commit here. Its own repository
  later if contributions grow.
- **D4. No signatures**: `narHash` pins only (integrity, not origin). The
  listing says so; signatures are a later step if third parties publish.
- **D5. Server-side providers include the marketplace**: built-in and
  curated providers may run on nixontabd, not only ours. **Consequence**: a
  sandbox for provider code on the server (a process per provider, no
  network but its declared hosts, its secrets only, resource limits: to
  design before M3 lets one run there); unknown sources stay VM-only.
- **D6. BOM / audit: open tools, report only** (bombon + sbomnix's
  `vulnxscan`) during the test; later, block the base image in CI with an
  expiring exceptions list. Never block a user's own image.
- **D7. Per-user images on an aarch64 builder** the server delegates to, with
  a binary cache; images cached by configuration hash, shared between users
  with the same one.
- **D8. `.mowgli/`**: the files take the interface's name (`.mowgli/`,
  `mowgli-secret`…), migrated once with the rename; nixontab stays the
  project's and repository's name.
- **D9. Every id is namespaced**, built-ins too (`mowgli/mail`,
  `mowgli/github`); third parties `publisher/id`. The built-ins' rename is
  part of A6's migration (saved configurations, not vault names).
- **D10. The manifest is a JSON file** (`module.json`) checked against the
  schema and the derivation: listing the catalogue evaluates no code.
- **D11. English required, French optional** for third-party texts (fallback
  to English).

Also decided the same day (module-architecture.md): technical gates for
external effects, server-usable secrets by opt-in, the user's LLM key with a
monthly cap, a GitHub App.

## Dependencies

- [module-architecture.md](module-architecture.md) (providers, projects, the
  decided points), [module-protocol.md](module-protocol.md) (manifest fields,
  per-config image build), [modules.md](modules.md) (today's catalogue and
  configuration), [guest-secrets.md](guest-secrets.md) (the page's allowlist),
  [vault.md](vault.md), [lean-image.md](lean-image.md),
  [light-snapshots.md](light-snapshots.md) (`persist`),
  [ux-overhaul.md](ux-overhaul.md) (Connexions), [network-wisp.md](network-wisp.md)
  (egress).

## Known problems

- A broken manifest breaks the Bureau's module pages, as a broken
  `catalog.json` did (the loader throws); nixontabd refuses to start its
  catalogue then (saves refused, logged).
- Declared network hosts cannot be enforced (one global egress policy), and the
  guest's secret rule has known limits (an allowed program that prints its
  secret); a listing must say so rather than promise it.

## TODO

- Split the built-ins into providers and projects, with its configuration
  migration (needs the Bureau's Connexions by type, ux-overhaul.md phase 3).
- The Bureau reads format 2 and `/api/modules/v2`; then the adapters
  (`toCatalogModule`, the server's v1 view) go.
- The built-in manifests shipped with nixontabd (not only the site).
- M3 to M5.

## Tests

### Covered

- `node --experimental-strip-types tests/catalog.mjs`: the validator refuses
  bad manifests (format, id without publisher, unknown kind/type/runs, a
  provider without type, a select without options, an unknown value type, a
  secret without consumers, a bad host); every manifest valid against
  `module.schema.json` (format 2) and the index against `index.schema.json`;
  ids match `<publisher>/<name>` directories, every directory listed; unique
  params and legacy ids; values before secrets; `instances.idParam` is a value
  param; `{…}` in a secret is the idParam, in `network` a value param; `when`
  names a select and one of its options; select defaults are options; the
  adapted catalogue equals `tests/fixtures/catalog-v1.json`; the manifests are
  kept in order; broken manifests are refused.

### Not covered

- The Bureau and `~/.session-config/` in a browser with the new loader (same
  data as before, by the test above; not run in Chromium).
- The rest of M1, and M2 to M5.
