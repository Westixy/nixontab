# nixontabd: static site + nixontab's WISP relay + LLM relay + accounts and
# secrets (see server/). Its source is server/, the module manifests
# (ui/public/modules/: the catalogue's tests, server/src/catalog.rs, check
# the built-in ones) and nixontab's relay crate (`relay`: the flake input's
# relay/, at ../.nixontab/relay as server/Cargo.toml expects).
{ lib, rustPlatform, runCommand, relay }:
let
  own = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      (lib.fileset.difference ../server (lib.fileset.maybeMissing ../server/target))
      ../ui/public/modules
    ];
  };
in
rustPlatform.buildRustPackage {
  pname = "nixontabd";
  version = "0.1.0";
  src = runCommand "nixontabd-source" { } ''
    cp -r ${own} $out
    chmod u+w $out
    mkdir $out/.nixontab
    cp -r ${relay} $out/.nixontab/relay
    chmod -R u+w $out/.nixontab/relay
  '';
  sourceRoot = "nixontabd-source/server";
  cargoLock.lockFile = ../server/Cargo.lock;
  meta.mainProgram = "nixontabd";
}
