# Module architecture: providers and projects

**Status:** planned (direction decided by the user on 2026-12-01; design to do together)
**Code:** none yet; replaces the catalogue's first shape (now one manifest per module, `ui/public/modules/<id>/module.json`) and refines module-protocol.md. The overhaul's phases and the marketplace: [module-marketplace.md](module-marketplace.md)

## Index
<!-- index -->
- L25: TL;DR
- L33: Technical documentation
  - L35: Providers (the I/O)
  - L47: Projects (the composition)
  - L54: Decided (2026-12-01)
  - L71: Decided: agent engines, not our own agent (2026-12-01)
  - L104: Proposal: a project's directory
  - L183: From what exists
- L194: Dependencies
- L200: Known problems
- L204: TODO
- L251: Tests
  - L253: Covered
  - L257: Not covered

<!-- /index -->

## TL;DR

Two levels. **Providers** are the system's I/O: typed, each exposing an **MCP
API**, swappable (a GitHub or a GitLab is a `gitforge-provider`). **Projects**
(a website, an accounting…) **compose providers** and bring the
**directives** that say how to glue them together. Agents (Baloo, Claude
Code, IronClaw) reach everything through those MCP APIs.

## Technical documentation

### Providers (the I/O)

| Type | What it gives | First ones |
|---|---|---|
| `secret-provider` | secrets by name, permissions per consumer, **rotation** (in the interface) | the built-in vault (needs no secret itself: today's age vault); later HashiCorp Vault |
| `ai-provider` | an LLM endpoint, its secrets, the **list of models and their costs** | Anthropic (through `llm.internal`); others later |
| `gitforge-provider` | git (clone, push), **pull requests**, **issues**, one interface whatever the forge | GitHub, GitLab |
| (to confirm) `mail-provider`, `host-provider` (SSH/deploy), `storage-provider`… | the other I/O of today's modules | himalaya accounts, SSH hosts, kDrive |

A provider's secrets come from a `secret-provider` (by reference), never from
its own configuration.

### Projects (the composition)

A project names the providers it uses (by type, chosen by the user) and adds
directives: how they fit together, what an agent may do. Example, a website:
its repository on a `gitforge-provider`, its publication on a host, "Baloo
may open pull requests, never merge".

### Decided (2026-12-01)

- **Scope = access, chosen**: for each provider and project, the owner picks
  who has access to what (users, later an organisation), not a fixed
  user/session/orga level.
- **A project lives in its directory**: its state and its configuration
  (which providers, its directives) are files inside it; versionable, readable
  in the code interface.
- **A provider's code is a plain Nix derivation**: so providers can be taken
  from the web (a flake reference, a URL) as easily as a package. Its manifest
  (type, MCP API, the secrets and network it needs) comes with it.

- **Trust in providers from the web is the user's risk** (their choice, shown
  as such). Alongside, **flakeBOM and flakeAudit** are added, in test, to the
  generation of the base images: a bill of materials of what goes into an
  image, and an audit of it.

### Decided: agent engines, not our own agent (2026-12-01)

nixontab stops writing an agent. It **runs existing ones in the VM and wraps
them**: an `agent` module does the connection (login, keys), the lifecycle
(start, stop, survive the tab), the persona, the MCP tools and the guard rails;
the agent's own interface does the conversation.

| Engine | For | Interface | LLM access | Page |
|---|---|---|---|---|
| **IronClaw** | the non-technical user (Baloo) | its WebUI (`ironclaw serve`, 127.0.0.1:3000, a token login) in a window of the Bureau, through the port proxy | `llm.internal`: no key in the VM | [agent-ironclaw.md](../ai-modules/agent-ironclaw.md) |
| **Claude Code** | the code interface, a user with a Claude plan | **Remote Control**: claude.ai/code or the Claude app drive the session running in the VM | the user's claude.ai login (`claude auth login`, wrapped by the module) | [agent-claude-code.md](../ai-modules/agent-claude-code.md) |

