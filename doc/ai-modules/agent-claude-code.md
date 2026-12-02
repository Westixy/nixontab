# Claude Code

**Status:** partial (Baloo's window runs it in a terminal through `llm.internal`, with Baloo's CLAUDE.md: baloo-window.md; Remote Control and the login flow planned)
**Type:** `agent`
**Scope:** user
**Code:** `nix/full.nix` (the package, its defaults), `core/nix/guest.nix` (its environment)

## Index
<!-- index -->
- L22: TL;DR
- L30: Parameters
- L38: Technical documentation
- L59: Dependencies
- L65: Known problems
- L72: TODO
- L80: Tests
  - L82: Covered
  - L87: Not covered

<!-- /index -->

## TL;DR

Claude Code running **in the VM**, driven from **Remote Control**
(claude.ai/code or the Claude app): the code interface's agent, for a user
with a Claude plan. The module wraps the login (`claude auth login`), starts
and stops the session, hands it the persona and the directives, and sets its
guard rails. It does not draw a chat: Anthropic's apps do.

## Parameters

| Parameter | Kind | Required | Description |
|---|---|---|---|
| `account` | the user's claude.ai login | yes | Through the module's login flow; credentials kept in the vault |
| `persona` | value | no | A personality (personas.ts); none by default in code mode |
| `tools` | module<`mcp`>[] | no | MCP servers, as the project's `.mcp.json` |

## Technical documentation

- **Login**: the module runs `claude auth login` in the VM (check the exact
  subcommand against the installed version), shows its URL in the Bureau, the
  user signs in and pastes the code back. The credentials file
  (`~/.claude/.credentials.json`) is saved to the vault (a `claude/*` name the
  guest declares for Claude Code only) and restored at the next session start.
- **Remote Control**, from the docs (code.claude.com/docs/en/remote-control):
  outbound HTTPS only, no port to open; needs a claude.ai subscription (Pro,
  Max, Team, Enterprise), not an API key; unavailable when `ANTHROPIC_BASE_URL`
  is not api.anthropic.com or with `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC`.
  So for Claude Code the module unsets both (today in `core/nix/guest.nix`); the
  rest of the VM keeps `llm.internal`.
- **Persona and directives**: `~/.claude/CLAUDE.md` (or an output style)
  generated from `~/.session-config/` (personality, house rules, the user's
  and session's directives); a project's `AGENTS.md` through its `CLAUDE.md`
  link (module-architecture.md).
- **Guard rails, technical**: `permissions.deny` / `ask` and a `PreToolUse`
  hook on the tools that leave the machine (send, publish, push), in the
  machine's managed settings; the effects of module-protocol.md.

## Dependencies

- Functionalities: **Vault**, **Guest secrets** (the credentials), **Module
  protocol** (directives), **Persistence**.
- Modules: `mcp`.

## Known problems

- The user's claude.ai credentials are in the VM while it runs: the one
  exception to "no LLM key in the VM" (llm-endpoint.md). Any process of the
  VM can read them (`user` has sudo).
- Usage goes to the user's Claude plan, not to nixontab's metering.

## TODO

- The login wrapper and the vault round trip; the Remote Control start/stop in
  the Bureau (the session link, its state).
- The environment split: Claude Code without `ANTHROPIC_BASE_URL` and
  `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC`.
- Generated `CLAUDE.md`, settings and hooks from `~/.session-config/`.

## Tests

### Covered

- None for this module (Claude Code through `llm.internal` in the terminal:
  llm-endpoint.md).

### Not covered

- Everything above.
