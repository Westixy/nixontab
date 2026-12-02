# Getting started

Mowgli (formerly **nixontab**; the code, binaries and browser keys still use
that name) is a NixOS machine running **in a browser tab**, with an
assistant, **Baloo**, for non-technical users: their mail, their accounting,
their small websites. This page gets a developer from a fresh clone to a
running instance, a working dev loop, the tests and a deployment.

- What each part does: [functionnalities/index.md](functionnalities/index.md)
  (one page per functionality, with status, technical doc, tests).
- The modules (mail, assistant, accounting…): [ai-modules/index.md](ai-modules/index.md).

## Prerequisites

- **Nix** with flakes enabled, on an **x86_64-linux** host (the flake only
  defines `x86_64-linux` outputs). The aarch64 guest comes from
  cache.nixos.org; anything not cached builds through binfmt (aarch64
  emulation), so enable it if you change the guest
  (`boot.binfmt.emulatedSystems = [ "aarch64-linux" ]` on NixOS).
- Disk: the built site is ~1.2 GB (two guest images) plus the build closure.
- A browser with **JSPI** (Chrome/Edge 137+, Firefox 153+, Safari 27+), and
  OPFS (any current browser; not in some private windows: the session is
  then a throwaway copy).
- For the dev loop: the flake's dev shell has everything (`nix develop`):
  Node, Bun, the Rust toolchain with the wasm32 target, binaryen. `node` and
  `bun` are not expected on the host's PATH.

## Run it

```bash
nix run .                                       # builds the site and nixontabd, serves http://localhost:8080
PORT=9000 nix run .                             # another port
nix run . -- --state ./my-state --admin alice   # extra nixontabd flags go after --
NIXONTAB_RELAY_HOSTS=api.example.com nix run .  # + the LLM relay for an endpoint without CORS
```

