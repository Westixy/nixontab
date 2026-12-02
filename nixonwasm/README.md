# nixonwasm (PoC)

Goal: `wasmer run nixonwasm` gives a NixOS in the terminal — nixontab's guest,
on unkernel's kernel, with no JavaScript host: one WebAssembly package.

**Verdict (2026-12-02): it runs.** NixOS boots and answers on its console
under a pure WASI runtime, with no JavaScript: unkernel's kernel
(asyncified, patched by `kpatch.mjs`) and a host in Rust (`host/`), merged
into one 14.5 MB module whose only imports are WASI preview 1.

- **wasmtime 45**: works, interactive: systemd at 12 s, a shell on the
  console, `systemctl is-system-running` = running, `poweroff`.
- **wasmer 7.1**: boots fast **with `--llvm`** (systemd at 6.7 s; its default
  compiler, cranelift, is ~20x slower on this module), but only while stdin
  never blocks (`< /dev/null`, a pipe with data): any read of an empty pipe
  or TTY blocks the guest until input arrives (even O_NONBLOCK, even polled),
  so an interactive console stalls the machine. A wasmer issue; the fix on
  our side would be a reader thread (WASIX threads: shared memory, passive
  data segments).

```bash
nix develop -c nixonwasm/build-wasmer.sh            # -> nixonwasm/out/w/{nixonwasm.wasm,boot/}
cd nixonwasm/out/w
wasmtime run -W max-memory-size=4294967296 --dir boot::/boot nixonwasm.wasm
wasmer run --llvm --volume boot:/boot nixonwasm.wasm < /dev/null   # boots; no console input
```

The JSPI-free PoC below (Node, `jspi-asyncify.mjs`) came first.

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

## The WASI host (`host/`, `kpatch.mjs`, `build-wasmer.sh`)

- `kpatch.mjs`: unkernel.wasm's imports go to module `host` (its WASI ones
  renamed `kw_wasi_*`: the host serves the kernel's fds itself), `_start`'s
  only `memory.size` reads a constant global (the RAM: 1 GiB), `_start`
  becomes `kw_start`; the bundled initrd and command line become files.
- `wasm-opt --asyncify` on `host.wasm_switch_to` only: idle waits, yields and
  exits need no suspension in a native host.
- `host/` (Rust, `no_std`, wasm32, linked at `--global-base` = the RAM, stack
  after its data): the tasks as Asyncify coroutines (`wasm_switch_to`: unwind
  the current one, rewind the next or start `ret_from_fork`; at most a few
  KiB saved each), the kernel's WASI (args = `vmlinux <cmdline>`, its "/"
  with `initrd`, stdout/stderr, clocks, random), the idle wait in 20 ms
  slices with the console's input read between them (it raises IRQ bit 2),
  block device 0 = `nixos.erofs` read with `fd_pread`, block device 1 =
  `data.img` read-write (`fd_pwrite`, flushes with `fd_datasync`): the data
  disk, made once by `mkdata.mjs` from unkernel's template (4 GiB sparse,
  `DATA_GIB`; the initramfs grows its ext4): `/data`, so `/home`, `/root`,
  `/etc/nixos` and the Nix store cache persist across runs (tested: a file
  written in `~` is there at the next boot, wasmtime), every other device
  `-ENODEV`, no JIT.
- `wasm-merge host.wasm kernel.async.wasm`: one memory, two tables; imports:
  WASI preview 1 only.

Found on the way: the boot directory is under wasmer's `/` preopen
(`--volume boot:/boot` -> `boot/…`), a link out of the volume is not
followed, a read-only file gives EPERM (wasmer opens host files read-write),
WASI buffers must be 8-byte aligned (wasmtime checks).

Known: stage 2 prints `init: line 114: /dev/fd/63: No such file or directory`
(harmless; not checked against the JS host).

Left: wasmer's console (above), the network (a user-mode stack on WASIX sockets),
kwtty, several CPUs, a `wasmer.toml` package (`wasmer run nixonwasm`).
