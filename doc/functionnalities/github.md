# GitHub

**Status:** partial (needs an OAuth App client id; untested end to end)
**Code:** `server/src/github.rs`, `ui/src/vault.ts` (`connectGitHub`), `shell/src/desk.rs` (`view_github`: Réglages › Connexions)

## Index
<!-- index -->
- L19: TL;DR
- L25: Technical documentation
- L39: Dependencies
- L43: Known problems
- L48: TODO
- L55: Tests
  - L57: Covered
  - L62: Not covered

<!-- /index -->

## TL;DR

"Connect GitHub" runs OAuth's **device flow**: the user types a code on
github.com; the token lands in the vault as `git/github.com`, where the
guest's git credential helper finds it.

## Technical documentation

- nixontabd needs an OAuth App with the device flow enabled:
  `--github-client-id` / `NIXONTAB_GITHUB_CLIENT_ID` (no secret needed).
- `POST /api/github/device`: `login/device/code` (scope `repo read:user`) →
  `{ flow, userCode, verificationUri, interval, expiresIn }`; the device
  code stays on the server (per user, until it expires).
- `POST /api/github/poll {flow}`: `login/oauth/access_token` → pending,
  `connected` (the token stored with `put_plain`: encrypted to the user's key,
  whoever holds it), or an error.
- Page: `vault.connectGitHub(show)` polls at GitHub's interval (+1 s per
  round, 15 s at most).
- GitHub's endpoints have no CORS: hence the server.

## Dependencies

- **Vault**, **Guest secrets** (git credential helper), **Accounts**.

## Known problems

- Not tested against GitHub with a real client id.
- The token is a user-to-server OAuth token with `repo` scope: broad.

## TODO

- **A GitHub App instead of the OAuth App (decided 2026-12-01)**: access per
  repository chosen by the user, short-lived tokens (refresh), its device
  flow for the user token; register it, then test end to end. The OAuth App
  is no longer registered.

## Tests

### Covered

- Without a client id: a clear 501 message in the page.
- With a bogus client id: GitHub's error comes back ("Not Found").

### Not covered

- A real device flow; token refresh / expiry.
