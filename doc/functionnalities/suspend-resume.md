# Suspend and resume

**Status:** working
**Code:** `core/web/src/session.ts`, `core/web/src/vm.ts` (restore, `autoSave`), `ui/src/vm.ts` (encrypted to the vault: `SessionCrypto`), `shell/src/splash.rs` (resume entry)

## Index
<!-- index -->
- L20: TL;DR
- L28: Technical documentation
- L53: Dependencies
- L58: Known problems
- L74: TODO
- L80: Tests
  - L82: Covered
  - L89: Covered (ad-hoc Chromium scripts)
  - L98: Not covered

<!-- /index -->

## TL;DR

When the tab is hidden, the running machine is saved (an unkernel snapshot,
**gzip'd then age-encrypted** to the user's key, ~30 MiB in OPFS; ~190 MiB
before 2026-12-01). The next visit offers **Resume my session**: back in
~2-6 s, processes and all. A save is only
resumed with the very disk it was taken with; otherwise the page boots.

## Technical documentation

- Save (`saveSession`): `kernel.snapshot({ dropCaches: true })` (the guest's
  page cache is left out), `encodeSnapshot`, then encrypted as it is written
  (`vault.encrypt`, streaming age) to `session.snap.tmp`, moved over
  `session.snap`; `session.json` has the image, unkernel version, CPUs,
  memory, disk size, the recipient, the size. Per user:
  `OPFS:nixontab/<user id>/`.
- When: `visibilitychange` → hidden, once the machine is up, one save at a
  time; `vm.save()` on demand (leaving: sign-in, code mode).
- Resume (`startVm` with `resume`): `decodeSnapshot(loadSession())`: the
  payload is decrypted in the page; in "server" key mode only the age
  header's stanzas go to nixontabd (`/api/unwrap`) for the file key. Then
  `createKernel({ restore, transferRestore, ...same devices })`.
- Refused by unkernel when the data disk changed since the snapshot
  (identity, write generation): the page drops the save and boots. An idle
  machine does not write to the disk (the root's changes are in tmpfs), so
  the save from when the tab was hidden usually still holds.
- Dropped when the image, unkernel or the key's recipient changed; kept
  while the key is locked (the menu waits for it).
- After a restore: wall clock stepped by unkernel; fresh entropy written to
  `/dev/urandom`.
- `psi=0`: systemd's PSI monitors start `psimon` kernel threads that keep
  unkernel from parking the CPUs ("did not park").

## Dependencies

- **Vault** (encryption), **VM runtime**, **Persistence** (disk identity),
  **Boot menu**.

## Known problems

- A save takes ~3 s: the snapshot (0.2-0.4 s), gzip (the browser's
  CompressionStream, 2-3 s) and age (in JS) on 30 MiB instead of 190; a tab
  closed during a save keeps the previous one (written aside, then moved).
- **Sizes, measured 2026-12-01** (2 GiB of memory, free pages and zero 64 KiB
  chunks already left out by unkernel): lean image 180 MiB raw → 27.7 MiB
  gzip'd; full 201 → 32.4 MiB. Compacting the guest's memory first
  (`/proc/sys/vm/compact_memory`) gives 154 / 169 MiB raw but the same once
  gzip'd: not done. What is left is mostly resident services (systemd-resolved,
  udevd, logind, nsncd, dbus: 50-60 MB): trimming them is guest-system.md's
  TODO.
- A tab closed while visible saves nothing new: the last save from a hide is
  resumed only if the disk did not change since.
- Throwaway sessions are never saved.

## TODO

- Faster encryption (a worker, or WebCrypto for the payload); gzip in a worker.
- Fewer resident services in the guest (guest-system.md), for a smaller memory.
- Chromium scenarios into `tests/`: see [index.md](index.md#tests-at-a-glance).

## Tests

### Covered

- `tests/suspend-resume.mjs` (Chromium, the VM): a tmpfs file and a running
  process, the session saved (compressed: under 60 MiB; 28.7 MiB measured, in
  3.2 s), the page reloaded: resumed without a boot (2 s after "who"), the
  file and the process there.

### Covered (ad-hoc Chromium scripts)

- Save (0.8-5 s, ~190 MiB), resume in 3-6 s with a process and uptime kept,
  the clock right; a disk written after the save: refused, booted, files kept.
- The file is an age file; a marker written in the guest's memory is not in
  it in clear; resume through the server's unwrap.
- Key held by the user: locked, the countdown waits; passkey or pasted key,
  then resume.

### Not covered

- Resume on another browser / device (the disk is per browser).
- Very large memory (4 GiB) save times.
