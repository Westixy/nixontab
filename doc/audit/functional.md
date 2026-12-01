# Functional audit: Mowgli (nixontab)

Date: 2026-12-01 · Commit audited: `8aaf7ac` (main) · Auditor: Claude (read-only: no source changed)

> Another agent was editing 12 doc pages at the same time (`doc/ai-modules/*.md`, `accounts.md`,
> `github.md`, `modules.md`, `ssh-agent.md`). Those edits only change the "Code:" lines; no status
> changed. This audit was written against what those pages said while it ran.

## Summary

- **The code matches the docs on the big claims.** Every module or functionality that the docs call
  working has real code behind it. No `todo!()` or `unimplemented!()` exists in server/, shell/,
  agent/ or ui/src. The UI↔server contract is **clean**: every route the page calls exists on
  nixontabd, with matching methods. The Leptos↔TS bridge (`DeskBridge`) and the agent RPC
  (`fs.*`, `vm.exec`, `agent.*`) also match on both sides.
- **The headless VM boot test passes**: `bun tests/boot.mjs result`, 8/8. But systemd reports
  a 27.6 s startup, against the README's "~15 s".
- **Every cheap test passes** (11 commands): server unit tests (14/14), shell and agent compile
  checks, UI typecheck, doc-index, i18n, the catalogue, guest secrets (with `--nix`), "My secrets",
  the modules API and the port proxy. Note: `cargo check` on the agent **fails when run for the
  host target**. It passes for `wasm32-unknown-unknown`, the only target it is built for. This is
  expected, not a bug.
- **Nothing in a browser could be checked here**: there is no Chromium on this machine. That
  covers 11 of the 20 `tests/*.mjs` (ui-smoke, vm-features, suspend-resume, settings-sync,
  ui-baloo, ui-connections, ui-courrier, ui-onboarding, wm-close, custom-secrets-vm, agent-live).
  So boot menu, suspend/resume, window manager, Bureau and Courrier rest on code reading only.
- **The docs have drifted from the code in several places** (details in the matrix, column
  "gaps"):
  - The index's status for marketplace and UX overhaul.
  - The index's test table: it still calls scenarios "ad-hoc", but they are now in `tests/`.
  - ui-user, window-manager and i18n still say settings are kept per browser. They are now
    synced with the server.
  - ui-user still calls Courrier a placeholder. It is implemented, read-only.
  - modules.md says field patterns are not validated. The server validates them.
  - README says the explorer opens on `nixontab:/root`. It opens on `/home/user`.
  - The modules index lists 4 catalogue modules. There are 5.
