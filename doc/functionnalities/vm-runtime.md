# VM runtime

**Status:** working
**Code:** `ui/src/vm.ts`, `nix/unkernel.nix`, `nix/site.nix`, `tests/boot.mjs`

## Index
<!-- index -->
- L22: TL;DR
- L30: Technical documentation
  - L32: Loading
  - L39: prepareVm / startVm (vm.ts)
  - L62: Bun / Node
- L67: Dependencies
- L72: Known problems
- L80: TODO
- L85: Tests
  - L87: Covered
  - L94: Not covered

<!-- /index -->

## TL;DR

[unkernel](https://github.com/pithings/unkernel) (Linux compiled to
WebAssembly, aarch64 user space on a JIT CPU) runs the guest image: in the
page (a worker, several CPUs on shared memory) or under Bun/Node (tests,
later server sessions). The page talks to the guest through unkernel's
exec/spawn (kwtty over vsock) and vsock ports of its own.

## Technical documentation

### Loading

`nix/unkernel.nix` packages the npm release (no dependencies); the site serves
it at `/vendor/unkernel`. The page imports `dist/web.mjs` at runtime (not
bundled); Bun/Node import `dist/node.mjs`. `checkSupport()` must pass
(WebAssembly, JSPI; memory64 is optional).

### prepareVm / startVm (vm.ts)

- `prepareVm()`: loads unkernel, the site's `guest/manifest.json` (image id,
  cmdline, unkernel version) and the user's vault (vault.md); works out the
  boot menu's knobs (boot-menu.md) and whether a saved session can resume
  (suspend-resume.md).
- `startVm(prepared, settings, hooks)`: `createKernel({ worker: true, cmdline,
  cpus, memoryMiB, memoryFallbackMiB, distro, disks, net })`, or a restore.
  - `distro`: `guest/nixos.erofs` over HTTP Range (lazy).
  - `disks`: the user's data disk, `kwdata-<user id>` in OPFS ("keep"), or a
    throwaway copy of the template in memory.
  - `net`: WISP to `/wisp/?grant=…` (network-wisp.md, llm-endpoint.md).
  - CPUs need a cross-origin isolated page (COOP/COEP: nixontabd sends them).
  - The kernel is wasm32: 4 GiB of memory at most.
- vsock ports served by the page: 6420 secrets (guest-secrets.md), 6421 the
  SSH agent (ssh-agent.md).
- `Vm`: `exec(command)` (bash -c as `user`, stdout+stderr merged, truncated:
  the agent's tool), `openPty()` (a login shell), `history()/onConsole()`
  (hvc0, the boot log), `booted` (kwtty answers), `save()`, `ssh`,
  `persistence`, `resumed`.
- `AS_USER` / `AS_ROOT`: kwtty's default PATH is FHS (empty on NixOS), so the
  page passes NixOS's PATH and `SSH_AUTH_SOCK`; login shells set their own.

### Bun / Node

`tests/boot.mjs` boots the image from a built site: the manifest's cmdline,
`direct` network (host sockets) or WISP to a running nixontabd.

## Dependencies

- **Guest system** (the image), **Network (WISP)**, **Vault** (prepare),
  **Persistence** (data disk, cmdline), **Suspend and resume**.

## Known problems

- Bun crashes ("pure virtual method called") when one process creates a
  third kernel: `tests/session.mjs` runs under Node.
- The JIT CPU is slower than native; the first boot is ~15 s, a resume ~3-6 s.
- unkernel's console logs the WISP URL (with the session's grant) in the
  page's console.

## TODO

- Server-side sessions under Bun (the same image, the user's disk).
- Reach the guest's servers from the page (a port proxy over `vm.fetch`).

## Tests

### Covered

- `tests/boot.mjs` (Bun): boot, exec as root and `user`, a pty, network
  (direct or WISP), Nix.
- `tests/ui-smoke.mjs` (Chromium): the page boots, cross-origin isolated,
  4 CPUs, exec and network through WISP.

### Not covered

- Memory fallback (`memoryFallbackMiB`) on a device that cannot allocate.
- Firefox and Safari.
