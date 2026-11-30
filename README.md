# nixontab

NixOS in a browser tab: a NixOS (i686) system emulated by [v86](https://github.com/copy/v86),
with a VS Code-style workbench around it and an AI agent that acts on the VM.
The whole system is declared in Nix: one configuration, built into a static site.

> Status: proof of concept. Works end to end in Chromium; see *Status* below.

## What you get

- **Boot splash** (Leptos): choose *boot from scratch* or *resume from a snapshot*;
  progress by boot stage, with the live boot log blurred behind (click to bring it into focus).
- **Workbench** ([monaco-vscode-api](https://github.com/CodinGame/monaco-vscode-api)):
  explorer on the VM's filesystem (`nixontab:/root`, read/write over 9p), editor,
  terminals in the bottom panel (one real PTY each, with resize), search.
- **Agent** (left activity bar): a [Rig](https://github.com/0xPlaygrounds/rig) agent
  compiled to WebAssembly, running in a Web Worker. Tools: run a command in the VM,
  read and write files. Providers: Anthropic (API key or OAuth access token) or any
  OpenAI-compatible endpoint. Credentials stay in the worker's memory for the tab.
- **nixontabd** (Rust): serves the site, relays the VM's TCP connections (WISP) and,
  for LLM endpoints without CORS, relays their API calls.

## Run it

```bash
nix run .                                    # http://localhost:8080
NIXONTAB_RELAY_HOSTS=api.example.com nix run .   # + LLM relay for an endpoint without CORS
```

`?boot=scratch` or `?boot=snapshot` in the URL skips the boot chooser.
Building the guest from scratch compiles a fair amount for i686 (nothing for i686 is
in cache.nixos.org beyond the basics): count tens of minutes the first time.

## Layout

| Path | What |
|---|---|
| `flake.nix` | everything: guest, site, server, apps |
| `nix/guest.nix`, `nix/guest-etc.nix` | the NixOS guest (i686, root on 9p, guestd, network); its own flake is shipped to `/etc/nixos` |
| `nix/rootfs.nix` | system closure → v86 9p filesystem (`fs.json` + zstd blobs, lazy-loaded) |
| `nix/snapshot.nix`, `tools/make-snapshot.mjs` | boot headless, save the machine state |
| `guestd/` | Rust daemon in the guest: PTYs and exec over the virtio console ([protocol](guestd/PROTOCOL.md)) |
| `ui/` | the page: Vite + monaco-vscode-api, v86 wiring, 9p file system, terminals, host RPC |
| `shell/` | Leptos components: splash, agent view |
| `agent/` | the agent (Rust + Rig → wasm32) |
| `server/` | nixontabd: static site, WISP relay, LLM relay |
| `tests/` | headless boot, guestd, snapshot resume, agent (bogus and live keys), browser smoke test |

## Tests

```bash
nix build .#site-dev -o result-dev                           # site without snapshot, quicker
node tests/boot-node.mjs result-dev                          # boot + guestd (exec, PTY, SIGWINCH)
node tests/snapshot-node.mjs result-dev state.bin.zst        # resume from a snapshot
node tests/agent-node.mjs result-dev                         # agent wasm vs. the APIs, bogus keys
node tests/agent-live.mjs result-dev .secret.conf            # agent vs. a real endpoint (url/token/model)
CHROMIUM=… PUPPETEER=… HEADED=1 node tests/ui-smoke.mjs result-dev out/   # browser, visible window
```

`.secret*` files are git-ignored.

## Status

Verified (headless and in Chromium): boot to a shell, workbench, explorer over 9p,
guestd PTYs and exec inside the VM, agent tool calls against Anthropic and an
OpenAI-compatible endpoint, snapshot resume in ~2 s (67 MB zstd).

In progress / not verified yet:
- Nix, git and networking inside the guest: configured, guest build not finished yet.
- Building the snapshot inside the Nix sandbox is much slower than outside; under investigation.
- VS Code terminal shell startup was slow (~17 s, bash-completion): disabled, to verify.
- Guest network goes through nixontabd's WISP relay (egress policy: no private,
  loopback, link-local or metadata addresses, no port 25).

Next: per-user configs built on a server, binary cache and remote `nix develop`,
secrets delivered at login, snapshot size and boot time.
