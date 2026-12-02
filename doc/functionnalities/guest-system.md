# Guest system

**Status:** working
**Code:** `core/nix/guest.nix`, `core/nix/image.nix`, `core/nix/guest-etc.nix`, `core/flake.nix` (`nixosModules.guest`, `lib.mkImage`), `nix/mowgli.nix`, `flake.nix` (`toplevel`, `image`, `image-next`)

## Index
<!-- index -->
- L22: TL;DR
- L30: Technical documentation
  - L32: The image
  - L53: The NixOS configuration (guest.nix)
  - L84: /etc/nixos
- L90: Dependencies
- L96: Known problems
- L104: TODO
- L110: Tests
  - L112: Covered
  - L123: Not covered

<!-- /index -->

## TL;DR

The machine is NixOS for **aarch64-linux**, built entirely from cache.nixos.org
(nothing compiles), packed as an **erofs** image labelled `kwroot` that
unkernel's base initramfs mounts. It runs as `boot.isContainer` (unkernel
brings the kernel and initramfs). One user, `user` (uid 1000, passwordless
sudo). Its own flake is copied to `/etc/nixos` on first boot.

## Technical documentation

### The image

`core/nix/image.nix` takes the evaluated NixOS system and makes the erofs image:

- the closure of the toplevel, `kwInit` (persistence.md) and the
  interactive bash, copied to `root/nix/store`; `root/nix-path-registration`
  for the Nix database;
- mount points unkernel's initramfs moves into the root: `/dev /proc /sys
  /run /data /mnt` (without `/proc`, kw-init ran without procfs and Nix failed);
- `/bin/sh` (unkernel's initramfs checks that the merged root's shell runs),
  `/usr/lib/kw-distro` (`nixos`), `/usr/lib/kw-image` (the image id,
  `nixos-<16 chars of the toplevel hash>`), `/usr/local/sbin/kw-init`;
- `mkfs.erofs -zzstd --workers`: **zstd**, not lz4hc (unkernel's kernel
  cannot vmap the non-contiguous pages lz4 decompression wants), no
  dedupe/fragments (single-threaded: minutes instead of ~20 s).

`passthru.cmdline` is the kernel command line every boot must use:
`console=hvc0 rdinit=/init kw.root=initramfs psi=0` (`kw.root=initramfs`:
persistence.md; `psi=0`: suspend-resume.md). It is published in the site's
`guest/manifest.json` with the image id and the toplevel.

### The NixOS configuration (guest.nix)

- `boot.isContainer = true`; `networking.useHostResolvConf = false`.
- Network: networkd + DHCP on eth0 (unkernel's user-mode stack,
  10.0.2.0/24). isContainer leaves udev without coldplug, so networkd waits
  forever on eth0 ("pending"): `kw-udev-coldplug` replays the devices.
  No IPv6 (unkernel has none).
- `llm.internal` → 192.0.2.80 in `/etc/hosts`, and `ANTHROPIC_*`/`OPENAI_*`
  variables pointing at it (llm-endpoint.md).
- unkernel glue: `kwtty` (`kwbox tty serve`, the host's exec/spawn over
  vsock), `kw-console` (a root login on hvc0, the boot log in the splash).
- `sysctl.d/55-nixos-aslr-entropy.conf` disabled: its `vm.mmap_rnd_bits`
  comes from the NixOS kernel's config and is invalid on unkernel's kernel
  (systemd-sysctl failed).
- The Nix sandbox stays on (namespaces work), flakes enabled,
  `trusted-users = root @wheel`.
- `user`: normal user, uid 1000, wheel, no password; root likewise.
- The bash prompt (`prompt.nix`, `prompt.bash`): a home-made powerline
  (last status if not 0, root, the directory's last three parts, git's branch
  read from `.git/HEAD`, `nix shell`, jobs). Pure bash, no fork per prompt;
  the arrows (U+E0B0) are xterm.js custom glyphs (WebGL renderer), no font
  needed. A directory name is put in PS1 escaped (no `$(…)` runs).
  `NIXONTAB_PROMPT=plain` or the Linux console: `user@host:dir$`.
- The message of the day (`motd.bash`, in `interactiveShellInit`): when a
  terminal opens (an interactive login bash: `openPty` runs `bash -l`; not in
  subshells nor the agents' `bash -c`), Baloo's face, the system, CPUs,
  memory, whether `~` is kept, the enabled modules (`~/.session-config/`),
  and a random tip, in the user's language. Builtins only. Off:
  `NIXONTAB_MOTD=off` or `~/.hushlogin`.
- Imports `persist.nix` and `secrets.nix`.

### /etc/nixos

`guest-etc.nix` copies the guest's own flake (same nixpkgs revision; the
guest, persist and secrets modules) to `/etc/nixos` on first activation when
there is none; `/etc/nixos` is persisted, so the user's edits stay.

## Dependencies

- **VM runtime**: boots it.
- **Persistence**: kw-init, the state and store cache.
- **Guest secrets**, **LLM endpoint**, **SSH agent**: their guest sides.

## Known problems

- Rebuilding the system inside the VM is slow (emulated aarch64); the
  server is meant to build it (modules.md).
- After `nixos-rebuild switch` in the guest, a reboot boots the image's
  system again, not the switched one.
- The image is ~600 MiB (read lazily, ~50 MiB per boot).

## TODO

- Boot time (~15 s): trim services.
- Per-user images built by the server from the module configuration: see
  [module-protocol.md](module-protocol.md#todo).

## Tests

### Covered

- `tests/boot.mjs`: boots to `multi-user.target` with no failed unit,
  aarch64, 4 CPUs, root and `user` (home, sudo), DHCP, HTTPS, `nix-store -r`
  from the cache, a pty with its size.
- `tests/session.mjs`: an image update (`.#image-next`, one more package).

- `tests/vm-features.mjs` (Chromium, the VM): the message of the day and the
  powerline prompt in an interactive login bash, no message in a plain
  interactive one; the full image boots with a module on.

### Not covered

- `/etc/nixos` content and a rebuild from it.
- `kw-console` (the console login).
