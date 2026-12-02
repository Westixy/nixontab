# Mowgli architecture

Mowgli, formerly nixontab, is a NixOS (aarch64) machine that runs in a browser
tab. It is built on [unkernel](https://github.com/pithings/unkernel): Linux
compiled to WebAssembly, user programs running on a JIT-compiled aarch64 CPU,
one Web Worker per vCPU (SMP), and the data disk in OPFS. Around the machine
the page runs two interfaces: the **Bureau**, also called the "Wizard" (Leptos,
for non-technical users), and the **code** workbench (monaco-vscode-api).
The page also runs an assistant, **Baloo**. A Rust server, **nixontabd**,
serves the static site, relays the VM's TCP connections (WISP) and keeps each
user's account, age vault and module configuration. Nix declares and builds
everything.

> The code still uses the old name (`nixontab`, `nixontabd`, `nixontab-secret`,
> OPFS `kwdata-*`). The rename to Mowgli is decided but not done yet
> ([functionnalities/index.md](functionnalities/index.md)).

Labels used throughout: **implemented** means it is in the code today.
**PLANNED** means it is designed, often in a `doc/functionnalities/` page, but
not implemented. Every claim cites the file it comes from. The per-feature
pages in [functionnalities/](functionnalities/index.md) and
[ai-modules/](ai-modules/index.md) have more detail.

## Contents

1. [Component and deployment overview](#1-component-and-deployment-overview)
2. [Build pipeline (Nix)](#2-build-pipeline-nix)
3. [Boot sequence](#3-boot-sequence)
4. [Networking](#4-networking)
5. [Secrets flow](#5-secrets-flow)
6. [Agent / assistant (Baloo)](#6-agent--assistant-baloo)
7. [Persistence, suspend and resume](#7-persistence-suspend-and-resume)
8. [Modules](#8-modules)
9. [Page and guest protocols](#9-page-and-guest-protocols)
10. [Code map](#10-code-map)

---

## 1. Component and deployment overview

```mermaid
flowchart LR
  subgraph browser["Browser tab, cross-origin isolated (COOP/COEP)"]
    direction TB
    main["Main thread<br/>ui/src/main.ts<br/>window manager, Bureau, workbench, vault"]
    shellwasm["Leptos shell wasm<br/>shell/src: Splash, DeskView, AgentView"]
    agentw["Agent Web Worker<br/>ui/public/agent/worker.js<br/>agent/src/lib.rs (Rig, wasm)"]
    kern["unkernel kernel worker<br/>Linux wasm32 + vsock + user-mode TCP/IP"]
    cpus["vCPU workers<br/>aarch64 JIT, one per CPU, SharedArrayBuffer"]
    opfs[("OPFS<br/>kwdata-user disk<br/>nixontab/user/session.snap")]
    ls[("localStorage<br/>token, settings cache,<br/>passkey-wrapped key")]
    main --- shellwasm
    main <-->|"postMessage RPC"| agentw
    main <-->|"exec, spawn, connect, vsock"| kern
    kern --- cpus
    kern --- opfs
    main --- ls
    main --- opfs
  end

  subgraph vps["Server (baloo.wagu.lu)"]
    caddy["Caddy<br/>TLS + basic_auth"]
    d["nixontabd<br/>server/src/main.rs"]
    state[("state dir<br/>server-key.txt, users/id/...")]
    site[("site dir<br/>nix build .#site")]
    caddy --> d
    d --- state
    d --- site
  end

  browser -->|"HTTPS: site, guest image by Range, /api"| caddy
  browser -->|"WSS /wisp/ : guest TCP"| caddy
  browser -->|"WSS /api/proxy : port proxy"| caddy

  anth["api.anthropic.com<br/>api.openai.com"]
  gh["github.com<br/>device flow"]
  cache["cache.nixos.org"]
  mail["IMAP / SMTP servers"]
  other["any Internet host<br/>allowed by policy.rs"]

  agentw -->|"direct HTTPS, CORS<br/>or /llm-relay/"| anth
  d -->|"llm.internal: key added"| anth
  d -->|"device flow"| gh
  d -->|"WISP-relayed TCP"| cache
  d -->|"WISP-relayed TCP"| mail
  d -->|"WISP-relayed TCP"| other
```

**Browser side** (one tab owns the machine. A Web Lock `holdLock` in
[ui/src/vm.ts](../ui/src/vm.ts) makes any other tab run a throwaway copy):

| Piece | What it does | Source |
|---|---|---|
| Main thread | Boot flow, window manager, vault, port proxy, SSH agent, guest secret server, session save | [ui/src/main.ts](../ui/src/main.ts), [ui/src/vm.ts](../ui/src/vm.ts) |
| Leptos shell (wasm, `/vendor/shell`) | Splash, boot menu, "who is there", the Bureau (`DeskView`), the agent chat view (`AgentView`) | [shell/src/lib.rs](../shell/src/lib.rs) |
| Agent worker (wasm, `/vendor/agent`) | The Rig agent loop. The provider credentials stay in this worker's memory | [ui/public/agent/worker.js](../ui/public/agent/worker.js), [agent/src/lib.rs](../agent/src/lib.rs) |
| unkernel (`/vendor/unkernel/dist/web.mjs`) | `createKernel({ worker: true, cpus, memoryMiB, distro, disks, net })`: the kernel and its CPUs in workers. 4 GiB maximum (wasm32) | [core/nix/unkernel.nix](../nix/unkernel.nix), [ui/src/vm.ts](../ui/src/vm.ts) |
| Guest image | `guest/nixos.erofs` (full) or `guest/lean.erofs`, read lazily with HTTP Range requests | [core/nix/image.nix](../nix/image.nix), [nix/site.nix](../nix/site.nix) |
| OPFS | The data disk `kwdata-<user id[0..16]>` (unkernel's OPFS backend) and the encrypted snapshot `nixontab/<user id>/session.snap` + `session.json` | [ui/src/vm.ts](../ui/src/vm.ts) `diskName`, [core/web/src/session.ts](../ui/src/session.ts) |
| localStorage / sessionStorage | Bearer token, settings cache, remembered interface, passkey-wrapped age key ([keyring.ts](../ui/src/keyring.ts)), the pending boot choice across a reload (`PENDING_KEY`) | [ui/src/vault.ts](../ui/src/vault.ts), [ui/src/settings.ts](../ui/src/settings.ts) |
| IndexedDB | **Not used by Mowgli's own code** (no reference in `ui/src` or `shell/src`). Only third-party libraries such as monaco-vscode-api may use it internally | n/a |

**Server side.** nixontabd is one axum binary ([server/src/main.rs](../server/src/main.rs)):

| Route | Purpose | Source |
|---|---|---|
| `/` (fallback) | The static site via `ServeDir` (Range requests). Every response carries COOP `same-origin` and COEP `require-corp` | `main.rs` |
| `/wisp/?grant=` | WISP v1 relay for the guest's TCP. The grant opens `llm.internal` | [wisp.rs](../server/src/wisp.rs), [llm.rs](../server/src/llm.rs) |
| `/llm-relay/{host}/{*path}` | Same-origin relay for LLM endpoints without CORS (only allowlisted hosts, `--relay-host`) | [relay.rs](../server/src/relay.rs) |
| `/api/session, secrets, reveal, unwrap, key/*` | Accounts, the age vault, key modes | [api.rs](../server/src/api.rs), [secrets.rs](../server/src/secrets.rs) |
| `/api/account/{register,login,logout}`, `/api/admin/*` | Username + password (argon2id), admin impersonation | `api.rs`, `secrets.rs` |
| `/api/catalog`, `/api/modules[/v2]`, `/api/profile`, `/api/settings` | Module catalogue, the user's module config (no secrets), assistant profile, settings | [catalog.rs](../server/src/catalog.rs), [settings.rs](../server/src/settings.rs) |
| `/api/llm/grant` | A grant for this session's WISP connection | `llm.rs` |
| `/api/github/{device,poll}` | "Connect GitHub" (OAuth device flow). The token goes to the vault as `git/github.com` | [github.rs](../server/src/github.rs) |
| `/api/proxy`, `/api/proxy/{ticket}/control`, `/api/proxy/{ticket}/conn/{id}` + host `p<port>-<token>.<host>` | Port proxy: a guest web server on its own origin | [proxy.rs](../server/src/proxy.rs) |

**Deployment.** The test deployment is **https://baloo.wagu.lu**, on a Debian
VPS. Caddy terminates TLS and enforces `basic_auth`, because the WISP relay
would otherwise be an open TCP proxy for anyone. It reverse-proxies to
`nixontabd --site ~/nixontab/site --listen 127.0.0.1:8090 --state ~/nixontab/state --admin <name>`.
That binary is a statically linked build of [nix/server.nix](../nix/server.nix).
The site is the output of `nix build .#site`, copied dereferenced with
`rsync -aL` (about 1.15 GB with both images). For local runs, `nix run .`
starts nixontabd on `127.0.0.1:8080` ([flake.nix](../flake.nix) `apps.default`).
Port-proxy hosts (`p<port>-<token>.<host>`) need a wildcard DNS name and a
matching proxy rule in front of nixontabd.

---

## 2. Build pipeline (Nix)

Everything comes from [flake.nix](../flake.nix). Builds run on `x86_64-linux`.
The guest is `aarch64-linux`, which cache.nixos.org serves, so building the
guest compiles nothing. The Rust toolchain is 1.97.1 from rust-overlay, with
the `wasm32-unknown-unknown` target, because Rig needs a newer rustc than
nixos-26.05 ships.

```mermaid
flowchart TB
  subgraph inputs["Sources"]
    gnix["core/nix/guest.nix + guest-etc.nix<br/>persist.nix, prompt.nix"]
    fnix["nix/full.nix<br/>+ secrets.nix, ironclaw.nix"]
    mods["ui/public/modules/*<br/>module manifests"]
    uisrc["ui/ (Vite, TS)"]
    shsrc["shell/ (Leptos crate)"]
    agsrc["agent/ (Rig crate)"]
    svsrc["server/ (axum crate)"]
    npm["npm: unkernel tarball"]
  end

  gnix --> lean["nixosConfigurations.guest-lean"]
  gnix --> full["nixosConfigurations.guest"]
  fnix --> full
  mods -->|"secret consumers"| fnix
  gnix -.->|"copied as /etc/nixos flake"| etcflake["guestFlake<br/>(runCommand)"]
  fnix -.-> etcflake
  etcflake -->|"nixontab.configSource"| lean
  etcflake -->|"nixontab.configSource"| full

  lean --> imgl["image-lean<br/>core/nix/image.nix<br/>lean.erofs"]
  full --> imgf["image<br/>core/nix/image.nix<br/>nixos.erofs"]
  full -.->|"+ jq, test fixture"| imgn["image-next"]

  npm --> unk["unkernel<br/>core/nix/unkernel.nix"]
  uisrc --> ui["ui<br/>nix/ui.nix<br/>buildNpmPackage"]
  shsrc --> shell["shell<br/>nix/wasm-crate.nix<br/>wasm-bindgen"]
  agsrc --> agent["agent<br/>nix/wasm-crate.nix<br/>wasm-bindgen"]
  svsrc --> server["server: nixontabd<br/>nix/server.nix"]
  mods --> server

  ui --> site["site (default)<br/>nix/site.nix"]
  unk -->|"/vendor/unkernel"| site
  shell -->|"/vendor/shell"| site
  agent -->|"/vendor/agent"| site
  imgf -->|"/guest/nixos.erofs + manifest.json"| site
  imgl -->|"/guest/lean.erofs + manifest-lean.json"| site

  site --> app["apps.default: nixontabd --site site"]
  server --> app
```

| Output | Built by | What it is |
|---|---|---|
| `nixosConfigurations.guest` / `guest-lean` | `flake.nix` | Full = [full.nix](../nix/full.nix) (lean + [secrets.nix](../nix/secrets.nix) + [ironclaw.nix](../nix/ironclaw.nix) + git/vim/htop/curl/claude-code). Lean = [guest.nix](../nix/guest.nix) only ([lean-image.md](functionnalities/lean-image.md)) |
| `image`, `image-lean` | [core/nix/image.nix](../nix/image.nix) | The system closure plus `kwInit` and bash, copied into a root tree, then `mkfs.erofs -L kwroot -zzstd`. `passthru`: `imageId` (`nixos-<hash>`), `cmdline` (`console=hvc0 rdinit=/init kw.root=initramfs psi=0`) |
| `image-next` | `flake.nix` | The full image plus `jq`: a fixture for [tests/session.mjs](../tests/session.mjs) (image update on an existing disk) |
| `unkernel` | [core/nix/unkernel.nix](../nix/unkernel.nix) | Prebuilt npm tarball (`dist/web.mjs` for browsers, `dist/node.mjs` for Bun/Node) |
| `ui` | [nix/ui.nix](../nix/ui.nix) | Vite bundle of `ui/` (monaco-vscode-api, xterm, TS sources, `public/`: agent worker, icons, module manifests) |
| `shell`, `agent` | [nix/wasm-crate.nix](../nix/wasm-crate.nix) | `cargo build --target wasm32-unknown-unknown`, then `wasm-bindgen --target web` |
| `server` | [nix/server.nix](../nix/server.nix) | `nixontabd`. Its source includes `ui/public/modules` because the catalogue tests check the built-in manifests |
| `site` (default) | [nix/site.nix](../nix/site.nix) | `ui` at the root, `/vendor/{unkernel,agent,shell}`, `/guest/{nixos,lean}.erofs` + `manifest{,-lean}.json` (`image`, `toplevel`, `cmdline`, `size`, `unkernel`, `distro`) |

The guest also carries its own flake in `/etc/nixos`. `guestFlake` in
`flake.nix` copies `nix/*.nix`, and [guest-etc.nix](../nix/guest-etc.nix) puts
it in place on first activation. Rebuilding inside the VM is slow (emulated
aarch64). The intent is for the server to build images (see section 8).

**How an image boots** ([core/nix/image.nix](../nix/image.nix),
[core/nix/persist.nix](../nix/persist.nix)): unkernel's initramfs mounts the erofs
labelled `kwroot` read-only under an overlay (its `kw` layer, then a tmpfs
layer because of `kw.root=initramfs`). It mounts the data disk on `/data` and
execs `/usr/local/sbin/kw-init`. kw-init mounts the Nix store cache and the
user's state (section 7), then execs NixOS stage 2. `boot.isContainer = true`
means there is no kernel or initrd of our own.

---

## 3. Boot sequence

Source: [ui/src/main.ts](../ui/src/main.ts), [ui/src/vm.ts](../ui/src/vm.ts)
(`prepareVm`, `startVm`), [core/web/src/session.ts](../ui/src/session.ts),
[shell/src/splash.rs](../shell/src/splash.rs).

```mermaid
sequenceDiagram
  autonumber
  participant U as User
  participant P as Page main.ts
  participant S as Splash (Leptos)
  participant V as Vault vault.ts
  participant D as nixontabd
  participant K as unkernel
  participant G as Guest NixOS

  U->>P: open the site
  P->>S: loadShell, new Splash, mountForest
  P->>K: import /vendor/unkernel/dist/web.mjs
  P->>V: Vault.open
  V->>D: POST /api/session (Bearer token or none)
  D-->>V: account (id, age recipient, mode, token)
  P->>D: GET /api/settings (pullSettings)
  P->>D: GET /api/modules (lean or full variant)
  P->>D: GET guest/manifest-lean.json or manifest.json
  P->>P: checkSupport, CPU and memory knobs, Web Lock, OPFS disk info
  P->>P: savedSession: same image, unkernel and recipient?
  alt vault unlocked and no ?boot=menu
    P->>K: launch early, behind the splash
  end
  P->>S: who(): continue, sign in, register, guest, fresh, settings
  alt sign in or guest
    S-->>P: choice
    P->>P: store the choice in sessionStorage, stop the early VM, reload
  else settings, ?boot=menu, or key still locked
    P->>S: configure(): boot menu, 3 s countdown or 0
    S-->>P: CPUs, memory, disk, keep or reset, resume or boot, interface
  end
  alt resume a saved session
    P->>V: loadSession: decrypt OPFS session.snap
    V->>D: POST /api/unwrap (age header only, server mode)
    P->>P: gunzip (DecompressionStream)
    P->>K: createKernel with restore, same devices
  else fresh boot
    P->>P: dropSession
    P->>D: POST /api/llm/grant
    P->>K: createKernel(cpus, memoryMiB, distro, disks, net wisp)
    K->>G: Linux, initramfs, kw-init, systemd stage 2
    G-->>S: console markers advance the splash steps
  end
  P->>K: vsock listen 6420 (secrets) and 6421 (SSH agent)
  loop until kwtty answers
    P->>G: exec /bin/sh -c true (as root)
  end
  opt resumed
    P->>G: reseed /dev/urandom
  end
  P->>P: createHost (RPC), WindowManager
  P->>P: register windows: bureau, baloo, terminal, monitor, code
  P->>S: done
  P->>G: refreshSession: write ~/.session-config, My secrets
```

Notes:

- **Steps shown by the splash** ([splash.rs](../shell/src/splash.rs)): a boot
  goes `emulator`, `linux` (marker "Linux version"), `systemd` ("Welcome to
  NixOS"), `network`, `login` ("Reached target Multi-User System"). A resume
  goes `emulator`, `session`, `restore`, `reconnect`.
- **Early start.** When the browser already knows the user and the vault is
  unlocked, the machine starts while the splash is still asking "who is
  there". If the user picks something else, the page reloads into that choice
  (`reloadInto` with `PENDING_KEY`). The early machine is stopped, not saved.
- **When the boot menu appears.** It shows with `?boot=menu`, when the user
  picks "settings", or when the key must be given first (user-held key and a
  saved session to decrypt). `?boot=now` skips the questions.
- **Resume vs boot.** Resuming needs the same image id, the same unkernel
  version, the same age recipient and an intact disk. unkernel checks the
  disk's identity and write generation. If any check fails, the page drops
  the snapshot and boots instead (`onResumeFailed`).
- **Interface.** The window manager ([wm.ts](../ui/src/wm.ts)) always
  registers the Bureau ("Wizard") as the home window. `code` opens the
  workbench ([workbench.ts](../ui/src/workbench.ts)) too. With `ui=user`, a
  lean machine opens the Bureau on Réglages > Connexions.
- **Leaving.** On `pagehide` the page calls `kernel.stop()` so a reload does
  not run two machines' memory at once ([vm-runtime.md](functionnalities/vm-runtime.md)).

---

## 4. Networking

The guest's NIC uses unkernel's user-mode TCP/IP stack in the browser
(`10.0.2.0/24`, DHCP via systemd-networkd, no IPv6: [core/nix/guest.nix](../nix/guest.nix)).
The stack hands each TCP connection to a WISP backend, `ws(s)://<host>/wisp/?grant=…`
([ui/src/vm.ts](../ui/src/vm.ts) `startVm`).

```mermaid
flowchart LR
  subgraph guest["Guest NixOS"]
    app["program: curl, nix, git, himalaya"]
    cc["claude-code / ironclaw<br/>ANTHROPIC_BASE_URL=http://llm.internal/anthropic"]
    web["web server<br/>127.0.0.1:port"]
  end
  subgraph tab["Browser tab"]
    stack["unkernel user-mode TCP/IP<br/>wisp backend"]
    pp["PortProxy<br/>ui/src/portproxy.ts"]
    aw["agent worker"]
    frame["iframe / tab<br/>p-port-token.host"]
  end
  subgraph srv["nixontabd"]
    wisp["wisp.rs<br/>CONNECT / DATA / CONTINUE / CLOSE"]
    pol["policy.rs Egress"]
    llm["llm.rs<br/>grant, add key"]
    relay["relay.rs<br/>/llm-relay/host/path"]
    proxy["proxy.rs<br/>host p-port-token"]
  end
  net["Internet"]
  llmapi["api.anthropic.com<br/>api.openai.com"]

  app --> stack
  cc -->|"192.0.2.80:80"| stack
  stack -->|"one WebSocket, multiplexed"| wisp
  wisp -->|"host is 192.0.2.80"| llm
  wisp --> pol
  pol -->|"allowed"| net
  llm --> llmapi
  aw -->|"endpoint without CORS"| relay
  relay -->|"allowlisted host"| net
  frame -->|"HTTP"| proxy
  proxy -->|"WS control: open id"| pp
  pp -->|"WS conn id, raw bytes"| proxy
  pp -->|"kernel.connect(port)"| web
```

- **WISP** ([core/relay/src/wisp.rs](../server/src/wisp.rs)): one WebSocket.
  Frames are `u8 type | u32 stream id LE | payload`, with types `0x01 CONNECT`
  (stream type TCP, u16 port, hostname), `0x02 DATA`, `0x03 CONTINUE` (flow
  control), `0x04 CLOSE` (reason).
- **Egress policy** ([core/relay/src/policy.rs](../server/src/policy.rs)): private,
  loopback, link-local, CGNAT and metadata ranges are refused, and so is port
  25 (spam). `--wisp-allow-private` lifts the address check for development.
- **`llm.internal`**: `192.0.2.80` (TEST-NET-1) in the guest's `/etc/hosts`
  ([guest.nix](../nix/guest.nix)). The guest's environment carries
  `ANTHROPIC_API_KEY=added-by-nixontab` and `OPENAI_API_KEY=added-by-nixontab`.
  When a WISP CONNECT targets `LLM_ADDR`, nixontabd serves it in-process with
  `llm::serve` ([llm.rs](../server/src/llm.rs)). It drops every auth header,
  forwards only a short header allowlist, and adds the user's key
  (`x-api-key` for `anthropic`, `Authorization: Bearer` for `openai`). The
  WISP connection only gets this route when it carries a grant from
  `POST /api/llm/grant` (24 h TTL).
- **Port proxy** ([server/src/proxy.rs](../server/src/proxy.rs),
  [ui/src/portproxy.ts](../ui/src/portproxy.ts)): `POST /api/proxy {port}`
  returns `{url, ticket}`. The page holds a control WebSocket. For each HTTP
  request on `p<port>-<token>.<host>`, the server sends `{"open": id}` and the
  page opens `/conn/{id}` and pipes it to `kernel.connect(port)`. HTTP/1.1,
  SSE and WebSocket upgrades work. The proxy rewrites `X-Frame-Options` and
  `frame-ancestors` so that only the user's own page may frame the app (this
  is how IronClaw's WebUI shows in Baloo's window). Each user may have at most
  16 open. Bureau entries for it are **PLANNED** ([port-proxy.md](functionnalities/port-proxy.md)).
- **CORS relay** ([server/src/relay.rs](../server/src/relay.rs)): the agent
  worker rewrites an OpenAI-compatible `baseUrl` to `/llm-relay/<host>/…`
  when the config says `relay` ([worker.js](../ui/public/agent/worker.js) `viaRelay`).
  The credential passes through and is never stored or logged. Only
  `--relay-host` hosts are allowed. Anthropic itself is called directly,
  because it allows browser CORS with `anthropic-dangerous-direct-browser-access`.
- **Host side, no network**: the page reaches the guest through unkernel's
  vsock (kwtty for `exec`/`spawn`/`connect`, plus ports 6420 and 6421, see
  section 9), not through TCP.

---

## 5. Secrets flow

### 5.1 Accounts and age keys

Source: [server/src/secrets.rs](../server/src/secrets.rs),
[server/src/api.rs](../server/src/api.rs), [ui/src/vault.ts](../ui/src/vault.ts),
[ui/src/keyring.ts](../ui/src/keyring.ts).

- A first visit gets an **anonymous user** bound to the browser. The bearer
  token is `<id>.<secret>`, and the server keeps only its sha256. The user
  can then **register** (username + password, argon2id) and **log in** from
  another browser, which issues a new token. SSO is **PLANNED**. Admins
  (`--admin`) can list users and impersonate them (temporary tokens).
- Every user has an **age X25519 key pair**. Every secret is
  `users/<id>/secrets/<name>.age`, encrypted to the user's public key. Accesses
  are logged in `users/<id>/access.log` (name and who, never the value).
- Who holds the private key (`Mode`):

```mermaid
flowchart TB
  subgraph servermode["mode server (default)"]
    sk["state/server-key.txt<br/>server age key"]
    id1["users/id/identity.age<br/>user key, encrypted to the server key"]
    sk --> id1
    id1 -->|"reveal: one secret"| pg1["page"]
    id1 -->|"unwrap: age header only,<br/>the page decrypts the payload"| pg1
  end
  subgraph usermode["mode user (user-held)"]
    br["key made in the browser<br/>shown once"]
    pk["passkey PRF, HKDF, AES-GCM<br/>wrapped key in localStorage"]
    mem["key in page memory<br/>after unlock"]
    br --> pk
    pk -->|"unlockWithPasskey"| mem
    br -->|"paste text or file"| mem
    mem -->|"decrypts secrets and snapshot itself"| pg2["page"]
  end
  servermode -->|"POST /api/key/rotate<br/>secrets re-encrypted, server forgets key"| usermode
  usermode -->|"POST /api/key/import"| servermode
```

In server mode, the server holds the user key wrapped by its own key. It can
`reveal` a single secret, or `unwrap` the file key of an age header so the page
can stream-decrypt a large payload (the snapshot) without sending it. In user
mode, the server keeps only the recipient and the ciphertexts. The page needs
the key in memory: pasted, picked from a file, or released by a passkey on
this device (WebAuthn PRF, [keyring.ts](../ui/src/keyring.ts)).

### 5.2 How a secret reaches a guest program

```mermaid
sequenceDiagram
  participant Prog as program, e.g. git or himalaya
  participant Cli as nixontab-secret get NAME
  participant Dmn as nixontab-secretd (root)
  participant Pg as page vm.ts serveSecrets
  participant Vt as vault.ts
  participant Sv as nixontabd

  Prog->>Cli: run, e.g. git-credential-nixontab
  Cli->>Dmn: unix socket /run/nixontab/secret.sock, NAME
  Dmn->>Dmn: SO_PEERCRED, walk up past shells and our tools
  Dmn->>Dmn: check nixontab.secrets: NAME pattern and allowed programs
  Dmn->>Pg: vsock 2:6420, JSON name and program
  Pg->>Pg: guestMayRead: enabled module consumers or git/*, never llm/* or ssh/*
  Pg->>Vt: reveal(name, guest program)
  Vt->>Sv: GET /api/reveal/NAME (server mode) or decrypt locally (user mode)
  Sv-->>Vt: value, access logged
  Vt-->>Pg: bytes
  Pg-->>Dmn: JSON value base64
  Dmn-->>Cli: value
  Cli-->>Prog: stdout, never written to disk
```

- **Guest declarations** ([nix/secrets.nix](../nix/secrets.nix)):
  `nixontab.secrets` maps a name pattern to its allowed programs. Entries come
  from every module manifest's `secret` param that has `consumers`
  (`mail/{id}` becomes `mail/*`, consumers are nixpkgs attributes), plus
  `git/*` for git. Secrets with `file = true` are also written at boot to
  `/run/secrets/<name>` (tmpfs, 0400).
- **The page's check is the one that counts.** Any process in the VM can open
  vsock 6420 itself, and the user has sudo. So the page applies its own
  allowlist from the *enabled* modules ([ui/src/guestsecrets.ts](../ui/src/guestsecrets.ts)).
  `NEVER_IN_GUEST = ['llm/*', 'ssh/*']` always wins. Both sides read the same
  manifests ([tests/guest-secrets.mjs](../tests/guest-secrets.mjs)).
- **git**: `credential.helper = nixontab`. `git-credential-nixontab` asks for
  `git/<host>`. The GitHub device flow stores a token as `git/github.com`
  ([github.rs](../server/src/github.rs)).
- **"My secrets"** (user-declared files and environment variables,
  [ui/src/customsecrets.ts](../ui/src/customsecrets.ts)): the vault's
  `custom/<id>` values are written by the page as root, through stdin, at each
  session start and after each save. Files go to the configured paths.
  Variables go to `/run/nixontab/user-env`, which every login shell sources
  ([guest.nix](../nix/guest.nix) `environment.extraInit`). These are *meant*
  to be in the VM.

### 5.3 Keys that never enter the VM

| Secret | Where it is used | Mechanism |
|---|---|---|
| LLM keys `llm/anthropic`, `llm/openai` | Guest programs: Claude Code, IronClaw, curl | `llm.internal`: nixontabd adds the key (server mode: reads `llm/<p>` from the vault. User mode: the page sends the values with the grant, kept in server memory only) ([llm.rs](../server/src/llm.rs), `Vault.llmGrant`) |
| LLM key for the page's agent | Baloo in the page | The page reveals `llm/anthropic` and passes it to the **agent worker** in `agent.init` ([desk.ts](../ui/src/desk.ts) `refreshSession`). It lives in that worker's memory, in the browser, not in the VM |
| SSH private key `ssh/id_ed25519` | `ssh`, `git` over SSH in the guest | The **page is the SSH agent** ([ui/src/sshagent.ts](../ui/src/sshagent.ts)): an Ed25519 key made with WebCrypto, stored in the vault, imported as a non-extractable `CryptoKey`. The guest's `SSH_AUTH_SOCK=/run/nixontab-ssh/agent.sock` is relayed with socat to vsock 2:6421 ([secrets.nix](../nix/secrets.nix)). Only `REQUEST_IDENTITIES` and `SIGN_REQUEST` are answered |

### 5.4 Encrypted snapshots

The machine's memory holds whatever secrets its programs read, so the saved
session is an **age file encrypted to the user's key** (section 7). Resuming
in server mode asks the server only to unwrap the header's file key.

---

## 6. Agent / assistant (Baloo)

Two engines exist today. A third is **PLANNED**. The decision of 2026-12-01
is that the in-page Rig agent will be retired in favour of agents running in
the VM ([assistant.md](functionnalities/assistant.md)).

| Engine | Where | Status | How it reaches the LLM |
|---|---|---|---|
| Rig agent (wasm) | Web Worker in the page | implemented (partial) | Direct from the browser (Anthropic key or OAuth token, or OpenAI-compatible, optionally via `/llm-relay`) |
| IronClaw | In the VM (`ironclaw serve` on 127.0.0.1:3000), shown in Baloo's window via the port proxy | implemented (partial): `engine = ironclaw` in the assistant module | `llm.internal` |
| Claude Code | In the VM's terminal (full image) | CLI available. The module is **PLANNED** ([agent-claude-code.md](ai-modules/agent-claude-code.md)) | `llm.internal` |

```mermaid
sequenceDiagram
  participant UI as AgentView (shell/src/agent.rs)
  participant H as host RPC (ui/src/rpc.js)
  participant W as worker.js
  participant R as Rig agent (agent/src/lib.rs)
  participant L as Anthropic or OpenAI-compatible
  participant G as Guest (vm.exec, kwtty)

  Note over H,W: Bureau path: desk.ts refreshSession reveals llm/anthropic and builds the persona
  H->>W: init(config with provider, key, model, persona)
  W->>R: init: preamble + persona, tools vm_exec, read_file, write_file
  W-->>UI: event ready
  UI->>H: agent.prompt(text)
  H->>W: prompt
  W-->>UI: event busy true
  W->>R: chat(text, history)
  loop Rig tool loop, max 30 turns
    R->>L: completion request (fetch from the worker)
    L-->>R: tool_use
    R-->>UI: event tool (name, input)
    R->>W: nixontab.call(vm.exec or fs.read or fs.write)
    W->>H: rpc
    H->>G: kernel.exec bash -c as user
    G-->>H: output (merged, truncated)
    H-->>W: rpc-reply
    R-->>UI: event tool_result
  end
  L-->>R: final text
  W-->>UI: event assistant (text), busy false
```

- **Tools** ([agent/src/lib.rs](../agent/src/lib.rs)): `vm_exec` (bash as
  `user`, sudo allowed), `read_file`, `write_file`. They go through the host
  RPC ([rpc.js](../ui/src/rpc.js)): `vm.exec`, `fs.read`, `fs.write`. The
  agent uses `max_tokens 16000` and `default_max_turns 30`. The default model
  is `CLAUDE_OPUS_5_5`.
- **Providers** (`ProviderConfig`): `anthropic-key` (`x-api-key` plus the
  browser opt-in header), `anthropic-oauth` (Bearer plus the
  `oauth-2025-04-20` beta), `openai-compatible` (`baseUrl`, `model`).
- **Persona and directives**: `agentInstructions` ([sessionconfig.ts](../ui/src/sessionconfig.ts))
  combines the base directive [protocol.ts](../ui/src/protocol.ts), the
  personality ([personas.ts](../ui/src/personas.ts): Baloo, Sobre, Mentor,
  Express), the house rules, the user's and the session's directives, and the
  modules' index. The same text is written to `~/.session-config/` so that any
  engine (IronClaw, Claude Code) reads the same rules.
- **Confirmation flow**: Baloo reads freely but **asks before anything leaves
  the machine or cannot be undone**: sending, publishing, paying, deleting.
  Today this is **prompt-only** (house rules and section 4 of the base
  directive, "Effects: what needs the user's yes"). Technical enforcement is
  **PLANNED**: per-command `effect` (`read`, `draft`, `write`, `external`)
  with `confirm: true` in module manifests, gated by the agent
  ([module-protocol.md](functionnalities/module-protocol.md),
  [agent-baloo.md](ai-modules/agent-baloo.md)).
- **Lifetime**: the worker belongs to the page, so a conversation survives its
  window being closed but not the tab.
- **MCP tools** for the agent are **PLANNED** ([mcp-server.md](ai-modules/mcp-server.md)).

---

## 7. Persistence, suspend and resume

### 7.1 What is on the data disk (OPFS)

```mermaid
flowchart TB
  subgraph root["Guest root /"]
    erofs["image erofs, read-only<br/>LABEL kwroot"]
    tmp["tmpfs upper layer<br/>throwaway (kw.root=initramfs)"]
    erofs --> ov["overlay /"]
    tmp --> ov
  end
  subgraph data["/data = OPFS file kwdata-userid"]
    st["/data/nixontab/state<br/>home, root, etc/nixos, var/lib/nixos<br/>files/etc/machine-id"]
    nc["/data/nixontab/nix-cache<br/>upper, work, image"]
  end
  st -->|"bind mounts (kw-init)"| ov
  nc -->|"overlay on /nix<br/>lower = image's /nix"| ov
  run["/run (tmpfs)<br/>secrets, user-env, sockets"]
```

- **State** ([core/nix/persist.nix](../nix/persist.nix)): `nixontab.persist.directories
  = [ /home /root /etc/nixos /var/lib/nixos ]` are bind mounted from
  `/data/nixontab/state`. A stable `machine-id` is created on first boot.
- **Store cache**: an overlay on `/nix` whose lower layer is the image's own
  erofs. When `/usr/lib/kw-image` differs from `nix-cache/image`, kw-init
  rebuilds the Nix database from the new image's registration, plus the
  user-added paths whose whole closure is still present. The others are
  dropped.
- **Throwaway**: everything else in `/`, and everything when there is no data
  disk (another tab owns it, a private window, or "don't keep"). In that case
  the disk is `{ template: 'bundled', mode: 'snapshot' }` in memory.
- Disk size: the user picks it in the boot menu, up to the browser's free
  quota. It only grows. "Erase" calls `unkernel.resetDataDisk`.

### 7.2 Snapshot format and disk binding

```mermaid
flowchart LR
  hide["visibilitychange hidden<br/>autoSave, after booted"] --> snap["kernel.snapshot(dropCaches)"]
  snap --> enc["unkernel.encodeSnapshot<br/>bytes"]
  enc --> gz["CompressionStream gzip<br/>about 6x smaller"]
  gz --> age["vault.encrypt<br/>age to user recipient"]
  age --> tmpf["OPFS nixontab/userid/session.snap.tmp"]
  tmpf -->|"move"| final["session.snap"]
  final --> meta["session.json<br/>image, unkernel, cpus, memoryMiB,<br/>diskGiB, savedAt, bytes, recipient"]
```

Source: [core/web/src/session.ts](../ui/src/session.ts).

- **Save**: on every `visibilitychange → hidden` once the machine is up, one
  save at a time. The steps are snapshot (guest file cache dropped), encode,
  gzip, age-encrypt, write to `.tmp`, move over `session.snap`, then write
  `session.json`. A tab closed mid-write keeps the previous snapshot. Sizes
  measured 2026-12-01: 180 to 28 MiB (lean), 201 to 32 MiB (full).
- **Load**: decrypt (server mode: `/api/unwrap` for the header only), then
  gunzip if the gzip magic `1f 8b` is present (older snapshots are raw), then
  `unkernel.decodeSnapshot`, then `createKernel({ restore, transferRestore, ...same devices })`.
- **Binding**: `savedSession()` requires `snap.size === meta.bytes`.
  `prepareVm` drops a snapshot whose `image`, `unkernel` or `recipient`
  differs. unkernel itself refuses a restore if the data disk's identity or
  write generation changed. A fresh boot always drops the snapshot. After a
  resume the guest's `/dev/urandom` is reseeded.
- **Light snapshots** (configuration + secret names + current work on the
  server, restorable anywhere) are **PLANNED** ([light-snapshots.md](functionnalities/light-snapshots.md)).
  Off-site backups are **PLANNED**.

---

## 8. Modules

### 8.1 What exists today

```mermaid
flowchart LR
  subgraph cat["Catalogue (implemented)"]
    idx["ui/public/modules/index.json"]
    man["mowgli/assistant, himalaya,<br/>dolibarr, website, secrets<br/>module.json (format 2)"]
    sch["module.schema.json"]
    idx --> man
    sch -.-> man
  end
  srvcat["nixontabd catalog.rs<br/>GET /api/catalog"]
  man --> srvcat
  loader["ui/src/catalog.ts<br/>adapts to format 1 for the Bureau"]
  srvcat --> loader
  desk["Bureau: Reglages > Connexions<br/>shell/src/desk.rs"]
  loader --> desk
  desk -->|"values, no secrets<br/>PUT /api/modules"| cfg[("users/id/modules.json<br/>version 2, checked")]
  desk -->|"secrets<br/>PUT /api/secrets/name"| vault[("users/id/secrets/*.age")]
  cfg --> variant{"any module enabled?"}
  variant -->|"no"| lean["lean.erofs"]
  variant -->|"yes"| full["nixos.erofs (full)"]
  cfg --> sc["~/.session-config/<br/>sessionconfig.ts"]
  cfg --> gsa["guest secret allowlist<br/>guestsecrets.ts"]
  man -->|"build time"| nixsec["nix/secrets.nix<br/>nixontab.secrets"]
  admin["admin: tools/apply-modules.mjs"] -->|"PUT /api/modules"| cfg
```

- **Manifests** (format 2, one per module): typed `params` (value, secret
  with `consumers`, module reference), `kind`, `type`, commands. The server
  is the source of truth: it checks saves against the manifests (known
  modules and params only, typed values, no secret in a configuration). It
  migrates a version 1 configuration on first read and keeps the original
  as `modules.v1.json` ([catalog.rs](../server/src/catalog.rs)).
- **User configuration**: stored per user on nixontabd, so it follows the
  user. Secret params go to the vault. An admin can preconfigure an account
  with [tools/apply-modules.mjs](../tools/apply-modules.mjs).
- **Effect on the machine today**: (a) **lean vs full image**: the page picks
  `lean.erofs` when no module is enabled ([vm.ts](../ui/src/vm.ts) `prepareVm`).
  (b) `~/.session-config/` (index, module JSON, directives, personality) is
  rewritten after boot or resume and after each change. (c) The page's guest
  secret allowlist. (d) "My secrets" files and environment variables.
- **Module types and modules**: see [ai-modules/index.md](ai-modules/index.md).
  Working: Secret, Anthropic (`llm-provider`), Mail (himalaya), SSH key,
  git provider, My secrets. Partial: Baloo, IronClaw, GitHub. **PLANNED**:
  Claude Code, deploy target, Website, Dolibarr, MCP server.

### 8.2 Planned

```mermaid
flowchart TB
  cfg["user module config<br/>(implemented)"] -.->|"PLANNED"| build["server builds a per-user,<br/>secret-free NixOS image"]
  build -.->|"PLANNED"| img["user image + binary cache"]
  img -.->|"PLANNED"| boot["page boots the user's image<br/>instead of lean or full"]

  subgraph arch["PLANNED: module architecture (module-architecture.md)"]
    prov["Providers = system I/O, each an MCP API<br/>secret-provider, ai-provider, gitforge-provider,<br/>mail, host, accounting..."]
    proj["Projects = website, accounting...<br/>compose providers + glue directives"]
    agents["Agents: Baloo, Claude Code, IronClaw<br/>reach everything via the MCP APIs"]
    proj --> prov
    agents --> prov
    agents --> proj
  end

  subgraph mkt["PLANNED: marketplace (module-marketplace.md)"]
    src["sources: built-in, curated registry, any flake"]
    lock["providers.lock: pin + signature"]
    bom["BOM + audit shown before install"]
    src --> lock
    src --> bom
  end
```

| Item | Status | Page |
|---|---|---|
| One manifest per module, format 2, server-side catalogue and validation, v1 to v2 migration | implemented (step 1 / M2 parts) | [module-marketplace.md](functionnalities/module-marketplace.md) |
| Lean vs full image chosen from the configuration | implemented | [lean-image.md](functionnalities/lean-image.md) |
| Per-user image built by the server from the configuration (secret-free) | **PLANNED** | [modules.md](functionnalities/modules.md) |
| Providers with MCP APIs, projects with glue directives | **PLANNED** | [module-architecture.md](functionnalities/module-architecture.md) |
| Marketplace (registry, any flake, pins, BOM/audit) | **PLANNED** | [module-marketplace.md](functionnalities/module-marketplace.md) |
| Organisation scope (`orga`) | **PLANNED** (no organisations yet) | [ai-modules/index.md](ai-modules/index.md) |
| Technical confirmations per command effect | **PLANNED** | [module-protocol.md](functionnalities/module-protocol.md) |

---

## 9. Page and guest protocols

[ui/src/protocol.ts](../ui/src/protocol.ts) is **not a wire format**. It is
the **base directive**: the text every agent gets first (`PROTOCOL_VERSION = 1`),
also written to `~/.session-config/directives/base/protocol.md`. Its
sections are: 1. find out what you can do (`~/.session-config/`), 2. modules
are the way to services, 3. secrets, 4. effects: what needs the user's yes,
5. the machine, 6. working with the user.

The wire-level channels between the page and the guest, and inside the
page, are:

### 9.1 Page and guest channels

| Channel | Direction | Messages / format | Page side | Guest side |
|---|---|---|---|---|
| kwtty over vsock | page to guest | unkernel's `exec(path, args, {user, env, cwd, input, signal})`, `spawn` (pty, resize), `connect(port)` | [vm.ts](../ui/src/vm.ts) `exec`, `openPty`, [fsguest.ts](../ui/src/fsguest.ts), [terminal.ts](../ui/src/terminal.ts), [term.ts](../ui/src/term.ts), [portproxy.ts](../ui/src/portproxy.ts) | `kwtty.service` = `kwbox tty serve` ([guest.nix](../nix/guest.nix)) |
| Console hvc0 | guest to page | Raw bytes. Splash steps match markers ("Linux version", "Welcome to NixOS", "Reached target Multi-User System") | `kernel.onOutput`, [splash.rs](../shell/src/splash.rs) | `kw-console.service` (root login), kw-init logs |
| vsock 6420: secrets | guest to page | Request `{"name","program"}\n`. Reply `{"value": base64}\n` or `{"error"}\n` | [vm.ts](../ui/src/vm.ts) `serveSecrets` + [guestsecrets.ts](../ui/src/guestsecrets.ts) | `nixontab-secretd` ([secrets.nix](../nix/secrets.nix)) |
| vsock 6421: SSH agent | guest to page | draft-miller-ssh-agent: `REQUEST_IDENTITIES 11`, `IDENTITIES_ANSWER 12`, `SIGN_REQUEST 13`, `SIGN_RESPONSE 14`, `FAILURE 5` | [sshagent.ts](../ui/src/sshagent.ts) | `nixontab-ssh-agent.service` (socat, `/run/nixontab-ssh/agent.sock`) |
| `~/.session-config/` | page to guest (files) | `README.md`, `session.json`, `personality.md`, `index.md`, `agent.md`, `modules/<m>[.<inst>].json` (secrets as `{"secret": name}`), `directives/{base,orga,user,session}/…`, `directives/house-rules.md` | [sessionconfig.ts](../ui/src/sessionconfig.ts), [desk.ts](../ui/src/desk.ts) `refreshSession` | Read by agents, [motd.bash](../nix/motd.bash) (language) |
| My secrets | page to guest (files) | Configured files (mode, owner), `/run/nixontab/user-env` (`export NAME='value'`), `/run/nixontab/custom-files` (list for cleanup) | [customsecrets.ts](../ui/src/customsecrets.ts) | `environment.extraInit` ([guest.nix](../nix/guest.nix)) |
| Entropy reseed | page to guest | 512 random bytes to `/dev/urandom` after a resume | [vm.ts](../ui/src/vm.ts) | n/a |
| Network | guest to server | WISP frames (section 4) | unkernel net backend | systemd-networkd, DHCP |

### 9.2 Inside the page

| Channel | Messages | Source |
|---|---|---|
| App RPC (`window.postMessage`, same origin) | Request `{rpc: "nixontab", id, method, params}`. Reply `{rpc: "nixontab", id, result \| error}`. Events `{rpc: "nixontab-event", kind, data}` after `agent.subscribe` | [rpc.js](../ui/src/rpc.js) |
| RPC methods ("system API") | `fs.read {path}`, `fs.write {path, text}`, `vm.exec {command, cwd, timeoutMs}`, `agent.init`, `agent.prompt`, `agent.reset`, `agent.status`, `agent.subscribe` | [rpc.js](../ui/src/rpc.js) |
| Page to agent worker | `{type: "init" \| "prompt" \| "reset" \| "status", id, ...}`, `{type: "rpc-reply", id, result \| error}` | [rpc.js](../ui/src/rpc.js) `makeAgentRelay`, [worker.js](../ui/public/agent/worker.js) |
| Agent worker to page | `{type: "reply", id, result \| error}`, `{type: "rpc", id, method, params}` (tool call), `{type: "event", kind, data}` | same |
| Agent events (`kind`) | `ready`, `busy` (bool), `tool` `{name, input}`, `tool_result` `{name, output}`, `assistant` `{text}`, `error` `{message}` | [agent/src/lib.rs](../agent/src/lib.rs), [worker.js](../ui/public/agent/worker.js), consumed by [shell/src/agent.rs](../shell/src/agent.rs) |
| Leptos bridges | `Splash.{step, log, who, configure, resuming, done, fail}`, `DeskBridge` (`info`, `saveModules`, `putSecret`, `login`, `githubStart`, `mailList`, `testConnection`, `keyAction`, `restartMachine`...), `AgentBridge {call, onEvent}` | [shell.ts](../ui/src/shell.ts), [desk.ts](../ui/src/desk.ts) |
| Port proxy control | Server to page `{"open": "<id>"}` on `/api/proxy/{ticket}/control`. Then raw binary on `/conn/{id}` | [proxy.rs](../server/src/proxy.rs), [portproxy.ts](../ui/src/portproxy.ts) |

---

## 10. Code map

### server/src (nixontabd, Rust, axum)

| File | Responsibility |
|---|---|
| [main.rs](../server/src/main.rs) | CLI args (`--site`, `--listen`, `--relay-host`, `--wisp-allow-private`, `--admin`, `--github-client-id`, `--create-user`, `--state`), `AppState`, routes, COOP/COEP headers, static `ServeDir`, WISP upgrade, admin account creation |
| [api.rs](../server/src/api.rs) | `/api/*` router: session, secrets CRUD, reveal, unwrap, key export/import/rotate, account register/login/logout, catalogue, modules v1/v2, profile, settings, admin users and impersonation |
| [secrets.rs](../server/src/secrets.rs) | `Store`: users (`user.json`, tokens, argon2id passwords, `by-name`), age identities (`identity.age`, `server-key.txt`), secrets (`secrets/*.age`), `access.log`, modules/settings/profile JSON, key modes |
| [catalog.rs](../server/src/catalog.rs) | Loads `<site>/modules/` manifests, validates module configurations, migrates v1 to v2 |
| [settings.rs](../server/src/settings.rs) | User settings schema (version 1): checked and migrated |
| [wisp.rs](../server/src/wisp.rs) | WISP v1 server: streams, flow control, routing `192.0.2.80` to `llm::serve` |
| [policy.rs](../server/src/policy.rs) | Egress policy: denied networks, blocked port 25 |
| [llm.rs](../server/src/llm.rs) | `llm.internal`: grants, providers (anthropic, openai), header allowlist, key injection |
| [relay.rs](../server/src/relay.rs) | `/llm-relay/{host}/{*path}` CORS relay for allowlisted hosts |
| [proxy.rs](../server/src/proxy.rs) | Port proxy: tokens, tickets, control/conn WebSockets, host middleware, frame-ancestors rewrite |
| [github.rs](../server/src/github.rs) | GitHub OAuth device flow, token stored as `git/github.com` |

### ui/src (the page, TypeScript, Vite)

| File | Responsibility |
|---|---|
| [main.ts](../ui/src/main.ts) | Entry point: splash, "who is there", boot menu, early start, VM launch, window registration (bureau, baloo, terminal, monitor, code, guest ports) |
| [vm.ts](../ui/src/vm.ts) | `prepareVm` (unkernel, vault, settings, variant, knobs, Web Lock, OPFS, saved session), `startVm` (createKernel or restore, WISP, vsock services, exec, pty, autosave, pagehide stop), `AS_USER`/`AS_ROOT` |
| [session.ts](../ui/src/session.ts) | Suspend and resume: save/load/drop the encrypted, gzip'd snapshot in OPFS, `autoSave` |
| [vault.ts](../ui/src/vault.ts) | Account and vault client: token, age encrypt/decrypt (unwrap via server), reveal/put/list, key modes, passkey unlock, LLM grant, proxy open, GitHub, modules, settings, profile, admin |
| [keyring.ts](../ui/src/keyring.ts) | Passkey (WebAuthn PRF) wrapping of the user-held age key in localStorage |
| [sshagent.ts](../ui/src/sshagent.ts) | SSH agent on vsock 6421, Ed25519 key in the vault, WebCrypto signing |
| [guestsecrets.ts](../ui/src/guestsecrets.ts) | Allowlist of vault secrets the guest may read (`BASE_GUEST_SECRETS`, `NEVER_IN_GUEST`) |
| [customsecrets.ts](../ui/src/customsecrets.ts) | "My secrets": files and environment variables written into the guest |
| [portproxy.ts](../ui/src/portproxy.ts) | Port proxy page side, `mountGuestService` window content |
| [ironclaw.ts](../ui/src/ironclaw.ts) | Starts IronClaw's WebUI in the VM and opens it logged in through the port proxy |
| [rpc.js](../ui/src/rpc.js) | Host RPC ("system API") and the agent worker relay |
| [protocol.ts](../ui/src/protocol.ts) | The base directive text for agents |
| [personas.ts](../ui/src/personas.ts) | Assistant personalities (Baloo, Sobre, Mentor, Express) and house rules, en/fr |
| [sessionconfig.ts](../ui/src/sessionconfig.ts) | Builds and writes `~/.session-config/`, assembles agent instructions |
| [desk.ts](../ui/src/desk.ts) | Bureau glue: `DeskBridge`, `refreshSession` (session config, My secrets, agent init), interface memory |
| [catalog.ts](../ui/src/catalog.ts) | Module catalogue loader (`/api/catalog` or files), format 2 to format 1 adaptation |
| [settings.ts](../ui/src/settings.ts) | Settings sync with the server, localStorage as cache |
| [shell.ts](../ui/src/shell.ts) | Loads the Leptos wasm (`/vendor/shell`) and types its API |
| [wm.ts](../ui/src/wm.ts) | Window manager: top bar, tiling/floating windows, palette, dock, layout state |
| [workbench.ts](../ui/src/workbench.ts) | VS Code workbench (monaco-vscode-api) wired to the VM |
| [fsguest.ts](../ui/src/fsguest.ts) | `nixontab://` file system provider through exec in the guest |
| [terminal.ts](../ui/src/terminal.ts) | Workbench terminals, one guest pty each |
| [term.ts](../ui/src/term.ts) | Terminal window (xterm.js) with back-pressure |
| [monitor.ts](../ui/src/monitor.ts) | Resource monitor: unkernel stats + `/proc` sampling, canvas charts |
| [forest.ts](../ui/src/forest.ts) | SVG forest wallpaper (time-of-day scenes) |
| [i18n.ts](../ui/src/i18n.ts) | UI language choice (en/fr) |
| [agent.css](../ui/src/agent.css), [desk.css](../ui/src/desk.css), [splash.css](../ui/src/splash.css), [wm.css](../ui/src/wm.css), [monitor.css](../ui/src/monitor.css) | Styles for the agent view, Bureau, splash, window manager, monitor |

### shell/src (Leptos components, Rust to wasm)

| File | Responsibility |
|---|---|
| [lib.rs](../shell/src/lib.rs) | Crate root: exports `Splash`, `DeskView`, `AgentView`, `set_language`, panic hook |
| [splash.rs](../shell/src/splash.rs) | Boot splash over the blurred console log, "who is there", the boot menu (machine, disk, key, interface) |
| [desk.rs](../shell/src/desk.rs) | The Bureau: home, spaces (Courrier...), Réglages (Me, Machine, Assistant, Connections), onboarding, admin |
| [agent.rs](../shell/src/agent.rs) | Agent chat view: provider form, chat, tool entries from worker events |
| [machine.rs](../shell/src/machine.rs) | Machine size presets (small, normal, large) mapped onto the device's knobs |
| [ansi.rs](../shell/src/ansi.rs) | Console bytes to display text (UTF-8 across chunks, escape sequences stripped) |
| [i18n.rs](../shell/src/i18n.rs) | `tr`/`trf` and the French table |

### agent/ and ui/public/

| File | Responsibility |
|---|---|
| [agent/src/lib.rs](../agent/src/lib.rs) | Rig agent (wasm): providers, browser HTTP client, tools `vm_exec`/`read_file`/`write_file`, `init`/`chat`/`reset`/`ready` |
| [ui/public/agent/worker.js](../ui/public/agent/worker.js) | Agent Web Worker: loads the wasm, bridges RPC and events, `/llm-relay` rewrite |
| `ui/public/modules/` | Module catalogue: `index.json`, `index.schema.json`, `module.schema.json`, `mowgli/{assistant,himalaya,dolibarr,website,secrets}/module.json` |

### nix/

| File | Responsibility |
|---|---|
| [guest.nix](../nix/guest.nix) | Lean NixOS guest: aarch64, container boot, networkd, `llm.internal`, LLM env vars, udev coldplug, kwtty, console, user `user`, slimming |
| [guest-etc.nix](../nix/guest-etc.nix) | `nixontab.configSource`: copies the guest flake to `/etc/nixos` on first activation |
| [persist.nix](../nix/persist.nix) | `nixontab.persist`, `kw-init`: state bind mounts, Nix store cache overlay, DB rebuild on image change |
| [secrets.nix](../nix/secrets.nix) | `nixontab.secrets`, `nixontab-secret`, `nixontab-secretd`, git credential helper, SSH agent relay, `/run/secrets` files, himalaya |
| [full.nix](../nix/full.nix) | Full guest: lean + secrets + IronClaw + git/vim/htop/curl/claude-code, installer tools back, Claude Code defaults |
| [ironclaw.nix](../nix/ironclaw.nix) | IronClaw static aarch64 release packaged for the guest |
| [prompt.nix](../nix/prompt.nix) | Wires the bash prompt and motd into interactive shells |
| [prompt.bash](../nix/prompt.bash) | Home-made powerline prompt (no forks) |
| [motd.bash](../nix/motd.bash) | Message of the day for new terminals |
| [image.nix](../nix/image.nix) | Closure to erofs distro image, `imageId`, `cmdline` |
| [unkernel.nix](../nix/unkernel.nix) | unkernel npm tarball |
| [wasm-crate.nix](../nix/wasm-crate.nix) | Rust crate to wasm32 + wasm-bindgen (agent, shell) |
| [ui.nix](../nix/ui.nix) | Vite build of `ui/` |
| [server.nix](../nix/server.nix) | nixontabd build |
| [site.nix](../nix/site.nix) | Assembles the static site and image manifests |

### tools/

| File | Responsibility |
|---|---|
| [apply-modules.mjs](../tools/apply-modules.mjs) | Admin: sign in and merge a module configuration (no secrets) into an account |
| [doc-index.mjs](../tools/doc-index.mjs) | Regenerate (or `--check`) the line indexes of the functionality and module pages |
| [i18n-check.mjs](../tools/i18n-check.mjs) | Every `tr()`/`trf()` string has a French entry, and no entry is unused |

### tests/

| File | Runs on | Covers |
|---|---|---|
| [boot.mjs](../tests/boot.mjs) | Bun/Node | Boot, systemd, exec/pty, network (direct or WISP), Nix from the cache |
| [session.mjs](../tests/session.mjs) | Node | State across reboots and an image update (`image-next`) |
| [suspend-resume.mjs](../tests/suspend-resume.mjs) | Chromium | Save (gzip + age), reload, resume with memory state |
| [ui-smoke.mjs](../tests/ui-smoke.mjs) | Chromium | Page boots, workbench explorer and terminal |
| [vm-features.mjs](../tests/vm-features.mjs) | Chromium | Prompt and motd, secret allowlist over vsock, port proxy window |
| [agent-node.mjs](../tests/agent-node.mjs) | Node | Agent wasm against APIs with bogus keys |
| [agent-live.mjs](../tests/agent-live.mjs) | Node | Agent against a real endpoint |
| [catalog.mjs](../tests/catalog.mjs) | Node | Manifests vs schema, loader vs [fixtures/catalog-v1.json](../tests/fixtures/catalog-v1.json) |
| [modules-api.mjs](../tests/modules-api.mjs) | Node + nixontabd | Catalogue API, v1 to v2 migration, checked saves |
| [guest-secrets.mjs](../tests/guest-secrets.mjs) | Node (`--nix`) | Page allowlist and Nix `nixontab.secrets` agree |
| [custom-secrets.mjs](../tests/custom-secrets.mjs) | Node | My secrets logic without a VM |
| [custom-secrets-vm.mjs](../tests/custom-secrets-vm.mjs) | Chromium | My secrets in the VM: files, env, removal |
| [port-proxy.mjs](../tests/port-proxy.mjs) | Node + nixontabd | Port proxy end to end without a VM |
| [settings-sync.mjs](../tests/settings-sync.mjs) | Chromium | Settings follow the user across two devices |
| [ui-baloo.mjs](../tests/ui-baloo.mjs) | Chromium | Baloo on IronClaw through the port proxy |
| [ui-connections.mjs](../tests/ui-connections.mjs) | Chromium | Réglages > Connexions from format 2 manifests |
| [ui-courrier.mjs](../tests/ui-courrier.mjs) | Chromium + dovecot | Courrier space against a real IMAP server |
| [ui-onboarding.mjs](../tests/ui-onboarding.mjs) | Chromium | Onboarding flow |
| [wm-close.mjs](../tests/wm-close.mjs) | Chromium | Bureau window close and reopen |
| `fixtures/catalog-v1.json` | n/a | Frozen format 1 catalogue |

Server unit tests run with `cargo test` in `server/` (vault store, accounts,
module config, egress policy).