- **The Bureau stays the home**: Réglages, Connexions, the vault, projects.
  An engine is configured there and opened from there.
- **The Rig agent in the page (agent/, assistant.md) is retired** once the
  IronClaw window works; until then it stays as it is.
- **Personas are engine-neutral**: `~/.session-config/personality.md` and the
  directives (module-protocol.md) are written as files; each module hands them
  to its engine (IronClaw's identity files, Claude Code's `CLAUDE.md` /
  output style).
- **Guard rails are technical where the engine allows it**: Claude Code's
  `PreToolUse` hooks and `permissions.deny` on sending/publishing tools;
  IronClaw's tool approvals in its WebUI.
- **The port proxy comes first** (vm-runtime.md): it opens IronClaw's WebUI,
  the sites' preview and any guest web app.
- **Consequence for Claude Code**: Remote Control needs a claude.ai
  subscription login and does not work when `ANTHROPIC_BASE_URL` points away
  from api.anthropic.com or with `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC`
  (code.claude.com/docs/en/remote-control). So Claude Code leaves
  `llm.internal`, and its OAuth credentials live in the VM while it runs: the
  one exception to "no LLM key in the VM", the user's own login, kept in the
  vault between sessions.

### Proposal: a project's directory

A project is a plain directory (usually a git repository) under
`~/projects/<name>/`. Its configuration and its glue directives are files in
it, edited by hand or by the Bureau; what the system generates or keeps is
under `.nixontab/`.

```
~/projects/mon-site/
├── project.toml          the project: providers it uses, their settings (never a secret)
├── AGENTS.md             the glue directives, for every agent (CLAUDE.md → AGENTS.md, a link)
├── directives/*.md       more directives, when AGENTS.md gets long (optional)
├── …                     the project's own content (the site's sources, the accounting's files)
└── .nixontab/
    ├── providers.lock    each provider resolved: its derivation, version, hash (the BOM's input)
    ├── mcp.json          generated: the providers' MCP servers for this project
    ├── state/            the project's state kept by the system (deploy history, agent notes); git-ignored unless the project opts in
    └── log/              what agents did here (tool calls, effects); git-ignored
```

`project.toml`, for a website:

```toml
name = "mon-site"
description = "Le site de l'association, publié sur le VPS."

# Providers by role: the role is how directives and tools name them.
[providers.repo]
type = "gitforge"
use = "github"                 # one of the user's providers of this type
repository = "Westixy/mon-site"

[providers.host]
type = "host"
use = "quizz-vps"
path = "/var/www/mon-site"

[providers.ai]
type = "ai"
use = "anthropic"
model = "claude-sonnet-5-5"

# Secrets are never here: each provider gets its own from the secret-provider.
```

`AGENTS.md`, the glue:

```markdown
# mon-site
- Sources in `src/`, built with `npm run build` into `dist/`.
- Changes go through a pull request on `repo`; never push to main, never merge.
- Publishing = `dist/` to `host` (rsync), only after the pull request is merged and the user says yes.
```

**Versioning `state/` is the user's choice, off by default** (decided):
`[state] versioned = false` in `project.toml`. Off, `.nixontab/state/` and
`log/` are git-ignored and kept with the user's persisted home; on, `state/` is
committed (with the risks: noisy history, conflicts between sessions, a
sensitive extract pushed). Either way, what is a deliberate decision can be
promoted to a versioned file (`NOTES.md`, `docs/decisions/`) through a commit or
a pull request, like code.

Why this shape:

- **Everything is a file**, so a project can be versioned, shared, copied, read
  in the code interface, and edited without the Bureau.
- **`AGENTS.md`** is the convention agents already read (with `CLAUDE.md` as a
  link): Claude Code and IronClaw opened in the directory get the directives as
  they are; Baloo gets them through the session-config.
