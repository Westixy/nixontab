# nixonwasm: NixOS in `wasmer run` (PoC)

**Status:** partial (2026-12-02: NixOS boots, runs its console and keeps /data with no JS: wasmtime and wasmer --llvm with a stdin reader thread; wasmi runs but too slowly to reach the console; network under wasmer (DHCP, DNS, TCP: Nix substitutes); several CPUs (SMP, wasi-threads))
**Code:** `nixonwasm/` (`host/`, `kpatch.mjs`, `build-wasmer.sh`; the PoC `build.sh`, `jspi-asyncify.mjs`; `README.md`), `tests/boot.mjs` (`JIT=0`)

## Index
<!-- index -->
- L19: TL;DR
- L28: Technical documentation
- L32: Dependencies
- L38: Known problems
- L43: TODO
- L47: Tests
  - L49: Covered
  - L55: Not covered

<!-- /index -->

## TL;DR

A third target proposed by the user on 2026-12-02, beside nixontab (the
browser) and Mowgli: a NixOS run from a terminal with `wasmer run`, with no
JavaScript host. The PoC shows the kernel needs neither JSPI (replaced by
Asyncify: NixOS boots, 8/8) nor the JIT (the interpreter), in one memory,
and wasmer compiles it. Left: a host for WASIX. The full results and the
plan are in `nixonwasm/README.md`.

## Technical documentation

See `nixonwasm/README.md` ("What was tested", "The way to `wasmer run`").

## Dependencies

repo-split.md (it builds on nixontab's bare image, `core#site`, and
unkernel, `core#unkernel`); vm-runtime.md (unkernel's host, whose imports
are the contract).

## Known problems

- wasmer 7.1 refuses multi-memory: the saved stacks share the kernel's memory.
- The kernel ignores `mem=`: the RAM size comes from `memory.size` in `_start`.

## TODO

The steps of `nixonwasm/README.md`; first, ask unkernel upstream about a WASI host.

## Tests

### Covered

- `tests/boot.mjs` on `nixonwasm/out/site` under Node with
  `jspi-asyncify.mjs` and `JIT=0` (8/8, 2026-12-02); `wasmer compile` of the
  asyncified kernel.

### Not covered

- Anything under `wasmer run` (no host yet).
