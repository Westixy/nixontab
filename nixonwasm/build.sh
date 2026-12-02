#!/usr/bin/env bash
# nixonwasm PoC: unkernel's kernel without JSPI. Builds a site (unkernel with
# the asyncified kernel + nixontab's bare image) that tests/boot.mjs boots
# under Node with jspi-asyncify.mjs in place of JSPI.
#   nix develop -c nixonwasm/build.sh [out-dir]          (needs wasm-opt: binaryen)
#   env -u LD_LIBRARY_PATH JIT=0 nix develop -c node --import ./nixonwasm/jspi-asyncify.mjs tests/boot.mjs <out-dir>/site 1
# Also writes <out-dir>/kernel.async.wasm, which `wasmer compile` accepts.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
out=$(realpath -m "${1:-$here/out}")
mkdir -p "$out"
unkernel=$(nix build --no-link --print-out-paths "$here/../core#unkernel")
site=$(nix build --no-link --print-out-paths "$here/../core#site")

# Every import the kernel suspends on (WebAssembly.Suspending in unkernel's host):
# the context switch between kernel tasks, the snapshot point, and WASI's idle
# waits. The saved stacks go in the kernel's own memory (one memory: wasmer has
# no multi-memory); the host puts them above the RAM the kernel sized.
imports=unkernel.wasm_switch_to,unkernel.wasm_snapshot_point
imports+=,wasi_snapshot_preview1.poll_oneoff,wasi_snapshot_preview1.sched_yield,wasi_snapshot_preview1.proc_exit
wasm-opt "$unkernel/dist/unkernel.wasm" --all-features \
  --asyncify --pass-arg=asyncify-imports@$imports -O1 -o "$out/kernel.async.wasm"

rm -rf "$out/unkernel" "$out/site"
cp -r "$unkernel" "$out/unkernel" && chmod -R u+w "$out/unkernel"
cp "$out/kernel.async.wasm" "$out/unkernel/dist/unkernel.wasm"
mkdir -p "$out/site/vendor" "$out/site/guest"
ln -s "$out/unkernel" "$out/site/vendor/unkernel"
ln -s "$(readlink -f "$site/guest/nixos.erofs")" "$out/site/guest/nixos.erofs"
cp "$site/guest/manifest.json" "$out/site/guest/"
ls -la "$unkernel/dist/unkernel.wasm" "$out/kernel.async.wasm"
