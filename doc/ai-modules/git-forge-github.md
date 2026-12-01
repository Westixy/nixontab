# GitHub

**Status:** partial (device flow implemented; the OAuth App is deferred, so untested end to end)
**Type:** `git-forge`
**Scope:** user
**Code:** `server/src/github.rs`, `ui/src/vault.ts` (`connectGitHub`), `shell/src/desk.rs` (`view_github`: Réglages › Connexions)

## Index
<!-- index -->
- L22: TL;DR
- L28: Parameters
- L35: Technical documentation
- L40: Dependencies
- L45: Known problems
- L49: TODO
- L54: Tests
  - L56: Covered
  - L60: Not covered

<!-- /index -->

## TL;DR

GitHub as a forge: "Connect GitHub" (OAuth device flow) puts a token in the
vault as `git/github.com`, which also serves the `git-provider` for
github.com. Later: repositories, Pages, pull requests for the `website` module.

## Parameters

| Parameter | Kind | Required | Description |
|---|---|---|---|
| `token` | module<`secret`> (`git/github.com`) | yes | Filled by the device flow |
| `account` | value | no | The GitHub user or organisation used by default |

## Technical documentation

See doc/functionnalities/github.md (`/api/github/device`, `/api/github/poll`,
`--github-client-id`).

## Dependencies

- Functionalities: **GitHub**, **Vault**.
- Modules: `secret`; it provides the token of the `git-provider` for github.com.

## Known problems

- Needs an OAuth App client id on the server (deferred).

## TODO

- Move to a GitHub App (decided 2026-12-01): see [github.md](../functionnalities/github.md#todo).
- A forge API layer (repos, Pages, PRs); Gitea/Forgejo siblings.

## Tests

### Covered

- Without a client id: a clear error; with a bogus one: GitHub's error.

### Not covered

- A real device flow.
