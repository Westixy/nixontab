# nixontab: functionalities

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
listed on the page), **planned** (designed, not implemented).

**Open work (2026-12-01, stopped mid-way, not committed):**

- Verify the QA fixes in a browser (the test stopped at the reload crash):
  mailbox id normalised and fields flagged, second-tab banner, `?boot=menu`,
  empty guests hidden in Admin, wider directive cards, Language icon.
- Verify the VM stop on `pagehide` (vm-runtime.md) that fixes the tab crash.
- `tools/i18n-check.mjs` (new): 2 false positives to exclude (the examples in
  i18n.rs's doc comment); then add it to the checks.
- Rerun the whole regression suite, then commit (Baloo expanded, Claude Code,
  IronClaw, QA fixes, admin reserved names, the crash fix).
- **Rename to Mowgli** (decided 2026-12-01): code, binaries, flake, browser
  keys and OPFS names (with a migration of existing data), server paths, the
  guest's commands, the docs; the GitHub repository only when the user says so.
- UI/UX overhaul step 1: the mock-up to validate with the user (ux-overhaul.md).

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
| User interface (Bureau) | partial | [ui-user.md](ui-user.md) | Spaces, modules, account, and the assistant (Baloo) |
| Code interface | working | [ui-code.md](ui-code.md) | The VS Code workbench on the VM: files, terminals, the assistant |
| Assistant | partial | [assistant.md](assistant.md) | A Rig agent (wasm, in a worker) acting on the VM |
| Module protocol | partial | [module-protocol.md](module-protocol.md) | Manifests (spec), personalities, directives by scope, `~/.session-config/` |
| Resource monitor | partial | [resource-monitor.md](resource-monitor.md) | A Monitor window: CPU per vCPU, memory, disk, network, processes, live |
| Lean and full images | working | [lean-image.md](lean-image.md) | A new user boots a lean NixOS (288 MB: essentials and Nix); modules bring the full one |
| Window manager | partial | [window-manager.md](window-manager.md) | The page as a desktop: tiling/floating windows (Bureau, Code, Baloo), palette, phones |
| Light snapshots | planned | [light-snapshots.md](light-snapshots.md) | Config + secret names + current work, on the server: restore anywhere; the memory snapshot stays a local cache |
| Module architecture | planned | [module-architecture.md](module-architecture.md) | Providers (I/O, MCP: secret, AI, gitforge…) composed by projects with glue directives |
| Module overhaul and marketplace | planned | [module-marketplace.md](module-marketplace.md) | One manifest per module (done), format 2, server as source of truth; a catalogue to add modules from a registry or any flake |
| UI/UX overhaul | planned | [ux-overhaul.md](ux-overhaul.md) | The big pass to make the PoC usable: one Settings area, onboarding, modules from manifests, real spaces |
| Gaston parity | partial | [gaston-parity.md](gaston-parity.md) | Gaston's capabilities (mail, git, SSH, Telegram, accounting) mapped to modules |
| Languages (i18n) | working | [i18n.md](i18n.md) | English and French: menu, Bureau, assistant view, catalogue |

## Tests at a glance

| Suite | Runs | Covers |
|---|---|---|
| `cargo test` (server/) | host | the vault store (keys, secrets, modes), accounts, module config, egress policy |
| `tests/boot.mjs` | Bun or Node | boot, systemd, exec/pty as user and root, sudo, network (direct or WISP), Nix from the cache |
| `tests/session.mjs` | Node | state across reboots and an image update (`.#image-next`), the store cache |
| `tests/ui-smoke.mjs` | Chromium | the page boots, exec, network through WISP, the code workbench |
| `tests/agent-node.mjs`, `agent-live.mjs` | Node | the agent wasm against the APIs (bogus keys; a real key) |
| `tests/guest-secrets.mjs`, `tests/catalog.mjs` | Node (`--experimental-strip-types`) | the page's guest-secret allowlist; the module manifests against their schema and the loader against the frozen catalogue |
| ad-hoc Chromium scripts (not yet in tests/) | Chromium | boot menu, disk modes, suspend/resume, vault modes + passkey, guest secrets, SSH agent |

**TODO (tests):** move the ad-hoc Chromium scenarios into `tests/` (a script
per scenario, or steps of `ui-smoke.mjs`): boot menu (menu, disk, key),
suspend/resume, vault modes + passkey, guest secrets, SSH agent, the
resource monitor. The pages link here; what each scenario checks stays in its
page's **Tests** section.
