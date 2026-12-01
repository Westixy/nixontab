# Resource monitor

**Status:** partial (the window shows live numbers; tests under load not finished)
**Code:** `ui/src/monitor.ts`, `ui/src/monitor.css`, `ui/src/main.ts` (the `monitor` window)

## Index
<!-- index -->
- L21: TL;DR
- L30: Technical documentation
  - L32: Where the numbers come from
  - L46: Drawing
- L55: Dependencies
- L59: Known problems
- L67: TODO
- L73: Tests
  - L75: Covered
  - L81: Not covered

<!-- /index -->

## TL;DR

A "Monitor" window (palette → Moniteur), in the desktop's dark glass style:
a strip with the vCPUs, the uptime and the load, then cards with live graphs
(60 s): CPU (overall and per vCPU, plus the JIT's pace), memory (used and
cache; the wasm memory and the JIT's code size), disk (read/write rates, the
data disk's size and kind), network (rx/tx), and the 8 busiest processes. It
pauses when the window is closed or the tab hidden.

## Technical documentation

### Where the numbers come from

- **The host (unkernel), every second, no round trip**: `vm.kernel.stats()`
  (refreshed by the worker every 500 ms): disk bytes and requests (all disks,
  the erofs image included), network packets and TCP flows, the uptime, the
  JIT (blocks compiled, compile time, code size), `memoryMiB`.
- **The guest, one `vm.exec` every 2 s** (~160 ms, ~20 KB): `/proc/stat`
  (CPU overall and per vCPU), `/proc/meminfo`, `/proc/loadavg`,
  `/proc/net/dev` (bytes, without `lo`), every `/proc/<pid>/stat` (a
  process's CPU from its utime+stime delta, 100 % = one CPU, as in `top`);
  every 30 s `df /data`; the page size once.
- unkernel has no per-CPU busy time on the host (its `profile` option has no
  time sampler in a browser): per-vCPU CPU is the guest's `/proc/stat`.

### Drawing

`<canvas>` graphs (devicePixelRatio aware), 60 s of history, scrolling at
~12 frames per second, a slight delay so the line reaches the right edge.
Numbers in the user's language (Kio/KiB). One column under 520 px (a
container query). Timers and frames stop when the window is closed (an
`IntersectionObserver`) or the tab hidden; on resume the rates start again
from zero (a gap in the lines) rather than averaging over the pause.

## Dependencies

- window-manager.md (the window, glass), vm-runtime.md (`stats()`, `exec`).

## Known problems

- It partly measures itself: its `exec` every 2 s counts in the guest's CPU.
- The wasm memory shown is what is reserved (`memoryMiB`), not what the
  browser really uses.
- Host disk numbers mix the system image (`wda`) and the data disk.
- The memory graph is scaled to the guest's total: nearly flat at low use.

## TODO

- Finish the tests: CPU and disk under load, frame gaps while it runs, the
  pause, narrow and phone widths, English; then into `tests/` with the other
  Chromium scenarios ([index.md](index.md#tests-at-a-glance)).

## Tests

### Covered

- Chromium, French, 1440×900: opened from the palette ("monit" + Enter),
  titled "Moniteur", real numbers shown (4 vCPU, memory, the data disk kept
  in OPFS, processes), no page error.

### Not covered

- Everything listed in the TODO.
