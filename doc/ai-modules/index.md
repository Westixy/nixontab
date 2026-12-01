# Mowgli (formerly nixontab): modules

A **module** is a functionality the user adds to their machine (an assistant,
a mail account, a git forge, an accounting…). Each has its own page here,
with the sections of the functionalities (doc/functionnalities/) plus:

- **Type**: what kind of module it is (table below). Other modules ask for a
  module **by type**, not by name: a website wants *a* `git-forge`, GitHub or
  Gitea.
- **Parameters**: what the user sets once. A parameter is a **value** (text,
  choice…), a **secret** (it goes to the vault, never into the configuration:
  doc/functionnalities/vault.md), or **another module** of a given type
  (`module<git-forge>`), possibly several (`module<mail-account>[]`).
- **Scope**: who it belongs to:
  - **user**: follows the user, on every device and session;
  - **session**: this session only (a throwaway session, a grant);
  - **orga**: shared by an organisation's users (planned: there are no
    organisations yet).

The configuration (no secrets) is saved per user on nixontabd and, as
planned, the server builds the user's image from it
(doc/functionnalities/modules.md: the module system).

Each page: **title**, **status**, **type**, **scope**, an **index with line
numbers**, **TL;DR**, **parameters**, technical documentation,
**dependencies** (functionalities and module types), **known problems**,
**TODO**, **tests** (covered / not covered). Regenerate the indexes with
`node tools/doc-index.mjs`.

## Types

| Type | Manifest `type` (D1 vocabulary) | Gives | Used by |
|---|---|---|---|
| `secret` | `secret` | one value in the vault, delivered to the programs declared for it | most modules (passwords, tokens) |
| `llm-provider` | `ai` | an LLM API with the user's key, `llm.internal` in the VM | `agent` |
| `agent` | `kind: agent` | an assistant acting on the machine | the Bureau |
| `mail-account` | `mail` | a mailbox (read, draft, send) | `agent` (Baloo), the Courrier space |
| `ssh-identity` | `ssh` | an SSH key; signs from the page, never enters the VM | `git-provider`, `deploy-target` |
| `git-provider` | `gitforge` | access to git repositories (https token or SSH) | `website` |
| `git-forge` | `gitforge` | a forge's API (repositories, pages, pull requests) | `website` |
| `deploy-target` | `host` | somewhere to publish files (FTP, SSH/rsync) | `website` |
| `website` | `website` (`kind: project`) | a site: edit, preview, publish | the Sites space |
| `accounting` | `accounting` | clients, time, invoices, payments | `agent`, the Compta space |
| `mcp` | `mcp` | an MCP server's tools for the agent | `agent` |

## Modules

| Module | Type | Scope | Status | Page |
|---|---|---|---|---|
| Secret | `secret` | user | working | [secret.md](secret.md) |
| Anthropic | `llm-provider` | user (orga planned) | working | [llm-anthropic.md](llm-anthropic.md) |
| Baloo | `agent` | user | partial | [agent-baloo.md](agent-baloo.md) |
| IronClaw | `agent` | user | partial | [agent-ironclaw.md](agent-ironclaw.md) |
| Claude Code | `agent` | user | planned | [agent-claude-code.md](agent-claude-code.md) |
| Mail account (himalaya) | `mail-account` | user | working | [mail-account.md](mail-account.md) |
| SSH key | `ssh-identity` | user | working | [ssh-key.md](ssh-key.md) |
| Git over HTTPS / SSH | `git-provider` | user | working | [git-provider.md](git-provider.md) |
| GitHub | `git-forge` | user | partial | [git-forge-github.md](git-forge-github.md) |
| FTP / SSH deploy | `deploy-target` | user | planned | [deploy-target.md](deploy-target.md) |
| Website | `website` | user | planned | [website.md](website.md) |
| Dolibarr | `accounting` | user (orga planned) | planned | [accounting-dolibarr.md](accounting-dolibarr.md) |
| MCP server | `mcp` | user / orga | planned | [mcp-server.md](mcp-server.md) |
| My secrets | `secret` | user | working | [my-secrets.md](my-secrets.md) (files and environment variables) |

Today's catalogue (one format 2 manifest per module, `ui/public/modules/mowgli/<name>/module.json`:
`mowgli/assistant`, `mowgli/himalaya`, `mowgli/dolibarr`, `mowgli/website`, `mowgli/secrets`: five modules) is typed
(`kind`, `type`, typed params) but not yet split into providers and projects (the
assistant still holds the Anthropic key, the website its FTP host); the split is a TODO of
[modules.md](../functionnalities/modules.md#todo), planned in
[module-marketplace.md](../functionnalities/module-marketplace.md) (format 2, one vocabulary of types).

The manifests use the D1 vocabulary (the second column of the Types table;
module-marketplace.md, A3); these pages keep their original type names.
Which page documents each catalogue module: `mowgli/assistant` → [agent-baloo.md](agent-baloo.md)
(engine `claude`) or [agent-ironclaw.md](agent-ironclaw.md) (engine `ironclaw`) with
[llm-anthropic.md](llm-anthropic.md) (its key); `mowgli/himalaya` → [mail-account.md](mail-account.md);
`mowgli/dolibarr` → [accounting-dolibarr.md](accounting-dolibarr.md); `mowgli/website` →
[website.md](website.md) + [deploy-target.md](deploy-target.md); `mowgli/secrets` → [my-secrets.md](my-secrets.md).
