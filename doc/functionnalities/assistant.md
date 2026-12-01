# Assistant

**Status:** partial (Rig agent in the page); to be retired, decided 2026-12-01: the agents are IronClaw and Claude Code in the VM, wrapped by modules (module-architecture.md, "agent engines")
**Code:** `agent/src/lib.rs`, `ui/public/agent/worker.js`, `ui/src/rpc.js`, `shell/src/agent.rs`

## Index
<!-- index -->
- L19: TL;DR
- L27: Technical documentation
- L39: Dependencies
- L44: Known problems
- L52: TODO
- L58: Tests
  - L60: Covered
  - L67: Not covered

<!-- /index -->

## TL;DR

A Rig agent compiled to WebAssembly, in a Web Worker of the page: it talks
to Claude (or an OpenAI-compatible endpoint) and acts on the VM with three
tools (run a command, read a file, write a file) as `user` (sudo for system
changes). Shown in the Bureau's right panel ("Baloo") and the workbench's
activity bar.

## Technical documentation

- Providers: `anthropic-key`, `anthropic-oauth`, `openai-compatible`; the
  credential stays in the worker's memory for the tab (the agent view's form).
- Tools call the host RPC: `vm.exec` (`bash -c` as `user`, output merged and
  truncated), `fs.read`, `fs.write`.
- `init` takes an optional `persona`: the assembled instructions
  (personality, house rules, directives, the modules' index; sessionconfig.ts).
  The worker emits `ready` after `init`.
- Preamble: NixOS aarch64 on unkernel, user `user` with sudo, network and Nix
  available, answer in the user's language.

## Dependencies

- **VM runtime** (exec), **User interface** / **Code interface** (where it
  is shown).

## Known problems

- The agent runs in the page, not in the VM: it dies with the tab. In the
  Bureau it gets the vault's `llm/anthropic` (test setup); in the code
  interface the key is still typed in the view.
- The Baloo persona (looser rules than Gaston, mail read directly) is not in
  the preamble yet.

## TODO

- Take the key from the vault (or call `llm.internal` from a guest agent).
- Baloo's persona and rules; IronClaw as an engine (in the guest,
  agent-ironclaw.md); MCP servers declared by the modules (mcp-server.md).

## Tests

### Covered

- `tests/agent-node.mjs`: the wasm against the APIs with bogus keys (each
  provider), rejected configurations.
- `tests/agent-live.mjs`: a real endpoint (Anthropic key or OpenAI-compatible),
  a simple answer and a tool call.

### Not covered

- The agent in the Bureau panel end to end.
