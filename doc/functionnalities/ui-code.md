# Code interface

**Status:** working
**Code:** `ui/src/workbench.ts`, `ui/src/terminal.ts`, `ui/src/fsguest.ts`, `ui/src/rpc.js`, `ui/src/agent.css`

## Index
<!-- index -->
- L19: TL;DR
- L26: Technical documentation
- L51: Dependencies
- L55: Known problems
- L61: TODO
- L65: Tests
  - L67: Covered
  - L72: Not covered

<!-- /index -->

## TL;DR

The "code" interface: a VS Code workbench (monaco-vscode-api) on the VM:
explorer and editor on `nixontab:/home/user`, terminals (one guest pty each),
search, and the assistant in the activity bar. Chosen in the boot menu
(Interface → Code) or from the Bureau ("Mode code").

## Technical documentation

- Loaded only in code mode (`import('./workbench')`): the Bureau does not
  pay for Monaco.
- `GuestFileSystem` (`nixontab://`): stat/readdir/read/write/mkdir/delete/
  rename through `exec` as `user` (paths as arguments, never in the script).
- `GuestTerminalBackend`: `vm.openPty()` (a login shell), resize, signals;
  input queued until the VM is up.
- `~/.session-config/` is written at the start (module-protocol.md): the
  session's whole configuration, readable here as files.
- The workbench is the **Code window** of the window manager
  (window-manager.md): opened from the Bureau ("Mode code") or the palette, next
  to the Bureau, on the same VM (no reload).
- **Claude Code** in the terminal: `claude` (nixpkgs, unfree, allowed for it
  only; auto-update and non-essential traffic off). It talks to `llm.internal`
  (`ANTHROPIC_BASE_URL`) with the placeholder key `added-by-nixontab`; the
  server adds the user's key, never in the VM (llm-endpoint.md). A boot service
  (`nixontab-claude-defaults`) approves that key and skips the onboarding in
  `~/.claude.json`, adding to the user's settings without overwriting them.
  About 4 s to start, ~20 s for a first one-line answer (Node on the JIT CPU).
- **IronClaw** in the terminal: `ironclaw repl` / `ironclaw run --message`,
  on `llm.internal` too (doc/ai-modules/agent-ironclaw.md).
- `rpc.js`: the host API for the agent worker and apps (`fs.read`,
  `fs.write`, `vm.exec`, `agent.*`), over postMessage.

## Dependencies

- **VM runtime**, **Assistant**.

## Known problems

- File watching is not implemented (the explorer does not see changes made
  in a terminal until refreshed).
- Large files go through exec stdout (no streaming).

## TODO

- A watcher (inotify in the guest over vsock).

## Tests

### Covered

- `tests/ui-smoke.mjs`: the workbench loads, a terminal opens, the explorer
  lists the home, exec and network work (run with the code interface).

### Not covered

- Editing and saving a file through the explorer; rename/delete.
