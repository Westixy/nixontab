# Security audit: server side and infrastructure (nixontabd / Mowgli)

**Date:** 2026-12-01 · **Commit:** `8aaf7ac` (main) · **Scope:** `server/src/*.rs`,
`server/Cargo.{toml,lock}`, `nix/server.nix`, `nix/site.nix`, the repository's
history and ignore rules, and the deployment *as documented* (baloo.wagu.lu
behind Caddy `basic_auth`; nothing deployed was contacted). The browser UI and
the guest are covered by a separate audit.

Method: every route and every handler was read; each finding below was checked
against the code (file:line refer to commit `8aaf7ac`). Confidence is given
per finding. No source code was changed. `cargo audit` is not installed on
this machine (nor `cargo`), so dependency advisories were **not** checked
automatically (see F-24).

## Summary of findings

| ID | Severity | Title | Confidence |
|----|----------|-------|------------|
| F-01 | **High** | `/wisp/` is an unauthenticated open TCP proxy; Caddy basic auth is the only gate | High |
| F-02 | **High** | No `Origin` check on any WebSocket: cross-site WebSocket hijacking of `/wisp/` with the visitor's cached basic-auth credentials | Medium |
| F-03 | **High** | WISP egress policy does not deny the server's own public addresses (firewall bypass to services bound on `0.0.0.0`) and several IPv6 transition prefixes | High (code) / Medium (impact) |
| F-04 | Medium | Guest web servers are served on sibling subdomains of `wagu.lu`: same-site with `compta.wagu.lu` (Dolibarr), cookie tossing, SameSite bypass | High |
| F-05 | Medium | Memory exhaustion: unbounded channels in the WISP relay (client ignores flow control / does not read) | High |
| F-06 | Medium | Memory exhaustion: LLM grants are never purged on insert and hold client-supplied keys of up to ~2 MB each for 24 h | High |
| F-07 | Medium | Argon2 and all file I/O run on the async runtime; unthrottled parallel logins can starve or OOM the server | High |
| F-08 | Medium | Disk / inode exhaustion: unlimited anonymous users, unlimited secrets per user, no quotas | High |
| F-09 | Medium | Bearer tokens never expire and the first (anonymous) token can never be revoked; no password change | High |
| F-10 | Medium | `/llm-relay/` forwards the browser's `Authorization` (Caddy basic-auth credentials) and `X-Forwarded-*` to third-party hosts | Medium |
| F-11 | Medium | `/llm-relay/` serves upstream responses (any Content-Type) on the site's origin: XSS if an allowlisted host returns attacker-influenced HTML | Medium |
| F-12 | Medium | Proxied guest requests receive the visitor's `Authorization` / `Cookie` headers | Medium (deployment-dependent) |
| F-13 | Medium | nixontabd runs as `debian`, a user with passwordless sudo, on a host shared with Dolibarr and another app; no systemd hardening | Medium (from deployment notes) |
| F-14 | Low | Lost updates / corruption of `user.json` under concurrent requests (fixed `.tmp` name, read-modify-write without lock) | High |
| F-15 | Low | No rate limit on login; username enumeration by timing and by the register error | High |
| F-16 | Low | LLM grant is a 24 h bearer not bound to the user's token or connection; travels in a URL query string | High |
| F-17 | Low | Port proxies whose control line never connects are never removed (unbounded map growth) | High |
| F-18 | Low | Log injection in the per-user `access.log` through `POST /api/unwrap {what}` | High |
| F-19 | Low | `/llm-relay/` logs the full URL including the query string (API keys passed as `?key=` would be logged) | High |
| F-20 | Low | No timeouts on outbound HTTP clients (relay, LLM, GitHub) and no idle timeout on WISP streams | High |
| F-21 | Low | Impersonation tokens can perform destructive / key-exfiltrating actions (export, rotate, register) | High |
| F-22 | Low | GitHub OAuth scope `repo` is very broad; device-flow map grows until polled | High |
| F-23 | Info | Server key stored in clear next to the data it protects; backups of `state/` = all server-mode secrets | High |
| F-24 | Info | `cargo audit` could not be run; duplicate crate versions | n/a |
| F-25 | Info | Missing hardening headers (CSP, `X-Content-Type-Options`, `Referrer-Policy`) on the site | High |
| F-26 | Info | Non-constant-time token hash comparison | High |
| F-27 | Info | Admin role is by username: adding `--admin <name>` for an already-registered web user promotes that user | High |

