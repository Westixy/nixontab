# Mowgli (formerly nixontab): functionalities

New here? Start with [getting-started.md](../getting-started.md) (run, develop,
test, deploy, glossary).

One page per functionality, all with the same sections: **status**, an
**index with line numbers** (to jump to a section), **TL;DR**, the detailed
**technical documentation**, **dependencies** on other functionalities,
**known problems**, **TODO**, and what the **tests** cover (and do not).

These pages are kept up to date with the code: a change to a functionality
updates its page in the same commit. After editing a page, regenerate the
line indexes: `node tools/doc-index.mjs` (`--check` fails on a stale one).

**Modules** (each a functionality of its own, with a type, parameters and a
scope) have their pages in [doc/ai-modules/](../ai-modules/index.md).

Status: **working** (implemented and tested), **partial** (works, with gaps
listed on the page), **in progress** (a multi-step plan, some steps done),
**planned** (designed, not implemented).

**Open work (as of 2026-12-02):**

- **Repository split** (decided 2026-12-02): nixontab, the Linux-on-wasm
  core, is self-contained in `core/` (a flake input of Mowgli); left: commit,
  move the core's tests, extract it to its own repository
  ([repo-split.md](repo-split.md)).
- **Rename to Mowgli** (decided 2026-12-01): done in the interface (the bar,
  the Bureau, the onboarding) and the module namespace (`mowgli/*`); left:
  the code, binaries (`nixontabd`), flake, browser keys (`nixontab.*`) and
  OPFS names (with a migration of existing data), server paths, the guest's
  commands (`nixontab-secret`), the docs' file names; the GitHub repository
  only when the user says so.
- UI/UX overhaul: step F (visible states, design system, admin) and the
  mock-up to validate with the user (ux-overhaul.md).
- `tools/i18n-check.mjs` passes (0 missing) but is not in a regular test
  run or CI (dev-tools.md).
- The earlier QA fixes (mailbox id normalised and fields flagged,
  second-tab banner, `?boot=menu`, empty guests hidden in Admin, the VM stop
  on `pagehide`) are committed; a full browser regression pass after them is
  not recorded.

**The product's goal** (the user's correction, README.md, 2026-12-01): an
assistant for **non-technical users** to run their small web servers, their mail
and their accounting without stress; an **admin preconfigures their account**;
**Baloo is their accounting secretary, webmaster and security engineer**; the
interface takes them by the hand. Every choice below defaults to that user.

**Big TODOs** (from the README, with where they land):

