# Server (nixontabd)

**Status:** working (single process, state on local disk; no TLS of its own: put it behind a reverse proxy)
**Code:** `server/src/main.rs` (CLI `Args` L36, `AppState` L76, the router L124, `wisp_upgrade` L163, `create_user` L174), `server/src/api.rs` (the `/api` router L44), `server/src/relay.rs` (LLM relay), `server/src/secrets.rs` (the store), `server/src/settings.rs`, `server/src/catalog.rs`, `server/src/llm.rs`, `server/src/github.rs`, `server/src/proxy.rs`, `core/relay/src/wisp.rs`, `core/relay/src/policy.rs`, `nix/server.nix` (the package)

## Index
<!-- index -->
- L25: TL;DR
- L34: Technical documentation
  - L36: Command line
  - L54: Routes
  - L77: The state directory
  - L97: The LLM relay
  - L107: Logging
- L113: Dependencies
- L119: Known problems
  - L132: Abuse limits (`limits.rs`)
- L157: TODO
- L163: Tests
  - L165: Covered
  - L180: Not covered

<!-- /index -->

## TL;DR

`nixontabd` (Rust, axum) is the only server: it serves the static site with
Range requests and cross-origin isolation, relays the VM's TCP (WISP), keeps
the users, their age-encrypted secrets, module configuration, profile and
settings, runs the guest's `llm.internal` with the user's key, the "Connect
GitHub" device flow, the port proxy, and an optional same-origin relay for
LLM endpoints without CORS. `nix run .` starts it on the built site.

## Technical documentation

### Command line

| Flag | Env | Default | What |
|---|---|---|---|
| `--site <dir>` | `NIXONTAB_SITE` | required (but with `--create-user`) | the built site (`nix build .#site`); its `modules/` is the catalogue |
| `--listen <addr>` | `NIXONTAB_LISTEN` | `127.0.0.1:8080` | where to listen (`nix run .` uses `127.0.0.1:${PORT:-8080}`) |
| `--relay-host <host>` (repeat) | `NIXONTAB_RELAY_HOSTS` (comma separated) | none (relay off) | hosts `/llm-relay/` may reach |
| `--wisp-allow-private` | `NIXONTAB_WISP_ALLOW_PRIVATE` | off | let the VM reach private, loopback, link-local addresses (dev and tests only) |
| `--wisp-deny <cidr>` (repeat) | `NIXONTAB_WISP_DENY` (comma separated) | none | more destinations the VM may not reach; the host's own outgoing addresses are always denied |
| `--behind-proxy` | `NIXONTAB_BEHIND_PROXY` | off | the client's address is the last hop of `X-Forwarded-For` (a reverse proxy on this host), for the rate limits |
| `--csp <policy>` | `NIXONTAB_CSP` | `DEFAULT_CSP` (main.rs) | the site's `Content-Security-Policy`: scripts from the site only (plus `wasm-unsafe-eval` for the kernel's JIT, `blob:` workers), no inline script, no eval; `""` sends an empty one (no policy) |
| `--admin <name>` (repeat) | `NIXONTAB_ADMINS` | none | usernames that are admins; these names cannot be registered from the web |
| `--github-client-id <id>` | `NIXONTAB_GITHUB_CLIENT_ID` | none | an OAuth App's client id: enables "Connect GitHub" (github.md) |
| `--create-user <name>` | password: `NIXONTAB_PASSWORD`, else stdin's first line | — | create an account (the way to make an admin), then exit |
| `--state <dir>` | `NIXONTAB_STATE` | `nixontab-state` (relative to the working directory) | users, secrets, the server's age key |

Log level: `RUST_LOG` (default `nixontabd=info`).

### Routes

| Route | Where | What |
|---|---|---|
| `/` (fallback) | `ServeDir` | the site, `index.html` on directories, Range requests (the guest image is read lazily) |
| every response | `SetResponseHeaderLayer` | `Cross-Origin-Opener-Policy: same-origin`, `Cross-Origin-Embedder-Policy: require-corp` (shared memory: several CPUs); `X-Content-Type-Options: nosniff`, `Referrer-Policy: same-origin` |
| `GET /wisp/?grant=` | wisp.rs | the VM's TCP over a WebSocket; **needs** a valid grant (401), same-site `Origin` (403), 4 per user (429) (network-wisp.md, llm-endpoint.md) |
| `ANY /llm-relay/{host}/{*path}` | relay.rs | below |
| `/api/session`, `/api/secrets…`, `/api/reveal/…`, `/api/unwrap`, `/api/key/{export,import,rotate}` | api.rs | the user and the vault (accounts.md, vault.md) |
| `/api/account/{register,login,logout}` | api.rs | accounts.md |
| `/api/admin/users`, `/api/admin/impersonate` | api.rs | admins only (accounts.md) |
| `GET /api/catalog`, `GET\|PUT /api/modules`, `/api/modules/v2` | api.rs, catalog.rs | modules.md |
| `GET\|PUT /api/profile` | api.rs | personality and user directives (module-protocol.md) |
| `GET\|PUT /api/settings` | api.rs, settings.rs | settings-sync.md |
| `POST /api/llm/grant` | llm.rs | llm-endpoint.md |
| `POST /api/github/{device,poll}` | github.rs | github.md |
| `POST /api/proxy`, `GET /api/proxy/{ticket}/control`, `…/conn/{id}` | proxy.rs | port-proxy.md |
| host `p<port>-<token>.<host>` | `proxy::middleware` (outermost layer) | a guest web server on its own origin; skips the site |