No Critical finding. No path traversal in the state store, no secret committed
to git, and `nixontab-state/` is correctly ignored (see "Positive
observations").

## Route inventory

Auth legend: **Bearer** = `Authorization: Bearer <id>.<secret>` checked by
`Store::auth` (accepts normal *and* impersonation tokens); **none** = no
application-level check (only Caddy basic auth in the deployment).

| Method | Path | Handler (file:line) | AuthN | AuthZ / notes |
|--------|------|---------------------|-------|---------------|
| POST | `/api/session` | api.rs:279 | none (Bearer optional) | Without a valid token **creates a new user** (no limit, F-08) |
| GET | `/api/secrets` | api.rs:292 | Bearer | own user only |
| GET/PUT/DELETE | `/api/secrets/{*name}` | api.rs:300-324 | Bearer | own user; name validated (`secrets.rs:153`); body ≤ 2 MB (axum default) |
| GET | `/api/reveal/{*name}` | api.rs:326 | Bearer | server mode only; logged with caller-supplied `x-nixontab-for` (control chars filtered) |
| POST | `/api/unwrap` | api.rs:355 | Bearer | server mode; decrypts any age header for the user (decryption oracle by design); `what` unfiltered (F-18) |
| POST | `/api/key/export` | api.rs:371 | Bearer | also allowed with impersonation tokens (F-21) |
| POST | `/api/key/import` | api.rs:379 | Bearer | checks key matches recipient |
| POST | `/api/key/rotate` | api.rs:392 | Bearer | |
| POST | `/api/llm/grant` | llm.rs:94 | Bearer | creates a 24 h grant (F-06, F-16) |
| POST | `/api/account/register` | api.rs:143 | Bearer | admin names reserved (case-insensitive) |
| POST | `/api/account/login` | api.rs:155 | none | 300 ms sleep only (F-07, F-15) |
| POST | `/api/account/logout` | api.rs:164 | Bearer | removes only *login* tokens (F-09) |
| GET | `/api/catalog` | api.rs:172 | none | public module manifests |
| GET/PUT | `/api/modules`, `/api/modules/v2` | api.rs:200-277 | Bearer | validated against catalogue; ≤ 256 KiB |
| GET/PUT | `/api/profile` | api.rs:236-250 | Bearer | any JSON object ≤ 256 KiB |
| GET/PUT | `/api/settings` | api.rs:216-234 | Bearer | strict schema (settings.rs) |
| GET | `/api/admin/users` | api.rs:116 | Bearer | admin, not while impersonating |
| POST | `/api/admin/impersonate` | api.rs:129 | Bearer | admin, not while impersonating; 1 h token; logged |
| POST | `/api/github/device` | github.rs:55 | Bearer | calls github.com (F-22) |
| POST | `/api/github/poll` | github.rs:89 | Bearer | flow bound to user id |
| POST | `/api/proxy` | proxy.rs:93 | Bearer | ≤ 16 per user (trivially bypassed with new anonymous users) |
| GET (WS) | `/api/proxy/{ticket}/control` | proxy.rs:131 | ticket (192 bit) | no Origin check |
| GET (WS) | `/api/proxy/{ticket}/conn/{id}` | proxy.rs:157 | ticket + id (96 bit) | no Origin check |
| GET (WS) | `/wisp/` (`?grant=`) | main.rs:163 | **none** | open TCP egress (F-01, F-02, F-03); grant = LLM key access |
| ANY | `/llm-relay/{host}/{*path}` | relay.rs:50 | **none** | host allowlist (`--relay-host`; empty in the documented deployment ⇒ always 403) (F-10, F-11, F-19) |
| ANY | `p<port>-<token>.<host>/*` (Host-based, outermost middleware) | proxy.rs:224 | capability token (128 bit) in host name | forwarded to the user's guest port (F-04, F-12) |
| GET | everything else | main.rs:132 (`ServeDir`) | none | static site; Range supported; COOP/COEP set |

Global layers (main.rs:133-143): `Cross-Origin-Opener-Policy: same-origin` and
`Cross-Origin-Embedder-Policy: require-corp` on every non-proxy response. No
CORS layer (cross-origin JS cannot read API responses), no rate limiting, no
request tracing layer, axum's default 2 MB body limit for `Json`/`Bytes`/`String`
extractors (not for the streamed relay body).

## Detailed findings

### F-01 — High — `/wisp/` is an unauthenticated open TCP proxy

- **Where:** `server/src/main.rs:125` (route), `main.rs:163-171` (`wisp_upgrade`: no token check), `server/src/wisp.rs:67-124`.
- **Description:** Any client that can reach `/wisp/` may open up to 128 TCP
  connections per WebSocket (and unlimited WebSockets) to any public IP on any
  port except 25. There is no user authentication, no per-user/IP quota, no
  accounting (acknowledged in `doc/functionnalities/network-wisp.md`). In the
  deployment the only gate is Caddy basic auth with **one shared credential**.
- **Exploit:** anyone who obtains the basic-auth password (shared, so it will
  leak; see also F-02 and F-10) uses the VPS as an anonymising proxy: port
  scans, brute force on SSH/SMTP submission (465/587 are open), abuse that is
  attributed to the VPS's IP (provider abuse reports, blocklisting of the IP
  shared with `quizcan.app` and `compta.wagu.lu`).
