# Port proxy (guest web servers)

**Status:** partial (working and tested in Chromium with the VM; no Bureau entry yet)
**Code:** `server/src/proxy.rs`, `ui/src/portproxy.ts`, `ui/src/main.ts` (`openGuestPort`), `ui/src/vault.ts` (`proxyOpen`), `ui/src/wm.css` (`.nx-guest`)

## Index
<!-- index -->
- L19: TL;DR
- L27: Technical documentation
- L63: Dependencies
- L70: Known problems
- L82: TODO
- L91: Tests
  - L93: Covered
  - L108: Not covered

<!-- /index -->

## TL;DR

A web server in the VM (`127.0.0.1:<port>` in the guest) opens in a window
of the Bureau, **on its own origin**: `p<port>-<token>.<the site's host>`.
nixontabd takes the request and hands it, over a WebSocket, to the page that
runs the VM, which connects to the port with unkernel's `kernel.connect()`.
HTTP, SSE and WebSocket work; the guest app never runs on nixontab's origin.

## Technical documentation

```
browser ──HTTP── nixontabd ──WebSocket── the page ──kernel.connect(port)── guest 127.0.0.1:port
```

- `POST /api/proxy {port}` (Bearer): `{ url, ticket }`. The **token** in the
  host name (128 bits) is the capability to reach that port while it is open;
  the **ticket** (192 bits) is the page's and appears in no URL the guest app
  sees. At most 16 open ports per user. Refused when the site is opened by an
  IP address (no subdomain possible): use `localhost` or the domain.
- `GET /api/proxy/{ticket}/control` (WebSocket): the page's control line. For
  each incoming connection nixontabd sends `{"open":"<id>"}`; the proxy is
  removed when this line closes (the tab is gone).
- `GET /api/proxy/{ticket}/conn/{id}` (WebSocket): binary messages both ways,
  piped by the page to `kernel.connect(port)` (kwtty's CONNECT, over vsock).
  Nothing listens: the page closes it with the reason, nixontabd answers 502.
- On a proxy host, nixontabd speaks HTTP/1.1 to the guest with hyper's client
  over that stream, upgrades included (`101` → raw bytes both ways). The
  host header is passed as is.
- Its responses get `Cross-Origin-Embedder-Policy: require-corp` and
  `Cross-Origin-Resource-Policy: cross-origin` (the page is cross-origin
  isolated: a frame must allow it), not the site's COOP.
- An app that refuses frames (IronClaw: `X-Frame-Options: DENY`, CSP
  `frame-ancestors 'none'`) is framable by the user's page only: the proxy
  removes `X-Frame-Options` and sets `frame-ancestors` to the site's origin
  (any other site still cannot frame it).
- The page: `PortProxy.service(port)` (one per port, reused);
  `nixontab.openGuestPort(port, { title?, path? })` (devtools for now) opens
  a window: an address bar (reload, open in a new tab) over an iframe
  (`sandbox` without top navigation; `allow-same-origin` is the guest app's
  own origin).
- Deployment: a wildcard DNS name and certificate for `*.<domain>`
  (decided 2026-12-01). In development, `*.localhost` resolves by itself in
  Chromium and Firefox.

## Dependencies

- Functionalities: **VM runtime** (`kernel.connect`), **Accounts** (the
  Bearer token), **Window manager**.
- Used by: IronClaw's WebUI (agent-ironclaw.md), the sites' preview
  (website.md), any guest web app.

## Known problems

- Only while the tab runs the VM (the page is the relay); server sessions
  will connect directly.
- Whoever has the URL reaches the port while it is open (the token is the
  capability, no login on top): fine for a frame of the user's own page, not
  for sharing.
- Every request goes through the server and back (latency); one WebSocket per
  TCP connection.
- The guest app sees `Host: p<port>-<token>.<host>`; an app that checks its
  host name (Vite's `allowedHosts`, Django's `ALLOWED_HOSTS`) must allow it.

## TODO

- IronClaw's `serve` through it.
- Open it from the Bureau: the IronClaw module, a site's "Preview", a list of
  the guest's listening ports.
- Keep-alive / idle timeout of the control line; close the windows when it
  closes.
- Server sessions: nixontabd connects to the VM itself.

## Tests

### Covered

- `tests/port-proxy.mjs` (`node --experimental-strip-types`, nixontabd from
  `cargo build`): the real server and `portproxy.ts`, with `kernel.connect`
  replaced by TCP to a local server: GET, POST, SSE, 8 parallel requests, an
  upgrade with raw bytes both ways, 502 when nothing listens, 404 for a wrong
  token and after close, 401 without a user, 400 for an IP host, the COEP /
  CORP headers.
- `proxy::tests::hosts` (cargo test): host parsing.

- `tests/vm-features.mjs` (Chromium, the VM, the real nixontabd): a
  `python -m http.server` in the VM reached at `p3000-<token>.localhost`
  through nixontabd and `kernel.connect`, and shown in a window's frame (COEP
  passes).

### Not covered

- A real WebSocket app in the VM (the upgrade is covered without a VM).