Authentication: `Authorization: Bearer <id>.<secret>` from
`POST /api/session` (or a login). `X-Nixontab-For` (what the page says asks
for a secret, e.g. `guest:/nix/store/…-himalaya`) goes to the access log.

### The state directory

```
<state>/                    0700
  server-key.txt            the server's age identity (made on first start, private)
  by-name/<username>        the user id a username belongs to
  users/<id>/
    user.json               id, recipient, mode, token hashes, username, argon2id hash
    identity.age            the user's age key, encrypted to the server's (mode "server")
    secrets/<name>.age      each secret, encrypted to the user's key
    modules.json            module configuration, version 2 (modules.v1.json: the original)
    profile.json            personality and user directives
    settings.json           settings-sync.md
    access.log              who revealed what, when (never values)
```

JSON documents are private files, objects only, ≤ 256 KiB (`set_document`).
Back it up as a whole: without `server-key.txt`, the keys of users in mode
"server" cannot be decrypted.

### The LLM relay

`/llm-relay/<host>/<path>` forwards to `https://<host>/<path>` (query
kept) for allowlisted hosts only (403 otherwise), so the page's agent can
call an endpoint that does not send CORS headers. Hop-by-hop, `origin`,
`referer`, `cookie`, `sec-*` request headers are dropped; `set-cookie` and
`access-control-*` response headers too; bodies stream both ways; redirects
are not followed. The credential comes from the browser and passes through:
logged are the method and URL only.

### Logging

`tracing` to stderr: start-up (site, relay hosts, catalogue size, private
WISP warning), each relayed call (method, URL), each user event; per user,
`access.log`.

## Dependencies

- Serves every functionality: **Accounts**, **Vault**, **Network (WISP)**,
  **LLM endpoint**, **GitHub**, **Port proxy**, **Modules**, **Settings on the
  server**; built by **Build and deploy** (`nix/server.nix`).

## Known problems

- No TLS (the reverse proxy's job). Anyone who reaches the server can still
  make anonymous users (30 per address per hour) and, with one, a grant: the
  WISP relay is then theirs, within its limits. Until sign-up is gated
  (invitations, an admin's approval), keep the reverse proxy's basic auth
  (getting-started.md).
- An anonymous user's own token never expires (sign-ins do, after 60 days:
  accounts.md).
- The CSP allows `'unsafe-inline'` styles (the workbench and Leptos set
  inline styles), any HTTPS endpoint for `connect-src` (the page's LLM
  providers) and any frame (guest services on their own origins).

### Abuse limits (`limits.rs`)

| What | Limit |
|---|---|
| `/wisp/` | a grant; same-site `Origin`; 4 connections per user; 128 streams each; bounded queues |
| WebSockets of the port proxy | same-site `Origin`; a proxy whose control line never connects goes after 60 s |
| `POST /api/account/login` | 10 tries per 10 min, by address and by username (429); Argon2 off the async runtime, 2 at once |
| `POST /api/session` (new anonymous user) | 30 per address per hour |
| grants | purged on insert; 8 live per user (oldest dropped); keys ≤ 1 KiB |
| secrets | 256 per user, 1 MiB each |
| logins | 32 browsers per user (oldest signed out) |
| `user.json` | read-modify-write under a lock, unique temporary files |
| impersonation tokens | cannot register, export, import or rotate the user's key |
| outbound HTTP | 10 s to connect, 300 s between reads |
| `/llm-relay/` | drops basic-auth `Authorization`, `X-Forwarded-*`, `Forwarded`; answers are sandboxed (CSP `sandbox`, `nosniff`); logs host and path only |
| port proxy | drops basic-auth `Authorization` and `Proxy-Authorization`; strips `Domain=` from `Set-Cookie`; `Referrer-Policy: no-referrer` |

Covered by `cargo test` (limits, policy, relay, proxy) and
`tests/server-hardening.mjs`.
- `--state` defaults to a relative path: started from another directory, it
  makes a new, empty state.
- One process, one disk: no replication; the users' files are the database.
- Without `<site>/modules/` the catalogue is missing and module saves are
  refused (a warning at start, not an error).

## TODO

- Accounts with SSO, per-user image builds, a binary cache, server-side
  sessions and a scheduler (README's big TODOs, index.md).
- Rate limits and quotas (WISP bandwidth, LLM usage: module-architecture.md).

## Tests

### Covered

- `cargo test` in `server/`: the store (`server_key_is_made_once_and_private`,
  `users_and_tokens`, `secrets_are_encrypted_at_rest_and_revealed`,
  `unwrap_gives_the_file_key_of_a_header`, `accounts_register_login_logout`,
  `admins_impersonate_with_a_temporary_logged_token`,
  `modules_are_kept_per_user`, `modes_export_import_rotate`), the egress
  policy (`denies_internal_destinations`), the catalogue
  (`loads_the_built_ins`, `migrates_v1_both_ways`, `checks_configurations`),
  settings (`checks_and_migrates`), proxy host names (`hosts`).
- End to end against the real binary: `tests/modules-api.mjs`,
  `tests/port-proxy.mjs`, and every Chromium test that takes
  `<path/to/nixontabd>` (settings-sync, ui-*, wm-close, vm-features,
  custom-secrets-vm, suspend-resume); `WISP=… bun tests/boot.mjs` for WISP.

### Not covered

- The LLM relay (`relay.rs`) has no test; `--create-user` and `--admin` are
  exercised by hand only; graceful shutdown.
