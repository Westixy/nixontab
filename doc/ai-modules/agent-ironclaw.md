# IronClaw

**Status:** planned
**Type:** `agent`
**Scope:** user
**Code:** none yet

## Index
<!-- index -->
- L22: TL;DR
- L29: Parameters
- L37: Technical documentation
- L43: Dependencies
- L48: Known problems
- L53: TODO
- L57: Tests
  - L59: Covered
  - L63: Not covered

<!-- /index -->

## TL;DR

[IronClaw](https://github.com/nearai/ironclaw) (Rust, NEAR AI) as an agent
running **inside the VM** as a service: it survives the tab (with suspend
and server sessions), has memory, routines, MCP and WASM tools. Its release
ships an `aarch64-unknown-linux-musl` static binary.

## Parameters

| Parameter | Kind | Required | Description |
|---|---|---|---|
| `llm` | module<`llm-provider`> | yes | Reached through `llm.internal`: no key in the VM |
| `persona` | value | no | Baloo by default |
| `tools` | module<`mcp`>[] | no | MCP servers |

## Technical documentation

Planned: package the musl binary; a systemd user service with SQLite
storage on the persisted state; its WebUI on the guest's loopback, shown in
the page through a port proxy (`vm.fetch`); its LLM calls to `llm.internal`.

## Dependencies

- Functionalities: **LLM endpoint**, **Persistence**, a port proxy (TODO).
- Modules: `llm-provider`, `mcp`.

## Known problems

- Its Docker sandbox cannot run in the guest; its credential store must not
  hold the LLM key (llm.internal instead).

## TODO

- Spike: start, memory use, one turn with a shell tool.

## Tests

### Covered

- None.

### Not covered

- Everything.
