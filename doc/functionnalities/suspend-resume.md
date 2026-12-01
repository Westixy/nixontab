# Suspend and resume

**Status:** working
**Code:** `ui/src/session.ts`, `ui/src/vm.ts` (restore, `autoSave`), `shell/src/splash.rs` (resume entry)

## Index
<!-- index -->
- L19: TL;DR
- L26: Technical documentation
- L51: Dependencies
- L56: Known problems
- L64: TODO
- L69: Tests
  - L71: Covered (ad-hoc Chromium scripts)
  - L80: Not covered

<!-- /index -->

## TL;DR

When the tab is hidden, the running machine is saved (an unkernel snapshot,
**age-encrypted** to the user's key, ~190 MiB in OPFS). The next visit offers
**Resume my session**: back in ~3-6 s, processes and all. A save is only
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

- Encryption runs in JS: a save takes ~5 s (0.8 s unencrypted), a resume
  ~5.6 s (3 s).
- A tab closed while visible saves nothing new: the last save from a hide is
  resumed only if the disk did not change since.
- Throwaway sessions are never saved.

## TODO

- Faster encryption (a worker, or WebCrypto for the payload).
- Chromium scenarios into `tests/`: see [index.md](index.md#tests-at-a-glance).

## Tests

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
