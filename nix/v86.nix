# v86 runtime: prebuilt JS/WASM from npm + BIOS images from the matching git commit.
{ stdenvNoCC, fetchurl, fetchFromGitHub }:
let
  version = "0.5.473";
  # copy/v86 commit published as npm 0.5.473 (2026-10-30)
  rev = "315b2b0b758703ef0e6cc7b4088d6068f83f3c20";
  npm = fetchurl {
    url = "https://registry.npmjs.org/v86/-/v86-${version}.tgz";
    hash = "sha256-Nkq2emjB2DZG4t33yvc8JFdGlKEysrQ2ia0PcuckJjY=";
  };
  src = fetchFromGitHub {
    owner = "copy";
    repo = "v86";
    inherit rev;
    hash = "sha256-rBeSilx12PhnCAiD4pdfF0gRkwGwkmR/6eELJIEDM1M=";
  };
in
stdenvNoCC.mkDerivation {
  pname = "v86";
  inherit version;
  dontUnpack = true;
  installPhase = ''
    mkdir -p $out/bios $out/tools
    tar xzf ${npm} --strip-components=2 -C $out package/build/libv86.mjs package/build/libv86.js package/build/v86.wasm
    cp ${src}/bios/seabios.bin ${src}/bios/vgabios.bin $out/bios/
    cp ${src}/tools/fs2json.py ${src}/tools/copy-to-sha256.py $out/tools/
  '';
  passthru = { inherit src; };
}
