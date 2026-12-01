# IronClaw

**Status:** partial (its WebUI is Baloo's window when the assistant's engine is IronClaw; Baloo's persona not handed to it yet)
**Type:** `agent`
**Scope:** user
**Code:** `nix/ironclaw.nix` (the package, `ironclaw serve`), `ui/src/ironclaw.ts` (start it, its login), `ui/src/main.ts` (Baloo's window), `ui/src/portproxy.ts`, `server/src/proxy.rs` (framing for the user's page); the engine is the `engine` param of `mowgli/assistant`

## Index
<!-- index -->
- L22: TL;DR
- L29: Parameters
- L37: Technical documentation
- L92: Dependencies
- L97: Known problems
- L102: TODO
- L109: Tests
  - L111: Covered
  - L117: Not covered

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

**Baloo's window (done 2026-12-01, `ui/src/ironclaw.ts`, `ui/src/baloo.ts`; the frame: baloo-window.md)**:
with the assistant's engine set to IronClaw (Réglages › Assistant, applied at
the next start), Baloo's window starts `ironclaw serve --host 127.0.0.1 --port
3000` in the VM if nothing answers there (detached, from the home, its log in
`~/.cache/ironclaw-serve.log`), reads its login token from
`~/.ironclaw/reborn/webui-token` (made by its onboarding; at least 32 bytes,
it is also its session-signing key) and opens `/login?token=…` through the
port proxy. IronClaw refuses frames (`X-Frame-Options: DENY`, CSP
`frame-ancestors 'none'`): the proxy drops the first and sets the second to
the user's page only (port-proxy.md). Tested: `tests/ui-baloo.mjs`.

**Findings for the persona (to do)**: IronClaw reads `SOUL.md`, `AGENTS.md`,
`USER.md`, `IDENTITY.md`, `SYSTEM.md`, `MEMORY.md`, `HEARTBEAT.md`,
`BOOTSTRAP.md` from its workspace, kept in its database
(`~/.ironclaw/reborn/local-dev/reborn-local-dev.db`, written through its
workspace operations: write, append, patch, import, profile_update), not as
plain files; its base prompt is `local-dev/system/prompts/default-system.md`
("You are IronClaw Agent…"), written at start. Handing it Baloo's character
sheet (`~/.session-config/personality.md`) and the directives means using
that workspace API (its HTTP API or a CLI path), to find.

**Was planned**: a service with its WebUI, shown in a window of the Bureau
through the port proxy.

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

- Baloo's persona and the directives into its workspace (findings above).
- (Done: the default engine of Baloo's window, baloo-window.md; the persona still to hand over.)
- A module (persona, MCP tools).
- Its INFO logs ignore `RUST_LOG` (cosmetic).

## Tests

### Covered

- Chromium (ad-hoc): `--version`; the boot setup; one turn and a tool use
  (wrote a file) through `llm.internal`; started from the home; `ironclaw repl`
  in a pty (question → answer).

### Not covered

- Its WebUI, channels, routines, MCP; long sessions (memory).
