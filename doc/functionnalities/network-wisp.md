# Network (WISP)

**Status:** working
**Code:** `server/src/wisp.rs`, `server/src/policy.rs`, `server/src/main.rs` (`wisp_upgrade`), `ui/src/vm.ts` (`net`)

## Index
<!-- index -->
- L19: TL;DR
- L26: Technical documentation
- L41: Dependencies
- L45: Known problems
- L50: TODO
- L54: Tests
  - L56: Covered
  - L62: Not covered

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
- `?grant=`: the session's LLM grant (POST /api/llm/grant), looked up at
  upgrade; without one, `llm.internal` is blocked.
- `--wisp-allow-private` (dev only) lifts the private-address rule.
- Unchanged from the v86 days: unkernel's wisp client speaks the same v1.

## Dependencies

- **LLM endpoint** (the reserved address), **VM runtime** (the net spec).

## Known problems

- No IPv6, no UDP (DNS goes over unkernel's resolver), no inbound connections.
- No per-user quota or rate limit on egress.

## TODO

- Per-user egress policy and accounting.

## Tests

### Covered

- `cargo test`: the egress policy denies internal destinations.
- `tests/boot.mjs` with `WISP=`: DHCP, HTTPS, Nix substitution through nixontabd.
- `tests/ui-smoke.mjs`: `curl github.com` from the page's VM.

### Not covered

- Flow control under load; many parallel streams (MAX_STREAMS 128).
- Blocked destinations seen from the guest (only the policy unit test).
