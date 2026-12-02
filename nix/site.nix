# Static site: everything the browser needs. Any HTTP server will do if it
# answers Range requests (the guest image is read lazily) and sends
# COOP/COEP (cross-origin isolation: shared memory for the kernel's CPUs).
#   /                 the workbench bundle (ui/)
#   /vendor/unkernel  Linux on WebAssembly   /vendor/agent  agent wasm   /vendor/shell  Leptos UI
#   /guest            the NixOS images (erofs) and their manifests (nixontab's
#                     lib.manifest): the full one (nixos.erofs, manifest.json)
#                     and the lean one (lean.erofs, manifest-lean.json), for a
#                     user with no module enabled
{ runCommand, unkernel, image, imageLean, agent, shell, ui, manifest }:
runCommand "nixontab-site" { } ''
  mkdir -p $out/vendor $out/guest
  cp -r ${ui}/. $out/
  chmod -R u+w $out
  ln -s ${unkernel} $out/vendor/unkernel
  ln -s ${agent} $out/vendor/agent
  ln -s ${shell} $out/vendor/shell
  ln -s ${image} $out/guest/nixos.erofs
  ln -s ${imageLean} $out/guest/lean.erofs
  cat > $out/guest/manifest-lean.json <<JSON
  ${manifest { inherit unkernel; image = imageLean; distro = "guest/lean.erofs"; }}
  JSON
  cat > $out/guest/manifest.json <<JSON
  ${manifest { inherit unkernel image; distro = "guest/nixos.erofs"; }}
  JSON
''
