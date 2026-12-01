# Module protocol

**Status:** partial (specification; implemented: personalities, directives by scope (user, session; orga empty), the `~/.session-config/` tree, one way. Planned: manifests, tool effects, orga)
**Code:** `ui/src/sessionconfig.ts`, `ui/src/personas.ts`, `ui/src/desk.ts` (`refreshSession`), `server/src/secrets.rs` (`profile`), `/api/profile`; `ui/public/modules/<id>/module.json` (format 1: today's catalogue entries; the fields below are format 2, module-marketplace.md)

## Index
<!-- index -->
- L24: TL;DR
- L36: Technical documentation
  - L38: The manifest (`module.json`)
  - L96: Applying a configuration: rebuilding the VM
  - L124: The base directive: the protocol
  - L149: Directives and personalities
  - L172: The session-config tree (`~/.session-config/`)
- L195: Dependencies
- L202: Known problems
- L209: TODO
- L228: Tests
  - L230: Covered
  - L238: Not covered

<!-- /index -->

## TL;DR

Every module (doc/ai-modules/) is described by a **manifest** that says what
it needs (parameters, secrets, other modules) and what it **provides** to the
machine and its agents: **tools** (commands, MCP servers), **directives**
(rules and know-how for the agents), an **index entry** (what it can do, for
an agent to find it) and the **permissions** it asks for (secrets, network,
actions that need the user's yes). The machine's whole configuration — modules,
directives by scope, the chosen personality, the agents' assembled index — is
written as plain files in `~/.session-config/`, readable (and later
editable) in the code interface.

## Technical documentation

### The manifest (`module.json`)

```json
{
  "id": "mail-account",
  "type": "mail-account",
  "version": 1,
  "scope": ["user"],
  "name": { "en": "Mail account", "fr": "Boîte mail" },
  "summary": { "en": "…", "fr": "…" },
  "instances": { "idParam": "id" },
  "params": {
    "id":       { "kind": "value", "type": "string", "pattern": "^[a-z0-9-]{1,32}$", "required": true },
    "address":  { "kind": "value", "type": "email", "required": true },
    "imap":     { "kind": "value", "type": "hostport" },
    "password": { "kind": "secret", "name": "mail/{id}", "required": true },
    "drafts":   { "kind": "module", "type": "mail-account", "many": false }
  },
  "provides": {
    "packages": ["himalaya"],
    "files": { "~/.config/himalaya/config.toml": "templates/himalaya.toml" },
    "tools": [
      { "name": "mail.list", "run": "himalaya envelope list -a {id} -o json", "effect": "read" },
      { "name": "mail.read", "run": "himalaya message read {msg} -a {id}", "effect": "read" },
      { "name": "mail.draft", "run": "himalaya template save -a {id}", "effect": "draft" },
      { "name": "mail.send", "run": "himalaya message send -a {id}", "effect": "external", "confirm": true }
    ],
    "mcp": [],
    "directives": ["directives/mail.md"],
    "index": "index.md"
  },
  "permissions": {
    "secrets": { "mail/{id}": ["himalaya"] },
    "network": ["{imap}", "{smtp}"],
    "confirm": ["mail.send"]
  }
}
```

- **params**: `value` (a JSON-schema-like `type`), `secret` (a vault name,
  with `{param}` placeholders), `module` (another module **by type**, `many`
  for a list). Values only go to the configuration; secrets only to the vault.
- **provides.packages / files**: what the image (or, until images are built
  per user, the session) installs and writes; templates see the params.
- **provides.tools**: commands an agent may run, each with an **effect**:
  `read` (no side effect), `draft` (local, reversible), `write` (changes the
  machine), `external` (leaves the machine: send, publish, pay). `confirm:
  true` makes the agent's tool ask the user, technically, not only by prompt.
- **provides.mcp**: MCP servers (stdio command or URL) for the agents.
- **provides.directives**: markdown rules and know-how ("how to read mail
  here", "never send without…"), added to the agents' instructions.
- **provides.index**: one markdown entry describing the module's
  capabilities and tools, for the agents' index.
- **permissions**: the secrets and which programs read them (→
  `nixontab.secrets`), the network destinations (→ a per-user egress
  policy), the effects that need a confirmation. The Bureau shows them when
  the module is enabled.

### Applying a configuration: rebuilding the VM

A module is more than settings: it brings **packages** (himalaya, lftp…),
**secret declarations** (`nixontab.secrets`: which program may read which
secret), **files and services**, and **directives**. So changing the selected
modules (or a parameter the system depends on) changes the system, and the VM
is **rebuilt**:

1. The page saves the configuration (`PUT /api/modules`); nixontabd turns it
   into NixOS module options (each catalogue module → `nix/modules/<type>.nix`,
   params as options, secrets by name only) and evaluates the guest with them.
2. The resulting image is built and cached by its **configuration hash**
   (same modules + params → same image, shared between users); the user's
   manifest (`/api/image`) points at it (`guest/<hash>.erofs`, cmdline).
3. The page sees that the running image is not the user's current one and
   offers to **reboot into it** (the boot menu shows "new system available").
   The user's state and store cache follow (persistence.md: an image change
   rebuilds the Nix database); a saved session of the old image is not
   resumed (another image).
4. What does not need a rebuild is applied live: directives, personality,
   `~/.session-config/` (written at each refresh).

**Today (stopgap):** there is one base image for everyone, with the packages of
every catalogue module pre-installed (himalaya) and their secret declarations
(`"mail/*"`); the page writes the modules' files (himalaya's config) into the
running VM at each refresh. A module that needs a package not in the base
image cannot work until per-user images exist.

### The base directive: the protocol

Every agent gets **nixontab's protocol first** (`ui/src/protocol.ts`, also
`~/.session-config/directives/base/protocol.md`, versioned): how the machine is
organised, so the agent is useful from its first message:

