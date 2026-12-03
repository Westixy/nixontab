# nixontab

![NixOS booted in a browser tab from the nested demo on Wasmer Edge: ufetch, then nix run nixpkgs#hello](doc/images/cover.png)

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
> [unkernel](https://github.com/pithings/unkernel)'s work.

**NixOS on pure WebAssembly**, three ways:

| | What | Try it |
|---|---|---|
| **nixontab** | NixOS in a browser tab | <https://nixontab.wagu.lu> |
| **nixonwasm** | NixOS as one WASI module, in your terminal, no JavaScript | `wasmer run westixy/nixonwasm --llvm --net -- --cpus 4` |
| **nested** | nixonwasm on Wasmer Edge, serving nixontab — from its own disk | <https://nixontab-nested.wasmer.app> |

All three run the same thing: a NixOS 26.05 (aarch64) booted as a container
on [unkernel](https://github.com/pithings/unkernel) — Linux 7.3 compiled to
WebAssembly, user programs on an emulated (JIT-compiled) aarch64 CPU. The
system is declared in Nix, from the guest configuration down to the erofs
image, the web page and the WASI module.

## nixontab: NixOS in a browser tab

[`core/`](core/README.md)

- **A real NixOS**: systemd, networkd, a shell as `user` (passwordless sudo),
  Nix pulling from cache.nixos.org (aarch64 is cached: nothing compiles),
  several CPUs (one worker per CPU).
- **Network** through a WebSocket relay (WISP, `nixontab-relay`, Rust): the
  VM's TCP connections leave from the server, with an egress policy.
- **Your changes are kept** in the browser (OPFS): `/home`, `/root`,
  `/etc/nixos`, and the Nix store as a cache. When the tab is hidden, the
  running machine is saved; the next visit resumes it in a few seconds.
- **Lazy image**: the erofs image is read over HTTP Range requests; a boot
  fetches about 50 MB.

```bash
nix run ./core      # http://127.0.0.1:8080: a bare NixOS with a terminal
```

Needs a browser with JSPI (Chrome/Edge 137+, Firefox 153+, Safari 27+) and
cross-origin isolation (the relay sends COOP/COEP).

## nixonwasm: NixOS as a WASI module

[`nixonwasm/`](nixonwasm/README.md) · [wasmer.io/westixy/nixonwasm](https://wasmer.io/westixy/nixonwasm)

unkernel's kernel needs a JavaScript host (~70 host functions, JSPI for its
task switches). nixonwasm replaces it with a `no_std` Rust host, merged with
the kernel into one module:

- **No JSPI**: Binaryen's Asyncify on the single task-switch import; each
  kernel task keeps its own saved stack (2.6 KiB at most).
- **One memory**: the host lives above the kernel's RAM (the kernel reads
  `memory.size` once; that instruction is patched to a constant).
- **SMP on wasi-threads**: one instance per CPU on a shared memory; 4 busy
  loops take 6.7 s on 4 CPUs against 26 s on one.
- **Network** on WASIX sockets: a user-mode gateway (smoltcp) with DHCP, DNS
  and TCP NAT, plus port forwarding into the guest (`--forward H:G`).
- **Persistence**: `--volume ./data:/data` keeps your changes between runs.

```bash
wasmer run westixy/nixonwasm --llvm --net -- --cpus 4                       # from the registry
nix develop -c nixonwasm/build-wasmer.sh                                    # or build it: nixonwasm/out/w
```

Runs under wasmer 7.1 (`--llvm`: cranelift is ~20× slower here) and wasmtime
45 (no network); wasmi runs it too, very slowly. NixOS reaches systemd in
about 8 s.

## The nested demo

[`nixonwasm/README.md#the-nested-demo`](nixonwasm/README.md#the-nested-demo-nixontab-served-from-inside-nixonwasm)

Linux on wasm serving Linux on wasm. On Wasmer Edge, nixonwasm boots a NixOS
whose systemd starts `nixontab-relay` (cross-compiled to static aarch64). It
serves the nixontab page, the tab's network relay, and — as the tab's disk
image — **its own block device** (`/dev/wda`), the very bytes it booted from.
Your tab then boots the same system as the server.

Edge forced a few things: the package must stay under 512 MiB (hence the
image serving itself instead of shipping twice), and the guest gets 320 MB of
RAM. It works; it is slow — instances sleep when idle, and each start boots
NixOS again. Please don't do this in production.

```bash
RAM_MIB=320 IMAGE=image-server nix develop -c nixonwasm/build-wasmer.sh nixonwasm/out/server-small
cd nixonwasm/out/server-small
sleep infinity | wasmer run --llvm --net --volume boot:/boot nixonwasm.wasm -- \
  --cpus 4 --forward 8080:8080 --kernel-arg nixontab.serve
# then http://127.0.0.1:8080
```

## Repository layout

| Path | What |
|---|---|
| [`core/`](core/README.md) | **nixontab**: the guest NixOS module, the image builder, the page's VM code (`web/`), the relay (`relay/`); a flake of its own |
| [`nixonwasm/`](nixonwasm/README.md) | **nixonwasm**: the WASI host (`host/`, Rust), the kernel patching and merging tools, the Wasmer packages |
| `flake.nix`, `ui/`, `shell/`, `agent/`, `server/` | **Mowgli**: an experimental distribution on top of nixontab (below) |
| `doc/` | [getting started](doc/getting-started.md), one page per [functionality](doc/functionnalities/index.md) |

### Mowgli

![Mowgli: the code workbench, the machine monitor, a terminal and Baloo, the assistant, side by side](doc/images/mowgli.png)

The repository's root flake is Mowgli, a distribution built on nixontab
(through a flake input on `core/`): a VS Code-style workbench
([monaco-vscode-api](https://github.com/CodinGame/monaco-vscode-api)), an AI
agent ([Rig](https://github.com/0xPlaygrounds/rig), compiled to wasm) that
acts in the VM, accounts and age-encrypted secrets, and its own server
(`nixontabd`). Same warning, more so: it is a playground.

```bash
nix run .           # Mowgli, http://localhost:8080
```

## Tests

```bash
nix build ./core#site ./core#relay        # result, result-1
CHROMIUM=… PUPPETEER=… node core/tests/demo.mjs result result-1/bin/nixontab-relay   # boot, terminal, network in Chromium
BASE_URL=http://127.0.0.1:8080/ node core/tests/demo.mjs                            # against a running site (the nested demo)
```

Mowgli's tests are in [doc/getting-started.md](doc/getting-started.md).
`.secret*` files are git-ignored.

## Credits

- [unkernel](https://github.com/pithings/unkernel) by pithings: Linux compiled
  to WebAssembly and the aarch64 emulator. Everything here stands on it.
- [NixOS](https://nixos.org), [Binaryen](https://github.com/WebAssembly/binaryen)
  (Asyncify, wasm-merge), [smoltcp](https://github.com/smoltcp-rs/smoltcp),
  [wasmer](https://wasmer.io).
