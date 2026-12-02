#!/usr/bin/env bash
# The wasmer package westixy/nixonwasm, from build-wasmer.sh's output:
#   nix develop -c nixonwasm/build-wasmer.sh && nixonwasm/package.sh [out]
#   wasmer run nixonwasm/out/pkg --llvm --net -- --cpus 4      (local test)
#   cd nixonwasm/out/pkg && wasmer publish                     (the registry)
# The package holds the module (SMP, threads, network) and the boot files
# (unkernel's initrd and command line, the NixOS image, the data disk's
# template), at /boot; the data disk itself is the user's (--volume <dir>:/data).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
w=${1:-$here/out/w}
pkg=$here/out/pkg
version=${VERSION:-0.1.0}
rm -rf "$pkg" && mkdir -p "$pkg/boot"
cp "$w/nixonwasm.wasm" "$pkg/"
cp "$w/boot/cmdline" "$w/boot/initrd" "$w/boot/datadisk.kwsparse" "$pkg/boot/"
cp --reflink=auto "$w/boot/nixos.erofs" "$pkg/boot/nixos.erofs"
cat > "$pkg/wasmer.toml" <<TOML
[package]
name = "westixy/nixonwasm"
version = "$version"
description = "Experimental: NixOS (aarch64: systemd, Nix, network, several CPUs) as one WASI module, with no JavaScript: unkernel's Linux compiled to WebAssembly and a Rust host. A test project, not maintained. Run: wasmer run westixy/nixonwasm --llvm --net -- --cpus 4"
readme = "README.md"
repository = "https://github.com/Westixy/nixontab"
homepage = "https://github.com/Westixy/nixontab/tree/main/nixonwasm"
entrypoint = "nixonwasm"

[[module]]
name = "nixonwasm"
source = "nixonwasm.wasm"
abi = "wasi"

[[command]]
name = "nixonwasm"
module = "nixonwasm"
runner = "wasi"

[fs]
"/boot" = "boot"
TOML
cat > "$pkg/README.md" <<'MD'
# nixonwasm

> **An experiment, not a product. It is not maintained.** A test project to see
> what is possible with Linux (NixOS) on pure WebAssembly: no support, no
> stability, no security guarantees. The heavy lifting (Linux compiled to
> WebAssembly, the aarch64 CPU emulator) is [unkernel](https://github.com/pithings/unkernel)'s work.

A NixOS 26.05 (aarch64) booting to a shell on the console, as one WASI
module (wasi-threads, WASIX sockets), with no JavaScript:

```sh
wasmer run westixy/nixonwasm --llvm --net -- --cpus 4
# keep the machine's changes (/home, /root, the Nix store cache) between runs:
mkdir -p nixonwasm-data
wasmer run westixy/nixonwasm --llvm --net --volume ./nixonwasm-data:/data -- --cpus 4
```

- `--llvm`: wasmer's default compiler is about 20 times slower on this module.
- `--net`: the network (DHCP, DNS, TCP; `nix` can substitute from cache.nixos.org).
- `--cpus N`: 1 to 16 CPUs (4 by default).
- The guest's CPU is interpreted (no JIT outside a browser): boot in ~8 s,
  CPU-bound work is slow.

Source, design and limits: <https://github.com/Westixy/nixontab/tree/main/nixonwasm>
MD
du -sh "$pkg"; ls -la "$pkg" "$pkg/boot"
