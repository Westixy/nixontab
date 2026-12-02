# Repository split: nixontab and Mowgli

**Status:** in progress (step 1 done: the core is self-contained in `core/`; extraction to its own repository not done)
**Code:** `core/` (nixontab: `flake.nix`, `nix/`, `web/`, `relay/`), `.nixontab` (a link to `core/`), `flake.nix` (input `nixontab`), `ui/src/vm.ts` (Mowgli's machine on nixontab's), `ui/vite.config.ts` and `ui/tsconfig.json` (`@nixontab/web`), `server/Cargo.toml` (`nixontab-relay`), `nix/mowgli.nix`, `nix/ui.nix`, `nix/server.nix`, `nix/site.nix`

## Index
<!-- index -->
- L21: TL;DR
- L40: Technical documentation
  - L42: What is where
  - L52: The seams
- L87: Dependencies
- L93: Known problems
- L104: TODO
- L117: Tests
  - L119: Covered
  - L139: Not covered

<!-- /index -->

## TL;DR

Decided by the user on 2026-12-02: the project becomes two repositories.

- **nixontab**: the stack that runs Linux on pure WebAssembly — unkernel
  packaged, the bare NixOS guest and its image, the VM in the page (boot,
  exec, terminals, persistence, suspend/resume), the WISP relay. Its demo:
  a bare NixOS in a tab with a terminal (`nix run ./core`).
