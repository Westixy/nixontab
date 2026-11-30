# nixontab

NixOS in a browser tab: a NixOS (aarch64) system run by [unkernel](https://github.com/pithings/unkernel)
(Linux compiled to WebAssembly, user programs on a JIT-compiled CPU), with a VS Code-style
workbench around it and an AI agent that acts on the VM.
The whole system is declared in Nix: one configuration, built into a static site.

> Status: proof of concept. Works end to end in Chromium and headless under Bun; see *Status* below.

## What you get

- **A real NixOS**: systemd, networkd, Nix with cache.nixos.org (aarch64 is cached: building
  the guest compiles nothing), several CPUs (SMP, one worker per CPU, needs cross-origin isolation).
- **Your changes are kept**: the root is an overlay on the read-only image; changes go to
  unkernel's data disk in OPFS and survive reloads (one tab at a time; another tab runs on a
  throwaway copy).
- **Boot splash** (Leptos): progress by boot stage, with the live console log blurred behind
  (click to bring it into focus).
- **Workbench** ([monaco-vscode-api](https://github.com/CodinGame/monaco-vscode-api)):
  explorer on the VM's filesystem (`nixontab:/root`, read/write through exec in the guest),
  editor, terminals in the bottom panel (one real pty each, with resize), search.
- **Agent** (left activity bar): a [Rig](https://github.com/0xPlaygrounds/rig) agent
  compiled to WebAssembly, running in a Web Worker. Tools: run a command in the VM,
  read and write files. Providers: Anthropic (API key or OAuth access token) or any
  OpenAI-compatible endpoint. Credentials stay in the worker's memory for the tab.
- **nixontabd** (Rust): serves the site (Range requests, COOP/COEP), relays the VM's TCP
  connections (WISP) and, for LLM endpoints without CORS, relays their API calls.

## Run it

```bash
nix run .                                    # http://localhost:8080
NIXONTAB_RELAY_HOSTS=api.example.com nix run .   # + LLM relay for an endpoint without CORS
```

Needs a browser with JSPI (Chrome/Edge 137+, Firefox 153+, Safari 27+).
The guest image (~600 MB) is read lazily over HTTP: a boot fetches about 50 MB.

## How it boots

unkernel's base initramfs mounts the image (erofs, `LABEL=kwroot`) read-only under an
overlay (its kw layer with `kwbox`, then the writable upper on the data disk) and runs
`/usr/local/sbin/kw-init`, which starts NixOS's stage 2 (`boot.isContainer`: no kernel or
initrd of our own). In the guest, `kwtty` (`kwbox tty serve`, a systemd unit) serves the
host's `spawn()`/`exec()` over vsock: terminals, the explorer and the agent's tools use it.

## Layout

| Path | What |
|---|---|
| `flake.nix` | everything: guest, image, site, server, apps |
| `nix/guest.nix`, `nix/guest-etc.nix` | the NixOS guest (aarch64, unkernel glue: kwtty, console, udev coldplug); its own flake is shipped to `/etc/nixos` |
| `nix/image.nix` | system closure → unkernel distro image (erofs, zstd) |
| `nix/unkernel.nix` | unkernel runtime, from npm |
| `ui/` | the page: Vite + monaco-vscode-api, VM wiring (`vm.ts`), guest file system, terminals, host RPC |
| `shell/` | Leptos components: splash, agent view |
| `agent/` | the agent (Rust + Rig → wasm32) |
| `server/` | nixontabd: static site, WISP relay, LLM relay |
| `tests/` | headless boot (Bun), agent (bogus and live keys), browser smoke test |

## Tests

```bash
nix build .#site                                              # → result
bun tests/boot.mjs result                                     # boot + systemd, exec, pty, network, nix (host sockets)
WISP=ws://127.0.0.1:8080/wisp/ bun tests/boot.mjs result      # same, network through a running nixontabd
node tests/agent-node.mjs result                              # agent wasm vs. the APIs, bogus keys
node tests/agent-live.mjs result .secret.conf                 # agent vs. a real endpoint (url/token/model[/type])
CHROMIUM=… PUPPETEER=… BASE_URL=http://127.0.0.1:8080/ node tests/ui-smoke.mjs result out/   # browser (HEADED=1: visible)
```

`.secret*` files are git-ignored.

## Status

Verified (Bun and Chromium): boot to `multi-user.target` in ~18 s (no failed unit),
4 CPUs, exec and ptys as root, DHCP + HTTPS through WISP, `nix-store -r` from
cache.nixos.org, workbench with explorer and terminals, root changes kept across reloads.

Next:
- Boot time: trim services; resume from an unkernel snapshot (disks must match).
- Persistence policy: keep the user's changes but not `/nix/store` (re-substituted)
  nor secrets (delivered at login, in `/run`).
- Server side: the same image under Bun (`createKernel` in Node mode) for remote sessions.
- Per-user configs built on a server, binary cache, remote `nix develop`.
