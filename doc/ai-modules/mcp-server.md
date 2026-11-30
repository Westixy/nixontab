# MCP server

**Status:** planned
**Type:** `mcp`
**Scope:** user, or orga (a shared server)
**Code:** none yet

## Index
<!-- index -->
- L22: TL;DR
- L28: Parameters
- L36: Technical documentation
- L41: Dependencies
- L45: Known problems
- L50: TODO
- L54: Tests
  - L56: Covered
  - L60: Not covered

<!-- /index -->

## TL;DR

Tools for the agents through the Model Context Protocol: a server run in the
VM (stdio) or reached over HTTP. Other modules may come with one (e.g. the
accounting module exposing its commands as MCP tools).

## Parameters

| Parameter | Kind | Required | Description |
|---|---|---|---|
| `transport` | value: `stdio` \| `http` | yes | How the agent talks to it |
| `command` / `url` | value | yes | The command in the VM, or the URL |
| `token` | module<`secret`> | no | When the server needs one |

## Technical documentation

Planned: the agent (Baloo, IronClaw) lists the enabled `mcp` modules and
connects; stdio servers run in the VM as the user; HTTP ones go through WISP.

## Dependencies

- Modules: `agent` (consumer), `secret`.

## Known problems

- The page agent (Rig in the browser) cannot spawn stdio servers in the VM
  directly: a bridge over exec/vsock is needed.

## TODO

- Everything.

## Tests

### Covered

- None.

### Not covered

- Everything.
