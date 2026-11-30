# FTP / SSH deploy

**Status:** planned
**Type:** `deploy-target`
**Scope:** user
**Code:** catalogue `sites` (`publish`, `source`, `path`, `ftp/<id>`)

## Index
<!-- index -->
- L22: TL;DR
- L27: Parameters
- L38: Technical documentation
- L44: Dependencies
- L49: Known problems
- L53: TODO
- L57: Tests
  - L59: Covered
  - L63: Not covered

<!-- /index -->

## TL;DR

Somewhere to publish a site's files when it is not a forge's Pages: an FTP(S)
server (`lftp mirror`) or an SSH host (`rsync`).

## Parameters

| Parameter | Kind | Required | Description |
|---|---|---|---|
| `protocol` | value: `ftp` \| `sftp` \| `rsync` | yes | How to publish |
| `host` | value | yes | The server |
| `path` | value | yes | The remote directory |
| `login` | value | for FTP | The user |
| `password` | module<`secret`> (`ftp/<id>`) | for FTP | Read by lftp only |
| `ssh` | module<`ssh-identity`> | for SSH | The user's SSH key |

## Technical documentation

Planned: `lftp` and `rsync` in the guest; `nixontab.secrets."ftp/*" = {
programs = [ lftp ]; }`; a dry run (diff) before publishing, and the user's
yes.

## Dependencies

- Functionalities: **Guest secrets**, **SSH agent**, **Network (WISP)**.
- Modules: `secret`, `ssh-identity`.

## Known problems

- Plain FTP sends the password in clear (prefer FTPS/SFTP).

## TODO

- Everything.

## Tests

### Covered

- None.

### Not covered

- Everything.