- **Real gaps** (these match the docs' own "partial"/"planned"):
  - Compta and Sites spaces are placeholder pages.
  - Dolibarr, website, deploy-target, MCP and Claude Code (as a module) are not implemented.
  - No per-user image is built.
  - GitHub needs a server client id. Without one, the "Connect GitHub" button is still offered
    and fails with a 501 error.
  - The port proxy has no UI entry: it opens only from devtools (`nixontab.openGuestPort`), or
    when IronClaw uses it internally.

## Matrix

Real status: **works** (code complete, test ran here and passed) · **works\*** (code complete;
the test needs Chromium or a VM and was not run here) · **partial** · **stub** (UI or config
only, no behaviour) · **not implemented**.

### Functionalities (doc/functionnalities/)

| Functionality | Documented | Real | Evidence | Gaps / drift |
|---|---|---|---|---|
| Guest system | working | works (boot test 8/8 on the older `result/` build) | `nix/guest.nix`, `nix/full.nix`, flake `guest`/`guest-lean` (flake.nix:38-61) | — |
| VM runtime | working | works under Bun (boot test passed); browser untested here; one known bug | `ui/src/vm.ts` (exec :382, pagehide stop :374) | Tab crash on reload (vm-runtime.md) is still open; a wrapper that tracks workers exists (vm.ts:79) but terminating them is disabled |
| Boot menu | working | works\* | `shell/src/splash.rs` (Interface :769, knobs :755, key :914-1001); `ui/src/main.ts:36-140` (`?boot=now/menu`) | Duplicates Réglages (see UX). Knob notes are English only (documented) |
| Persistence | working | works\* | `nix/persist.nix` (kw-init) | `tests/session.mjs` needs `.#image-next` (not run) |
| Suspend and resume | working | works\* | `ui/src/session.ts:126` (visibilitychange), gzip+age (commit 8aaf7ac) | `tests/suspend-resume.mjs` needs Chromium (not run) |
| Network (WISP) | working | works (policy unit test) / works\* (end to end) | `server/src/wisp.rs`, `policy.rs` (test `denies_internal_destinations` passes) | No IPv6/UDP, no quota (documented) |
| Port proxy | partial | **works on the server**; no way in from the UI | `tests/port-proxy.mjs` **passed** (GET, POST, SSE, parallel, upgrade, 502/404/401); `ui/src/main.ts:200-209` exposes only `window.nixontab.openGuestPort` | **UX dead end**: no Bureau or palette entry for a guest port (only IronClaw's window uses it) |
| Accounts | partial | partial (as documented) | `server/src/api.rs:55-57`; 300 ms fixed delay on login `api.rs:157`; tests `accounts_register_login_logout`, admin impersonation pass | No SSO, reset or lockout. Admin/impersonation is implemented (`api.rs:116-131`) |
| Vault and secrets | working | works | `server/src/secrets.rs`; unit tests (encrypt at rest, modes, export/import/rotate) pass; `ui/src/vault.ts`, `keyring.ts` (passkey PRF) | Passkey path not tested here (Chromium). `POST /api/key/export` has no caller in the UI (see contract) |
| Guest secrets | working | works | `tests/guest-secrets.mjs` and `--nix` **passed**; `ui/src/guestsecrets.ts` | `ftp/*` is allowed in the guest although no deploy-target code exists yet |
| LLM endpoint | working | works\* | `server/src/llm.rs` (anthropic/openai, streamed, grant TTL :82), `wisp.rs:134` | No end-to-end test run. Grant id leaks to the console (documented) |
| SSH agent | working | works\* | `ui/src/sshagent.ts` (Ed25519 in WebCrypto) | Chromium only |
| GitHub | partial | partial: code complete, not usable without config | `server/src/github.rs:58-59,92-93` returns **501** with no `--github-client-id` | Home suggests "Connect GitHub" (`desk.rs:947`) and Connexions shows the button (`desk.rs:1561`) even when the server cannot do it |
| Module system | partial | partial | `server/src/catalog.rs` (v1/v2 checks, patterns :82, file-path :74); `tests/catalog.mjs` and `tests/modules-api.mjs` **passed** | modules.md says patterns are not validated and the catalogue is only static: both stale (the server checks patterns and serves `/api/catalog`). No per-user image build |
| User interface (Bureau) | partial | partial | `shell/src/desk.rs` (onboarding :801, home :934, Moi :1100, Machine :1298, Connexions :1489, Admin :1835, Assistant :1936, Courrier :2094, placeholder :2218-2252) | ui-user.md "spaces are placeholders" is stale for **Courrier** (list and read work via himalaya). "Machine settings only in this browser" is stale (synced, `ui/src/settings.ts`). Dead `"courrier"` arm in `view_space` (desk.rs:2225, unreachable after the early return :2221) |
| Code interface | working | works\* | `ui/src/workbench.ts:60` (root = `/home/user`), `fsguest.ts:50` (`watch()` is a no-op) | README says `nixontab:/root`: stale. No file watching (documented) |
| Assistant (page Rig agent) | partial (to be retired) | partial | `agent/src/lib.rs` (3 tools; providers anthropic-key / anthropic-oauth / openai-compatible :283-305); `cargo check --target wasm32` passes; `ui/src/desk.ts:88-103` (Bureau init with the vault key) | In the code interface the key is typed in the view again (`shell/src/agent.rs:155-163`). "Ask before sending" is prompt text only |
| Module protocol | partial | partial | `ui/src/sessionconfig.ts` (orga = README only :148), `desk.ts:180` (`orga: []`) | Writes go one way. Session directives live in sessionStorage |
| Resource monitor | partial | works\* | `ui/src/monitor.ts` (569 lines); window registered `main.ts:174` | Not tested under load (documented) |
| Lean and full images | working | works\* | `ui/src/vm.ts:177-184` picks lean/full by enabled modules; flake `image-lean` | The local `result/` site is older: it has no `manifest-lean.json`. Images are not per user (documented) |
| Window manager | partial | works\* | `ui/src/wm.ts` (palette :562), `tests/wm-close.mjs` (not run) | window-manager.md "layout kept per browser" is stale: the layout syncs via `/api/settings` (`settings.ts:19`, `wm.ts:624`) |
| Settings on the server (ux-overhaul step C) | (inside ux-overhaul) | works | `server/src/settings.rs` (unit test `checks_and_migrates` passes), `ui/src/settings.ts`, `GET/PUT /api/settings` | Not listed as a functionality; ui-user, window-manager and i18n pages still describe the old per-browser behaviour |
| Light snapshots | planned | not implemented | design only | — |
| Module architecture | planned | not implemented (design) | — | — |
| Module marketplace | index: **planned**; page: **in progress (M0–M2 done)** | partial (format 2 manifests, `/api/catalog`, v1→v2 migration) | `ui/public/modules/mowgli/*/module.json`, `catalog.rs`, `tests/modules-api.mjs` passed | **The index status contradicts the page** |
| UX overhaul | index: **planned**; page: **partial** | partial (Réglages, onboarding, Courrier, settings sync, IronClaw window done) | see above | **The index status contradicts the page** |
| Gaston parity | partial | partial | mail via himalaya only | — |
| i18n | working | works | `node tools/i18n-check.mjs`: 325 strings, 0 missing in French | Index "open work" still lists 2 false positives to exclude: resolved (the check passes). i18n.md says the switch is only in Réglages: the language now also syncs from the server (`vm.ts:171`) |

### Modules (doc/ai-modules/)

| Module | Documented | Real | Evidence | Gaps |
|---|---|---|---|---|
| Secret / My secrets | working | works | `mowgli/secrets` manifest; `ui/src/customsecrets.ts`; `tests/custom-secrets.mjs` **passed**; server file-path rule tested | VM variant (`custom-secrets-vm.mjs`) not run |
| Anthropic (`llm-provider`) | working | works\* | the `llm/anthropic` secret of the `mowgli/assistant` manifest; `llm.rs` | Not a separate manifest: it lives inside the assistant module (documented split TODO) |
| Baloo (`agent`) | partial | partial | `ui/src/personas.ts`, `desk.ts:98-103` (persona sent to `agent.init`), `main.ts:156-170` | Runs in the page; rules are in the prompt only |
| IronClaw (`agent`) | partial | partial / works\* | `nix/ironclaw.nix`, `ui/src/ironclaw.ts`, engine select in the assistant manifest; `tests/ui-baloo.mjs` (not run) | The persona is not handed to IronClaw (documented) |
| Claude Code (`agent`) | planned | not implemented as a module | `claude-code` package in `nix/full.nix:10`; usable from a terminal only | — |
| Mail account (himalaya) | working | works\* | `mowgli/himalaya`; Courrier list/read `desk.ts:205-209`; `tests/ui-courrier.mjs` (needs dovecot and Chromium, not run) | No send, reply or folders in the UI (documented) |
| SSH key | working | works\* | `sshagent.ts` | — |
| Git over HTTPS/SSH | working | works\* | credential helper (`nix/secrets.nix`), `git/*` guest pattern (test passed) | Hosts are not per module |
| GitHub (`git-forge`) | partial | partial | see GitHub above | 501 without a client id |
| FTP/SSH deploy | planned | not implemented | no code; `ftp/*` secret pattern only | — |
| Website | planned | **stub** (config form + placeholder space) | `mowgli/website` manifest; `desk.rs:2229-2252` "This space is coming soon" | — |
| Dolibarr | planned | **stub** (config + API key saved) | `mowgli/dolibarr` manifest; Compta space is a placeholder | — |
| MCP server | planned | not implemented | no code | — |

## Test runs

Environment: `nix develop` (the flake's devShell: nodejs, bun, Rust toolchain). No Chromium or
puppeteer is installed. The times include compiling.

| Command | Result | Duration |
|---|---|---|
| `cd server && cargo test` | **pass**: 14 passed, 0 failed | 14 s |
| `cd shell && cargo check` | **pass** | 56 s |
| `cd agent && cargo check` (host target) | **fail** (expected): 3 errors, "future is not `Send`" (`Rc<RefCell<…>>` / `JsFuture`) at lib.rs:249 and similar. Rig requires `WasmCompatSend`, which is `Send` on the host | 32 s |
| `cd agent && cargo check --target wasm32-unknown-unknown` | **pass** | 41 s |
| `cd server && cargo build` | **pass** | 8 s |
| `cd server && cargo clippy` | pass, 7 warnings | 31 s |
| `cd ui && npx tsc --noEmit` | **pass** | 4 s |
| `node tools/doc-index.mjs --check` | **pass**: "indexes up to date" | <1 s |
| `node tools/i18n-check.mjs` | **pass**: 325 strings, 0 missing in French, 14 French entries unused (server messages) | <1 s |
| `node --experimental-strip-types tests/catalog.mjs` | **pass** (5 manifests, format 2 = catalog-v1.json) | <1 s |
| `node --experimental-strip-types tests/guest-secrets.mjs` | **pass** | <1 s |
| `node --experimental-strip-types tests/guest-secrets.mjs --nix` | **pass** ("same as the image") | 1 s |
| `node --experimental-strip-types tests/custom-secrets.mjs` | **pass** | 1 s |
| `node --experimental-strip-types tests/modules-api.mjs server/target/debug/nixontabd` | **fail** with the stale debug binary from 2026-11-30 (`SyntaxError: Unexpected end of JSON input`); **pass** after `cargo build` | <1 s |
| `node --experimental-strip-types tests/port-proxy.mjs server/target/debug/nixontabd` | **pass** | 1 s |
| `bun tests/boot.mjs result` (older `result/` site, network on) | **pass**: 8/8 (systemd, multi-user with no failed unit, root, user + sudo, DHCP, HTTPS, Nix substitute, pty). systemd reports `Startup finished in 11.0s (kernel) + 16.5s (userspace) = 27.6s`, against the README's "~15 s" | 47 s |

Not run:
- **Needs Chromium/puppeteer** (none on this machine): `ui-smoke`, `vm-features`,
  `suspend-resume`, `settings-sync`, `ui-baloo`, `ui-connections`, `ui-onboarding`, `wm-close`,
  `custom-secrets-vm`.
- **Also needs dovecot**: `ui-courrier`.
- **Needs a real LLM key** (secrets forbidden for this audit): `agent-live.mjs`.
- **Calls the real api.anthropic.com**: `agent-node.mjs`.
- **Needs `nix build .#image-next` and three kernels**: `session.mjs`.
- **Long build** (a fresh `nix build .#site` was not made): the VM tests above would need it.
  The local `result/` is older: no lean image.

Caution: `tests/modules-api.mjs` (and other tests) default to `server/target/debug/nixontabd`
without rebuilding it. A stale binary gives a misleading JSON parse error, not a clear failure.

## UI ↔ server contract

Server routes (`server/src/api.rs:46-66`, `main.rs:125-129`) against the callers in `ui/src/*.ts`,
`ui/public/agent/worker.js` and `shell/src/*.rs`:

| Route | Server | Client | Status |
|---|---|---|---|
| `POST /api/session` | yes | vault.ts:48 | ok |
| `GET /api/secrets`, `GET/PUT/DELETE /api/secrets/{*name}` | yes | vault.ts:120-147 | ok |
| `GET /api/reveal/{*name}` | yes | vault.ts:138 | ok |
| `POST /api/unwrap` | yes | vault.ts:94 | ok |
| `POST /api/key/rotate`, `/api/key/import` | yes | vault.ts:278, 289 | ok |
| `POST /api/key/export` | yes | — | **server only**, no UI caller (unit-tested `modes_export_import_rotate`) |
| `POST /api/llm/grant` | yes | vault.ts:169 → `/wisp/?grant=` (vm.ts:314) | ok |
| `POST /api/account/register/login/logout` | yes | vault.ts:197-215 | ok |
| `GET /api/catalog` | yes | catalog.ts:92 (falls back to the files) | ok |
| `GET/PUT /api/modules` (v1) | yes | vault.ts:242, 264 | ok |
| `GET/PUT /api/modules/v2` | yes | — | **server only** (used by tests/modules-api.mjs). The Bureau still saves v1 although it reads the format 2 manifests |
| `GET/PUT /api/profile` | yes | vault.ts:256-260 | ok |
| `GET/PUT /api/settings` | yes | vault.ts:248-252 | ok |
| `GET /api/admin/users`, `POST /api/admin/impersonate` | yes | vault.ts:222-227 | ok |
| `POST /api/github/device`, `/poll` | yes (501 without a client id) | vault.ts:178-184 | ok, but see GitHub |
| `POST /api/proxy`, `GET /api/proxy/{ticket}/control` (ws), `/conn/{id}` (ws) | yes | vault.ts:157, portproxy.ts:19-45 | ok (test passed) |
| `GET /wisp/` (ws) | yes | vm.ts:314 | ok |
| `ANY /llm-relay/{host}/{*path}` | yes (off unless `--relay-host`) | worker.js:21-25 (code interface, "Go through the relay") | ok. With no relay host set, the checkbox is still offered and calls fail |

In-page contracts:
- **`DeskBridge`** (shell/src/desk.rs:28-90 ↔ ui/src/desk.ts:143-245): all 27 methods are on
  both sides.
- **Host RPC** (agent/src/lib.rs `vm.exec`/`fs.read`/`fs.write`; shell/src/agent.rs
  `agent.*` ↔ ui/src/rpc.js:18-24): matches.
- **`agent.init` payload**: `{config:{type, apiKey|accessToken|baseUrl, model, persona?, relay?}}`
  (desk.ts:101, agent.rs:157-163). It matches `InitConfig` (flattened `ProviderConfig` + `persona`).

No route called by a client is missing on the server.

## UX dead ends and duplicates (from the code)

1. **Port proxy is reachable only through devtools**: `window.nixontab.openGuestPort(port)`
   (main.ts:200-209). There is no Bureau entry and nothing in the palette.
2. **Settings are duplicated**:
   - Interface (code/user): boot menu (splash.rs:769, 830), Réglages (`setStartInterface`), and
     `?ui=`.
   - Machine size and disk: boot menu knobs (splash.rs:755) and Réglages › Machine
     (desk.rs:1363).
   - Key custody (unlock, new key, give to server, passkey): boot menu (splash.rs:914-1001) and
     Réglages › Moi › Sécurité (desk.rs:1247-1290). These are two parallel action maps
     (main.ts:79-92 and desk.ts:223-234).
   - The assistant key: Bureau (vault `llm/anthropic`) and code interface (typed in the agent
     view, shell/src/agent.rs).
3. **URL-only switches**: `?boot=now`, `?boot=menu` (main.ts:36, 107-116), `?ui=code|user`
   (main.ts:43).
4. **Devtools-only hooks**: `nixontab.refreshSession`, `nixontab.openSettings`, `nixontab.wm`,
   `nixontab.ports`.
5. **Buttons offered that the server cannot serve**:
   - "Connect GitHub" without `--github-client-id` (501).
   - "Go through the nixontab relay" without `--relay-host`.
6. **Placeholder spaces**: Compta and Sites (desk.rs:2218-2252) show "This space is coming soon"
   with a single "Connection settings" button.
7. **Module changes on a lean machine apply at the next start only.** The full image is picked
   at boot (vm.ts:177-184). The Bureau says so in a note; there is no restart prompt
   (documented in lean-image.md).
8. **The Baloo engine is read once at page start** (main.ts:156-157). Switching
   Claude ↔ IronClaw needs a reload, as the manifest label says.

## Detailed notes

- **No stubs in code**: a grep for `todo!`, `unimplemented!`, `TODO`, `FIXME` and
  `not implemented` over server/, shell/, agent/, ui/src and nix/ finds nothing in executable
  paths. Unfinished parts show up as placeholder pages or manifests without behaviour instead.
- **Stale statements in the docs** (to fix):
  - `doc/functionnalities/index.md`:
    - Module marketplace and UX overhaul are listed as "planned"; their pages say
      in progress/partial.
    - The "Tests at a glance" table omits 13 test files and still calls suspend/resume, guest
      secrets and the monitor "ad-hoc Chromium scripts (not yet in tests/)". `tests/` now holds
      `suspend-resume.mjs`, `vm-features.mjs`, `port-proxy.mjs`, `modules-api.mjs`,
      `settings-sync.mjs`, `ui-*.mjs`, `wm-close.mjs`, `custom-secrets*.mjs`.
    - "Open work": the i18n false positives look resolved (the check passes).
  - `README.md`:
    - Explorer on `nixontab:/root` → `/home/user`.
    - Still named nixontab (the rename to Mowgli is pending).
    - "Modules … the server will build their image" is accurate as future work, but today the
      page picks lean or full.
    - The Tests section lists only 6 suites.
  - `ui-user.md`:
    - "spaces are placeholders" → Courrier works (read-only).
    - "Machine settings live in this browser" → synced to the server.
  - `window-manager.md`: "layout kept per browser" → synced.
  - `modules.md`: "field patterns are not validated" and "catalogue static" → the server
    validates patterns (catalog.rs:82) and serves `/api/catalog`.
  - `doc/ai-modules/index.md`: "Today's catalogue (… 4 modules)" → 5 (`mowgli/secrets`).
- **Settings sync** is a full functionality: server schema with migration, client cache and
  debounce, and a Chromium test. It has no page of its own; ux-overhaul.md step C describes it.
- **Agent crate on the host target**: anyone running `cargo check` in `agent/` without
  `--target wasm32-unknown-unknown` sees 3 errors. A `.cargo/config.toml` with
  `build.target = "wasm32-unknown-unknown"` would avoid that (suggestion only; not changed).
- **Clippy**: 7 warnings in nixontabd, no errors.
- **Security notes seen in passing** (all already in the docs): tokens in localStorage, LLM grant
  in the console, "ask before sending" not enforced, any `user` process can use the SSH agent.
