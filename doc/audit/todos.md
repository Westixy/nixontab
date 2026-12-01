# Mowgli: TODO and technical-debt inventory

Audit of 2026-12-01, at commit `8aaf7ac` (main, clean tree). Read-only: no code changed.

## How to read this

- **Sources**: where the item comes from. `doc/f/` = `doc/functionnalities/`, `doc/m/` =
  `doc/ai-modules/`, `KP` = the page's *Known problems*, `TODO` = its *TODO*,
  `mem:` = the owner's memory notes (decisions not always in the repo), `code:` = found in code.
- **Effort**: S = under a day, M = a few days, L = a week or more / a design phase.
- **Priority**: P0 = do before anyone else uses the deployment; P1 = blocks the product goal
  (non-technical users: sites, mail, accounting; admin preconfiguration; Baloo); P2 = needed,
  not blocking; P3 = nice to have / later.
- **Deps**: item ids this one waits on.

### What was searched

- `TODO|FIXME|XXX|HACK|unimplemented!|todo!` in `server/ shell/ ui/src nix/ tests/ tools/ agent/
  flake.nix`: **zero hits**. All open work is tracked in the docs, not in code comments.
- Every *Known problems* and *TODO* section of the 28 + 14 doc pages; the index's "Open
  work" and "Big TODOs"; README *Status* / *Manual todos*.
- `git log --oneline -80` (39 commits), `git branch -a`: only `main` and `unkernel`
  (fully merged, 0 commits ahead of main: stale). No stash, no extra worktree.
- Memory notes (rename, UX overhaul, user UI, per-user images, module architecture,
  secrets design, product goal, deploy on quizz-vps).
- Debt scan: file sizes, `unwrap/expect/panic` outside tests, `any` in TS, `nixontab`
  occurrences, duplicated adapters, dead files, tests vs features.

Not done: `tools/doc-index.mjs --check` and `tools/i18n-check.mjs` could not be run (no
`node`/`bun` on the PATH of this shell); worth running in the dev shell.

---

## 1. Security

