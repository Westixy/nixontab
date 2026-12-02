# The nested demo: an image that serves itself. This NixOS (the bare guest,
# plus nixontab-relay and the site without its image) runs in nixonwasm;
# with `nixontab.serve` on the kernel's command line, the relay serves the
# site on port 8080, and as the site's guest image it serves this machine's
# own disk, /dev/wda: the very bytes it booted from. A browser on it boots
# the same system, where the service stays off (no nixontab.serve). One
# image, under the wasmer registry's 512 MiB package limit.
#
# Credentials: `nixontab.basic_auth=user:password` on the kernel's command
# line (nixonwasm: -- --kernel-arg …, from a private configuration, never in
# the image). Without them the relay is open (--open-relay): keep the outer
# port on loopback.
{ lib, pkgs, relay, siteShell, unkernelVersion, ... }:
let
  cmdline = import ./kernel-cmdline.nix;
in
{
  systemd.services.nixontab-relay = {
    description = "nixontab: the demo site, its WISP relay, and this disk as its image";
    wantedBy = [ "multi-user.target" ];
    after = [ "network-online.target" ];
    wants = [ "network-online.target" ];
    unitConfig.ConditionKernelCommandLine = "nixontab.serve";
    path = [ pkgs.coreutils pkgs.gnugrep pkgs.util-linux ];
    script = ''
      site=/run/nixontab-site
      rm -rf "$site" && mkdir -p "$site"
      cp -rs ${siteShell}/. "$site/"
      mkdir -p "$site/guest"
      # The manifest vm.ts reads: this image's id (kw-init's), its command line.
      cat > "$site/guest/manifest.json" <<JSON
      {
        "image": "$(cat /usr/lib/kw-image)",
        "toplevel": "$(readlink -f /run/current-system)",
        "cmdline": "${cmdline}",
        "size": $(blockdev --getsize64 /dev/wda),
        "unkernel": "${unkernelVersion}",
        "distro": "guest/nixos.erofs"
      }
      JSON
      args=(--site "$site" --listen 0.0.0.0:8080 --serve-device /guest/nixos.erofs=/dev/wda)
      auth=$(grep -o 'nixontab\.basic_auth=[^ ]*' /proc/cmdline | cut -d= -f2- || true)
      if [ -n "$auth" ]; then
        export NIXONTAB_BASIC_AUTH=$auth
        exec ${relay}/bin/nixontab-relay "''${args[@]}"
      fi
      exec ${relay}/bin/nixontab-relay "''${args[@]}" --open-relay
    '';
    serviceConfig = {
      Restart = "always";
      RestartSec = 2;
    };
  };
}
