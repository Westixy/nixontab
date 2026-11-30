# guestd for the guest (i686): built with the guest's own nixpkgs.
{ lib, rustPlatform }:
rustPlatform.buildRustPackage {
  pname = "nixontab-guestd";
  version = "0.1.0";
  src = lib.cleanSourceWith {
    src = ../guestd;
    filter = path: type: baseNameOf path != "target";
  };
  cargoLock.lockFile = ../guestd/Cargo.lock;
  doCheck = false;
  meta.mainProgram = "nixontab-guestd";
}
