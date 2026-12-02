#!/usr/bin/env bash
# nixonwasm: unkernel's kernel + a WASI host (host/), one module for wasmer.
#   nix develop -c nixonwasm/build-wasmer.sh [out-dir]
#   wasmer run --llvm --net --volume <out-dir>/boot:/boot <out-dir>/nixonwasm.wasm
# The kernel's RAM is RAM_MIB (1 GiB): the host lives above it, in the same memory.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
out=$(realpath -m "${1:-$here/out/w}")
ram_mib=${RAM_MIB:-1024}
pages=$((ram_mib * 16))
mkdir -p "$out/boot"
unkernel=$(nix build --no-link --print-out-paths "$here/../core#unkernel")
site=$(nix build --no-link --print-out-paths "$here/../core#site")

echo "== kernel: imports to the host, RAM $ram_mib MiB, boot files"
node "$here/kpatch.mjs" "$unkernel/dist/unkernel.wasm" "$out/kernel.patched.wasm" "$pages" "$out/boot"
# The image's command line (its manifest's), as the browser boots it.
node -e 'process.stdout.write(JSON.parse(require("fs").readFileSync(process.argv[1])).cmdline)' "$site/guest/manifest.json" > "$out/boot/cmdline"
# A real file (wasmer does not follow a link out of the volume).
img=$(readlink -f "$site/guest/nixos.erofs")
if [ -L "$out/boot/nixos.erofs" ] || ! cmp -s "$img" "$out/boot/nixos.erofs" 2>/dev/null; then
  rm -f "$out/boot/nixos.erofs"; cp "$img" "$out/boot/nixos.erofs"
  chmod u+w "$out/boot/nixos.erofs" # wasmer opens host files read-write (EPERM otherwise); the host only reads it
fi

# The data disk, once (DATA_GIB, 4 GiB by default; sparse).
node "$here/mkdata.mjs" "$out/boot/datadisk.kwsparse" "$out/boot/data.img" "${DATA_GIB:-4}"

echo "== kernel: asyncify on its task switch"
wasm-opt "$out/kernel.patched.wasm" --all-features \
  --asyncify --pass-arg=asyncify-imports@host.wasm_switch_to -O1 -o "$out/kernel.async.wasm"

# Three hosts, one kernel:
#   nixonwasm.wasm       threads + network (WASIX sockets): wasmer run --llvm --net
#   nixonwasm-wasi.wasm  threads, no network (WASI only): wasmtime -S threads
#   nixonwasm-1t.wasm    one thread, no network: wasmi…
echo "== hosts"
host() { # <name> <cargo args…>
  local name=$1; shift
  (cd "$here/host" && RUSTFLAGS="-C link-arg=--global-base=$((ram_mib * 1048576)) -C link-arg=--max-memory=4294967296 -C link-arg=--no-stack-first" \
    cargo build --release --target wasm32-unknown-unknown --target-dir "target/$name" "$@")
  cp "$here/host/target/$name/wasm32-unknown-unknown/release/nixonwasm_host.wasm" "$out/host-$name.wasm"
}
host net --features net
host wasi
host 1t --no-default-features

(cd "$here/tools" && [ -d node_modules/binaryen ] || npm install --ignore-scripts --no-audit --no-fund)
for v in net wasi 1t; do
  echo "== merge ($v)"
  wasm-merge --all-features "$out/host-$v.wasm" host "$out/kernel.async.wasm" kernel -o "$out/merged-$v.wasm"
done
echo "== threads (wasi-threads: shared memory, passive data, wasi_thread_start)"
node "$here/tools/threadify.mjs" "$out/merged-net.wasm" "$out/nixonwasm.wasm"
node "$here/tools/threadify.mjs" "$out/merged-wasi.wasm" "$out/nixonwasm-wasi.wasm"
mv "$out/merged-1t.wasm" "$out/nixonwasm-1t.wasm"
rm -f "$out/merged-net.wasm" "$out/merged-wasi.wasm" "$out/merged.wasm" "$out/host.wasm" "$out/host-1t.wasm" "$out/kernel.patched.wasm"
ls -la "$out"/nixonwasm*.wasm
