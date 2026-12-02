# Anthropic

**Status:** working
**Type:** `llm-provider`
**Scope:** user (one key per user; per organisation planned)
**Code:** `server/src/llm.rs`, `core/nix/guest.nix` (env), `ui/src/vault.ts` (`llmGrant`), `ui/public/modules/mowgli/assistant/module.json` (legacy id `assistant`, today)

## Index
<!-- index -->
- L22: TL;DR
- L29: Parameters
- L36: Technical documentation
- L44: Dependencies
- L49: Known problems
- L54: TODO
- L60: Tests
  - L62: Covered
  - L67: Not covered

<!-- /index -->

## TL;DR

Claude for the machine and its agents, with the user's API key kept in the
vault (`llm/anthropic`). In the VM it is `http://llm.internal/anthropic`: the
server adds the key, the VM never sees it. For now the page's agent also
reads the key from the vault (test setup).

## Parameters

| Parameter | Kind | Required | Description |
|---|---|---|---|
| `apiKey` | secret (`llm/anthropic`) | yes | The API key (console.anthropic.com) |
| `model` | value | no | Default model for the agents (`claude-sonnet-5-5`) |

## Technical documentation

- Guest: `ANTHROPIC_BASE_URL=http://llm.internal/anthropic`, a dummy
  `ANTHROPIC_API_KEY`; nixontabd forwards to `api.anthropic.com` with the
  key (doc/functionnalities/llm-endpoint.md).
- Page agent (test setup): the Bureau reveals `llm/anthropic` and configures
  the agent worker with it (agent-baloo.md).

## Dependencies

- Functionalities: **LLM endpoint**, **Vault**, **Network (WISP)**.
- Modules: `secret` (the key).

## Known problems

- The page agent holds the key in the worker's memory (test setup).
- No usage limits or accounting.

## TODO

- Organisation keys (scope orga).
- Quotas; an OpenAI-compatible sibling (`llm-openai`): see
  [llm-endpoint.md](../functionnalities/llm-endpoint.md#todo).

## Tests

### Covered

- Bun + nixontabd: from the VM, a real Claude answer through `llm.internal`;
  the key nowhere in the guest; the access log.

### Not covered

- Streaming; a user-held vault key.
