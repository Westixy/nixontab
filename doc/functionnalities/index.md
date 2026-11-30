# nixontab: functionalities

One page per functionality, all with the same sections: **status**, an
**index with line numbers** (to jump to a section), **TL;DR**, the detailed
**technical documentation**, **dependencies** on other functionalities,
**known problems**, **TODO**, and what the **tests** cover (and do not).

These pages are kept up to date with the code: a change to a functionality
updates its page in the same commit. After editing a page, regenerate the
line indexes: `node tools/doc-index.mjs` (`--check` fails on a stale one).

Status: **working** (implemented and tested), **partial** (works, with gaps
listed on the page), **planned** (designed, not implemented).

| Functionality | Status | Page | In one line |
|---|---|---|---|
| Guest system | working | [guest-system.md](guest-system.md) | NixOS aarch64 as an unkernel distro image (erofs), its unkernel glue, the user |
| VM runtime | working | [vm-runtime.md](vm-runtime.md) | unkernel in the page (worker, SMP) or under Bun/Node: devices, exec, ptys |
| Boot menu | working | [boot-menu.md](boot-menu.md) | Splash and boot-loader-like menu: resume/boot, machine, disk, key, interface |
| Persistence | working | [persistence.md](persistence.md) | The user's state kept, the Nix store as a cache, the rest throwaway (kw-init) |
| Suspend and resume | working | [suspend-resume.md](suspend-resume.md) | The running machine saved (encrypted) when the tab hides, resumed in seconds |
| Network (WISP) | working | [network-wisp.md](network-wisp.md) | The VM's TCP through nixontabd's WISP relay, with an egress policy |
| Accounts | partial | [accounts.md](accounts.md) | Anonymous browser user, then username + password; no SSO yet |
| Vault and secrets | working | [vault.md](vault.md) | Per-user age key (held by the server, or by the user + passkey) |
| Guest secrets | working | [guest-secrets.md](guest-secrets.md) | `nixontab-secret` in the VM: declared secrets, per program, from the vault |
| LLM endpoint | working | [llm-endpoint.md](llm-endpoint.md) | `llm.internal` in the VM: the user's key added by the server, never in the VM |
| SSH agent | working | [ssh-agent.md](ssh-agent.md) | The VM's SSH agent is the page: the private key never enters the VM |
| GitHub | partial | [github.md](github.md) | "Connect GitHub" (device flow): the token goes to the vault |
| Modules | partial | [modules.md](modules.md) | A catalogue of modules; the user's configuration (no secrets) on the server |
| User interface (Bureau) | partial | [ui-user.md](ui-user.md) | Spaces, modules, account, and the assistant (Baloo) |
| Code interface | working | [ui-code.md](ui-code.md) | The VS Code workbench on the VM: files, terminals, the assistant |
| Assistant | partial | [assistant.md](assistant.md) | A Rig agent (wasm, in a worker) acting on the VM |

## Tests at a glance

| Suite | Runs | Covers |
|---|---|---|
| `cargo test` (server/) | host | the vault store (keys, secrets, modes), accounts, module config, egress policy |
| `tests/boot.mjs` | Bun or Node | boot, systemd, exec/pty as user and root, sudo, network (direct or WISP), Nix from the cache |
| `tests/session.mjs` | Node | state across reboots and an image update (`.#image-next`), the store cache |
| `tests/ui-smoke.mjs` | Chromium | the page boots, exec, network through WISP, the code workbench |
| `tests/agent-node.mjs`, `agent-live.mjs` | Node | the agent wasm against the APIs (bogus keys; a real key) |
| ad-hoc Chromium scripts (not yet in tests/) | Chromium | boot menu, disk modes, suspend/resume, vault modes + passkey, guest secrets, SSH agent |

Moving the ad-hoc Chromium scenarios into `tests/` is a TODO on several pages.
