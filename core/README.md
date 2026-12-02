# nixontab

> [!WARNING]
> **An experiment, not a product. It is not maintained.**
>
> This repository is a test project: its only goal is to see **what is possible**
> with Linux (NixOS) on pure WebAssembly — in a browser tab, and in WASI runtimes
> with no JavaScript at all. It is **not meant to become a product**: no support,
> no releases, no stability, no security guarantees, and **no maintenance** — issues
> and pull requests may stay unanswered. Read it, learn from it, borrow ideas;
> don't run it for anything that matters.
>
> The heavy lifting (Linux compiled to WebAssembly, the aarch64 CPU emulator) is
> [unkernel](https://github.com/pithings/unkernel)'s work. Live demo, for as long
> as it stays up: <https://nixontab.wagu.lu>.


Linux in a browser tab, on pure WebAssembly: a NixOS (aarch64) system run by
[unkernel](https://github.com/pithings/unkernel) (Linux compiled to
WebAssembly, user programs on a JIT-compiled CPU), declared in Nix and built
into a static site.

    nix run .        # http://127.0.0.1:8080: a bare NixOS, with a terminal

## What it is

- **`nixosModules.guest`** (`nix/guest.nix`): a bare NixOS for unkernel,
  booted as a container (the kernel is unkernel's); its host services
  (kwtty: exec and terminals over vsock; the console), networkd, Nix, the
  user `user` (passwordless sudo). `nix/persist.nix`: the user's state and
  the Nix store as a cache kept on the data disk, the rest throwaway.
- **`lib.mkImage pkgs <nixos>`** (`nix/image.nix`): the system as an
  unkernel distro image (erofs, zstd); **`lib.manifest`**: its manifest.
- **`web/`** (`@nixontab/web`): the VM in the page — `vm.ts` (load
  unkernel, the device's bounds, boot or resume, exec, ptys, the data disk
  in OPFS, one tab at a time), `session.ts` (suspend/resume: the running
  machine saved when the tab is hidden, optionally encrypted), `term.ts`
  (an xterm.js terminal on a pty). `web/demo/`: the demo page.
- **`relay/`** (crate `nixontab-relay`): the WISP v1 relay for unkernel's
  network (the VM's TCP connections over one WebSocket), with an egress
  policy (no private, loopback, link-local or metadata addresses, no port
  25), and hosts a distribution serves itself (`wisp::Internal`). The
  binary serves a built site with COOP/COEP and the relay, on loopback.

## Building on it

A distribution takes this flake as an input (Mowgli does):

- its guest: `nixosModules.guest` plus its own modules, built with `lib.mkImage`;
- its page: imports `@nixontab/web/*` from this source (`web/src`), passes
  `prepareVm({ account, manifests, crypto, userEnv })` and the start hooks
  (`beforeNetwork`, `onKernel`);
- its server: depends on the `nixontab-relay` crate, serves `/wisp/` behind
  its own authentication.

## Develop

    nix develop
    cd web && npm install && npm run dev    # needs a built site: nix build .#site -o result

## Test

    nix build .#site .#relay      # result (the site), result-1 (the relay)
    env -u LD_LIBRARY_PATH CHROMIUM=… PUPPETEER=… node tests/demo.mjs result result-1/bin/nixontab-relay