- **Mowgli**: the "webAgent" distribution on top — the Bureau, Baloo, the
  code interface (Monaco), the vault and secrets, modules, accounts, the
  LLM endpoint, deployment. It takes nixontab as a **flake input** (the
  user's choice), for its Nix modules and packages and for the sources of
  the web library and the relay crate.

Step 1 (done): nixontab lives in `core/` as a self-contained flake, with no
reference to Mowgli; Mowgli uses it only through the input and `.nixontab`.
Step 2: extract `core/` into its own repository with its history
(`git filter-repo`), and point the input to it.

## Technical documentation

### What is where

| nixontab (`core/`) | Mowgli (the rest) |
|---|---|
| `nix/unkernel.nix`, `nix/image.nix`, `nix/manifest.nix` | `nix/full.nix`, `nix/mowgli.nix`, `nix/secrets.nix`, `nix/ironclaw.nix`, `nix/motd.bash` |
| `nix/guest.nix`, `guest-etc.nix`, `persist.nix`, `prompt.nix` (`nixosModules.guest`) | `nix/site.nix`, `nix/ui.nix`, `nix/server.nix`, `nix/wasm-crate.nix` |
| `web/src/vm.ts`, `session.ts`, `term.ts` (`@nixontab/web`) | `ui/` (vm.ts wraps the core's; Monaco, the Bureau, the vault…), `shell/`, `agent/` |
| `web/demo/` (the demo page) | `ui/public/modules/` |
| `relay/` (crate `nixontab-relay`: `wisp`, `policy`; binary `nixontab-relay`) | `server/` (`nixontabd`: accounts, secrets, LLM, GitHub, port proxy…) |

### The seams

- **Guest (Nix).** `nixosModules.guest` is a bare NixOS for unkernel
  (hostname and user description `mkDefault`). Mowgli's `nix/mowgli.nix`
  adds `llm.internal`, the LLM variables, "My secrets" (`user-env`) and the
  motd; the lean image is `guest + mowgli.nix`, the full one `guest +
  full.nix` (which imports `mowgli.nix`). Images are built with
  `nixontab.lib.mkImage pkgs <nixos>`, their manifests with
  `nixontab.lib.manifest`. The guest's `/etc/nixos` flake ships nixontab's
  files in `nix/nixontab/`.
- **VM (TypeScript).** `@nixontab/web/vm`'s `prepareVm(options)` takes
  `account` (disk, lock and saved-session names), `manifests` (tried in
  order), `crypto` (a `SessionCrypto`: the saved session's encryption,
  none by default), `userEnv`, `wisp`, `unkernelUrl`. `startVm` takes hooks
  `beforeNetwork` (Mowgli: the relay's grant) and `onKernel` (Mowgli: the
  guest's secrets and SSH agent over vsock). Mowgli's `ui/src/vm.ts` wraps
  both and keeps the API the rest of the UI used (`Vm.ssh`,
  `Prepared.vault`, `variant`, `menu.vault`, `PENDING_KEY`,
  `preparedMachine`, settings sync in `rememberSettings`).
- **Web library resolution.** `@nixontab/web/*` → `../.nixontab/web/src/*`
  (Vite alias, tsconfig `paths`; `NIXONTAB_WEB` overrides). In this
  repository `.nixontab` is a link to `core/`; in the Nix build `nix/ui.nix`
  links it to the flake input. xterm is resolved from Mowgli's
  `node_modules` (`resolve.dedupe`).
- **Relay (Rust).** `wisp::Session { egress, internal }`: `internal` is a
  `wisp::Internal` that routes hosts the distribution serves itself; Mowgli's
  `llm::Internal` serves `llm.internal:80` with the session's grant and
  blocks its other ports (as before). `server/Cargo.toml` depends on
  `nixontab-relay` by path (`../.nixontab/relay`); `nix/server.nix` puts
  the input's `relay/` there.
- **Names.** "nixontab" stays right for the core (OPFS `nixontab/`,
  `nixontab.vm.settings`, the `nixontab-kwdata` lock, `nixontab.persist`
  options); Mowgli's rename (index.md, open work) is about Mowgli's own
  names only.

## Dependencies

All the core functionalities move: guest-system.md, vm-runtime.md,
persistence.md, suspend-resume.md, network-wisp.md, lean-image.md (the
image builder). Build: build-and-deploy.md.

## Known problems

- The guest's `/etc/nixos` flake was already incomplete before the split
  (`secrets.nix` reads `../ui/public/modules`, not shipped): rebuilding the
  full system inside the VM fails. Unchanged.
- The toplevel changes (the `/etc/nixos` layout, two comment lines): the
  next deploy changes the image id, so saved sessions boot once instead of
  resuming, as with any image update.
- The core's demo has no boot menu: it boots with the device's defaults
  (`?fresh` erases the disk).

## TODO

1. Commit step 1 (asked to the user).
2. Move the core's tests: `tests/boot.mjs`, `tests/session.mjs`,
   `tests/suspend-resume.mjs` (on the demo page) to `core/tests/`.
3. Extract: `git filter-repo --subdirectory-filter core` into the nixontab
   repository; this repository becomes Mowgli (its GitHub name: the user's
   call), with `inputs.nixontab.url = "github:<owner>/nixontab"`, and
   `.nixontab` made by the dev shell (a link to the input, or to a checkout
   with `--override-input`).
4. Pin the relay crate's version on both sides (Mowgli's `Cargo.lock` lists
   it as a path dependency).

## Tests

### Covered

- `cargo test` in `core/relay` (egress policy) and `server/` (20 tests,
  with the relay crate).
- `tsc --noEmit` in `ui/` (Mowgli and the core's web sources) and in
  `core/web` (the core alone, with its demo).
- `nix build ./core#site ./core#relay` and `nix build .#site .#server`.
- `core/tests/demo.mjs`: the demo page in headless Chromium, served by
  `nixontab-relay`: boot, a command typed in the terminal runs as `user`
  on aarch64, and reaches cache.nixos.org through the relay (passes,
  2026-12-02).
- `tests/boot.mjs core/result`: the bare image boots under Bun (8/8,
  2026-12-02; its first check can time out on a loaded machine: an exec
  sent before kwtty listens).
- Mowgli after the split (2026-12-02): `vm-features` 13/13 (vault, guest
  secrets over vsock, SSH agent, port proxy, full image), `suspend-resume`
  6/6 (the session encrypted through `SessionCrypto`), `ui-smoke` against a
  running nixontabd (`BASE_URL`; its built-in static server has no `/api`:
  the vault cannot open).

### Not covered

- The other Mowgli browser tests after the split (ui-baloo, ui-onboarding,
  ui-courrier, ui-connections, settings-sync, wm-close, custom-secrets-vm).