- **Fix:** require a valid user token for `/wisp/` (e.g. a short-lived,
  single-use WISP ticket from `POST /api/wisp/ticket`, since browsers cannot set
  headers on WebSockets), add per-user and per-IP limits on concurrent streams
  and bytes, log per-user egress, and consider a port allowlist (80, 443, 22,
  9418, 993/995/465/587 if mail is a feature) rather than a single blocked port.

### F-02 — High — Cross-site WebSocket hijacking (no `Origin` check)

- **Where:** `main.rs:163-171`, `proxy.rs:131-167` (no handler inspects `Origin`; grep confirms no Origin logic in `server/src`).
- **Description:** WebSocket handshakes are not subject to CORS. Browsers
  attach cached HTTP Basic credentials for the target origin to WebSocket
  handshakes, including cross-site ones. Since `/wisp/` needs nothing but the
  basic-auth credentials, **any web page** visited by someone who has logged in
  to baloo.wagu.lu in the same browser session can open
  `new WebSocket("wss://baloo.wagu.lu/wisp/")` and use the relay (F-01) with the
  victim's credentials. The same holds for guest apps on `p…baloo.wagu.lu`
  (same-site).
- **Exploit:** malicious page / ad / guest app → silent open proxy from the
  victim's browser, through the server; basic auth no longer limits who uses
  the relay.
- **Confidence:** medium — depends on the browser's credential-cache behaviour
  for cross-site WebSocket handshakes (Chromium and Firefox send cached HTTP
  auth for WebSockets; third-party-cookie partitioning does not apply to HTTP
  auth caches uniformly). Not tested against the deployment by design.
- **Fix:** reject upgrades whose `Origin` is not the site's own origin (exact
  match on scheme+host+port) on `/wisp/` and `/api/proxy/*`; combined with F-01's
  ticket this closes it.

### F-03 — High — Egress policy gaps: server's own public IP and IPv6 transition ranges

- **Where:** `server/src/policy.rs:17-35, 42-54`; `wisp.rs:155-168`.
- **Description:** The deny list covers RFC 1918, loopback, link-local, CGNAT,
  multicast, ULA. It does **not** cover:
  - the host's **own public IPv4/IPv6 addresses**. A connection from the host to
    its own public address is routed over `lo`; typical firewalls (ufw,
    nftables `iif lo accept`) accept it, so every service bound to `0.0.0.0` /
    `::` that is firewalled from the Internet (databases, admin panels, Docker
    published ports, Prometheus exporters, the Dolibarr DB if it listens on all
    interfaces…) becomes reachable from any VM;
  - `64:ff9b::/96` and `64:ff9b:1::/48` (NAT64), `2002::/16` (6to4),
    `2001::/32` (Teredo): these embed IPv4 addresses, e.g. `64:ff9b::a00:1` =
    10.0.0.1 if the network provides NAT64;
  - `192.0.2.0/24`, `198.51.100.0/24`, `203.0.113.0/24`, `100::/64`,
    `2001:db8::/32` (unroutable; harmless but cheap to add).
  Good: resolution happens once and the *resolved* addresses are connected to
  (`wisp.rs:155-168`), so DNS rebinding between check and connect is not possible.
