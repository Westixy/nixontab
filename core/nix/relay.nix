# nixontab-relay: the WISP relay crate (relay/), and its binary: a bare NixOS
# in a tab served locally (static site + /wisp/).
{ lib, rustPlatform }:
rustPlatform.buildRustPackage {
  pname = "nixontab-relay";
  version = "0.1.0";
  src = lib.fileset.toSource {
    root = ../relay;
    fileset = lib.fileset.difference ../relay (lib.fileset.maybeMissing ../relay/target);
  };
  cargoLock.lockFile = ../relay/Cargo.lock;
  meta.mainProgram = "nixontab-relay";
}
