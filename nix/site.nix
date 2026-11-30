# Static site: everything the browser needs, servable by any dumb HTTP server.
#   /            the workbench bundle (ui/)
#   /vendor/v86  emulator runtime   /vendor/agent  agent wasm   /vendor/shell  Leptos UI
#   /guest       NixOS rootfs (9p), kernel, initrd
#   /snapshot    a booted machine state to resume from (optional)
{ runCommand, v86, rootfs, agent, shell, ui, snapshot ? null }:
runCommand "nixontab-site" { } ''
  mkdir -p $out/vendor
  cp -r ${ui}/. $out/
  chmod -R u+w $out
  ln -s ${v86} $out/vendor/v86
  ln -s ${agent} $out/vendor/agent
  ln -s ${shell} $out/vendor/shell
  ln -s ${rootfs} $out/guest
  ${if snapshot != null then "ln -s ${snapshot} $out/snapshot" else ""}
''