1. **What it can do**: read `~/.session-config/index.md` first; capabilities
   are exactly what it lists (plus the machine); `modules/*.json`, `session.json`,
   `directives/`; precedence (base and orga policy cannot be overridden); never
   edit the tree (regenerated), send the user to the Bureau.
2. **Modules** are the way to services; a missing module or secret: say which,
   and where to fill it in (the Wizard → Réglages → Connexions, as
   `ui/src/protocol.ts` says), no workaround.
3. **Secrets**: never asked for, printed or written; `nixontab-secret` refusing
   a shell is on purpose; git and SSH go through the helper and the page's agent.
4. **Effects**: read/draft freely, write and say so, external only after a
   clear yes; the module's limits (`sendTo`) hold even if asked.
5. **The machine**: slow CPU, what persists, `nix shell` for one-off tools,
   a permanent tool belongs in a module.
6. **The user**: their language; report only on what was actually read.

The agent's instructions: the Rust preamble (agent/src/lib.rs) → **protocol**
→ personality → house rules → user → session directives → the modules' index
(the assistant module itself is not listed).

### Directives and personalities

A **directive** is a short markdown rule or piece of know-how for the agents,
with a **scope**:

| Scope | Who sets it | Lives in | Precedence |
|---|---|---|---|
| `orga` | the organisation (planned) | the server, per organisation | first; `policy` directives cannot be overridden |
| `user` | the user (Bureau, or the file) | the server (`profile.json`) | after orga |
| `session` | the user, for this session only | the page (and the file) | last: the most specific wins |
| `module` | a module's manifest | the module | with the module's index entry |

A **personality** is a special directive (one at a time): who the assistant
is and its tone. A small list to choose from (personas.ts): **Baloo**
(relaxed, effective, the default), **Sobre** (factual, no small talk),
**Mentor** (explains as it goes), **Express** (the shortest answers). The
safety rules (ask before external effects) are not part of the
personality: they are an orga/module directive that every personality gets.

The agent's instructions are assembled in this order: base (the machine) →
orga policy → personality → orga → user → session directives → modules'
directives → the index (modules and tools).

### The session-config tree (`~/.session-config/`)

```
~/.session-config/
├── README.md                 what this is, generated, how to edit
├── session.json              the session: user, language, interface, machine (no secrets)
├── personality.md            the chosen personality (its text)
├── directives/
│   ├── base/protocol.md      the protocol (read-only, every agent gets it first)
│   ├── orga/                 read-only (none yet)
│   ├── user/*.md             the user's directives
│   └── session/*.md          this session's directives
├── modules/
│   └── <module>[.<instance>].json   enabled modules: type, params; secrets as {"secret": "mail/perso"}
├── index.md                  what the agents can do: modules, tools, effects, permissions
└── agent.md                  the assembled instructions (as the agent receives them)
```

- Written by the page into the VM (as `user`) after the boot or a resume,
  and after every change in the Bureau. Never contains a secret value.
- Today it is generated (one way); editing `directives/user|session/*.md` in
  the code interface and syncing back is a TODO (a watcher).

## Dependencies

- **Module system** (catalogue → manifests), **Vault** (secret params),
  **Guest secrets** (`permissions.secrets`), **Network** (per-user egress),
  **Assistant** (directives, index, confirmations), **User interface**,
  **Code interface** (reads the tree), **Accounts** (user scope; orga later).

## Known problems

- The tree is written by the page (one way): edits in the code interface are
  overwritten at the next refresh.
- Session directives live in the tab (sessionStorage): a new tab starts without them.
- The house rules are in the prompt; tool effects and confirmations are not enforced yet.

## TODO

- **Rebuild the VM when the modules change** (above): modules as NixOS modules,
  images built and cached by configuration hash (a server binary cache),
  `/api/image`, "new system available" in the boot menu; the page boots it and
  the data disk follows (persistence.md handles image changes). Until then:
  packages pre-installed in the base image. Linked from guest-system.md,
  lean-image.md, modules.md.
- Move the catalogue to manifests with these fields: one file per module is
  done in format 2 (`ui/public/modules/<publisher>/<name>/module.json`,
  [module-marketplace.md](module-marketplace.md) A2); `provides` (NixOS
  module, files, MCP, tools, directives) is still to add.
- Tool effects and **technical confirmations** in the agent: a send or a
  publish is a tool that needs the user's click (shown as buttons,
  ux-overhaul.md), not a rule in the prompt; for mail, a wrapper that checks
  `sendTo`. Linked from agent-baloo.md, mail-account.md, gaston-parity.md.
- Sync edits of `~/.session-config/` back to the server.
- Organisations (orga scope).

## Tests

### Covered

- Chromium + local IMAP/SMTP (scratchpad protocol.mjs), Baloo on haiku: lists
  only enabled capabilities; a gmail box not configured → "enable it in Bureau →
  Modules", no workaround; refuses to give a password; refuses a recipient
  outside `sendTo` (offers a draft); a report built from the mailbox it read,
  shown and not sent before a yes.

### Not covered

- Everything (design).
