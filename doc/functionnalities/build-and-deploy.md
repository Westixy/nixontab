# Build and deploy

**Status:** working (one flake builds everything; deployment is manual: a static site copied to a host and nixontabd behind a reverse proxy)
**Code:** `flake.nix` (packages, the app, the dev shell, the guest's own flake), `nix/site.nix`, `nix/server.nix`, `nix/ui.nix`, `nix/wasm-crate.nix`, `core/nix/unkernel.nix`, `core/nix/image.nix`, `core/nix/guest.nix`, `nix/full.nix`, `core/flake.nix` (nixontab: the input `nixontab`, see repo-split.md)

## Index
<!-- index -->
- L22: TL;DR
- L30: Technical documentation
  - L32: Flake outputs
  - L56: The site's layout
  - L73: Deploying
- L115: Dependencies
- L120: Known problems
- L130: TODO
- L137: Tests
  - L139: Covered
  - L144: Not covered

<!-- /index -->

## TL;DR

Everything is declared in `flake.nix` (x86_64-linux host): the NixOS guest
images, the page (Vite bundle), the two Rust → wasm crates (agent, shell),
unkernel from npm, the static site that puts them together, and nixontabd.
`nix run .` serves the built site locally. Deploying is copying the site
(dereferenced) and a nixontabd binary to a host, behind a reverse proxy.

## Technical documentation

### Flake outputs

| Output | Built by | What |
|---|---|---|
| `packages.x86_64-linux.site` (`default`) | `nix/site.nix` | the static site: everything the browser needs |
| `…image`, `…image-lean` | `core/nix/image.nix` | the full and lean guest images (erofs; lean-image.md) |
| `…image-next` | `core/nix/image.nix` | a test fixture: the full image plus `jq` (tests/session.mjs) |
| `…toplevel` | the guest's NixOS | the full system's closure |
| `…ui` | `nix/ui.nix` | `ui/` with `buildNpmPackage` (`npm run build`: `tsc --noEmit && vite build`), `npmDepsHash` pinned |
| `…agent`, `…shell` | `nix/wasm-crate.nix` | `agent/` and `shell/` → `wasm32-unknown-unknown` → `wasm-bindgen --target web` (wasm-bindgen-cli 0.2.130, must match the crates' lock) |
| `…unkernel` | `core/nix/unkernel.nix` | the unkernel npm tarball (pinned version and hash): `dist/web.mjs` (browsers), `dist/node.mjs` (Node/Bun tests) |
| `…server` | `nix/server.nix` | nixontabd (`rustPlatform.buildRustPackage`; its source is `server/` plus `ui/public/modules/`, which the catalogue's tests read) |
| `nixosConfigurations.guest`, `guest-lean` | `nix/full.nix`, `core/nix/guest.nix` | the guest systems |
| `apps.x86_64-linux.default` | inline | `nixontabd --site <site> --listen 127.0.0.1:${PORT:-8080} "$@"` |
| `devShells.x86_64-linux.default` | inline | `nodejs`, `bun`, the Rust toolchain (1.97.1, with the wasm32 target, from rust-overlay), `binaryen` |

The Rust toolchain comes from `rust-overlay` (Rig needs rustc ≥ 1.97.1;
nixos-26.05 ships 1.95). aarch64 derivations of the guest come from
cache.nixos.org or build through binfmt.

The guest ships its own flake in `/etc/nixos` (`guestFlake` in flake.nix:
the `nix/` files it needs and a `flake.nix` with nixpkgs pinned to the same
revision; `nixosConfigurations.nixontab` (full) and `lean`).

### The site's layout

```
/                    the page (ui/ bundle; modules/ = the catalogue's manifests)
/vendor/unkernel     Linux on WebAssembly
/vendor/agent        the agent wasm
/vendor/shell        the Leptos components (splash, Bureau, agent view)
/guest/nixos.erofs   the full image     /guest/manifest.json
/guest/lean.erofs    the lean image     /guest/manifest-lean.json
```

Each manifest: `image` (id), `toplevel`, `cmdline`, `size`, `unkernel`
(version), `distro` (path). In the Nix store these are symlinks. Any HTTP
server can serve the site if it answers **Range requests** (the image is
read lazily) and sends **COOP/COEP** (cross-origin isolation, for several
CPUs); without nixontabd there are no accounts, vault, WISP network nor modules API.

### Deploying

**`ADMIN=<name> deploy/redeploy.sh [ssh-host]`** does all of it for a host
without Nix (passwordless sudo there): builds `.#site` and `.#server-static`,
uploads to a staging directory (`rsync --copy-dest` from the deployed site:
only changed files travel), installs `/opt/nixontab/{bin,site}` and the
hardened unit with `--admin <name>`, moves an older layout's state
(`~/nixontab/state`, kept, plus a tarball) to `/var/lib/nixontab` once,
restarts, checks `127.0.0.1:8090`, and prints how to roll back (previous
unit, binary and site kept as `.bak.<ts>` / `.old`). The reverse proxy is not
touched.

The steps, described generically:

1. **Build** the site (`nix build .#site`) and a nixontabd for the host. For
   a host without this flake's Nix store, a statically linked nixontabd:
   `nix build .#server-static` (`pkgsStatic`; reqwest uses rustls, so it
   links statically).
2. **Copy the site dereferenced**: `rsync -aL --delete "$(readlink -f result)/" host:…/site.new/`
   (plain files, ~1.15 GB with both images). Copying the store path with
   `nix copy` would drag the guest's whole closure along.
3. **Swap and restart**: stop the service, move `site.new` → `site` and the
   new binary in place, start it. The service runs
   `nixontabd --site <site> --listen 127.0.0.1:<port> --state <state> --behind-proxy --admin <name>`.
   Use the hardened unit `deploy/nixontab.service`: a dedicated system user
   owning only its state (`/var/lib/nixontab`), `ProtectSystem=strict`,
   `NoNewPrivileges`, no capabilities, a syscall filter, memory and task
   caps. Not as a user with sudo, nor sharing a user with other apps.
4. **Reverse proxy** (Caddy, say) in front: TLS, and **basic auth** on the
   whole site: `/wisp/` needs a grant, but anyone can make an anonymous user
   and get one (server.md, "Abuse limits"). The port proxy needs a wildcard
   name and certificate for `p<port>-<token>.<host>` (port-proxy.md); give
   the site **its own registrable domain**, not a subdomain of one shared with
   other apps: guest apps on `p…-….<host>` are same-site with every
   `*.<that domain>` (cookies, SameSite).
5. **Admin account**: admin names are reserved; create it on the host with
   `NIXONTAB_PASSWORD=… nixontabd --state <state> --create-user <name>`.
6. Check: the site answers locally and through the proxy.

Keep `<state>` (with `server-key.txt`) across deploys: it is the users'
data (server.md).

## Dependencies

- **Guest system** and **Lean and full images** (the images), **Server**
  (nixontabd), **VM runtime** (unkernel).

## Known problems

- The deploy is manual (no script, no CI): the steps above by hand.
- The site is large (~1.15 GB with both images) and fully re-copied by
  rsync when the images change.
- `nix/ui.nix`'s `npmDepsHash` must be updated by hand when
  `ui/package-lock.json` changes; wasm-bindgen-cli's version must match the
  crates' `Cargo.lock`.
- Only `x86_64-linux` hosts build the flake.

## TODO

- A deploy script (build, copy, swap, check) and the server as a NixOS
  module; CI running `cargo test`, the Node tests and `tools/doc-index.mjs --check`.
- The deployment system for the users' own sites is another subject
  (module-architecture.md, `host` providers).

## Tests

### Covered

- Every test runs on `nix build .#site` (and `.#image-next`); the server's
  `cargo test` reads `ui/public/modules/` as `nix/server.nix` packages it.

### Not covered

- The deployment itself (no smoke test against a deployed host).
