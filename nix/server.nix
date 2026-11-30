# nixontabd: static site + WISP relay + LLM relay (see server/).
{ lib, rustPlatform }:
rustPlatform.buildRustPackage {
  pname = "nixontabd";
  version = "0.1.0";
  src = lib.cleanSourceWith {
    src = ../server;
    filter = path: type: baseNameOf path != "target";
  };
  cargoLock.lockFile = ../server/Cargo.lock;
  meta.mainProgram = "nixontabd";
}