- **Exploit:** in the VM, `nc <vps-public-ip> 3306` (or any locally-firewalled
  port) → reaches the service as if from localhost-ish network position.
- **Fix:** at start-up, enumerate the host's interface addresses (and accept a
  `--wisp-deny` list for the public IP behind NAT) and deny them; add the
  prefixes above; better, run the relay in a network namespace / container
  whose only route is the Internet (nftables drop to the host and RFC1918),
  which also covers future gaps.

### F-04 — Medium — Guest content on sibling subdomains of `wagu.lu`

- **Where:** `proxy.rs:83-85` (`proxy_host`), `proxy.rs:224-257` (response headers passed through, incl. `Set-Cookie`); deployment: `*.baloo.wagu.lu` next to `compta.wagu.lu` (Dolibarr).
- **Description:** Arbitrary guest web content (a site preview, a downloaded
  app, anything running in a VM — possibly attacker content the user is
  previewing) is served on `p<port>-<token>.baloo.wagu.lu`. That origin is
  **same-site** with `baloo.wagu.lu` and `compta.wagu.lu`:
  - it can set cookies with `Domain=wagu.lu` (directly via `Set-Cookie` passed
    through by the proxy, or `document.cookie`): cookie tossing / session
    fixation / login-CSRF against Dolibarr;
  - requests it makes to `compta.wagu.lu` are same-site, so `SameSite=Lax/Strict`
    no longer protects Dolibarr against CSRF.
  The main Mowgli origin uses bearer tokens (not cookies), so it is less exposed.
- **Fix:** serve guest ports from a **separate registrable domain** (e.g.
  `mowgli-guest.example`, ideally listed in the Public Suffix List, like
  `googleusercontent.com`); at minimum strip `Set-Cookie` headers carrying a
  `Domain` attribute from proxied responses and do not co-host the accounting
  app under the same registrable domain.

### F-05 — Medium — WISP relay memory exhaustion (unbounded channels)

- **Where:** `wisp.rs:69` (`out_tx` unbounded), `wisp.rs:103` (per-stream `data_tx` unbounded), `wisp.rs:189-243` (`pump`).
- **Description:** Flow control is advisory: the server never refuses DATA
  beyond the advertised buffer, and queues it in an unbounded channel while
  `write_all` waits on a slow remote. Conversely, the remote→client direction
  pushes every read into the unbounded `out` channel regardless of whether the
  WebSocket peer reads. With axum's default 64 MB message size there is no
  effective bound.
- **Exploit:** (a) open streams to a tar-pit server that never reads and send
  DATA frames as fast as possible; (b) open 128 streams downloading large files
  and stop reading the WebSocket. Server RSS grows until OOM, killing every
  user's session.
- **Fix:** bounded `mpsc::channel`s; close a stream (reason THROTTLED/INVALID)
  that exceeds its advertised credit; for the downstream path, `await` on a
  bounded sender (back-pressure into `rd.read`). Set `max_message_size` /
  `max_frame_size` on the `WebSocketUpgrade` to something like 64 KiB + header.

### F-06 — Medium — LLM grants: unbounded, long-lived memory

- **Where:** `llm.rs:34` (`GRANT_TTL` 24 h), `llm.rs:80-85` (expiry only on `get`), `llm.rs:94-106` (insert, keys from body without size limit beyond 2 MB).
- **Description:** Every `POST /api/llm/grant` inserts a grant containing a
  `User` clone and the client's `keys` map (values unbounded; provider names
  filtered). Expired grants are only removed when some `/wisp/?grant=` lookup
  happens; they are never removed on logout, key export or rotation.
- **Exploit:** an anonymous user (one `POST /api/session`) loops
  `POST /api/llm/grant {"keys":{"anthropic":"<1.9 MB>"}}` → ~2 MB retained per
  request for 24 h → OOM in minutes.
- **Fix:** cap key length (e.g. 512 bytes), cap grants per user (replace the
  previous one per page session), purge expired grants on insert, shorten the
  TTL and revoke on logout / mode change.

### F-07 — Medium — Blocking work on the async runtime; login unthrottled

