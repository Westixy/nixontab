# nixonwasm (PoC)

Goal: `wasmer run nixonwasm` gives a NixOS in the terminal — nixontab's guest,
on unkernel's kernel, with no JavaScript host: one WebAssembly package.

**Verdict (2026-12-02): possible.** The two things only a JavaScript host gave
the kernel are not needed: stack switching (JSPI) is replaced by Asyncify,
and the JIT by unkernel's own interpreter. NixOS boots that way (8/8 in
tests/boot.mjs), and wasmer 7.1 compiles the transformed kernel. What is
left is engineering: a host written for WASIX instead of unkernel's JS.

## What was tested

| Question | Result |
|---|---|
| Does `wasmer run` take `unkernel.wasm` as it is? | No: besides WASI, it imports ~70 `unkernel.*` host functions (drivers, `wasm_switch_to`, JIT), all in unkernel's JS. |
| Does the kernel need JSPI? | Its host does: each kernel task is its own wasm stack (`WebAssembly.promising(ret_from_fork)`), switched by a `Suspending` `wasm_switch_to`; WASI's `poll_oneoff`/`sched_yield` suspend too. unkernel has no other path. |
| Can Asyncify replace it? | **Yes.** `wasm-opt --asyncify` on those 5 imports (13 → 18 MB, 20 s); `jspi-asyncify.mjs` emulates JSPI on top (one saved stack per task). NixOS boots on 1 CPU: **8/8 in 29.3 s** (JSPI: 25.3 s). ~10,000 switches, ~50 live tasks, **at most 2.6 KiB** saved per task. |
| Without the JIT? | unkernel's `jit: false`: boot unchanged (25.3 vs 25.8 s, 1 CPU); CPU-bound work 1.5–3.6× slower (sha256 64 MiB 0.8 → 2.9 s; xz 16 MiB 26.9 → 61.7 s; a bash loop 52.9 → 77.6 s). |
| One memory? (wasmer 7.1: "multiple memories" is a validation error) | **Yes.** The saved stacks go in the kernel's memory, above the RAM it sized: the kernel reads `memory.size` **once, in `_start`**, and never grows it. |
| Does wasmer compile it? | **Yes**: `wasmer compile kernel.async.wasm` (cranelift). |
| Does the kernel honour `mem=`? | No ("Unknown kernel command line parameters"). |

## Files

- `build.sh`: the asyncified kernel and a site to boot (nixontab's bare image).
- `jspi-asyncify.mjs`: `WebAssembly.Suspending`/`promising` on Asyncify; loaded
  with `node --import`, unkernel's JS host runs the transformed kernel unchanged.

```bash
nix develop -c nixonwasm/build.sh                       # -> nixonwasm/out/{kernel.async.wasm,site}
env -u LD_LIBRARY_PATH JIT=0 ASYNCIFY_STATS=1 \
  nix develop -c node --import ./nixonwasm/jspi-asyncify.mjs tests/boot.mjs nixonwasm/out/site 1
nix shell nixpkgs#wasmer -c wasmer compile nixonwasm/out/kernel.async.wasm -o /tmp/k.wasmu
```

## The way to `wasmer run`

One module, built with WASIX: the asyncified kernel merged (`wasm-merge`) with
a host written in Rust, so that only WASI/WASIX imports remain.

1. **Memory.** The kernel's `memory.size` in `_start` patched to read the RAM
   size from the host (a global); the host's data, stack and heap live above
   that RAM (`--global-base`), as the saved stacks did in this PoC.
2. **Scheduler.** The coroutines of `jspi-asyncify.mjs`, synchronous:
   `wasm_switch_to` unwinds the current task and rewinds the next (or starts
   `ret_from_fork` for a new one). Idle (`poll_oneoff`) need not suspend: the
   host blocks on its own WASI poll (timers, stdin, sockets) and raises the
   IRQs. `wasm_snapshot_point`: not offered at first.
3. **Devices**, rewritten from unkernel's JS (its imports are the contract):
   the console on stdin/stdout (NixOS's `kw-console` gives a root login on
   hvc0), the block device on WASI files (the erofs image in the package's
   volume, the data disk in a mapped directory), then the network (a
   user-mode TCP/IP stack on WASIX sockets: no WISP relay needed), vsock
   (kwtty), several CPUs (WASIX threads).
4. **Package**: `wasmer.toml` with the module, the image as a volume, an
   entrypoint; `wasmer run nixonwasm`.

Risks: the device ABI is unkernel's (internal, versioned by
`kw_abi_version`): ask upstream (pithings/unkernel) about a WASI host before
writing ours; Asyncify's cost under wasmer's compiler is not measured; the
interpreter's speed is the CPU's.

Rough sizes: steps 1–2 and the console + block device (a root shell in
`wasmer run`): one to two weeks; the network: about one more; SMP and kwtty after.
