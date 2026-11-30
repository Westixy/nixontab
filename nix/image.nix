# The NixOS closure as an unkernel distro image. unkernel's base initramfs
# mounts the disk labelled kwroot read-only under an overlay (its kw layer,
# then a writable layer) and runs /usr/local/sbin/kw-init, else /sbin/init.
# Before that it checks that the merged root's /bin/sh runs.
#
# kw-init is the system's (nix/persist.nix): it mounts the user's state and
# the Nix store cache from the data disk, then starts NixOS's stage 2. The
# kernel must boot with `cmdline` (passthru, also in the site's manifest):
# kw.root=initramfs keeps the root's own changes out of the data disk.
#
# erofs, zstd: the kernel cannot decompress lz4 here (its vmalloc cannot map
# non-contiguous pages: "vmap: cannot map 2 non-contiguous pages").
# No dedupe/fragments: single-threaded in mkfs.erofs, minutes instead of seconds.
{ runCommand, closureInfo, erofs-utils, nixos }:
let
  inherit (nixos.config.system.build) toplevel kwInit;
  bash = nixos.pkgs.bashInteractive;
  closure = closureInfo { rootPaths = [ toplevel kwInit bash ]; };
  # Names the image for unkernel and for kw-init (a new one rebuilds the Nix
  # database of the store cache).
  imageId = "nixos-${builtins.substring 11 16 (toString toplevel)}";
  # unkernel's bundled command line, plus kw.root=initramfs (see above).
  # psi=0: no pressure monitor threads (psimon), which systemd would start and
  # which keep unkernel from parking the CPUs for a snapshot ("did not park").
  cmdline = "console=hvc0 rdinit=/init kw.root=initramfs psi=0";
in
runCommand "nixontab-guest.erofs"
{
  nativeBuildInputs = [ erofs-utils ];
  passthru = { inherit closure toplevel imageId cmdline; };
}
  ''
    # Mount points: unkernel's initramfs moves /dev, /proc, /sys, /run (and /data)
    # into the root before it runs kw-init.
    mkdir -p root/dev root/proc root/sys root/run root/data root/mnt
    mkdir -p root/nix/store root/nix/var/nix/profiles root/usr/lib root/usr/local/sbin root/bin root/etc root/root root/var root/tmp root/home
    for p in $(cat ${closure}/store-paths); do cp -a "$p" root/nix/store/; done
    cp ${closure}/registration root/nix-path-registration
    ln -s ${toplevel} root/nix/var/nix/profiles/system-1-link
    ln -s system-1-link root/nix/var/nix/profiles/system
    ln -s ${bash}/bin/sh root/bin/sh
    echo nixos > root/usr/lib/kw-distro
    echo ${imageId} > root/usr/lib/kw-image
    ln -s ${kwInit} root/usr/local/sbin/kw-init
    mkfs.erofs -L kwroot -zzstd --workers=$NIX_BUILD_CORES -T1 --all-root $out root
  ''
