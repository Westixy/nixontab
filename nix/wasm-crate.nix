# A Rust crate -> wasm32 -> wasm-bindgen (web target): the agent, the shell UI.
{ lib, makeRustPlatform, rustPlatform, rustToolchain, buildWasmBindgenCli, fetchCrate }:
{ pname, src, wasmName }:
let
  # Must match the wasm-bindgen crate version in the crates' Cargo.lock.
  wasm-bindgen-cli = buildWasmBindgenCli rec {
    src = fetchCrate {
      pname = "wasm-bindgen-cli";
      version = "0.2.130";
      hash = "sha256-9Og1O/6/VC3sc5hBjoIWBErmLW2UHGMsTQO+6+m/dng=";
    };
    cargoDeps = rustPlatform.fetchCargoVendor {
      inherit src;
      inherit (src) pname version;
      hash = "sha256-j81sUf1m5yXU4FJfGj7GV+hdqVCV8mRmNb0QIsMCjqw=";
    };
  };
  rust = makeRustPlatform { cargo = rustToolchain; rustc = rustToolchain; };
in
rust.buildRustPackage {
  inherit pname;
  version = "0.1.0";
  src = lib.cleanSourceWith {
    inherit src;
    filter = path: type: baseNameOf path != "target";
  };
  cargoLock.lockFile = src + "/Cargo.lock";
  nativeBuildInputs = [ wasm-bindgen-cli ];
  auditable = false; # cargo-auditable does not know the overlay toolchain
  doCheck = false;

  buildPhase = ''
    runHook preBuild
    cargo build --release --offline --target wasm32-unknown-unknown \
      --target-dir target -j "$NIX_BUILD_CORES"
    wasm-bindgen --target web --no-typescript --out-dir pkg \
      target/wasm32-unknown-unknown/release/${wasmName}.wasm
    runHook postBuild
  '';
  installPhase = ''
    runHook preInstall
    mkdir -p $out
    cp pkg/* $out/
    runHook postInstall
  '';

  passthru = { inherit wasm-bindgen-cli; };
}
