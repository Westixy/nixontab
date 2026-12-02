# A static site: the page, unkernel and a guest image with its manifest. Any
# HTTP server will do if it answers Range requests (the image is read lazily)
# and sends COOP/COEP (cross-origin isolation: shared memory for the CPUs).
#   /                 the page (web: the demo; a distribution brings its own)
#   /vendor/unkernel  Linux on WebAssembly
#   /guest            the NixOS image (nixos.erofs) and manifest.json, which
#                     vm.ts reads (image id, kernel command line, unkernel version)
{ runCommand, unkernel, image, web }:
runCommand "nixontab-site" { } ''
  mkdir -p $out/vendor $out/guest
  cp -r ${web}/. $out/
  chmod -R u+w $out
  ln -s ${unkernel} $out/vendor/unkernel
  ln -s ${image} $out/guest/nixos.erofs
  cat > $out/guest/manifest.json <<JSON
  ${import ./manifest.nix { inherit unkernel image; distro = "guest/nixos.erofs"; }}
  JSON
''
