# Static site: everything the browser needs. Any HTTP server will do if it
# answers Range requests (the guest image is read lazily) and sends
# COOP/COEP (cross-origin isolation: shared memory for the kernel's CPUs).
#   /                 the workbench bundle (ui/)
#   /vendor/unkernel  Linux on WebAssembly   /vendor/agent  agent wasm   /vendor/shell  Leptos UI
#   /guest            the NixOS image (erofs) and its manifest
{ runCommand, unkernel, image, agent, shell, ui }:
runCommand "nixontab-site" { } ''
  mkdir -p $out/vendor $out/guest
  cp -r ${ui}/. $out/
  chmod -R u+w $out
  ln -s ${unkernel} $out/vendor/unkernel
  ln -s ${agent} $out/vendor/agent
  ln -s ${shell} $out/vendor/shell
  ln -s ${image} $out/guest/nixos.erofs
  cat > $out/guest/manifest.json <<JSON
  {
    "image": "${image.imageId}",
    "toplevel": "${image.toplevel}",
    "cmdline": "${image.cmdline}",
    "size": $(stat -Lc %s ${image}),
    "unkernel": "${unkernel.version}"
  }
  JSON
''
