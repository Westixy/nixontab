# Git over HTTPS / SSH

**Status:** working (HTTPS tokens via the credential helper; SSH via the agent)
**Type:** `git-provider`
**Scope:** user
**Code:** `nix/secrets.nix` (`git-credential-nixontab`, `"git/*"`)

## Index
<!-- index -->
- L22: TL;DR
- L28: Parameters
- L36: Technical documentation
- L45: Dependencies
- L50: Known problems
- L54: TODO
- L58: Tests
  - L60: Covered
  - L65: Not covered

<!-- /index -->

## TL;DR

How the machine reaches git repositories: over HTTPS with a token from the
vault (`git/<host>`, through git's credential helper), or over SSH with the
user's `ssh-identity`. Any host, any forge.

## Parameters

| Parameter | Kind | Required | Description |
|---|---|---|---|
| `host` | value | yes | `github.com`, `gitea.example.ch`… |
| `token` | module<`secret`> (`git/<host>`) | for HTTPS | A token, or `username=…\npassword=…` |
| `ssh` | module<`ssh-identity`> | for SSH | The user's SSH key |

## Technical documentation

- `credential.helper = nixontab`: `git-credential-nixontab get` asks
  `nixontab-secret get git/<host>`; a bare token becomes
  `username=x-access-token`.
- `nixontab.secrets."git/*" = { programs = [ git ]; }`: only git's binaries
  get these secrets.
- A `git-forge` (GitHub's device flow) can fill the token.

## Dependencies

- Functionalities: **Guest secrets**, **SSH agent**.
- Modules: `secret`, `ssh-identity`.

## Known problems

- Hosts are not configured per module yet (any `git/<host>` secret works).

## TODO

- One instance per host in the catalogue.

## Tests

### Covered

- Chromium: `git credential fill` for a host returns the stored token; bash
  is refused.

### Not covered

- A clone/push against a real host.
