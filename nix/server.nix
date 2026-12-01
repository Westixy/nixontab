# nixontabd: static site + WISP relay + LLM relay (see server/).
# Its source is server/ plus the module manifests (ui/public/modules/): the
# catalogue's tests (server/src/catalog.rs) check the built-in ones.
{ lib, rustPlatform }:
rustPlatform.buildRustPackage {
  pname = "nixontabd";
  version = "0.1.0";
  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      (lib.fileset.difference ../server (lib.fileset.maybeMissing ../server/target))
      ../ui/public/modules
    ];
  };
  sourceRoot = "source/server";
  cargoLock.lockFile = ../server/Cargo.lock;
  meta.mainProgram = "nixontabd";
}