| TODO | Lands in |
|---|---|
| Pricing | a new page (plans, what costs: LLM usage, storage, servers) |
| Secure backups | a new page (what: the user's state, projects, vault; where: encrypted to the user's key, off-site) |
| A deployment system | the projects (module-architecture.md: a `host` provider, publish after a yes) |
| A server-side scheduler for repetitive actions | a new page (agents' routines, run by the server, results in the Bureau) |
| The chatbot working with directives and module directives | assistant.md, module-protocol.md (Baloo on the user's own instance still asked to be configured: to investigate) |
| Secrets as files and environment variables | **done** for the user's own secrets: "My secrets" ([guest-secrets.md](guest-secrets.md)); the modules' ones through the `secret-provider` (module-architecture.md) |
| Reload from the interface without restarting the OS | vm-runtime.md (restart services / apply a new configuration in place) |
| Snapshots of what matters only: configs, secrets, the current work; not the Nix store nor files outside the workspace | [light-snapshots.md](light-snapshots.md) (design) |
| A tool to run flakeBOM + flakeAudit at run time (not only at image build) | [module-marketplace.md](module-marketplace.md) (D6: open tools, bombon + sbomnix, report only) |
| See a guest's web app in the page (a browser / iframe on the VM's localhost) | [port-proxy.md](port-proxy.md) (partial: done without the Bureau entries) |
| The module overhaul and a marketplace of modules to add (built-in, a curated registry, any flake) | [module-marketplace.md](module-marketplace.md) (plan; step 1 done; owner decisions D1–D11 taken) |

And the full UI/UX overhaul (settings consolidated, menus and protocol
rationalised, real spaces): [ux-overhaul.md](ux-overhaul.md).

| Functionality | Status | Page | In one line |
|---|---|---|---|
| nixonwasm | partial | [nixonwasm.md](nixonwasm.md) | NixOS in a pure WASI runtime, no JS: console, persistence, and under wasmer (--llvm --net) the network (Nix substitutes); wasmi too slow; one CPU yet |
| Repository split | in progress | [repo-split.md](repo-split.md) | nixontab (Linux on wasm: core/) and Mowgli (the webAgent distribution) become two repositories |
| Guest system | working | [guest-system.md](guest-system.md) | NixOS aarch64 as an unkernel distro image (erofs), its unkernel glue, the user |
| VM runtime | working | [vm-runtime.md](vm-runtime.md) | unkernel in the page (worker, SMP) or under Bun/Node: devices, exec, ptys |
| Boot menu | working | [boot-menu.md](boot-menu.md) | Splash and boot-loader-like menu: resume/boot, machine, disk, key, interface |
| Persistence | working | [persistence.md](persistence.md) | The user's state kept, the Nix store as a cache, the rest throwaway (kw-init) |
| Suspend and resume | working | [suspend-resume.md](suspend-resume.md) | The running machine saved (encrypted) when the tab hides, resumed in seconds |
| Network (WISP) | working | [network-wisp.md](network-wisp.md) | The VM's TCP through nixontabd's WISP relay, with an egress policy |
| Port proxy | partial | [port-proxy.md](port-proxy.md) | A web server in the VM in a window, on its own origin (`p<port>-<token>.<host>`) |
| Accounts | partial | [accounts.md](accounts.md) | Anonymous browser user, then username + password; no SSO yet |
| Vault and secrets | working | [vault.md](vault.md) | Per-user age key (held by the server, or by the user + passkey) |
| Guest secrets | working | [guest-secrets.md](guest-secrets.md) | `nixontab-secret` in the VM: declared secrets, per program, from the vault |
| LLM endpoint | working | [llm-endpoint.md](llm-endpoint.md) | `llm.internal` in the VM: the user's key added by the server, never in the VM |
| SSH agent | working | [ssh-agent.md](ssh-agent.md) | The VM's SSH agent is the page: the private key never enters the VM |
| GitHub | partial | [github.md](github.md) | "Connect GitHub" (device flow): the token goes to the vault |
| Module system | partial | [modules.md](modules.md) | The catalogue, the user's configuration (no secrets), module types and scopes |
| User interface (Bureau) | partial | [ui-user.md](ui-user.md) | The "Wizard" window: Accueil, Réglages (Moi, Machine, Assistant, Connexions), spaces, Admin |
| Onboarding | partial | [onboarding.md](onboarding.md) | A new user's four steps: language, what to do, connect it, meet Baloo; once per user |
| Courrier space | partial | [courrier.md](courrier.md) | The mailboxes' latest messages and reading one, through himalaya in the VM |
| Settings on the server | working | [settings-sync.md](settings-sync.md) | Language, interface, machine, window layout, onboarded: `/api/settings`, localStorage as cache |
| Code interface | working | [ui-code.md](ui-code.md) | The VS Code workbench on the VM: files, terminals, the assistant |
| Assistant | partial | [assistant.md](assistant.md) | A Rig agent (wasm, in a worker) acting on the VM: now only in the code interface (Baloo's window: baloo-window.md) |
| Baloo's window | working | [baloo-window.md](baloo-window.md) | The assistant as a real tool in the machine with its own interface: IronClaw's WebUI or Claude Code's terminal, in a Mowgli frame |
| Module protocol | partial | [module-protocol.md](module-protocol.md) | Manifests (spec), personalities, directives by scope, `~/.session-config/` |
| Resource monitor | partial | [resource-monitor.md](resource-monitor.md) | A Monitor window: CPU per vCPU, memory, disk, network, processes, live |
| Lean and full images | working | [lean-image.md](lean-image.md) | A new user boots a lean NixOS (288 MB: essentials and Nix); modules bring the full one |
| Window manager | partial | [window-manager.md](window-manager.md) | The page as a desktop: tiling/floating windows (the Wizard, Code, Terminal, Monitor, Baloo), every one closable, palette, phones |
| Light snapshots | planned | [light-snapshots.md](light-snapshots.md) | Config + secret names + current work, on the server: restore anywhere; the memory snapshot stays a local cache |
| Module architecture | planned | [module-architecture.md](module-architecture.md) | Providers (I/O, MCP: secret, AI, gitforge…) composed by projects with glue directives |
| Module overhaul and marketplace | in progress | [module-marketplace.md](module-marketplace.md) | One manifest per module (done), format 2, server as source of truth; a catalogue to add modules from a registry or any flake |
| UI/UX overhaul | partial | [ux-overhaul.md](ux-overhaul.md) | The big pass to make the PoC usable: Réglages, startup, steps A–E done (Connexions from manifests, Baloo on IronClaw, settings on the server, onboarding, Courrier); F and the mock-up left |
| Gaston parity | partial | [gaston-parity.md](gaston-parity.md) | Gaston's capabilities (mail, git, SSH, Telegram, accounting) mapped to modules |
| Languages (i18n) | working | [i18n.md](i18n.md) | English and French: menu, Bureau, assistant view, catalogue |
| Server (nixontabd) | working | [server.md](server.md) | The one server: site (COOP/COEP, Range), WISP, API, state directory, LLM relay, CLI flags |
| Build and deploy | working | [build-and-deploy.md](build-and-deploy.md) | The flake's outputs, the site's layout, deploying to a host behind a reverse proxy |
| Developer tools | working | [dev-tools.md](dev-tools.md) | `tools/`: the docs' line indexes, the French check, applying a module configuration |
## Tests at a glance

How to run them: [getting-started.md](../getting-started.md#running-the-tests).
"the VM" = the guest booted in Chromium; "nixontabd" = the real server
binary, started by the test on a temporary state.

| Suite | Runs | Covers |
|---|---|---|
| `cargo test` (server/) | host | the store (server key, users and tokens, secrets at rest, unwrap, accounts, admins, modules per user, key modes), egress policy, catalogue (built-ins, v1 ⇄ v2, typed checks), settings schema, proxy host names |
| `tests/boot.mjs` | Bun or Node | boot, systemd, exec/pty as user and root, sudo, network (direct or WISP), Nix from the cache |
| `tests/session.mjs` | Node | state across reboots and an image update (`.#image-next`), the store cache |
| `tests/agent-node.mjs`, `agent-live.mjs` | Node | the agent wasm against the APIs (bogus keys; a real key) |
| `tests/catalog.mjs` | Node (`--experimental-strip-types`) | the module manifests against their schema; the loader against the frozen catalogue |
| `tests/guest-secrets.mjs` | Node (`--experimental-strip-types`), `--nix` | the page's guest-secret allowlist from the manifests; the same patterns as `nixontab.secrets` in the image |
| `tests/custom-secrets.mjs` | Node (`--experimental-strip-types`) | My secrets without a VM: entries, the file-path rule, the variables' file |
| `tests/modules-api.mjs` | Node + nixontabd | `/api/catalog`, v1 → v2 migration, saves checked, the loader from the API |
| `tests/port-proxy.mjs` | Node + nixontabd | the port proxy end to end with a local server standing for the guest's |
| `tests/server-hardening.mjs` | Node + nixontabd | abuse limits: `/wisp/` grant, `Origin`, per-user cap, loopback blocked, login cap, security headers |
| `tests/network-grant.mjs` | Node + nixontabd | `--network granted`: guests blocked, admins out, granted and revoked by an admin, logged |
| `tests/ui-smoke.mjs` | Chromium | the page boots, the code workbench (explorer, terminal), JS errors |
| `tests/vm-features.mjs` | Chromium, the VM, nixontabd | the prompt, the motd, the secret allowlist over vsock, the port proxy and its window |
| `tests/suspend-resume.mjs` | Chromium, the VM, nixontabd | a memory-only state survives suspend (gzip'd, encrypted, size checked) and resume |
| `tests/settings-sync.mjs` | Chromium, the VM, nixontabd | settings on the server across two devices |
| `tests/custom-secrets-vm.mjs` | Chromium, the VM, nixontabd | My secrets: files, permissions, a variable, removal |
| `tests/ui-connections.mjs` | Chromium, the VM, nixontabd | Réglages › Connexions from the manifests, "Test the connection" |
| `tests/ui-baloo.mjs` | Chromium, the VM, nixontabd | Baloo's window as IronClaw's WebUI through the port proxy |
| `tests/ui-onboarding.mjs` | Chromium, the VM, nixontabd | the onboarding's four steps, remembered |
| `tests/ui-courrier.mjs` | Chromium, the VM, nixontabd, dovecot | the Courrier space against a real IMAP server |
| `tests/wm-close.mjs` | Chromium, the VM, nixontabd | the Wizard window closed and reopened |
| ad-hoc Chromium scripts (scratchpad, not in tests/) | Chromium | boot menu (menu, disk, key), vault modes + passkey, SSH agent, the window manager's gutters/snapping, the terminal's throughput, the resource monitor |

**TODO (tests):** move the remaining ad-hoc Chromium scenarios into `tests/`
(boot menu, vault modes + passkey, SSH agent, window manager, terminal,
resource monitor), and run the suite in CI. The pages link here; what each
scenario checks stays in its page's **Tests** section.