- **Where:** `api.rs:155-162` → `secrets.rs:340-357` (argon2 verify), `secrets.rs:309-337` (argon2 hash); all `Store` methods use blocking `std::fs` inside async handlers.
- **Description:** Argon2id with default parameters (19 MiB, t=2) runs directly
  on a Tokio worker. Concurrency is unbounded; the 300 ms sleep does not limit
  parallelism. N parallel logins for any existing username (usernames are
  enumerable, F-15; the admin's name is known) use N×19 MiB and block workers,
  stalling WISP, proxies and the API for everyone.
- **Fix:** run argon2 in `tokio::task::spawn_blocking` behind a semaphore
  (e.g. 4 concurrent), add per-IP and per-username rate limiting (also in
  Caddy: `rate_limit`), and move filesystem work to `spawn_blocking` or
  `tokio::fs`.

### F-08 — Medium — Disk/inode exhaustion, no quotas

- **Where:** `api.rs:279-290` + `secrets.rs:225-246` (a user per tokenless `POST /api/session`), `secrets.rs:478-495` (unlimited secrets, ≤ 2 MB each), `secrets.rs:416-427` (3 documents ≤ 256 KiB).
- **Description:** No limit on users, on secrets per user, or on total bytes.
  The admin listing (`secrets.rs:271-283`) walks every user, so it also degrades.
- **Exploit:** a script creates users in a loop and/or uploads thousands of
  2 MB secrets → fills the disk shared with the other apps on the VPS.
- **Fix:** per-user quota (count and bytes), per-IP rate limit on
  `/api/session`, garbage collection of anonymous users never seen again,
  put the state on its own filesystem/quota.

### F-09 — Medium — Tokens never expire; anonymous token irrevocable

- **Where:** `secrets.rs:53, 62` (`token_hash`, `tokens`), `secrets.rs:254-266` (no expiry check), `secrets.rs:360-367` (logout only removes login tokens).
- **Description:** A token stolen once (it lives in `localStorage`, readable by
  any XSS on the origin, see F-11) grants permanent access to the account and,
  in server mode, to every secret (`/api/reveal`, `/api/unwrap`). The first
  browser's token can never be revoked; there is no password change and no
  "sign out everywhere". `tokens` grows without bound with each login.
- **Fix:** store tokens with creation/last-use dates and an expiry (sliding);
  a sessions list with revoke; make the anonymous token revocable after
  registration; password change that revokes all other tokens; cap the list.

### F-10 — Medium — `/llm-relay/` leaks basic-auth credentials and client IP upstream

- **Where:** `relay.rs:34-41` (`authorization`, `x-forwarded-*`, `via`, `x-real-ip` are forwarded), `relay.rs:63-68`.
- **Description:** For a same-origin `fetch` without an explicit
  `Authorization` header (e.g. Anthropic, which uses `x-api-key`), the browser
  attaches the cached Caddy **basic-auth** credentials; Caddy passes the header
  to the upstream, and the relay forwards it to the third-party host. Headers
  added by Caddy (`X-Forwarded-For`, `X-Forwarded-Host`, `Via`) also go out,
  revealing the user's IP and the deployment's hostname.
- **Exploit:** the shared basic-auth password ends up in the logs of an LLM
  provider (or of any allowlisted host).
- **Fix:** forward an **allowlist** of request headers (as `llm.rs:49` already
  does), never `authorization` unless the page set it explicitly for the
  relay (e.g. via a dedicated `x-relay-authorization` header renamed by the
  relay); have Caddy strip `Authorization: Basic` before proxying
  (`request_header -Authorization` after `basic_auth`). Note: the documented
  deployment has no `--relay-host`, so the relay currently answers 403.

### F-11 — Medium — `/llm-relay/` serves third-party content on the site's origin

- **Where:** `relay.rs:43-48, 76-83` (upstream `Content-Type` and body passed through), route is unauthenticated (main.rs:126) and reachable by top-level navigation.
- **Description:** `https://<site>/llm-relay/<allowed-host>/<any path>` renders
  whatever the upstream returns, with its Content-Type, **on the Mowgli
  origin**, where the user's bearer token and vault keys live in
  `localStorage`/OPFS. If an allowlisted host ever returns HTML influenced by
  the attacker (error pages reflecting the path, user-hosted pages, open
  redirects are blocked but HTML is not), that is stored/reflected XSS on the
  main origin → token theft (permanent, F-09) and secrets.
- **Fix:** on relay responses, set `Content-Security-Policy: sandbox; default-src 'none'`,
  `X-Content-Type-Options: nosniff`, and refuse/neutralise `text/html`
  (only JSON, SSE and octet-stream are needed); require a bearer token on the
  relay so it cannot be navigated to.

### F-12 — Medium — Proxied guest requests carry the visitor's credentials

- **Where:** `proxy.rs:267-291` (`forward`: the request is sent as is, all headers).
- **Description:** Requests to `p<port>-<token>.<host>` are passed to the guest
  with every header, including `Authorization` (Caddy basic auth, if the
  wildcard vhost uses it — Caddy does not strip it) and any `Cookie` scoped to
  the parent domain (e.g. `Domain=wagu.lu` cookies). The guest app is arbitrary
  code controlled by the user or by whatever runs in their VM.
- **Exploit:** a user (or malware in their VM) shares a proxy URL; every
  visitor's basic-auth password is captured by the guest server.
- **Fix:** strip `Authorization`, `Proxy-Authorization`, `Cookie` (or at least
  cookies not set by the guest origin), `X-Forwarded-*` from proxied requests;
  have Caddy strip the basic-auth header on the wildcard vhost.
- **Confidence:** medium — the Caddy wildcard configuration is not in the
  repository.

### F-13 — Medium — Process privileges and isolation in the deployment

- **Where:** deployment notes (service `User=debian`, `debian` has passwordless sudo; same host as Dolibarr and the quiz app); `nix/server.nix` ships no NixOS/systemd module.
- **Description:** nixontabd is a network-facing proxy handling untrusted
  input; any RCE (or a future bug in a dependency) yields root on a host that
  also stores accounting data. The state directory (and the server's age key)
  is in the home of a sudo-capable user.
- **Fix:** a dedicated system user without sudo (`DynamicUser=` + `StateDirectory=`),
  systemd hardening (`ProtectSystem=strict`, `ProtectHome=yes`, `NoNewPrivileges`,
  `PrivateTmp`, `RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX`,
  `MemoryMax=`, `TasksMax=`, `IPAddressDeny=` for internal ranges — which also
  backs up F-03), ideally a separate VM/host from Dolibarr.

### F-14 — Low — Races on `user.json` (lost updates, possible corruption)

- **Where:** `secrets.rs:141-150` (`write_private` uses a fixed `<file>.tmp` name), `secrets.rs:208-211`, read-modify-write in `login`, `logout`, `impersonate`, `register`, `export_key`, `rotate_to`.
- **Description:** Two concurrent writers of the same file share the same temp
  file: writer B truncates while writer A is writing, and A's `rename` can
  publish a mixed/partial JSON. `load_user` then fails and **the account
  becomes unusable** (all tokens rejected). Concurrent logins also lose each
  other's token. Two concurrent `register` calls on one anonymous user both
  reserve a `by-name/` entry (one becomes orphaned and unusable).
- **Fix:** a per-user mutex in `Store` (or `flock`), unique temp names
  (`tempfile::NamedTempFile::persist`), and re-check `username.is_none()` under
  the lock.

### F-15 — Low — Login: no rate limit; username enumeration

- **Where:** `api.rs:155-162`; `secrets.rs:343-350` (nonexistent user returns before argon2, ~20-50 ms faster); `secrets.rs:329` ("This username is taken.").
- **Description:** Password guessing is limited only by the 300 ms sleep per
  request (parallelisable). Usernames are enumerable via timing and via
  register. Minimum 10 characters, no breached-password check.
- **Fix:** per-IP and per-account rate limit / backoff; verify against a dummy
  hash when the user does not exist; consider passkeys/SSO (already in TODO).

### F-16 — Low — LLM grant is a detached, long-lived bearer in a URL

- **Where:** `llm.rs:94-106`, `main.rs:168`, `ui/src/vm.ts:314` (grant in the WebSocket URL query).
- **Description:** Whoever learns the grant id (Caddy access logs record query
  strings; the page's console logs it, as documented) can spend the user's LLM
  key for 24 h from anywhere, with no user token, and it survives logout and
  key mode changes. Impersonation tokens can also create grants.
- **Fix:** bind the grant to the WISP connection (single-use: consume on
  upgrade), shorten TTL, revoke on logout; avoid logging query strings in Caddy.

### F-17 — Low — Proxy entries leak when the control line never connects

- **Where:** `proxy.rs:93-128` (insert), `proxy.rs:131-154` (removal only when a control WebSocket closes).
- **Description:** `POST /api/proxy` without ever opening `/control` leaves the
  entry forever. The 16-per-user cap does not bound the total, since users are
  free (F-08).
- **Fix:** expire proxies whose control line is not connected within ~30 s;
  global cap.

### F-18 — Low — Log injection via `/api/unwrap`

- **Where:** `api.rs:364` (`req.what.chars().take(100)` — control characters kept), written by `secrets.rs:213-222`.
- **Description:** `what` may contain `\n`, so a caller can forge lines in the
  user's `access.log` (e.g. hide a reveal among fake entries). `by()`
  (`api.rs:95-101`) filters control characters; `what` does not.
- **Fix:** apply the same `!c.is_control()` filter.

### F-19 — Low — Relay logs full URLs including query strings

- **Where:** `relay.rs:59-61`; also echoed in the error body `relay.rs:73`.
- **Description:** Providers that take the key in the query (Google's
  Generative Language API `?key=…`) would have their keys written to the
  journal, contradicting the module comment "neither stored nor logged".
- **Fix:** log host and path only.

### F-20 — Low — No outbound/idle timeouts

- **Where:** `main.rs:120` and `relay.rs:25-28` (`reqwest::Client` without `timeout`/`connect_timeout`), `wisp.rs:189-243` (no idle timeout), `llm.rs:135` (guest request body collected without limit).
- **Fix:** connect and read timeouts; idle timeout for WISP streams and proxy
  connections; a body limit on `llm.internal` requests.

### F-21 — Low — Impersonation can exfiltrate or change keys

- **Where:** `api.rs:88-92` (`user()` accepts impersonation tokens for every route), e.g. `export_key` api.rs:371.
- **Description:** An admin acting as a user can export the user's private key
  (and flip them to user mode), rotate to an admin-held key, register a name
  for them, or create LLM grants. Admins of a server-mode deployment can read
  secrets anyway (documented), but these actions are destructive and the user
  cannot see the access log (no API).
- **Fix:** forbid key export/import/rotate, register and grant creation for
  impersonation tokens; expose the access log to the user.

### F-22 — Low — GitHub: broad scope, unbounded flow map

- **Where:** `github.rs:24` (`repo read:user`), `github.rs:70` (insert; purge only in `poll`).
- **Description:** `repo` gives read/write to all of the user's repositories
  (documented; GitHub App planned). Each `device` call also consumes the OAuth
  App's GitHub rate limit, so one user can exhaust it for all.
- **Fix:** GitHub App with per-repo access (planned); purge on insert and
  rate-limit `device` per user.

### F-23 — Info — Server key in clear next to the data

- **Where:** `secrets.rs:177-202` (`<state>/server-key.txt`, 0600).
- **Description:** Anyone with a copy of the state directory (backup, rsync,
  snapshot of the VPS disk) decrypts every server-mode user's identity, hence
  all their secrets. Documented as a known limitation.
- **Fix:** keep the key outside the state dir (systemd `LoadCredential=`,
  a TPM/KMS-wrapped key), exclude it from backups or back it up separately;
  plan rotation.

### F-24 — Info — Dependencies

- `cargo audit` is not available here (and `cargo` is not on `PATH`); nothing
  was installed. Run `cargo audit` in CI (e.g. `nix run nixpkgs#cargo-audit`).
- Lock file versions are recent (axum 0.8.9, hyper 1.13.0, tokio 1.54.1,
  rustls 0.23.46, tungstenite 0.29.0, age 0.12.1, argon2 0.6.0). Duplicates:
  `rand` 0.8/0.9/0.10, `tower-http` 0.6/0.7, both `ring` and `aws-lc-rs`
  (larger attack surface/binary, not a vulnerability).

### F-25 — Info — Hardening headers

- The site sets COOP/COEP (needed for SharedArrayBuffer) but no CSP,
  `X-Content-Type-Options: nosniff`, `Referrer-Policy`, or HSTS (HSTS may be
  set by Caddy). Since the bearer token and vault material live in
  `localStorage`, a strict CSP (`script-src 'self' 'wasm-unsafe-eval'`) is the
  most valuable defence-in-depth here.

### F-26 — Info — Non-constant-time comparison

- `secrets.rs:261,264` compares SHA-256 hex strings with `==`/`contains`.
  Not practically exploitable (the attacker does not control the hash), but
  `subtle::ConstantTimeEq` is cheap.

### F-27 — Info — Admin by username

- `api.rs:108-114`, `main.rs:55-59`: admin status is "username ∈ `--admin`".
  Reservation only prevents *future* registration; if an operator adds an
  admin name that a web user already registered, that user becomes admin.
  Also the membership check is case-sensitive while the reservation is not
  (`--admin Westixy` would reserve the name but never grant admin).
- **Fix:** store an `admin` flag in `user.json` set by `--create-user --admin`,
  or refuse to start if an `--admin` name maps to a web-registered user.

## Positive observations

- **Path traversal:** secret names (`secrets.rs:153-161`: lowercase, no empty
  or dot-leading segment, ≤ 128), user ids (`valid_id`, 32 hex, checked before
  any `load_user` from a token or the impersonation API), and usernames
  (`valid_username`, no `/`, no leading `.`) are validated before touching the
  filesystem; axum's percent-decoding is applied before validation. No
  traversal found.
- **File permissions:** state root forced to 0700 at start (`secrets.rs:181`);
  every file written 0600 (`write_private`, `access.log`); atomic writes via
  rename. Sub-directories are 0755 but unreachable through the 0700 root.
  Local `nixontab-state/` confirmed 0700 / `server-key.txt` 0600.
- **Secrets at rest:** values are age-encrypted before writing
  (`put_plain`), user identities are wrapped to the server key, user-held mode
  keeps only the recipient. Values are never logged (only names and callers).
- **Tokens:** 256-bit random secrets, only SHA-256 stored; passwords with
  Argon2id (default OWASP parameters), PHC strings.
- **Admin:** reserved names cannot be registered from the web
  (case-insensitive), admin checks refuse impersonation tokens (no privilege
  chaining), impersonation tokens expire after 1 h and are logged on both sides.
- **WISP SSRF basics:** every resolved address is checked and the connection
  is made to the checked addresses (no DNS-rebinding TOCTOU); IPv4-mapped IPv6
  is normalised; cloud metadata and RFC 1918 are denied; port 25 blocked;
  `llm.internal` never opens a socket and only port 80 is served.
- **LLM endpoint:** fixed upstreams (host cannot be influenced by the guest's
  path), request headers allowlisted (guest cannot inject `Authorization`),
  response headers allowlisted; keys stay server-side in server mode.
- **Relay:** host allowlist (exact match), redirects disabled, cookies and
  `Set-Cookie` / CORS headers stripped; disabled when no host is configured.
- **Port proxy:** separate origin per port, 128-bit capability token and a
  192-bit page ticket never shown to the guest; `frame-ancestors` restricted to
  the site; COEP/CORP set for embedding.
- **API surface:** bearer-header auth (no cookies) and no CORS layer, so
  classic CSRF and cross-origin reads of the API are not possible; JSON
  extractors require `Content-Type: application/json`; request bodies capped
  at 2 MB by axum's default; settings and module configurations are
  schema-checked and size-capped.
- **Repository hygiene:** `.gitignore` covers `nixontab-state/` and `.secret*`
  (verified with `git check-ignore`); no tracked file under either; a history
  scan of all 39 commits (`git log --all -p`) for age secret keys, `sk-ant-`,
  `ghp_`/`github_pat_`, AWS keys and PEM private keys found only placeholders
  and an obviously invalid test key (`sk-ant-invalid-test-key`).

## Suggested order of work

1. F-01 + F-02 (ticketed, Origin-checked `/wisp/`), F-03 (deny own IPs; netns or
   systemd `IPAddressDeny=`), F-13 (dedicated unprivileged user).
2. F-05, F-06, F-07, F-08 (resource limits) and a Caddy `rate_limit`.
3. F-04 (separate domain for guest ports) before guest previews are used with
   real content; F-12 header stripping.
4. F-09 token lifecycle; F-14 per-user locking.
5. F-10/F-11/F-19 before enabling any `--relay-host`.
