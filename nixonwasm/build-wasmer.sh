#!/usr/bin/env bash
# nixonwasm: unkernel's kernel + a WASI host (host/), one module for wasmer.
#   nix develop -c nixonwasm/build-wasmer.sh [out-dir]
#   IMAGE=image-server nix develop -c nixonwasm/build-wasmer.sh nixonwasm/out/server   (the nested demo)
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

# Two kernels from unkernel's bundle: one CPU (UP), and the SMP one its own
# patch makes (smpkernel.mjs). Each: imports to the host, the RAM as a
# constant, the boot files; its addresses (JSON) go to the host's build.
echo "== kernels: imports to the host, RAM $ram_mib MiB, boot files"
node "$here/smpkernel.mjs" "$unkernel/dist" "$out/unkernel-smp.wasm"
up=$(node "$here/kpatch.mjs" "$unkernel/dist/unkernel.wasm" "$out/kernel-up.patched.wasm" "$pages" "$out/boot")
smp=$(node "$here/kpatch.mjs" "$out/unkernel-smp.wasm" "$out/kernel-smp.patched.wasm" "$pages" "$out/boot")
echo "UP: $up"; echo "SMP: $smp"
field() { node -e 'process.stdout.write(String(JSON.parse(process.argv[1])[process.argv[2]]))' "$1" "$2"; }
# The image's command line (its manifest's), as the browser boots it.
if [ -n "${IMAGE:-}" ]; then
  # Another of nixontab's images (IMAGE=image-server: the nested demo).
  nix eval --raw "$here/../core#$IMAGE.cmdline" > "$out/boot/cmdline"
else
  node -e 'process.stdout.write(JSON.parse(require("fs").readFileSync(process.argv[1])).cmdline)' "$site/guest/manifest.json" > "$out/boot/cmdline"
fi
# A real file (wasmer does not follow a link out of the volume).
if [ -n "${IMAGE:-}" ]; then img=$(nix build --no-link --print-out-paths "$here/../core#$IMAGE"); else img=$(readlink -f "$site/guest/nixos.erofs"); fi
if [ -L "$out/boot/nixos.erofs" ] || ! cmp -s "$img" "$out/boot/nixos.erofs" 2>/dev/null; then
  rm -f "$out/boot/nixos.erofs"; cp "$img" "$out/boot/nixos.erofs"
  chmod u+w "$out/boot/nixos.erofs" # wasmer opens host files read-write (EPERM otherwise); the host only reads it
fi

# The data disk, once (DATA_GIB, 4 GiB by default; sparse).
node "$here/mkdata.mjs" "$out/boot/datadisk.kwsparse" "$out/boot/data.img" "${DATA_GIB:-4}"

echo "== kernels: asyncify on their task switch"
for k in up smp; do
  wasm-opt "$out/kernel-$k.patched.wasm" --all-features \
    --asyncify --pass-arg=asyncify-imports@host.wasm_switch_to -O1 -o "$out/kernel-$k.async.wasm"
done

# Three modules:
#   nixonwasm.wasm       SMP kernel, threads, network (WASIX sockets): wasmer run --llvm --net
#   nixonwasm-wasi.wasm  SMP kernel, threads, no network (WASI only): wasmtime -S threads
#   nixonwasm-1t.wasm    one CPU, one thread, no network: wasmi…
echo "== hosts"
host() { # <name> <kernel JSON> <cargo args…>
  local name=$1 k=$2; shift 2
  (cd "$here/host" && KW_IRQ_ADDR=$(field "$k" irqAddr) KW_INIT_FLAG=$(field "$k" initFlag) \
    RUSTFLAGS="-C link-arg=--global-base=$((ram_mib * 1048576)) -C link-arg=--max-memory=4294967296 -C link-arg=--no-stack-first" \
    cargo build --release --target wasm32-unknown-unknown --target-dir "target/$name" "$@")
  cp "$here/host/target/$name/wasm32-unknown-unknown/release/nixonwasm_host.wasm" "$out/host-$name.wasm"
}
host net "$smp" --features smp,net
host wasi "$smp" --features smp
host 1t "$up" --no-default-features

(cd "$here/tools" && [ -d node_modules/binaryen ] || npm install --ignore-scripts --no-audit --no-fund)
merge() { # <host> <kernel> <out>
  echo "== merge ($1 + kernel-$2)"
  wasm-merge --all-features "$out/host-$1.wasm" host "$out/kernel-$2.async.wasm" kernel -o "$3"
}
merge net smp "$out/merged-net.wasm"
merge wasi smp "$out/merged-wasi.wasm"
merge 1t up "$out/nixonwasm-1t.wasm"
echo "== threads (wasi-threads: shared memory, passive data, wasi_thread_start, atomics)"
node "$here/tools/threadify.mjs" "$out/merged-net.wasm" "$out/nixonwasm.wasm"
node "$here/tools/threadify.mjs" "$out/merged-wasi.wasm" "$out/nixonwasm-wasi.wasm"
rm -f "$out"/merged-*.wasm "$out"/host-*.wasm "$out"/kernel-*.patched.wasm "$out/kernel.async.wasm" "$out/kernel.patched.wasm" "$out/merged.wasm"
ls -la "$out"/nixonwasm*.wasm
