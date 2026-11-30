# unkernel: Linux compiled to WebAssembly (kernel + aarch64 CPU with a JIT),
# prebuilt from npm. No dependencies: the tarball is the whole runtime.
#   dist/web.mjs   browsers (the page loads it from /vendor/unkernel)
#   dist/node.mjs  Node and Bun (tests, and later the server side)
{ stdenvNoCC, fetchurl }:
stdenvNoCC.mkDerivation rec {
  pname = "unkernel";
  version = "0.3.0-261130-3ef745b";
  src = fetchurl {
    url = "https://registry.npmjs.org/unkernel/-/unkernel-${version}.tgz";
    hash = "sha256-XBx94mY6bvWmasUnyOXrbLwrgV8PXY0IoPYnXat37pA=";
  };
  installPhase = ''
    mkdir -p $out
    cp -r package.json dist LICENSE LICENSE-MIT THIRD-PARTY.md $out/
  '';
}
