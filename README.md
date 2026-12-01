# nixontab

NixOS in a browser tab: a NixOS (aarch64) system run by [unkernel](https://github.com/pithings/unkernel)
(Linux compiled to WebAssembly, user programs on a JIT-compiled CPU), with a VS Code-style
workbench around it and an AI agent that acts on the VM.
The whole system is declared in Nix: one configuration, built into a static site.

> Status: proof of concept. Works end to end in Chromium and headless under Bun; see *Status* below.
>
> **Functionalities, one page each (status, TL;DR, technical doc, dependencies, known
> problems, TODO, test coverage): [doc/functionnalities/](doc/functionnalities/index.md).**

## What you get

- **A real NixOS**: systemd, networkd, Nix with cache.nixos.org (aarch64 is cached: building
  the guest compiles nothing), several CPUs (SMP, one worker per CPU, needs cross-origin isolation).
- **Your session is kept** (one tab at a time; another tab runs a throwaway copy), on
  unkernel's data disk in OPFS (`nix/persist.nix`):
  - your state: `/home`, `/root`, `/etc/nixos`, uid/gid allocations (bind mounts);
  - the Nix store as a cache (what you added is not downloaded again; when the image
    changes, the store's database is rebuilt: the new system, plus your paths whose
    closure is still there);
  - everything else of the root is throwaway; secrets are meant for `/run`.
- **Suspend and resume**: when the tab is hidden, the running machine is saved (~200 MiB in
  OPFS, under a second); the next visit resumes it in ~3 s instead of a ~15 s boot
  (processes, terminals' shells and all). A save is only resumed with the very disk it was
  taken with: if the disk changed since, it boots instead.
- **A user**: `user` (uid 1000, passwordless sudo); terminals, files and the assistant run
  as `user`.
- **Boot menu** (Leptos, like a boot loader's): "Resume my session" or "Fresh boot" (↑/↓),
  a 3 s countdown, any key opens the settings —
  CPUs and memory (bounds computed for the device: cores, reported memory, 4 GiB for the
  wasm32 kernel), the disk (size up to the browser's free storage, keep the changes or run a
  throwaway copy, erase the changes and start over from the image); the choice can be
  remembered. `?boot=now` skips it, `?boot=menu` opens the settings at once.
- **Boot splash** (Leptos): progress by boot stage, with the live console log blurred behind
  (click to bring it into focus).
- **Two interfaces**: **user** (the "Bureau", in French: spaces, modules, account, Baloo the
  assistant), the default; **code**, the workbench below.
- **Accounts** (anonymous per browser, or a username and password; no SSO yet), and **secrets
  in age**: a key per user, held by the server (encrypted to its own key) or by the user
  (passkey on the device). Secrets reach the VM only when a declared program uses them
  (`nixontab-secret`, git's credential helper); the LLM key and the SSH key never enter it
  (`llm.internal`, an SSH agent in the page). Saved sessions are encrypted too.
- **Modules**: a catalogue (assistant, mail, compta, websites) the user configures once;
  the server will build their image from it.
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
overlay (its kw layer with `kwbox`, then a throwaway tmpfs layer: the kernel boots with
`kw.root=initramfs`, and `psi=0` so that snapshots can park every CPU), mounts the data
disk on `/data` and runs `/usr/local/sbin/kw-init` (`nix/persist.nix`): it mounts the
user's state and the store cache, makes the Nix database when the image changed, then
starts NixOS's stage 2 (`boot.isContainer`: no kernel or initrd of our own). In the guest, `kwtty` (`kwbox tty serve`, a systemd unit) serves the
host's `spawn()`/`exec()` over vsock: terminals, the explorer and the agent's tools use it.

## Layout

| Path | What |
|---|---|
| `flake.nix` | everything: guest, image, site, server, apps |
| `nix/guest.nix`, `nix/guest-etc.nix` | the NixOS guest (aarch64, unkernel glue: kwtty, console, udev coldplug); its own flake is shipped to `/etc/nixos` |
| `nix/persist.nix` | what is kept (state), what is a cache (store), kw-init |
| `nix/image.nix` | system closure → unkernel distro image (erofs, zstd) |
| `nix/unkernel.nix` | unkernel runtime, from npm |
| `ui/` | the page: Vite + monaco-vscode-api, VM wiring (`vm.ts`), suspend/resume (`session.ts`), guest file system, terminals, host RPC |
| `shell/` | Leptos components: splash, agent view |
| `agent/` | the agent (Rust + Rig → wasm32) |
| `server/` | nixontabd: static site, WISP relay, LLM relay |
| `tests/` | headless boot (Bun), agent (bogus and live keys), browser smoke test |

## Tests

```bash
nix build .#site                                              # → result
bun tests/boot.mjs result                                     # boot + systemd, exec, pty, network, nix (host sockets)
WISP=ws://127.0.0.1:8080/wisp/ bun tests/boot.mjs result      # same, network through a running nixontabd
nix build .#image-next -o result-next
node tests/session.mjs result result-next/                     # state across reboots and an image update (Bun crashes on the 3rd kernel)
node tests/agent-node.mjs result                              # agent wasm vs. the APIs, bogus keys
node tests/agent-live.mjs result .secret.conf                 # agent vs. a real endpoint (url/token/model[/type])
CHROMIUM=… PUPPETEER=… BASE_URL=http://127.0.0.1:8080/ node tests/ui-smoke.mjs result out/   # browser (HEADED=1: visible)
```

`.secret*` files are git-ignored. Docs: `node tools/doc-index.mjs` regenerates the pages' line
indexes (`--check` in CI).

## Status

Verified (Bun, Node and Chromium): boot to `multi-user.target` in ~15 s (no failed unit),
4 CPUs, exec and ptys as `user` (and root), DHCP + HTTPS through WISP, `nix-store -r` from
cache.nixos.org, workbench with explorer and terminals, the user's state and store cache
across reboots and an image update, suspend (0.8 s, ~190 MiB) and resume (3 s) in Chromium.

Next:
- Secrets delivered at session start, in `/run`.
- Reach the guest's servers from the page (a port proxy over `vm.fetch`/`connect`).
- Server side: the same image under Bun (`createKernel` in Node mode) for remote sessions.
- Per-user configs built on a server, binary cache, remote `nix develop`.


# Manual todos:

- Rectification sur l'objectif du projet:

 - Un assistant pour des users non technique qui leur permet de gerer des petits serveur http et faire leur gestion de mail et compta pepouse.
 - Un admin peut leur preconfigurer leur compte
 - en gros, baloo c'est leur secretaire compta double d'un webmaster et inge secu
 - On prend l'utilisateur par la main. On l'aide a configurer ce qu'il a besoin et on le carresse dans le sens du poil

- Definir une tarification
- ajouter un system de backup securise
- definir un system de deployment
- Ajoute un system de scheduler pour les action repetitives, a executer cote serveur
- rendre le chatbot fonctionnel avec les directives et directives de modules
- ameliorer la gestion des secrets, on doit pouvoir mettre des fichiers en tant que secret, des variables d'environmente
- ajoute un system de reload via l interface sans completement redemarrer l'os
- ameliorer les snapshots, ne prendre que les configs/secrets qui permettent de recreer la session + le contenu de travail courrant, pas le nix store ni des fichier en dehors du workspace lie aux modules ou aux taches en cours

- un outil pour lancer la flakeBOM+audit au run, et peut-etr un moyen d'ouvrir un navigateur / iframe du localhost de la machine, pour avoir un rendu d'une webapp in VM 