# The nested demo: nixontab served from inside the guest. The guest (this
# NixOS, run by nixonwasm in a WASI runtime) runs nixontab-relay on port
# 8080, serving the demo site, whose page boots a NixOS in the browser:
# Linux on wasm, serving Linux on wasm. nixonwasm forwards a host port to
# it (-- --forward 8080:8080).
# The relay has no accounts (--open-relay: it does not listen on loopback):
# put the outer port behind an authentication, or on loopback.
{ lib, relay, site, ... }:
{
  networking.hostName = lib.mkForce "nixontab-server";
  systemd.services.nixontab-relay = {
    description = "nixontab: the demo site and its WISP relay";
    wantedBy = [ "multi-user.target" ];
    after = [ "network-online.target" ];
    wants = [ "network-online.target" ];
    serviceConfig = {
      ExecStart = "${relay}/bin/nixontab-relay --site ${site} --listen 0.0.0.0:8080 --open-relay";
      DynamicUser = true;
      Restart = "always";
      RestartSec = 2;
    };
  };
}
