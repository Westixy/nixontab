# Turn a NixOS system closure into a v86 9p root filesystem:
#   fs.json   : the file tree (names, modes, symlinks, content hash per file)
#   flat/     : file contents, one zstd blob per unique sha256, fetched lazily
#   bzImage, initrd, boot.json (kernel cmdline)
{ runCommand, closureInfo, python3, zstd, gnutar, v86, toplevel }:
let
  closure = closureInfo { rootPaths = [ toplevel ]; };
in
runCommand "nixontab-rootfs"
{
  nativeBuildInputs = [ python3 zstd gnutar ];
  passthru = { inherit closure toplevel; };
}
  ''
    mkdir -p root/nix/store root/nix/var/nix root/etc root/dev root/proc root/sys root/run root/tmp root/root
    chmod 1777 root/tmp
    chmod 0700 root/root
    for p in $(cat ${closure}/store-paths); do
      cp -a "$p" root/nix/store/
    done
    cp ${closure}/registration root/nix-path-registration

    # Everything owned by root, deterministic order and mtimes.
    # --hard-dereference: the store is hardlink-optimised; v86 tools choke on
    # hardlink entries, and flat/ dedups identical content by hash anyway.
    tar -C root --owner=0 --group=0 --numeric-owner --sort=name --mtime=@1 --hard-dereference \
        -cf rootfs.tar $(ls -A root)

    mkdir -p $out/flat
    # --zstd only changes the referenced names (<hash>.bin.zst); compress
    # ourselves afterwards, in parallel (the python tool is single-threaded).
    python3 ${v86}/tools/fs2json.py --zstd --out $out/fs.json rootfs.tar
    python3 ${v86}/tools/copy-to-sha256.py rootfs.tar $out/flat > /dev/null
    find $out/flat -name '*.bin' -print0 \
      | xargs -0 -P "$NIX_BUILD_CORES" -n 64 zstd -q -19 --rm

    cp ${toplevel}/kernel $out/bzImage
    cp ${toplevel}/initrd $out/initrd
    cmdline="init=${toplevel}/init $(cat ${toplevel}/kernel-params)"
    python3 -c 'import json,sys; json.dump({"cmdline": sys.argv[1], "toplevel": sys.argv[2]}, open(sys.argv[3], "w"))' \
      "$cmdline" "${toplevel}" $out/boot.json

    echo "files: $(ls $out/flat | wc -l), flat size: $(du -sh $out/flat | cut -f1)"
  ''
