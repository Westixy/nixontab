# The NixOS guest, run by unkernel (Linux compiled to WebAssembly, aarch64
# user space on its JIT CPU) in the browser tab or under Bun.
#
# unkernel brings the kernel and its base initramfs: this is only the root
# file system (see image.nix), started as a container would be, without a
# kernel, an initrd or a bootloader of its own. aarch64-linux is in
# cache.nixos.org: building the guest compiles nothing.
{ config, lib, pkgs, ... }:
let
  kwbox = "/usr/bin/kwbox"; # unkernel's tools, from its kw layer (static aarch64)
in
{
  # What every machine has: NixOS run by unkernel, its host services (kwtty,
  # the console), the user, Nix. A distribution adds its own modules (Mowgli:
  # its nix/mowgli.nix, full.nix).
  imports = [ ./guest-etc.nix ./persist.nix ./prompt.nix ];

  nixpkgs.hostPlatform = "aarch64-linux";
  system.stateVersion = "26.05";
  boot.isContainer = true; # kernel and initramfs are unkernel's

  # The Nix database (the image's registration), the user's state and the
  # store cache: kw-init, before stage 2 (persist.nix).

  # --- Network: unkernel's NIC, DHCP from its user-mode stack (10.0.2.0/24).
  # TCP goes out through a WISP relay (browser: relay/) or host sockets (Bun).
  networking.hostName = lib.mkDefault "nixontab";
  networking.useNetworkd = true;
  networking.useDHCP = true;
  networking.useHostResolvConf = false; # isContainer's default; we have our own DNS
  networking.firewall.enable = false;
  networking.enableIPv6 = false; # unkernel's network has no IPv6

  # ASLR entropy read from the NixOS kernel's config, not unkernel's: its
  # vm.mmap_rnd_bits=33 is out of range there and systemd-sysctl fails.
  environment.etc."sysctl.d/55-nixos-aslr-entropy.conf".enable = false;

  # isContainer leaves udev without coldplug: networkd then waits forever for
  # eth0 ("pending"). Replay the devices once udevd is up.
  systemd.services.kw-udev-coldplug = {
    description = "unkernel: udev coldplug";
    wantedBy = [ "sysinit.target" ];
    after = [ "systemd-udevd.service" ];
    before = [ "sysinit.target" "systemd-networkd.service" ];
    unitConfig.DefaultDependencies = false;
    serviceConfig = {
      Type = "oneshot";
      RemainAfterExit = true;
      ExecStart = [
        "${pkgs.systemd}/bin/udevadm trigger --action=add --type=subsystems"
        "${pkgs.systemd}/bin/udevadm trigger --action=add --type=devices"
        "${pkgs.systemd}/bin/udevadm settle"
      ];
    };
  };

  # --- unkernel's host side ---------------------------------------------------
  # kwtty: the host's terminals and exec (spawn()/exec() over vsock).
  systemd.services.kwtty = {
    description = "unkernel: host terminal sessions over vsock";
    wantedBy = [ "multi-user.target" ];
    serviceConfig = { ExecStart = "${kwbox} tty serve"; Restart = "always"; RestartSec = 1; };
    environment.PATH = lib.mkForce "/run/wrappers/bin:/root/.nix-profile/bin:/run/current-system/sw/bin";
  };
  # The console (hvc0): a root login, shown in the boot splash.
  systemd.services.kw-console = {
    description = "unkernel console login";
    wantedBy = [ "multi-user.target" ];
    serviceConfig = {
      ExecStart = "${kwbox} tty login";
      Restart = "always";
      StandardInput = "tty";
      StandardOutput = "tty";
      TTYPath = "/dev/hvc0";
    };
    environment.PATH = lib.mkForce "/run/current-system/sw/bin";
  };
  systemd.services."serial-getty@hvc0".enable = false;
  systemd.services."console-getty".enable = false;

  # --- Nix ------------------------------------------------------------------
  # The build sandbox works (namespaces): unlike under v86, keep it on.
  nix.settings.experimental-features = [ "nix-command" "flakes" ];

  # --- Slim down: every service is boot time --------------------------------
  documentation.enable = false;
  services.timesyncd.enable = false; # the host's clock
  systemd.oomd.enable = false;

  # The user: terminals, files and the assistant run as `user` (unkernel's
  # kwtty runs sessions as uid 1000 by default); root through sudo.
  users.users.user = {
    isNormalUser = true;
    uid = 1000;
    description = lib.mkDefault "nixontab user";
    extraGroups = [ "wheel" ];
    initialHashedPassword = "";
  };
  security.sudo.wheelNeedsPassword = false;
  nix.settings.trusted-users = [ "root" "@wheel" ];
  users.users.root.initialHashedPassword = "";
  # Lean: NixOS's essentials and Nix (no perl, rsync, strace, man pages,
  # command-not-found), plus a system monitor (btop) and a summary of the
  # machine (ufetch: a shell script; fastfetch would bring 230-450 MB).
  environment.defaultPackages = lib.mkDefault [ ];
  documentation.man.enable = false;
  documentation.info.enable = false;
  documentation.nixos.enable = false;
  programs.command-not-found.enable = false;
  environment.systemPackages = [ pkgs.btop pkgs.ufetch ];
  system.tools.nixos-version.enable = true; # ufetch's OS line (a small script)
  # Images are built outside and swapped, never switched in place: no
  # nixos-rebuild (Python), no switch-to-configuration (Perl); no image import
  # service (GnuPG); no copy of nixpkgs for the registry (`nix shell nixpkgs#…`
  # fetches it the first time). A distribution can bring them back (Mowgli: full.nix).
  system.disableInstallerTools = lib.mkDefault true;
  system.switch.enable = lib.mkDefault false;
  nixpkgs.flake.setNixPath = lib.mkDefault false;
  nixpkgs.flake.setFlakeRegistry = lib.mkDefault false;
  systemd.suppressedSystemUnits = [ "systemd-importd.service" ];
  # Perl stays (NixOS's activation: users, /etc): the user decided so.
}
