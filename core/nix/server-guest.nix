# The nested demo: nixontab served from inside the guest. The guest (this
# NixOS, run by nixonwasm in a WASI runtime) runs nixontab-relay on port
# 8080, serving the demo site, whose page boots a NixOS in the browser:
# Linux on wasm, serving Linux on wasm. nixonwasm forwards a host port to
# it (-- --forward 8080:8080).
#
# Credentials: `nixontab.basic_auth=user:password` on the kernel's command
# line (nixonwasm: -- --kernel-arg nixontab.basic_auth=…, from a private
# configuration: never in the image, which is public). Without it the relay
# is open (--open-relay): keep the outer port on loopback.
{ lib, pkgs, relay, site, ... }:
{
  networking.hostName = lib.mkForce "nixontab-server";
  systemd.services.nixontab-relay = {
    description = "nixontab: the demo site and its WISP relay";
    wantedBy = [ "multi-user.target" ];
    after = [ "network-online.target" ];
    wants = [ "network-online.target" ];
    script = ''
      auth=$(${pkgs.gnugrep}/bin/grep -o 'nixontab\.basic_auth=[^ ]*' /proc/cmdline | ${pkgs.coreutils}/bin/cut -d= -f2- || true)
      if [ -n "$auth" ]; then
        export NIXONTAB_BASIC_AUTH=$auth
        exec ${relay}/bin/nixontab-relay --site ${site} --listen 0.0.0.0:8080
      fi
      exec ${relay}/bin/nixontab-relay --site ${site} --listen 0.0.0.0:8080 --open-relay
    '';
    serviceConfig = {
      DynamicUser = true;
      Restart = "always";
      RestartSec = 2;
    };
  };
}
