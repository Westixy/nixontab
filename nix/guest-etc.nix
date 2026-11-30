# /etc/nixos: this very configuration, as an editable flake.
# Copied on activation when absent, so the user's edits are kept. Rebuilding
# it inside the VM is slow (emulated aarch64); the VPS is meant to build it.
{ config, lib, pkgs, ... }:
let
  src = config.nixontab.configSource;
in
{
  options.nixontab.configSource = lib.mkOption {
    type = lib.types.nullOr lib.types.path;
    default = null;
    description = "Flake source of this system, copied to /etc/nixos on first activation.";
  };

  config = lib.mkIf (src != null) {
    system.activationScripts.nixontab-etc-nixos = ''
      if [ ! -e /etc/nixos/flake.nix ]; then
        mkdir -p /etc/nixos
        cp -r ${src}/. /etc/nixos/
        chmod -R u+w /etc/nixos
      fi
    '';
  };
}
