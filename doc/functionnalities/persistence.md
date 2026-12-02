# Persistence

**Status:** working
**Code:** `core/nix/persist.nix` (kw-init), `core/nix/image.nix` (cmdline), `core/web/src/vm.ts` (data disk), `tests/session.mjs`

## Index
<!-- index -->
- L21: TL;DR
- L29: Technical documentation
  - L31: Boot sequence
  - L52: The disk in the page
- L58: Dependencies
- L67: Known problems
- L75: TODO
- L80: Tests
  - L82: Covered
  - L89: Not covered

<!-- /index -->

## TL;DR

What the user keeps across boots, on unkernel's **data disk** (OPFS in the
browser, a file under Bun): their **state** (`/home`, `/root`, `/etc/nixos`,
uid/gid allocations) and the **Nix store as a cache** (not re-downloaded at
each boot; rebuilt when the image changes). The rest of the root is
throwaway. Secrets never go there (they live in `/run`).

## Technical documentation

### Boot sequence

1. unkernel's initramfs, with `kw.root=initramfs` on the kernel command line:
   the root is the image under unkernel's kw layer and a **tmpfs** layer; the
   data disk (label `kwdata`) is mounted on `/data` and moved into the root.
2. `/usr/local/sbin/kw-init` (`system.build.kwInit`, persist.nix), before
   NixOS's stage 2:
   - mounts an overlay on `/nix`: lower = the image itself
     (`/run/kw-lower/kw/distro/nix`, unkernel's erofs mount), upper =
     `/data/nixontab/nix-cache/upper`. Stacking it on the root overlay
     corrupted substituted paths (hash mismatches);
   - when the image id changed (`$cache/image`): rebuilds the Nix database:
     the new image's `/nix-path-registration`, plus `nix-store --dump-db` of
     each path the user added whose whole closure still exists; the others
     are deleted from the cache;
   - bind-mounts `nixontab.persist.directories` from `/data/nixontab/state`;
     copies `nixontab.persist.files` in (and a service copies them back at
     shutdown); makes a stable `/etc/machine-id` once;
   - `exec`s the system's `init`.
3. Without a data disk: only the database is loaded; everything is in tmpfs.

### The disk in the page

`kwdata-<user id>` in OPFS (one per user), size from the boot menu (it only
grows), "keep" needs the per-user Web Lock (one tab) and OPFS. Erase:
`resetDataDisk`. Throwaway: the template in memory.

## Dependencies

- **Guest system** (image, cmdline), **VM runtime**, **Boot menu** (disk
  settings), **Accounts** (a disk per user).

- A second tab of the same user (the disk is locked by the first), or a
  browser without persistent storage: the session is throwaway, and the
  Bureau says so in a banner (`keepBlocked`), not only the console.

## Known problems

- Imperatively installed profiles (`nix profile`) are rebuilt only if their
  closure survives an image update.
- Data disks of the earlier model (whole root persisted, before kw.root) are
  not migrated: such a user starts with an empty `/home`.
- A file the user writes in `/home` is stored in clear on the OPFS disk.

## TODO

- Encrypt the data disk (it is the user's clear-text state).
- Export / import a disk (unkernel has `importDataDisk`, kwsparse).

## Tests

### Covered

- `tests/session.mjs` (Node, 11 checks): a file and a package survive a
  reboot; on the next image (`.#image-next`) the file survives, the new
  system is valid in the Nix database, its new package runs, the user's
  package is still in the cache, root is overlay, `/home` comes from the state.

### Not covered

- A package whose closure does not survive an image update (it is dropped).
- `nixontab.persist.files` (no file is declared yet).
