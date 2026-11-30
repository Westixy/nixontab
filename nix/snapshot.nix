# A booted machine, saved: the browser resumes from it in seconds instead of
# booting (~2 min). Built by booting the guest headless in v86 under Node.
# The state is tied to this exact v86 build, machine config and system.
{ lib, runCommand, nodejs, zstd, v86, rootfs }:
let
  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [ ../tools/make-snapshot.mjs ../ui/src/vmconfig.js ../ui/src/guestd.js ];
  };
in
runCommand "nixontab-snapshot"
{
  nativeBuildInputs = [ nodejs zstd ];
}
  ''
    mkdir -p site/vendor $out
    ln -s ${v86} site/vendor/v86
    ln -s ${rootfs} site/guest
    SNAPSHOT_VERBOSE=1 node ${src}/tools/make-snapshot.mjs site state.bin 1500
    zstd -q -19 -T$NIX_BUILD_CORES state.bin -o $out/state.bin.zst
    cat > $out/manifest.json <<JSON
    {
      "toplevel": "$(node -e 'console.log(require("${rootfs}/boot.json").toplevel)')",
      "v86": "${v86.version}",
      "size": $(stat -c %s $out/state.bin.zst),
      "rawSize": $(stat -c %s state.bin)
    }
    JSON
    echo "snapshot: $(du -h $out/state.bin.zst | cut -f1) (raw $(du -h state.bin | cut -f1))"
  ''
