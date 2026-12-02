# LLM endpoint

**Status:** working
**Code:** `server/src/llm.rs`, `core/relay/src/wisp.rs` (`llm.internal`), `core/nix/guest.nix` (hosts, env), `ui/src/vault.ts` (`llmGrant`), `ui/src/vm.ts`

## Index
<!-- index -->
- L19: TL;DR
- L26: Technical documentation
- L45: Dependencies
- L50: Known problems
- L56: TODO
- L62: Tests
  - L64: Covered (Bun + nixontabd, ad-hoc)
  - L75: Not covered

<!-- /index -->

## TL;DR

In the VM, `http://llm.internal/anthropic/…` (and `/openai/…`) is an LLM API
whose key **the VM never holds**: the connection goes out over the page's
WISP connection and nixontabd answers it, adding the user's key from the
vault. Programs only see `ANTHROPIC_API_KEY=added-by-nixontab`.

## Technical documentation

- Guest: `/etc/hosts` maps `llm.internal` to `192.0.2.80` (TEST-NET-1, never
  routed); `ANTHROPIC_BASE_URL=http://llm.internal/anthropic`,
  `OPENAI_BASE_URL=http://llm.internal/openai/v1`, dummy keys.
- Grant: before the boot the page asks `POST /api/llm/grant` (bearer) and
  opens WISP on `/wisp/?grant=<id>`. Key held by the server: the grant reads
  `llm/<provider>` from the vault on first use (logged) and keeps it in
  memory. Key held by the user: the page decrypts `llm/*` and sends the
  values with the grant (memory only). Grants expire after 24 h.
- WISP: a CONNECT to `192.0.2.80:80` with a grant is served by
  `llm::serve` over a tokio duplex (hyper HTTP/1.1); without a grant: BLOCKED.
- Proxy: `/<provider>/<path>` → `https://api.anthropic.com/<path>` (header
  `x-api-key`) or `https://api.openai.com/<path>` (`Authorization: Bearer`);
  only `content-type, accept, anthropic-version, anthropic-beta, openai-beta,
  user-agent` are forwarded (the guest's own key is dropped); the response is
  streamed back (SSE works).
- Why not unkernel's `routes`: they only take GET/HEAD without a body.

## Dependencies

- **Network (WISP)**, **Vault** (`llm/anthropic`, `llm/openai`), **Modules**
  (the assistant module's secret).

## Known problems

- The grant id appears in the page's console (unkernel logs the WISP URL).
- No usage limits or accounting per user.
- Plain HTTP inside the VM (the hop to nixontabd is the WISP WebSocket).

## TODO

- Per-user quotas, model allowlist, usage log.
- More providers (OpenAI-compatible endpoints from the module config: an
  `llm-openai` module, sibling of llm-anthropic.md).

## Tests

### Covered (Bun + nixontabd, ad-hoc)

- From the VM, `curl http://llm.internal/anthropic/v1/messages` with a bogus
  `x-api-key`: a real answer from Claude (the server's key was used).
- An unknown provider: a clear 404.
- The key is in no file of the guest (`/etc /home /run /tmp`).
- The access log: `reveal llm/anthropic for the guest's LLM endpoint`.

- Claude Code in the VM (`claude -p`, a tool use writing a file, and the
  interactive prompt in a pty): answers through `llm.internal`, no sign-in.

### Not covered

- OpenAI; streaming responses; a user-held key.
