# Baloo

**Status:** partial (wired in the Bureau with the vault's key; the agent still runs in the page). Decided 2026-12-01: Baloo becomes a persona of IronClaw, and the page's Rig agent is retired once IronClaw's window works (module-architecture.md, "agent engines")
**Type:** `agent`
**Scope:** user
**Code:** `agent/src/lib.rs` (persona), `ui/src/personas.ts`, `ui/public/agent/worker.js`, `shell/src/agent.rs`, `ui/src/desk.ts`

## Index
<!-- index -->
- L22: TL;DR
- L30: Parameters
- L41: Technical documentation
- L57: Dependencies
- L63: Known problems
- L68: TODO
- L74: Tests
  - L76: Covered
  - L80: Not covered

<!-- /index -->

## TL;DR

The Bureau's assistant, Baloo (the bear from The Jungle Book): relaxed and
effective, **more permissive than a butler** (he reads mail, files, sites,
accounts without asking) but he **asks before anything leaves the machine
or cannot be undone** (sending, publishing, validating an invoice, paying,
deleting). Answers in the user's language.

## Parameters

| Parameter | Kind | Required | Description |
|---|---|---|---|
| `llm` | module<`llm-provider`> | yes | The model's provider (Anthropic for now) |
| `model` | value | no | Overrides the provider's default model |
| `persona` | value: `baloo` \| `sobre` | no | Baloo (default) or a plain, factual variant |
| `mail` | module<`mail-account`>[] | no | Mailboxes he may read and draft in |
| `accounting` | module<`accounting`> | no | The accounting he works with |
| `tools` | module<`mcp`>[] | no | Extra tools (MCP servers) |

## Technical documentation

- The agent: Rig compiled to wasm in a Web Worker (doc/functionnalities/assistant.md);
  `init` takes `{ type, apiKey, model, persona }`; the persona is added to
  the base preamble (the machine, the user, sudo, Nix).
- The persona (`personas.ts`, en/fr): house rules above; mail through
  himalaya (`envelope list`, `message read`); secrets through
  `nixontab-secret`, never printed.
- The worker emits `ready` after `init`, so the agent view switches to the
  chat when the page configures it.
- Wiring: when the Assistant module is on and `llm/anthropic` is in the vault,
  the Bureau configures the agent (no form) with the assembled instructions:
  personality, house rules, user and session directives, the modules' index
  (`refreshSession`, desk.ts). Personalities: Baloo (default), Sobre, Mentor,
  Express (personas.ts).

## Dependencies

- Functionalities: **Assistant**, **VM runtime** (tools), **Vault**,
  **User interface**.
- Modules: `llm-provider`, optionally `mail-account`, `accounting`, `mcp`.

## Known problems

- Runs in the page: it stops with the tab.
- The "ask before" rules are in the prompt only (no technical gate).

## TODO

- A technical confirmation for sending/publishing: see
  [module-protocol.md](../functionnalities/module-protocol.md#todo).
- Run it in the VM (or IronClaw) to survive the tab.

## Tests

### Covered

- `tests/agent-node.mjs`, `agent-live.mjs`: the agent wasm (without persona).

### Not covered

- The persona and its rules; the Bureau wiring.
