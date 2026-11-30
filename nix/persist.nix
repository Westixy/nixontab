# What the user keeps across boots, on unkernel's data disk (/data: OPFS in
# the browser, a file under Bun), and what is only a cache.
#
# The root is the image under a throwaway (tmpfs) layer: unkernel boots with
# kw.root=initramfs, which mounts /data but does not put the root's changes
# there. Before NixOS's stage 2, kw-init (system.build.kwInit, run by
# unkernel's initramfs as /usr/local/sbin/kw-init) mounts:
#
#   - the user's state, /data/nixontab/state: bind mounts of
#     nixontab.persist.directories and .files (home, /etc/nixos, uid/gid
#     allocations...); nothing else of the root is kept;
#   - the Nix store as a cache, /data/nixontab/nix-cache: an overlay on /nix,
#     so what the user adds to the store is not downloaded again at each
#     boot. It is not part of the state (secrets never go there either:
#     they live in /run). When the image changes, its database is made
#     again: the new image's registration, plus the paths the user added
#     whose whole closure is still there; the others are dropped.
#
# Without a data disk (a throwaway session) all of this is skipped: the
# root's tmpfs layer holds everything until the machine stops.
{ config, lib, pkgs, ... }:
let
  cfg = config.nixontab.persist;
  nix = config.nix.package;
  path = lib.makeBinPath [ pkgs.coreutils pkgs.util-linux pkgs.findutils pkgs.gnugrep nix ];
in
{
  options.nixontab.persist = {
    directories = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [ ];
      description = "Directories kept across boots (bind mounts from /data/nixontab/state).";
    };
    files = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [ ];
      description = ''
        Files restored at each boot from /data/nixontab/state/files (copied
        in, so that a program may replace them). They are saved back by
        nixontab-persist-files at shutdown.
      '';
    };
  };

  config = {
    nixontab.persist.directories = [ "/home" "/root" "/etc/nixos" "/var/lib/nixos" ];
    nixontab.persist.files = [ ];

    # Files: saved back at shutdown (they were copied in by kw-init).
    systemd.services.nixontab-persist-files = lib.mkIf (cfg.files != [ ]) {
      description = "nixontab: save the persisted files";
      wantedBy = [ "multi-user.target" ];
      unitConfig.ConditionPathIsMountPoint = "/data";
      serviceConfig = {
        Type = "oneshot";
        RemainAfterExit = true;
        ExecStop = pkgs.writeShellScript "nixontab-persist-files" ''
          for f in ${lib.escapeShellArgs cfg.files}; do
            [ -e "$f" ] || continue
            mkdir -p "$(dirname "/data/nixontab/state/files$f")"
            cp "$f" "/data/nixontab/state/files$f"
          done
        '';
      };
    };

    system.build.kwInit = pkgs.writeScript "kw-init" ''
      #!${pkgs.bash}/bin/bash
      # unkernel's initramfs runs this in the root (see nix/persist.nix), then NixOS.
      export PATH=${path}
      log() { echo "nixontab: $*" > /dev/hvc0 2>/dev/null || true; }
      exec 2>/dev/hvc0 # errors on the console (the boot log)
      image=$(cat /usr/lib/kw-image)

      if mountpoint -q /data; then
        state=/data/nixontab/state cache=/data/nixontab/nix-cache
        mkdir -p $state $cache/upper $cache/work

        # The Nix store and database, as a cache on the data disk. Its lower
        # layer is the image itself (unkernel's erofs mount, under the old
        # root), not the root overlay: overlays stacked on an overlay
        # corrupted substituted paths (hash mismatches).
        mount -t overlay overlay -o lowerdir=/run/kw-lower/kw/distro/nix,upperdir=$cache/upper,workdir=$cache/work /nix
        if [ "$(cat $cache/image 2>/dev/null)" != "$image" ]; then
          log "image $image: making the Nix database again"
          keep=/run/nixontab-keep.db
          : > $keep
          if [ -e /nix/var/nix/db/db.sqlite ]; then
            # The paths the user added (in the cache's layer) whose closure,
            # as the old database knows it, is all still there.
            for p in $(ls $cache/upper/store 2>/dev/null | grep -v '^\.'); do
              closure=$(nix-store -qR /nix/store/$p 2>/dev/null) || continue
              ok=1
              for q in $closure; do [ -e "$q" ] || { ok=; break; }; done
              if [ -n "$ok" ]; then nix-store --dump-db $closure >> $keep 2>/dev/null; else rm -rf $cache/upper/store/$p; fi
            done
          fi
          rm -rf /nix/var/nix/db
          nix-store --load-db < /nix-path-registration
          [ -s $keep ] && nix-store --load-db < $keep
          rm -f $keep
          echo "$image" > $cache/image
        fi

        # The user's state.
        for d in ${lib.escapeShellArgs cfg.directories}; do
          mkdir -p "$state$d" "$d"
          mount --bind "$state$d" "$d"
        done
        # Files are copied in, not bind mounted (systemd replaces some, e.g.
        # /etc/machine-id, and refuses a mount point); see nixontab.persist.files.
        for f in ${lib.escapeShellArgs cfg.files}; do
          [ -s "$state/files$f" ] || continue
          mkdir -p "$(dirname "$f")"
          cp "$state/files$f" "$f"
        done
        # A stable machine id, made on the first boot.
        if [ ! -s $state/files/etc/machine-id ]; then
          mkdir -p $state/files/etc
          tr -d - < /proc/sys/kernel/random/uuid > $state/files/etc/machine-id
        fi
        cp $state/files/etc/machine-id /etc/machine-id
        chmod 700 /root
      else
        log "no data disk: nothing is kept"
        nix-store --load-db < /nix-path-registration
      fi
      exec ${config.system.build.toplevel}/init
    '';
  };
}
