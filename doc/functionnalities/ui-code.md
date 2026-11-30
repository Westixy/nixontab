# Code interface

**Status:** working
**Code:** `ui/src/workbench.ts`, `ui/src/terminal.ts`, `ui/src/fsguest.ts`, `ui/src/rpc.js`, `ui/src/agent.css`

## Index
<!-- index -->
- L19: TL;DR
- L26: Technical documentation
- L37: Dependencies
- L41: Known problems
- L47: TODO
- L51: Tests
  - L53: Covered
  - L58: Not covered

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
