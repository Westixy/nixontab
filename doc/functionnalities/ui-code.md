# Code interface

**Status:** working
**Code:** `ui/src/workbench.ts`, `ui/src/terminal.ts`, `ui/src/fsguest.ts`, `ui/src/rpc.js`, `ui/src/agent.css`

## Index
<!-- index -->
- L19: TL;DR
- L26: Technical documentation
- L43: Dependencies
- L47: Known problems
- L53: TODO
- L57: Tests
  - L59: Covered
  - L64: Not covered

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
- A **↩ Desk / Bureau** button (top right) switches back to the user
  interface **in place**: both interfaces are mounted side by side on the same
  VM (`main.ts`, `showUi`), each the first time it is shown; switching only
  hides one and shows the other (no reload, no snapshot, no reboot).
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