The first build takes a while (the images, the UI bundle, two wasm crates).
Open the page: a splash, "who are you" (a guest bound to this browser, or an
account), then the machine boots (~15–20 s) or resumes a saved session
(a few seconds). The users' data lands in `./nixontab-state/` (relative to
where you started it; `--state` to choose). All flags:
[server.md](functionnalities/server.md#command-line).

To have an admin: `NIXONTAB_PASSWORD=… nix run . -- --state ./nixontab-state --create-user alice`,
then start with `--admin alice`.

## Dev loop

The page is a static site served by nixontabd; each part is rebuilt on its
own and the server pointed at a site that contains it.

| Part | Where | Rebuild |
|---|---|---|
| The page (TypeScript, Vite, monaco-vscode-api) | `ui/` | `cd ui && npm ci && npm run build` (type-check + bundle into `ui/dist/`); `npm run typecheck` alone; `nix build .#ui` as the flake does |
| The Leptos components (splash, Bureau, agent view) | `shell/` | `nix build .#shell` (wasm32 + wasm-bindgen; or `cargo build --release --target wasm32-unknown-unknown` in the dev shell, then `wasm-bindgen --target web`) |
| The page's agent (Rig, wasm) | `agent/` | `nix build .#agent` |
| The server | `server/` | `cd server && cargo build` (`target/debug/nixontabd`), `cargo test` |
| The guest (NixOS) | `core/nix/guest.nix`, `nix/full.nix`, `core/nix/persist.nix`, `nix/secrets.nix`… | `nix build .#image` / `.#image-lean` |
| Module manifests | `ui/public/modules/` | part of the UI bundle and read by nixontabd at start (restart it) |
| Everything | | `nix build .#site` → `result/` |

A fast loop on the server: `nix build .#site` once, then
`cargo run -- --site ../result --wisp-allow-private` from `server/`.
For a UI change, `nix build .#site` again (or copy `ui/dist/` over a writable
copy of the site, `cp -rL result site-dev`); the vendor wasm and the images
come from the store and do not change.

Conventions:

- Each functionality has its page in `doc/functionnalities/` (or
  `doc/ai-modules/` for a module), updated in the same commit as the code.
  After editing one: `nix develop -c node tools/doc-index.mjs` (regenerates
  the line indexes; `--check` fails on a stale one).
- Interface strings are English in the code (`tr("…")`) with a French entry
  in `shell/src/i18n.rs`: `nix develop -c node tools/i18n-check.mjs`.
- `.secret*` files are git-ignored (test credentials).

## Running the tests

All from the repository root, in `nix develop` (for `node`/`bun`), on a
built site (`nix build .#site` → `result`). Each test's header comment
gives its exact usage.

```bash
(cd server && cargo test)                                          # the server
bun tests/boot.mjs result                                          # boot, systemd, exec, pty, network, Nix
WISP=ws://127.0.0.1:8080/wisp/ bun tests/boot.mjs result           # same, network through a running nixontabd
nix build .#image-next -o result-next
node tests/session.mjs result result-next/                         # state across reboots and an image update
node --experimental-strip-types tests/catalog.mjs                  # module manifests
node --experimental-strip-types tests/guest-secrets.mjs [--nix]    # the guest-secret allowlist
node --experimental-strip-types tests/custom-secrets.mjs           # My secrets, no VM
node tests/agent-node.mjs result                                   # the agent wasm, bogus keys
node tests/agent-live.mjs result .secret.conf                      # the agent vs. a real endpoint
```

Against the real server binary (`server/target/debug/nixontabd` or
`$(nix build .#server --print-out-paths)/bin/nixontabd`):

```bash
node --experimental-strip-types tests/modules-api.mjs <nixontabd>
node --experimental-strip-types tests/port-proxy.mjs <nixontabd>
node tests/server-hardening.mjs <nixontabd>
node tests/network-grant.mjs <nixontabd>
```

In Chromium with the VM (slow: each boots the guest). They need
`CHROMIUM=/path/to/chromium` (`nix build --inputs-from . nixpkgs#chromium`)
and `PUPPETEER=` the puppeteer-core ESM entry; run them under
`env -u LD_LIBRARY_PATH`:

```bash
node tests/vm-features.mjs result <nixontabd> [out-dir]
node tests/suspend-resume.mjs result <nixontabd>
node tests/settings-sync.mjs result <nixontabd>
node tests/custom-secrets-vm.mjs result <nixontabd>
node tests/ui-connections.mjs result <nixontabd> [out-dir]
node tests/ui-baloo.mjs result <nixontabd> [out-dir]
node tests/ui-onboarding.mjs result <nixontabd> [out-dir]
node tests/ui-courrier.mjs result <nixontabd> <dovecot> [out-dir]   # <dovecot>: …/sbin/dovecot from nix build --inputs-from . nixpkgs#dovecot
node tests/wm-close.mjs result <nixontabd>
CHROMIUM=… PUPPETEER=… node tests/ui-smoke.mjs result out/          # BASE_URL=… to test a running server; HEADED=1 to watch
```

What each covers: [functionnalities/index.md](functionnalities/index.md#tests-at-a-glance).
There is no CI yet.

## Deploying

A test deployment runs on a VPS (described generically; details in
[build-and-deploy.md](functionnalities/build-and-deploy.md#deploying)):

1. Build the site and a statically linked nixontabd (no Nix store needed on
   the host).
2. `rsync -aL --delete` the site **dereferenced** to the host (plain files,
   ~1.15 GB), and the binary.
3. Run nixontabd as a service (systemd) on `127.0.0.1:<port>`, with
   `--site`, `--state` (keep it across deploys: it holds the users and the
   server's age key) and `--admin`; create the admin once with
   `--create-user`.
   Use `deploy/nixontab.service` (a dedicated user, hardened; `deploy/redeploy.sh` installs it) with
   `--behind-proxy`.
4. Put a reverse proxy (Caddy) in front for TLS **and basic auth**: `/wisp/`
   needs a grant, but anyone can make an anonymous user and get one. The
   port proxy also needs a wildcard DNS name and certificate
   (`p<port>-<token>.<host>`), on a domain not shared with other apps.
5. Swap the new site and binary in place, restart, check it answers.

## Repository layout

| Path | What |
|---|---|
| `flake.nix` | everything: guest, images, site, server, the app, the dev shell |
| `nix/` | the guest (`guest.nix` lean, `full.nix` with the modules' packages, `persist.nix`, `secrets.nix`, `ironclaw.nix`, prompt and motd), the image (`image.nix`), the site, the server, the UI and wasm builds, unkernel |
| `ui/` | the page: VM wiring (`vm.ts`), suspend/resume (`session.ts`), the vault (`vault.ts`, `keyring.ts`), the window manager (`wm.ts`), the workbench, terminals, the monitor, the port proxy, settings; `ui/public/modules/` the module manifests; `ui/public/agent/` the agent's worker |
| `shell/` | Leptos (Rust → wasm): the splash and boot menu (`splash.rs`), the Bureau (`desk.rs`), the agent view, the French table (`i18n.rs`) |
| `agent/` | the page's agent (Rust + Rig → wasm), to be retired for IronClaw |
| `server/` | nixontabd |
| `tests/` | the test scripts (above) and `fixtures/` |
| `tools/` | doc indexes, French check, applying a module configuration (dev-tools.md) |
| `doc/` | this page, `functionnalities/`, `ai-modules/`, `architecture.md`, `audit/` |

## Glossary

| Term | Meaning |
|---|---|
| **Mowgli** | the product's new name (decided 2026-12-01); the code still says nixontab |
| **nixontabd** | the server (Rust): site, WISP, API, vault, port proxy ([server.md](functionnalities/server.md)) |
| **unkernel** | Linux compiled to WebAssembly with a JIT-compiled aarch64 CPU, from npm; runs the guest in the page (a worker per CPU) or under Node/Bun ([vm-runtime.md](functionnalities/vm-runtime.md)) |
| **guest** | the NixOS (aarch64) system inside unkernel; its image is an **erofs** file read lazily over HTTP |
| **lean / full image** | the guest without / with the modules' packages; a user with no module boots the lean one ([lean-image.md](functionnalities/lean-image.md)) |
| **kw-init**, **kwtty**, **kwbox** | unkernel's glue in the guest: `kw-init` mounts the user's state and starts NixOS (core/nix/persist.nix); `kwtty` (`kwbox tty serve`) serves the page's `exec()` and terminals over vsock; `kwbox` is unkernel's own tool in the guest |
| **OPFS** | the browser's Origin Private File System: holds the guest's data disk and the saved (suspended) session |
| **WISP** | a protocol multiplexing TCP connections over one WebSocket: the guest's network goes through nixontabd's `/wisp/` ([network-wisp.md](functionnalities/network-wisp.md)) |
| **`llm.internal`** | a host the guest reaches through WISP: an LLM API with the user's key added by the server, never in the VM ([llm-endpoint.md](functionnalities/llm-endpoint.md)) |
| **age** | the file encryption tool/format; every user has an age key, their secrets are age files ([vault.md](functionnalities/vault.md)) |
| **vault** | the user's secrets, encrypted to their age key, on nixontabd; the key held by the server or by the user |
| **passkey / PRF** | WebAuthn's PRF extension: a passkey derives a secret that unlocks the user's age key on this device without typing it |
| **`nixontab-secret`** | the guest's command for a secret, checked per program then served by the page ([guest-secrets.md](functionnalities/guest-secrets.md)) |
| **My secrets** | the user's own secrets as files or environment variables in the machine ([my-secrets.md](ai-modules/my-secrets.md)) |
| **Bureau** | the "user" interface (French for desk): Accueil, spaces, Réglages, Admin ([ui-user.md](functionnalities/ui-user.md)) |
| **Wizard** | the title of the Bureau's window in the window manager; "Mowgli" in the bar reopens it ([window-manager.md](functionnalities/window-manager.md)) |
| **Réglages**, **Moi**, **Machine**, **Connexions** | the Bureau's settings page and its sections (Me, Machine, Assistant, Connections) |
| **spaces** | the Bureau's per-module pages: **Courrier** (mail, working), Sites, Compta (placeholders) |
| **workbench** / **code interface** | the VS Code-style editor (monaco-vscode-api) on the guest's files and terminals ([ui-code.md](functionnalities/ui-code.md)) |
| **window manager** | the page as a desktop: the Wizard, Code, Terminal, Monitor, Baloo windows |
| **Baloo** | the assistant's persona: secretary, webmaster, security engineer; asks before anything leaves the machine ([agent-baloo.md](ai-modules/agent-baloo.md)) |
| **IronClaw** | an agent engine running in the guest; with engine `ironclaw`, Baloo's window is its WebUI ([agent-ironclaw.md](ai-modules/agent-ironclaw.md)) |
| **module** | something the user enables (mail, accounting, a website, the assistant…), one manifest each (`ui/public/modules/<publisher>/<name>/module.json`); `kind` provider / agent / project ([modules.md](functionnalities/modules.md)) |
| **`~/.session-config/`** | files the page writes in the guest describing the user, the machine and the enabled modules, for the agents ([module-protocol.md](functionnalities/module-protocol.md)) |
| **port proxy** | a web server in the guest shown on its own origin `p<port>-<token>.<host>` ([port-proxy.md](functionnalities/port-proxy.md)) |
| **suspend / resume** | the running machine saved (gzip'd, age-encrypted) to OPFS when the tab hides, resumed on the next visit ([suspend-resume.md](functionnalities/suspend-resume.md)) |
| **JSPI** | JavaScript Promise Integration (WebAssembly): needed by unkernel; the browser requirement |
| **COOP/COEP** | the headers that make the page cross-origin isolated, needed for shared memory (several CPUs) |
