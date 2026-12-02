# Network (WISP)

**Status:** working
**Code:** `core/relay/src/wisp.rs`, `core/relay/src/policy.rs`, `server/src/main.rs` (`wisp_upgrade`, `--network`), `server/src/api.rs` (`network_allowed`, `admin_network`), `ui/src/vm.ts` (`net`)

## Index
<!-- index -->
- L19: TL;DR
- L26: Technical documentation
- L62: Dependencies
- L66: Known problems
- L80: TODO
- L85: Tests
  - L87: Covered
  - L100: Not covered

<!-- /index -->

## TL;DR

The VM's TCP connections leave the browser over one WebSocket (WISP v1) to
nixontabd, which opens them on the Internet, refusing private, loopback,
link-local and metadata addresses and port 25. One reserved address,
`192.0.2.80:80` (`llm.internal`), is served in-process instead (llm-endpoint.md).

## Technical documentation

- Guest side: unkernel's user-mode TCP/IP stack (DHCP 10.0.2.15, gateway
  .2, DNS .3) with a `wisp` backend (`servers: ws(s)://host/wisp/?grant=…`).
  Under Bun, `direct` (host sockets) instead.
- Frames: `u8 type | u32 stream (LE) | payload`; CONNECT (TCP only), DATA,
  CONTINUE (flow control, 128 packets), CLOSE (reasons).
- Per stream: `run_stream` checks the port and every resolved address
  against the egress policy, connects (10 s timeout), then `pump` relays both
  ways. `llm.internal` streams go to `llm::serve` over a tokio duplex.
- `?grant=` is **required**: the session's grant (`POST /api/llm/grant`,
  authenticated), looked up at upgrade. Without a valid one: 401, no relay.
  It names the user (at most `WISP_PER_USER` = 4 connections each, 429
  past it, `limits.rs`) and opens `llm.internal`.
- `Origin`: a WebSocket from another site's page is refused (403); clients
  without an `Origin` (not a browser) pass (`limits::same_origin`).
- Egress denies, besides private, loopback, link-local, multicast and
  documentation ranges: the IPv6 prefixes that carry an IPv4 address
  (NAT64 `64:ff9b::/96`, 6to4 `2002::/16`, Teredo `2001::/32`,
  IPv4-compatible `::/96`), **the host's own outgoing addresses** (found at
  start, `policy::own_addresses`, logged) and `--wisp-deny <cidr>`.
- Memory is bounded: frames to the page wait in a 256-frame queue (a page
  that does not read slows its remotes down); a stream's data in a queue of
  twice its window: a client past its window (ignoring CONTINUE) has the
  stream closed (THROTTLED).
- `--wisp-allow-private` (dev only) lifts the private-address rule.
- **Network access** (2026-12-02): at each upgrade, `api::network_allowed`
  reads the user now (not from the grant): `--network all`, an admin's
  name (`--admin`), or `User.network` (set by `POST /api/admin/network
  { id, allowed }`, admins only, logged on both sides). Not allowed: the
  session's egress is `no_egress` (`0.0.0.0/0` and `::/0` denied), the
  internal hosts still answer. A change applies from the next WISP
  connection (the machine's next start); open ones keep what they had.
  `/api/session` says `network`.
- Unchanged from the v86 days: unkernel's wisp client speaks the same v1.

## Dependencies

- **LLM endpoint** (the reserved address), **VM runtime** (the net spec).

## Known problems

- No IPv6, no UDP (DNS goes over unkernel's resolver), no inbound connections.
- No byte quota or rate limit on egress (only connections per user and
  streams per connection). A stream idle 30 minutes both ways is closed
  (`IDLE`, CLOSE 0x43): an idle SSH session needs keepalives
  (`ServerAliveInterval`).
- Behind 1:1 NAT the host's public address is not on an interface: give it
  with `--wisp-deny`.
- Grants last 24 h. The page's travels as a cookie (`nixontab-grant`,
  HttpOnly, SameSite=Strict, `Path=/wisp/`, set by `POST /api/llm/grant`),
  never in the URL; `?grant=` remains for clients that are not a browser
  (tests). One cookie per browser: the latest tab's grant (same user).

## TODO

- Per-user egress policy and accounting (bytes, rate).
- Byte quotas per user.

## Tests

### Covered

- `cargo test`: the egress policy denies internal destinations (IPv6
  transition prefixes, `--wisp-deny`); `same_origin`; the per-user cap.
- `tests/server-hardening.mjs`: no grant or a bad one → 401, another site's
  `Origin` → 403, a fifth connection → 429, CONNECT to loopback → CLOSE 0x48.
- `tests/network-grant.mjs` (`--network granted`): a guest is blocked
  (CLOSE 0x48) and `network: false`; an admin goes out; a guest cannot grant
  itself (403); granted by the admin it goes out and the admin's list shows
  it; revoked, blocked again; both changes in its access log.
- `tests/boot.mjs` with `WISP=`: DHCP, HTTPS, Nix substitution through nixontabd.
- `tests/ui-smoke.mjs`: `curl github.com` from the page's VM.

### Not covered

- Flow control under load; many parallel streams (MAX_STREAMS 128).
- Blocked destinations seen from the guest (only the policy unit test).