- **`.nixontab/mcp.json`** gives every agent the same tools; for Claude Code it
  is also written as `.mcp.json` (its own convention), generated, git-ignored.
- **`providers.lock`** pins what the project runs (like a `flake.lock`): the
  input of flakeBOM / flakeAudit, and what "trust is the user's risk" refers to.
- **Roles** (`repo`, `host`) decouple directives from products: switching from
  GitHub to GitLab changes `use`, not `AGENTS.md`.
- The user's providers themselves (their instances, settings) live in the
  user's configuration (`~/.config/nixontab/providers/`, mirrored on the
  server), not in projects: a project only refers to them.

### From what exists

| Today | Becomes |
|---|---|
| vault (age, per user), `nixontab-secret` | the built-in `secret-provider` |
| `llm.internal`, the Anthropic key | an `ai-provider` |
| GitHub device flow, git credentials | a `gitforge-provider` |
| mail (himalaya), SSH key | providers (types to confirm) |
| "Sites", "Compta" | projects |
| the base protocol directive | stays: common to every agent |

## Dependencies

- module-protocol.md (manifests, directives, the session-config tree), vault,
  guest-secrets, llm-endpoint, github, assistant, ux-overhaul (Connections =
  providers, spaces = projects).

## Known problems

- None yet (design).

## TODO

- The port proxy (vm-runtime.md), then the IronClaw window and the Claude
  Code module (agent engines above); retire the Rig agent after.

Decided on 2026-12-01 (the owner, question by question; the marketplace's
own D1–D11 are in [module-marketplace.md](module-marketplace.md#owner-decisions-decided-2026-12-01)):

- **Effects are not "yolo"**: access stays open (whoever has a provider or a
  project uses all of it), but sending, publishing, pushing and paying pass a
  **technical confirmation** (the user's click), enforced outside the prompt:
  the MCP gateway, Claude Code's hooks, IronClaw's approvals.
- **Server-usable secrets, by opt-in per secret**: with the key held by the
  user, they can mark a secret "usable by the server" (encrypted to the
  server's key too) so routines and deploys run without a tab; the rest
  stays unreadable there.
- **Provider code on the server, marketplace included** (D5): needs a server
  sandbox per provider.
- **flakeBOM / flakeAudit**: open tools, report only (D6).
- **LLM usage: the user's own key** (or their Claude plan for Claude Code);
  `llm.rs` meters it with a monthly cap the user sets, a warning at 80 %.
- **GitHub: a GitHub App** (per-repository access, short-lived tokens), not
  the OAuth App: github.md's "register the OAuth App" becomes "register the
  GitHub App".
- **Vocabulary** (D1) and **`.mowgli/`** (D8) for the project directory.
- **MCP servers run in the VM**, next to the agents. An `mcp` module may
  also point to a remote MCP server (a URL outside, HTTP through WISP, its
  token from the vault): the server is elsewhere, the connection is the VM's.

Still open, for the design session:

- Access rules' later shape (per provider, per project, per tool, sharing).
- Where the BOM/audit runs in the image build (tools decided: D6).
- Providers from the web: how the risk is shown to the user (the manifest's
  permissions before enabling), updates.
- The `secret-provider` interface: get, list, put, rotate, and the permission
  model (which consumer may read which secret) — today's per-program rule.
- `ai-provider`: where the model list and costs come from (provider API, a
  catalogue); the budget is the user's monthly cap (decided above).
- `gitforge-provider`: the common interface (repos, PRs, issues) and how
  forge-specific features show.
- The layout of a project's directory: **proposed above**, to validate
  (its prefix is `.mowgli/`, D8).
- Migration of today's modules and of the user's saved configuration: planned
  in [module-marketplace.md](module-marketplace.md) (A6), with the marketplace
  (sources, listings, `providers.lock`, trust tiers) and its owner decisions.

## Tests

### Covered

- None (design).

### Not covered

- Everything.
