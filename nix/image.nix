# The NixOS closure as an unkernel distro image. unkernel's base initramfs
# mounts the disk labelled kwroot read-only under an overlay (its kw layer,
# then a writable upper: tmpfs, or the persistent data disk) and runs
# /usr/local/sbin/kw-init, else /sbin/init. Before that it checks that the
# merged root's /bin/sh runs.
#
# erofs, zstd: the kernel cannot decompress lz4 here (its vmalloc cannot map
# non-contiguous pages: "vmap: cannot map 2 non-contiguous pages").
# No dedupe/fragments: single-threaded in mkfs.erofs, minutes instead of seconds.
{ runCommand, closureInfo, erofs-utils, toplevel, bash }:
let
  closure = closureInfo { rootPaths = [ toplevel ]; };
  # Names the distro for unkernel: its changes are kept per name on the data
  # disk (/data/distros/<name>/upper), and a new image id is logged there.
  imageId = "nixos-${builtins.substring 11 16 (toString toplevel)}";
in
runCommand "nixontab-guest.erofs"
{
  nativeBuildInputs = [ erofs-utils ];
  passthru = { inherit closure toplevel imageId; };
}
  ''
    mkdir -p root/nix/store root/nix/var/nix/profiles root/usr/lib root/usr/local/sbin root/bin root/etc root/root root/var root/tmp
    for p in $(cat ${closure}/store-paths); do cp -a "$p" root/nix/store/; done
    cp ${closure}/registration root/nix-path-registration
    ln -s ${toplevel} root/nix/var/nix/profiles/system-1-link
    ln -s system-1-link root/nix/var/nix/profiles/system
    ln -s ${bash}/bin/sh root/bin/sh
    echo nixos > root/usr/lib/kw-distro
    echo ${imageId} > root/usr/lib/kw-image
    cat > root/usr/local/sbin/kw-init <<EOF
    #!${bash}/bin/sh
    exec ${toplevel}/init
    EOF
    chmod 755 root/usr/local/sbin/kw-init
    mkfs.erofs -L kwroot -zzstd --workers=$NIX_BUILD_CORES -T1 --all-root $out root
  ''
