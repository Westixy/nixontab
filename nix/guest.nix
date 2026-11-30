# NixOS guest that runs inside v86 (32-bit x86 emulator, in the browser).
# Root filesystem = v86 virtio-9p ("host9p"), files lazy-loaded over HTTP.
{ config, lib, pkgs, modulesPath, ... }:
{
  imports = [
    (modulesPath + "/profiles/minimal.nix")
    ./guest-etc.nix
  ];

  nixpkgs.hostPlatform = "i686-linux";
  system.stateVersion = "26.05";

  # --- Boot: v86 loads bzImage + initrd directly, no bootloader -------------
  boot.loader.grub.enable = false;
  boot.initrd.availableKernelModules = [ "virtio_pci" "9p" "9pnet_virtio" ];
  boot.initrd.kernelModules = [ "virtio_pci" "9pnet_virtio" "9p" ];
  boot.kernelParams = [
    "console=ttyS0,115200"
    "tsc=reliable" # emulated TSC is jittery; avoid clocksource fallback noise
    "mitigations=off" # pure overhead in an emulator
  ];

  fileSystems."/" = {
    device = "host9p";
    fsType = "9p";
    options = [ "trans=virtio" "version=9p2000.L" "cache=loose" "msize=512000" ];
  };

  # The rootfs is built from a closure: register it in the Nix DB on first boot
  # (same trick as the NixOS ISO).
  boot.postBootCommands = ''
    if [ -f /nix-path-registration ] && command -v nix-store >/dev/null; then
      nix-store --load-db < /nix-path-registration && rm /nix-path-registration
    fi
  '';

  # --- Slim down: every service costs seconds of emulated CPU ---------------
  networking.hostName = "nixontab";
  # Network: v86's virtio-net + WISP adapter. Its virtual router answers DHCP
  # (and DNS via DoH) in the browser; TCP goes through nixontabd's /wisp/.
  networking.useDHCP = true;
  networking.dhcpcd.wait = "background"; # never hold the boot for a lease
  networking.firewall.enable = false;
  services.timesyncd.enable = false;
  services.udisks2.enable = false;
  security.polkit.enable = false;
  systemd.oomd.enable = false;
  security.sudo.enable = false; # its setuid wrapper pulls a static musl toolchain

  # Nix in the guest, without its test suite: on i686 nothing is cached, and
  # the "everything" package gates on unit + functional tests (perl, git,
  # mercurial...). Only that gate is removed; the components are unchanged.
  nix.enable = true;
  nix.settings = {
    experimental-features = [ "nix-command" "flakes" ];
    sandbox = false; # user namespaces are costly in an emulator
  };

  # i686 has no GHC in cache.nixos.org: ShellCheck (only used as a build-time
  # lint by writeShellApplication) would bootstrap GHC from source. Tell
  # writeShellApplication there is no compiler, so it skips the lint.
  nixpkgs.overlays = [
    (final: prev: {
      shellcheck-minimal = prev.shellcheck-minimal // {
        compiler = { bootstrapAvailable = false; };
      };
      # Uncached on i686 → built from source: skip test suites (flaky under
      # load: bind's tlsdns_test times out). Only uncached leaves here, never
      # a global switch, or cached packages (glibc, gcc…) get rebuilt.
      bind = prev.bind.overrideAttrs { doCheck = false; };
      bmake = prev.bmake.overrideAttrs { doCheck = false; }; # varname-dot-make-jobs flaky under load
      # Every reference to nix (nix.conf check, nixos-rebuild…) gets the
      # test-less one, so nix-perl and its Test2Harness suite stay out.
      # nix-perl (Perl bindings, nothing in the VM uses them) is dropped from
      # `libs` too: its own test suite (Test2Harness) fails under emulation load.
      nix = prev.nix.overrideAttrs (old: {
        doCheck = false;
        checkInputs = [ ];
        passthru = old.passthru // {
          libs = builtins.removeAttrs old.passthru.libs [ "nix-perl-bindings" ];
        };
      });
    })
  ];

  # --- Console UX ------------------------------------------------------------
  # udev in the emulator can take more than 90s to announce /dev/ttyS0, and the
  # generated serial-getty@ttyS0 binds to dev-ttyS0.device: it times out and
  # the console never gets a login. Mask it and run agetty on the raw node
  # (devtmpfs creates it at boot), without waiting for udev.
  systemd.services."serial-getty@ttyS0".enable = false;
  systemd.services.nixontab-console = {
    description = "nixontab serial console (autologin root)";
    wantedBy = [ "multi-user.target" ];
    after = [ "systemd-user-sessions.service" ];
    serviceConfig = {
      ExecStart = "@${pkgs.util-linux}/sbin/agetty agetty --login-program ${config.services.getty.loginProgram} --autologin root --noclear --keep-baud ttyS0 115200,38400,9600 vt220";
      Type = "idle";
      Restart = "always";
      UtmpIdentifier = "ttyS0";
      TTYPath = "/dev/ttyS0";
      TTYReset = true;
      TTYVHangup = true;
      KillMode = "process";
      IgnoreSIGPIPE = false;
      SendSIGHUP = true;
    };
  };
  services.getty.autologinUser = "root";
  # Interactive bash startup took ~17s in the emulator, mostly bash-completion
  # (thousands of lines to parse on an emulated i686, files fetched over 9p).
  programs.bash.completion.enable = false;

  # --- guestd: PTYs and exec for the browser, over the virtio console -------
  # ttyS0 stays the boot/emergency console; terminals and the agent go through
  # guestd on /dev/hvc0 (see guestd/PROTOCOL.md).
  boot.kernelModules = [ "virtio_console" ];
  systemd.services."serial-getty@hvc0".enable = false;
  systemd.services.nixontab-guestd = {
    description = "nixontab guest daemon (PTY/exec multiplexer on hvc0)";
    wantedBy = [ "multi-user.target" ];
    after = [ "systemd-modules-load.service" ];
    environment.PATH = lib.mkForce "/run/wrappers/bin:/root/.nix-profile/bin:/run/current-system/sw/bin";
    serviceConfig = {
      ExecStart = "${pkgs.callPackage ./guestd.nix { }}/bin/nixontab-guestd /dev/hvc0";
      Restart = "always";
      RestartSec = 1;
    };
  };
  users.users.root.initialHashedPassword = "";
  environment.systemPackages = with pkgs; [
    vim
    htop
    curl
    (git.overrideAttrs { doCheck = false; doInstallCheck = false; }) # i686: built here, skip its long test suite
  ];

}
