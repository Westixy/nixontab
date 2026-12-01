# IronClaw

**Status:** partial (in the terminal of the code interface; not yet a service with its WebUI)
**Type:** `agent`
**Scope:** user
**Code:** none yet

## Index
<!-- index -->
- L22: TL;DR
- L29: Parameters
- L37: Technical documentation
- L72: Dependencies
- L77: Known problems
- L82: TODO
- L88: Tests
  - L90: Covered
  - L96: Not covered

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

**In the terminal (done)** — `nix/ironclaw.nix`:

- Upstream's static `aarch64-unknown-linux-musl` release 1.4.1 (not in
  nixpkgs), checked against its published sha256; 139 MB, starts in 0.5 s.
- `ironclaw` is a wrapper: started from the home (its workspace would overlap
  its skills: "workspace root must not overlap default skill root"), it works
  in `~/ironclaw`.
- A boot service (`nixontab-ironclaw-setup`, as `user`), only when
  `~/.ironclaw/reborn/config.toml` does not exist: `ironclaw onboard
  --no-service`, then its `[llm.default]` slot set to `anthropic`, `base_url =
  http://llm.internal/anthropic`, `api_key_env = ANTHROPIC_API_KEY` (the
  placeholder of the environment), model `claude-sonnet-5-5`. The real key is
  added by the server (llm-endpoint.md); IronClaw's encrypted store only ever
  holds the placeholder. The user's own configuration is never touched.
- Use: `ironclaw repl` (interactive), `ironclaw run --message "…"` (one turn).

**Planned (decided 2026-12-01: the engine for the non-technical user,
module-architecture.md "agent engines")**: a service with its WebUI, shown in
a window of the Bureau through the port proxy (`vm.fetch`).

- `ironclaw serve` (`--host`, `--port`, or `[webui].listen_host` /
  `listen_port`): 127.0.0.1:3000 by default. Login with a bearer token
  (`~/.ironclaw/reborn/webui-token`, or `IRONCLAW_REBORN_WEBUI_TOKEN`): the
  module sets it and the page opens `/login?token=…` itself.
- Its WebUI: chat with tool calls inline, approvals of sensitive actions, tool
  permissions, memory, routines (cron, events, webhooks: the scheduler TODO),
  settings, extensions (github.com/nearai/ironclaw, docs/using/webui.mdx).
- Serving under a sub-path is not documented: give it its own origin in the
  proxy.
- The persona: Baloo's character sheet (`personality.md`) and the directives
  into its identity files (README: "Identity Files"; their names and place
  still to check in its docs).

## Dependencies

- Functionalities: **LLM endpoint**, **Persistence**, a port proxy (TODO).
- Modules: `llm-provider`, `mcp`.

## Known problems

- Its Docker sandbox cannot run in the guest; its credential store must not
  hold the LLM key (llm.internal instead).

## TODO

- Its WebUI as a page view: the port proxy, see [vm-runtime.md](../functionnalities/vm-runtime.md#todo).
- A module (persona, MCP tools).
- Its INFO logs ignore `RUST_LOG` (cosmetic).

## Tests

### Covered

- Chromium (ad-hoc): `--version`; the boot setup; one turn and a tool use
  (wrote a file) through `llm.internal`; started from the home; `ironclaw repl`
  in a pty (question → answer).

### Not covered

- Its WebUI, channels, routines, MCP; long sessions (memory).
