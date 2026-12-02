# Light snapshots (what matters only)

**Status:** planned (design, 2026-12-01; the user's README TODO)
**Code:** none yet; next to `core/web/src/session.ts` (today's snapshots) and `core/nix/persist.nix` (the data disk)

## Index
<!-- index -->
- L23: TL;DR
- L36: Technical documentation
  - L38: Two kinds, two jobs
  - L49: What a light snapshot holds
  - L68: When
  - L75: Restore
- L82: Dependencies
- L88: Known problems
- L92: TODO
- L100: Tests
  - L102: Covered
  - L106: Not covered

<!-- /index -->

## TL;DR

Today a saved session is the **machine's memory** (unkernel's snapshot: the
RAM, the guest's file cache dropped), plus a **data disk** in the browser
(OPFS) holding the home and the Nix store cache. Both are tied to one browser
and the snapshot is large. A **light snapshot** keeps only what is needed to
recreate the session anywhere: the **configuration** (modules, settings,
directives), **references to secrets** (the secrets stay in the vault), and the
**current work** (projects and the home files modules declare). No Nix store,
no system files, no memory. Restoring = boot the user's image, put the work
back, apply the configuration. The memory snapshot stays, as a local cache
that makes a resume instant.

## Technical documentation

### Two kinds, two jobs

| | Memory snapshot (today) | Light snapshot (new) |
|---|---|---|
| What | the RAM (running programs) | config + secret references + current work |
| Size | hundreds of MiB | usually a few MiB (the work itself) |
| Where | the browser (OPFS), encrypted | the server, encrypted to the user's key |
| Restores | in seconds, same browser, same image | anywhere, any image: boot + unpack (~20 s) |
| Survives | nothing else: a new image or device drops it | image updates, new devices, a lost browser |
| Job | speed | continuity, sync between devices, the base of backups |

### What a light snapshot holds

```
snapshot.tar (encrypted with age to the user's key)
├── manifest.json        image, modules and their settings, the session-config, versions
├── secrets.json         secret NAMES the session uses (values stay in the secret-provider)
├── projects/<name>/     each project's directory (state included only if the project opts in)
└── home/                the home files modules declare (e.g. ~/.config/himalaya is NOT here:
                         it is regenerated; ~/.claude.json, shell history… only if declared)
```

- **Declared, not guessed**: each provider/module manifest lists the paths it
  owns (`persist: ["~/.ironclaw/reborn"]`); projects are kept whole; anything
  else in the home is left out unless the user adds it (an "also keep" list).
- **Not kept**: `/nix/store` (rebuilt from the image and the cache), generated
  files (session-config, himalaya's config), caches, `/tmp`, the system.
- **Secrets**: only their names, so the snapshot can be restored by someone
  with the vault access, and leaks nothing on its own.

### When

- On a change of the work (debounced: a minute after the last write in a
  project), on leaving the page, and on demand ("save now").
- Kept versions: the last N plus one a day (the base of backups, a separate
  page).

### Restore

1. Boot the user's image (built from their modules).
2. Unpack `projects/` and `home/`; regenerate the session-config.
3. If a memory snapshot of the same image exists in this browser and is newer
   than the light one, resume it instead (instant).

## Dependencies

- suspend-resume.md (memory snapshots), persistence.md (the data disk), vault
  (encryption, secret names), module-architecture.md (what each provider
  persists, projects), the backups TODO.

## Known problems

- None yet (design).

## TODO

- Measure today's snapshot sizes and boot times (to compare): **done 2026-12-01** for the memory snapshot (180-201 MiB raw, 28-32 MiB gzip'd, now gzip'd: suspend-resume.md); boot ~17-20 s (the Chromium tests).
- The `persist` field in provider manifests.
- Where it is stored on the server, quotas.
- Conflicts when two devices change the same project (last write wins at first;
  projects in git can merge).

## Tests

### Covered

- None (design).

### Not covered

- Everything.
