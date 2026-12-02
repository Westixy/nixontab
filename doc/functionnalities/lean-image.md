# Lean and full images

**Status:** working (two images; the page picks one by the user's modules)
**Code:** `core/nix/guest.nix` (the lean base), `nix/full.nix` (the full image), `flake.nix` (`guest`, `guestLean`, `image`, `image-lean`), `nix/site.nix` (`guest/lean.erofs`, `manifest-lean.json`), `ui/src/vm.ts` (`prepareVm`: the choice)

## Index
<!-- index -->
- L21: TL;DR
- L32: Technical documentation
  - L34: What the lean base leaves out
  - L55: Which one boots
- L63: Dependencies
- L68: Known problems
- L74: TODO
- L79: Tests
  - L81: Covered
  - L90: Not covered

<!-- /index -->

## TL;DR

Two NixOS images. The **lean** one is what a new user (no module enabled)
boots: NixOS's essentials and Nix, nothing else — no Python, no default tools,
no docs, no copy of nixpkgs (288 MB, against 831 MB). The **full** one adds
what modules need (guest secrets and SSH agent, himalaya, git/vim/curl, Claude
Code, IronClaw). The page picks the lean one when the user has no module
enabled; enabling one makes the next start use the full one. Until images are
built per user from their modules (module-protocol.md), these are the two
steps.

## Technical documentation

### What the lean base leaves out

| Left out | Why it was there | Saved |
|---|---|---|
| a copy of nixpkgs (`nixpkgs.flake.setNixPath/setFlakeRegistry`) | `nix shell nixpkgs#…` without a download | 207 MB |
| Python (`nixos-rebuild-ng`: `system.disableInstallerTools`) | rebuilding in place; images are built outside | 138 MB |
| GnuPG (`systemd-importd`, suppressed) | importing machine images | 14 MB |
| perl/rsync/strace (`environment.defaultPackages`), man/info/NixOS docs, command-not-found | the usual NixOS defaults | — |
| secrets.nix, ironclaw.nix, git, vim, htop, curl, Claude Code | modules | — |

Perl stays (NixOS's activation scripts: users, `/etc`): decided by the user.
Added on the user's request (2026-12-02), in every image: `btop` (system
monitor) and `ufetch` (a shell script summary; with `nixos-version` back for
its OS line): +1.3 MB. fastfetch was turned down: 450 MB of closure (230 MB
for `fastfetchMinimal`).
`system.switch.enable = false` (no in-place switch). `full.nix` imports the
base and turns each of these back on, so the full image behaves as before.

In the lean machine, `nix shell nixpkgs#hello` still works: it fetches nixpkgs
the first time (no registry copy), then substitutes from cache.nixos.org.

### Which one boots

`prepareVm` (vm.ts) reads the user's modules (`vault.modules()`): none enabled
→ `guest/manifest-lean.json`, else `guest/manifest.json`. Each manifest names
its image (`distro`), so `startVm` mounts the right one. Switching from one to
the other is an image change: the saved session (memory) of the other image is
not resumed, the user's state and store cache follow (persistence.md).

## Dependencies

- guest-system.md, persistence.md, modules.md, module-protocol.md (per-user
  images: the end of this two-step approach).

## Known problems

- Enabling a module in a lean machine takes effect at the next start (the
  Bureau should say so and offer to restart: with the Réglages page).
- The images are built for everyone, not from each user's modules.

## TODO

- "Restart to install" after enabling a module.
- Per-user images: see [module-protocol.md](module-protocol.md#todo).

## Tests

### Covered

- `tests/boot.mjs` (Bun) on the lean image: 8/8 (systemd, the user, sudo,
  DHCP, HTTPS, Nix substituting from the cache, a pty).

- Chromium: a new user boots the lean image (no `git`), the Wizard opens on
  Réglages; with a module enabled, the next start boots the full image (`git`
  there) on the same data disk.

### Not covered

- The Wizard opened on the Connexions section precisely (checked by its page,
  not its tab).
