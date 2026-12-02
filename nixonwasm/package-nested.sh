#!/usr/bin/env bash
# The nested demo as a Wasmer Edge app: nixontab served from inside nixonwasm.
#   IMAGE=image-server nix develop -c nixonwasm/build-wasmer.sh nixonwasm/out/server
#   nixonwasm/package-nested.sh
#   cd nixonwasm/out/pkg-nested && wasmer deploy
# Edge runs the app in proxy mode: it listens on port 80 (here: nixonwasm
# forwards 80 to the guest's 8080, on every address) and Edge proxies HTTP and
# WebSockets to it. The relay asks for credentials (HTTP Basic), given on the
# kernel's command line from app.yaml's cli_args: app.yaml stays in out/ (git
# ignores it) and the password in ../.secret.nixontab-nested-basicauth.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
w=${1:-$here/out/server}
pkg=$here/out/pkg-nested
secret=$here/../.secret.nixontab-nested-basicauth
version=${VERSION:-0.1.0}
[ -s "$secret" ] || { umask 077; printf 'nixontab:%s\n' "$(head -c 24 /dev/urandom | base64 | tr -d '/+=' | head -c 32)" > "$secret"; }
auth=$(cat "$secret")
rm -rf "$pkg" && mkdir -p "$pkg/boot"
cp "$w/nixonwasm.wasm" "$pkg/"
cp "$w/boot/cmdline" "$w/boot/initrd" "$w/boot/datadisk.kwsparse" "$pkg/boot/"
cp --reflink=auto "$w/boot/nixos.erofs" "$pkg/boot/nixos.erofs"
cat > "$pkg/wasmer.toml" <<TOML
[package]
name = "westixy/nixontab-nested"
version = "$version"
description = "Experimental, unmaintained: nixontab (NixOS in a browser tab) served from a NixOS running in WebAssembly (nixonwasm). Linux on wasm serving Linux on wasm."
readme = "README.md"
repository = "https://github.com/Westixy/nixontab"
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
# nixontab-nested

> **An experiment, not a product. It is not maintained.**

nixontab (a NixOS booting in a browser tab) served by `nixontab-relay` from
inside a NixOS that itself runs as one WASI module (nixonwasm, on
[unkernel](https://github.com/pithings/unkernel)'s Linux in WebAssembly).
The site asks for credentials (HTTP Basic: the relay would otherwise be an
open TCP proxy). Source: <https://github.com/Westixy/nixontab/tree/main/nixonwasm>
MD
cat > "$pkg/app.yaml" <<YAML
kind: wasmer.io/App.v0
name: nixontab-nested
owner: westixy
package: .
cli_args:
  - --cpus
  - "4"
  - --forward
  - "80:8080"
  - --listen-any
  - --kernel-arg
  - nixontab.basic_auth=$auth
YAML
chmod 600 "$pkg/app.yaml"
du -sh "$pkg"; ls -la "$pkg"
echo "credentials: $secret (user $(cut -d: -f1 "$secret"))"