| # | Item | Sources | Effort | Prio | Rationale | Deps |
|---|---|---|---|---|---|---|
| SEC-1 | **Authenticate `/wisp/`** (require the user's token or a short-lived ticket, like `/api/llm/grant`) | code: `server/src/main.rs:163` (`wisp_upgrade` takes no user); mem: deploy-quizz-vps (Caddy basic auth exists *only* because WISP is an open TCP proxy) | S | P0 | Anyone reaching the server gets a free TCP relay to the Internet; the only guard is the reverse proxy's shared password | – |
| SEC-2 | Per-user egress quota / rate limit on WISP; accounting | doc/f/network-wisp.md KP+TODO | M | P1 | Abuse (spam via SMTP, scanning) from any account once there are real users | SEC-1 |
| SEC-3 | Login rate limiting per IP and per username, lockout | doc/f/accounts.md KP+TODO; code: `server/src/api.rs:157` (fixed 300 ms sleep only) | S | P1 | Password guessing is cheap today | – |
| SEC-4 | Session token in `localStorage` (`nixontab.token`) readable by any script of the origin | doc/f/accounts.md KP; code: `ui/src` | M | P2 | Move to an HttpOnly cookie (+ CSRF) or a non-extractable key; XSS = account takeover | – |
| SEC-5 | Technical confirmations for effects (send mail, publish, push, pay) enforced outside the prompt (MCP gateway, Claude Code hooks, IronClaw approvals, a `sendTo`-checking himalaya wrapper) | doc/f/module-protocol.md TODO; doc/f/module-architecture.md (decision "effects are not yolo"); doc/m/agent-baloo.md, mail-account.md, deploy-target.md, doc/f/gaston-parity.md KP | L | P1 | Baloo "asks before sending" only in the prompt; for non-technical users a mis-sent mail or a broken site is the main risk | MOD-6 |
| SEC-6 | Claude Code's claude.ai credentials sit in the VM while it runs (any `user` process can read them, `user` has sudo) | doc/m/agent-claude-code.md KP | M | P2 | The one exception to "no LLM key in the VM" | – |
| SEC-7 | LLM grant id / WISP URL printed in the page console by unkernel | doc/f/llm-endpoint.md KP; doc/f/vm-runtime.md KP | S | P2 | Leaks a capability to anything reading the console (extensions, screenshots) | upstream unkernel or a log filter |
| SEC-8 | Data disk (OPFS) stores `/home` in clear | doc/f/persistence.md KP+TODO | L | P2 | Snapshots are encrypted, the disk is not: inconsistent promise | – |
| SEC-9 | SSH agent: confirmation per signature for unknown hosts; several keys; RSA | doc/f/ssh-agent.md, doc/m/ssh-key.md | M | P2 | Any `user` process can sign silently | – |
| SEC-10 | GitHub: switch to a GitHub App (per-repo, short-lived tokens); today a broad `repo` OAuth token, never tested with a real client id | doc/f/github.md KP+TODO; doc/m/git-forge-github.md | M | P2 | Least privilege for the webmaster flows; decided 2026-12-01 | – |
| SEC-11 | Port proxy: the URL token is the only capability (no login); keep-alive / idle timeout of the control line | doc/f/port-proxy.md KP+TODO | S | P2 | Fine for own frames, unsafe if a preview link is shared | – |
| SEC-12 | Impersonation: notify the user or ask consent | doc/f/accounts.md TODO | S | P2 | Admin preconfiguration is a key path; it must be transparent | – |
| SEC-13 | Guest secret rule limits: an allowed program may print its secret; `/proc` walk trusts the guest | doc/f/guest-secrets.md KP; doc/f/module-marketplace.md KP | – | P3 | Accepted by design; must be stated in marketplace listings, not fixed | MOD-9 |
| SEC-14 | flakeBOM / flakeAudit (bombon + sbomnix) at image build and at run time, report only | mem: module-architecture; doc/f/module-marketplace.md D6; index Big TODOs | M | P3 | Needed before third-party modules (M4/M5) | MOD-5 |

## 2. Secrets and vault

| # | Item | Sources | Effort | Prio | Rationale | Deps |
|---|---|---|---|---|---|---|
| SECR-1 | A secrets page in the Bureau: list, delete, rotate, **access log** | doc/f/vault.md TODO; doc/f/guest-secrets.md TODO | M | P1 | The "security engineer" side of Baloo needs something to show; users must see who read what | UX-1 |
| SECR-2 | Server key rotation; no HSM; the key file is the root of everything | doc/f/vault.md KP+TODO | M | P2 | Single point of compromise; at least a documented rotation and backup | INFRA-3 |
| SECR-3 | Server-usable secrets by opt-in per secret (user-held mode) for routines/deploys without a tab | doc/f/module-architecture.md (decided) | M | P2 | Prerequisite for the scheduler and server sessions | VM-3 |
| SECR-4 | Session-scoped and orga-scoped secrets; per-secret history/expiry | doc/m/secret.md KP+TODO | M | P3 | Organisations come later | MOD-10 |
| SECR-5 | `secret-provider` interface (get/list/put/rotate + permissions); the vault as the built-in provider; HashiCorp Vault later | mem: module-architecture; doc/f/module-architecture.md open questions | L | P2 | Unifies today's per-program rule with providers | MOD-1 |
| SECR-6 | `git/*` from the gitforge provider manifest; git hosts per instance | doc/f/guest-secrets.md TODO; doc/m/git-provider.md | S | P3 | Today any `git/<host>` secret works | MOD-1 |
| SECR-7 | LLM: user's own key, monthly cap with 80 % warning, model allowlist, usage log (`llm.rs`); one key per user/orga instead of the test `llm/anthropic` | doc/f/llm-endpoint.md KP+TODO; doc/m/llm-anthropic.md; doc/f/module-architecture.md (decided); mem: assistant-baloo | M | P1 | Cost control is mandatory before giving accounts to non-technical users | – |
| SECR-8 | Faster encryption of snapshots (worker / WebCrypto for the payload; gzip in a worker): a save takes ~3 s | doc/f/suspend-resume.md KP+TODO | S | P2 | A tab closed during the save keeps the previous one | – |

## 3. Modules, providers, projects

| # | Item | Sources | Effort | Prio | Rationale | Deps |
|---|---|---|---|---|---|---|
| MOD-1 | **Validate and implement the provider/project architecture** (typed providers with MCP APIs; projects = composition + directives; `.mowgli/` layout; access "open but effects gated") | mem: module-architecture; doc/f/module-architecture.md (planned, open questions list) | L | P1 | Structures everything that follows (Sites, Compta, Courrier as projects/providers); owner said "don't implement before validating" | owner design session |
| MOD-2 | Split built-ins into providers and projects (`sites` → `website` + `deploy-target` + `git-provider`), with configuration migration | doc/f/modules.md TODO; doc/f/module-marketplace.md TODO (A6); doc/m/website.md, deploy-target.md | M | P1 | Today's catalogue mixes deploy settings into the site | MOD-1, UX-2 |
| MOD-3 | Bureau reads format 2 / `/api/modules/v2`; drop the v1 adapters | doc/f/module-marketplace.md TODO; code: `ui/src/catalog.ts:43` (`toCatalogModule`), `server/src/catalog.rs:174` (`check_v1`), `server/src/api.rs:59` (`/api/modules` v1) | M | P2 | Two shapes of the same config, both validated: duplicated logic | – |
| MOD-4 | Built-in manifests shipped with nixontabd, not only the site; a broken manifest should not break the Bureau | doc/f/module-marketplace.md KP+TODO; doc/f/modules.md KP | S | P2 | Robustness; server as source of truth (A5) | – |
| MOD-5 | **Per-user images**: modules as NixOS modules, images built and cached by config hash (server binary cache), `/api/image`, "new system available" in the boot menu | doc/f/module-protocol.md TODO (canonical); doc/f/guest-system.md, lean-image.md, modules.md KP+TODO; mem: modules-and-images | L | P1 | Any module needing more than the pre-installed packages cannot work (lftp/rsync for deploys, doli for compta) | MOD-1 |
| MOD-6 | Manifest `provides` (NixOS module, files, MCP, tools, directives) + tool effects | doc/f/module-protocol.md TODO | M | P1 | Where technical confirmations are declared | MOD-1 |
| MOD-7 | MCP: servers run in the VM; bridge for the page agent (stdio over exec/vsock); agents connect to enabled `mcp` modules; generated `.mowgli/mcp.json` / `.mcp.json` | doc/m/mcp-server.md KP+TODO; doc/f/module-architecture.md (decided) | M | P2 | Providers expose MCP APIs: the glue for Baloo | MOD-1 |
| MOD-8 | Accounting (Dolibarr) client, inspired by `doli` (not the private repo) | doc/m/accounting-dolibarr.md ("not implemented"); mem: assistant-baloo | L | P1 | One of the three product pillars has nothing yet | MOD-5 (or runtime-only) |
| MOD-9 | Marketplace M3 (runtime-only modules, curated registry, `providers.lock`), M4 (image modules), M5 (any flake, signatures) | doc/f/module-marketplace.md TODO/Phasing | L | P3 | Not needed for admin-preconfigured non-technical users first | MOD-1..5, SEC-14 |
| MOD-10 | Organisations (orga scope): keys, secrets, configs | doc/f/module-protocol.md TODO; doc/m/llm-anthropic.md | L | P3 | Later | accounts |
| MOD-11 | Sync `~/.session-config/` edits back to the server (tree written one-way by the page); session directives in sessionStorage are lost in a new tab | doc/f/module-protocol.md KP+TODO | M | P2 | Edits silently overwritten | – |
| MOD-12 | "Test the connection" for the other modules (Dolibarr key has no guest consumer: server-side test) | doc/f/ui-user.md TODO | S | P1 | Core of the hand-holding UX | – |
| MOD-13 | Light snapshots (config + secret names + current work on the server; `persist` field, storage, quotas, conflicts) | doc/f/light-snapshots.md (planned) | L | P2 | Restore anywhere; foundation of "secure backups" | MOD-1 |
| MOD-14 | Gaston parity: Telegram, SSH hosts, git identity, storage, an always-on agent | doc/f/gaston-parity.md TODO | L | P3 | – | VM-3 |
| MOD-15 | `llm-openai` sibling module | doc/f/llm-endpoint.md, doc/m/llm-anthropic.md | S | P3 | – | – |

## 4. UI / UX (Bureau, Baloo, window manager)

| # | Item | Sources | Effort | Prio | Rationale | Deps |
|---|---|---|---|---|---|---|
| UX-1 | **Validate the information-architecture mock-up** (step 1; `.ux-mockup/`, private Design artifact) and the "next step F": visible states, design system, admin | doc/f/ux-overhaul.md TODO; mem: ux-overhaul | M | P1 | Owner asked to validate before building further sections | owner |
| UX-2 | Connexions grouped by provider type (phase 3) | doc/f/ux-overhaul.md TODO; doc/f/module-marketplace.md TODO | M | P2 | Follows MOD-1 | MOD-1 |
| UX-3 | **Baloo persona in IronClaw's workspace; IronClaw as default engine; retire the Rig page agent** (`agent/`, `shell/src/agent.rs`) | doc/f/ux-overhaul.md step B; doc/m/agent-ironclaw.md, agent-baloo.md; doc/f/assistant.md KP+TODO; doc/f/module-architecture.md TODO | M | P1 | Baloo is *the* product; today it dies with the tab and the persona is missing; three agent engines coexist | – |
| UX-4 | Baloo greets the user after onboarding and proposes a first task | doc/f/ux-overhaul.md step D | S | P1 | "Take the user by the hand" | UX-3 |
| UX-5 | Courrier: drafts and replies (Baloo drafts, user's yes sends), "ask Baloo about this message", attachments, folders, search | doc/f/ux-overhaul.md step E; doc/m/mail-account.md | M | P1 | Mail is a pillar; reading only today | SEC-5 |
| UX-6 | Sites space (preview through the port proxy, publish after a dry-run diff and a yes); port proxy entries in the Bureau, list of listening ports | doc/f/ui-user.md KP; doc/m/website.md; doc/f/port-proxy.md TODO | L | P1 | Websites pillar is a placeholder | MOD-2, MOD-5, SEC-5 |
| UX-7 | Compta space | doc/f/ui-user.md; doc/m/accounting-dolibarr.md | L | P1 | Accounting pillar is a placeholder | MOD-8 |
| UX-8 | **Admin preconfiguration as a first-class flow** (today: impersonation) | mem: product-goal; doc/f/accounts.md | M | P1 | Explicit in the product goal | SEC-12 |
| UX-9 | Moi: password change/reset, passkeys, devices list/revoke; SSO (OIDC) | doc/f/accounts.md TODO; doc/f/ui-user.md TODO | M | P2 | A forgotten password loses the account | – |
| UX-10 | Per-device exceptions for machine settings; conflict handling (last write wins) | doc/f/ux-overhaul.md step C; doc/f/ui-user.md | S | P3 | – | – |
| UX-11 | "Restart to install" after enabling a module in a lean machine | doc/f/lean-image.md KP+TODO | S | P2 | Silent "nothing happens" for the user | – |
| UX-12 | i18n gaps: knob notes from `vm.ts` in English; language choice on the startup screen and boot menu and in the code UI; missing FR entries fall back silently | doc/f/i18n.md, boot-menu.md, ui-user.md KP | S | P2 | French users are the first audience | TEST-3 |
| UX-13 | Window manager: workspaces per project, more windows (Courrier, project, Réglages, terminal, guest page), keyboard shortcuts | doc/f/window-manager.md TODO | M | P3 | – | MOD-1 |
| UX-14 | Phone layout: the sidebar takes a third of the screen | doc/f/ui-user.md KP | S | P2 | Non-technical users are often on phones | – |
| UX-15 | Boot menu is a developer tool shown to everyone; move it fully behind "Changer" (admins/advanced) | doc/f/ux-overhaul.md "What hurts today" | S | P2 | Product goal: no GRUB-like knobs for non-technical users | – |
| UX-16 | Code UI: file watcher (inotify over vsock); large files streamed | doc/f/ui-code.md | M | P3 | Code UI is for admins | – |
| UX-17 | Resource monitor accuracy (self-measurement, reserved vs used memory, disk mix, flat graph) | doc/f/resource-monitor.md KP | S | P3 | – | – |

## 5. VM runtime

| # | Item | Sources | Effort | Prio | Rationale | Deps |
|---|---|---|---|---|---|---|
| VM-1 | **Tab crash on reload** (~1 in 3 in headless Chromium); verify the `kernel.stop()` on `pagehide` fix (written, untested), retest in real Chrome; maybe a synchronous teardown in unkernel | doc/f/vm-runtime.md KP+TODO; index "Open work" | M | P1 | A crash on reload looks like data loss to a non-technical user | – |
| VM-2 | Boot time ~15-20 s and snapshot size: trim resident services (systemd-resolved, udevd, logind, nsncd, dbus) | doc/f/guest-system.md TODO; doc/f/suspend-resume.md KP+TODO; mem: unkernel-spike | M | P2 | First impression; also shrinks snapshots | – |
| VM-3 | **Server-side sessions under Bun** (same image, user's disk), port proxy connecting directly, remote `nix develop`; the base for always-on Baloo and a scheduler | doc/f/vm-runtime.md TODO; doc/f/port-proxy.md; index Big TODOs (scheduler); mem: unkernel-spike | L | P2 | Routines, deploys and an always-on secretary need a VM without a tab | SECR-3 |
| VM-4 | Bun crashes when one process creates a third kernel (`tests/session.mjs` runs under Node) | doc/f/vm-runtime.md KP | M | P2 | Blocks VM-3 at scale | upstream |
| VM-5 | Reload / apply a new configuration in place without restarting the OS; `nixos-rebuild switch` in the guest is lost at reboot | index Big TODOs; doc/f/guest-system.md KP | M | P2 | – | MOD-5 |
| VM-6 | Persistence: disks from the earlier model not migrated; `nix profile` installs lost on image change; export/import a disk | doc/f/persistence.md KP+TODO | M | P3 | Few users affected yet | – |
| VM-7 | Network: no IPv6, no UDP, no inbound | doc/f/network-wisp.md KP | L | P3 | – | – |
| VM-8 | Port proxy: guest apps that check `Host` (Vite `allowedHosts`, Django) must allow `p<port>-<token>.<host>`; one WebSocket per TCP connection | doc/f/port-proxy.md KP | S | P2 | Will bite the website preview | – |

## 6. Infra and deploy

| # | Item | Sources | Effort | Prio | Rationale | Deps |
|---|---|---|---|---|---|---|
| INFRA-1 | Scripted / declarative redeploy of baloo.wagu.lu (static build, rsync -aL ~1.15 GB, swap, health checks) instead of a manual recipe in memory | mem: deploy-quizz-vps | M | P1 | Manual 1 GB swaps on a shared VPS (quiz + Dolibarr in the same Caddy) are error-prone | – |
| INFRA-2 | CI: no `.github/`, no `checks` in `flake.nix` (`cargo test`, `tsc`, `tests/catalog.mjs`, `guest-secrets.mjs`, `doc-index --check`, `i18n-check`) | code: repo root, `flake.nix`, `ui/package.json` (no `test` script) | M | P1 | Nothing runs automatically; regressions caught only by manual runs | – |
| INFRA-3 | **Secure backups** of the server state (users, vault, server key) and of users' state, encrypted, off-site | index Big TODOs | M | P1 | Losing `server-key.txt` loses every server-mode secret | – |
| INFRA-4 | A deployment system for users' sites (a `host` provider, publish after a yes) | index Big TODOs; doc/m/deploy-target.md | L | P1 | Websites pillar | MOD-2, MOD-5, SEC-5 |
| INFRA-5 | Server-side scheduler for repetitive actions (agents' routines, results in the Bureau) | index Big TODOs | L | P2 | Secretary work is recurring (invoices, mail triage) | VM-3, SECR-3 |
| INFRA-6 | Pricing page (LLM usage, storage, servers) | index Big TODOs | S | P3 | Business, not tech | SECR-7 |
| INFRA-7 | Plain FTP in deploy-target sends passwords in clear: prefer FTPS/SFTP by default | doc/m/deploy-target.md KP | S | P2 | Security engineer persona should not allow it silently | – |

## 7. Rename nixontab → Mowgli

| # | Item | Sources | Effort | Prio | Rationale | Deps |
|---|---|---|---|---|---|---|
| REN-1 | Rename plan with a **browser data migration**: localStorage keys (`nixontab.token`, `.lang`, `.wm`, `.vm.settings`, `.ui`, `.onboarded`, `.keyring`, `.agent`, `.boot.pending`, `.session.directives`, `.settings.reloaded`), OPFS names (`nixontab-kwdata`), the `nixontab:` URI scheme | mem: project-name-mowgli; index "Open work"; code: `ui/src/*.ts` (~13 distinct keys) | M | P1 | Must happen before more users accumulate data under the old names | – |
| REN-2 | Server and infra: crate/binary `nixontabd` (`server/Cargo.toml:2`), `NIXONTAB_*` env vars, state paths, systemd unit and paths on quizz-vps, flake outputs | mem; code: 14 hits in `server/src`, 90 in `nix/` + `flake.nix` | M | P1 | Coordinated with INFRA-1 | REN-1 |
| REN-3 | Guest: `nixontab-secret`, `nixontab.secrets.*` options, hostname, `.nixontab/` project dir → `.mowgli/` (D8) | mem; doc/f/module-architecture.md; doc/m/mcp-server.md | S | P1 | `.mowgli/` already decided, docs still say `.nixontab/mcp.json` | REN-2 |
| REN-4 | Docs and README (title "nixontab: functionalities", README intro); GitHub repo only when the owner says | code: 114 tracked files mention nixontab (528 occurrences) vs 27 mentioning Mowgli | S | P2 | Inconsistent naming confuses readers and agents | REN-1..3 |

## 8. Docs

| # | Item | Sources | Effort | Prio | Rationale | Deps |
|---|---|---|---|---|---|---|
| DOC-1 | Index "Open work (stopped mid-way, not committed)" is stale: the tree is clean; verify which items (QA fixes in a browser, pagehide stop, i18n-check false positives, regression run) are actually done | doc/f/index.md "Open work" | S | P1 | The index is the LLM's entry point; stale state misleads | – |
| DOC-2 | "Tests at a glance" table misses suites that now exist (`custom-secrets*.mjs`, `port-proxy.mjs`, `suspend-resume.mjs`, `settings-sync.mjs`, `ui-baloo/connections/courrier/onboarding.mjs`, `vm-features.mjs`, `wm-close.mjs`, `modules-api.mjs`) and still calls suspend/resume ad-hoc | doc/f/index.md; `tests/` | S | P2 | Coverage map is wrong | – |
| DOC-3 | README still presents the Rig agent as *the* assistant and "Modules: the server will build their image" | README.md "What you get" | S | P3 | Out of date w.r.t. IronClaw/Claude Code | UX-3 |
| DOC-4 | New pages called for by the index: pricing, secure backups, scheduler | index Big TODOs | S each | P2 | Placeholders for P1/P2 work | – |
| DOC-5 | Folder name typo `functionnalities` (French double n) | `doc/functionnalities/` | S | P3 | Cosmetic; do it with REN-4 to break links once | REN-4 |

## 9. Tests

| # | Item | Sources | Effort | Prio | Rationale | Deps |
|---|---|---|---|---|---|---|
| TEST-1 | One runner for all suites (`tests/run.mjs` or a flake app), background-friendly, with the Chromium env quirk (`env -u LD_LIBRARY_PATH`) baked in | mem: docs-and-tests-workflow, unkernel-spike; `tests/` (20 scripts, no runner) | S | P1 | Prerequisite for CI and regression runs | – |
| TEST-2 | Move remaining ad-hoc Chromium scenarios into `tests/`: boot menu (menu, disk, key), vault modes + passkey, guest secrets in the browser, SSH agent, resource monitor | doc/f/index.md TODO (tests); doc/f/boot-menu.md, resource-monitor.md, suspend-resume.md TODO | M | P2 | Vault modes + passkey are security-critical and untested automatically | TEST-1 |
| TEST-3 | `tools/i18n-check.mjs` into the regular run (2 known false positives in `shell/src/i18n.rs` doc comments) | doc/f/i18n.md TODO; index "Open work" | S | P2 | Silent English fallbacks | TEST-1 |
| TEST-4 | Reload-crash regression test (5 plain reloads, saved session still resumes) | doc/f/vm-runtime.md TODO | S | P1 | Proves VM-1 | VM-1 |
| TEST-5 | Server tests for `api.rs`, `llm.rs`, `proxy.rs`, `github.rs`, `wisp.rs` (only `secrets`, `catalog`, `policy`, `settings`, `proxy` host parsing have `#[cfg(test)]`) | code: `server/src/*.rs` | M | P2 | Auth paths (SEC-1, SEC-3) need tests | – |
| TEST-6 | GitHub flow against a real client id (GitHub App) | doc/f/github.md KP | S | P3 | – | SEC-10 |
| TEST-7 | `agent-live.mjs` needs a funded key (the test key had no credits) | mem: unkernel-spike | S | P3 | – | SECR-7 |

## 10. Technical debt

| # | Item | Sources | Effort | Prio | Rationale | Deps |
|---|---|---|---|---|---|---|
| DEBT-1 | `shell/src/desk.rs` is 2 253 lines (Bureau, Réglages, onboarding, Courrier, admin…) and `splash.rs` 1 080: split per page/space | code | M | P2 | Every UX step lands in the same file; merge conflicts with parallel branches | – |
| DEBT-2 | `server/src/secrets.rs` (705 lines) mixes vault, accounts, sessions, impersonation, module config, profile: split into `accounts.rs` / `vault.rs` / `store.rs` | code | M | P2 | Security-critical code is easier to review when small | – |
| DEBT-3 | Three agent engines coexist: Rig (wasm, `agent/` crate + `shell/src/agent.rs` + `ui/src` worker), IronClaw, Claude Code | doc/f/module-architecture.md TODO ("retire the Rig agent") | M | P2 | Duplicated persona/tools wiring | UX-3 |
| DEBT-4 | Module protocol duplicated: manifests, hard-coded TypeScript (himalaya config, index lines), `nix/secrets.nix` permissions, docs; v1/v2 config shapes and adapters | doc/f/ux-overhaul.md "What hurts today"; code: `ui/src/catalog.ts`, `server/src/catalog.rs`, `server/src/api.rs` | M | P2 | One source of truth (A5/A7) | MOD-3, MOD-6 |
| DEBT-5 | Mutex `lock().unwrap()` throughout `proxy.rs` (12), `llm.rs`, `github.rs`; `panic!`/`expect` on startup paths in `main.rs` | code: `server/src/proxy.rs:62-229`, `llm.rs:61-151`, `github.rs:70-123`, `main.rs:100-182` | S | P3 | A poisoned lock takes the feature down; startup panics are acceptable but unfriendly | – |
| DEBT-6 | Stale branch `unkernel` (0 commits ahead of main) | `git branch -a` | S | P3 | Delete it | – |
| DEBT-7 | `.ux-mockup/` (8 `.dc.html` files) kept out of git via `.git/info/exclude` only: invisible to other clones, not dead but unversioned | `.git/info/exclude`; doc/f/ux-overhaul.md | S | P3 | Either keep the Design artifact as the source of truth and delete the folder after validation, or move it to `.gitignore` explicitly | UX-1 |
| DEBT-8 | Machine settings duplicated between localStorage (cache) and `/api/settings`; two i18n layers (`ui/src/i18n.ts` + `shell/src/i18n.rs`) | doc/f/ux-overhaul.md step C; code | S | P3 | Acceptable by design; document the contract | – |
| DEBT-9 | `any` in `ui/src/main.ts` (7) and `vm.ts` (5) around unkernel types | code | S | P3 | Typing the unkernel API catches breaking upgrades | – |

---

## Roadmap: next three milestones

Aligned with the product goal: a non-technical user, preconfigured by an admin, runs their
mail, small websites and accounting with Baloo as secretary, webmaster and security engineer.

### Milestone 1: "Safe to hand out" (about 2 weeks)

Make the existing deployment safe and stable enough for a few real, admin-created users.

- **P0** SEC-1 authenticate `/wisp/`.
- SEC-3 login rate limiting; SECR-7 per-user LLM key + monthly cap; SEC-2 egress quotas.
- VM-1 + TEST-4 the reload crash.
- REN-1..3 the rename with browser-data migration, done once now while users are few;
  INFRA-1 scripted redeploy (renamed unit and paths at the same time).
- INFRA-3 backups of the server state (server key first).
- TEST-1 + INFRA-2 one test runner and CI; DOC-1/DOC-2 refresh the index.

### Milestone 2: "Baloo, secretary" (about 3-4 weeks)

The mail pillar end to end, with Baloo as the default, persistent assistant.

- UX-1 validate the mock-up and step F (visible states, design system, admin).
- UX-3 Baloo persona in IronClaw, IronClaw default, Rig retired (DEBT-3); UX-4 first task.
- SEC-5 technical confirmations (starting with the `sendTo`-checking mail wrapper, as buttons).
- UX-5 Courrier drafts and replies through Baloo with the user's yes.
- UX-8 admin preconfiguration flow (+ SEC-12 notice to the user); MOD-12 "Test the
  connection" everywhere; SECR-1 secrets page with the access log (security side).
- UX-12/UX-14/UX-15 French everywhere, phone layout, boot menu out of the way.

### Milestone 3: "Webmaster and accountant" (about 4-6 weeks)

Providers/projects and per-user images, unlocking Sites and Compta.

- MOD-1 design session with the owner, then MOD-2 split and migration, MOD-6 `provides`.
- MOD-5 per-user images built and cached by the server (lftp/rsync, doli).
- UX-6 + INFRA-4 Sites: preview via the port proxy, publish after a dry-run diff and a yes
  (SFTP/FTPS by default, INFRA-7).
- MOD-8 + UX-7 Dolibarr client and the Compta space.
- MOD-7 MCP in the VM so Baloo uses providers uniformly.
- Prepare VM-3 (server sessions) and INFRA-5 (scheduler) for recurring secretary work.

Deferred: marketplace M3-M5 (MOD-9), organisations (MOD-10), light snapshots (MOD-13),
encrypted data disk (SEC-8), Gaston parity extras (MOD-14).
