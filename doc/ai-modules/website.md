# Website

**Status:** planned (configuration saved; no space yet)
**Type:** `website`
**Scope:** user
**Code:** `ui/public/modules/mowgli/website/module.json` (legacy id `sites`), the Bureau's Sites space (`view_space` in `shell/src/desk.rs`: a placeholder)

## Index
<!-- index -->
- L22: TL;DR
- L28: Parameters
- L39: Technical documentation
- L44: Dependencies
- L49: Known problems
- L53: TODO
- L59: Tests
  - L61: Covered
  - L65: Not covered

<!-- /index -->

## TL;DR

A site the user edits and publishes: its sources are a git repository in the
VM (`~/sites/<id>`), previewed live, published to a forge's Pages or a deploy
target, with a history to go back. Baloo can edit it on request.

## Parameters

| Parameter | Kind | Required | Description |
|---|---|---|---|
| `id` | value | yes | Short name: `~/sites/<id>` |
| `repository` | value | yes | Where the sources are (`github.com/me/site`) |
| `git` | module<`git-provider`> | yes | How to reach the repository |
| `forge` | module<`git-forge`> | no | For Pages / pull requests |
| `deploy` | module<`deploy-target`> | no | When published elsewhere than the forge |
| `preview` | value | no | The dev server command (`npm run dev`, `hugo server`…) |

## Technical documentation

Planned: clone on first open; a port proxy shows the dev server in the page;
"Publish" shows the diff, then pushes / deploys after the user's yes.

## Dependencies

- Functionalities: a port proxy (TODO in vm-runtime.md), **Guest secrets**.
- Modules: `git-provider`, optionally `git-forge`, `deploy-target`.

## Known problems

- Today's catalogue mixes the deploy settings into the site (to be split).

## TODO

- The Sites space (preview, publish; from ui-user.md).
- Preview the dev server: the port proxy, see [vm-runtime.md](../functionnalities/vm-runtime.md#todo).
- Split out of today's `sites` entry: see [modules.md](../functionnalities/modules.md#todo).

## Tests

### Covered

- None (configuration only).

### Not covered

- Everything.
