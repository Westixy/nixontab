# nixonwasm (PoC)

> [!WARNING]
> **An experiment, not a product. It is not maintained.**
>
> This repository is a test project: its only goal is to see **what is possible**
> with Linux (NixOS) on pure WebAssembly — in a browser tab, and in WASI runtimes
> with no JavaScript at all. It is **not meant to become a product**: no support,
> no releases, no stability, no security guarantees, and **no maintenance** — issues
> and pull requests may stay unanswered. Read it, learn from it, borrow ideas;
> don't run it for anything that matters.
>
> The heavy lifting (Linux compiled to WebAssembly, the aarch64 CPU emulator) is
> [unkernel](https://github.com/pithings/unkernel)'s work. Live demo, for as long
> as it stays up: <https://nixontab.wagu.lu>.


Goal: `wasmer run nixonwasm` gives a NixOS in the terminal — nixontab's guest,
on unkernel's kernel, with no JavaScript host: one WebAssembly package.

**Verdict (2026-12-02): it runs.** NixOS boots and answers on its console
under a pure WASI runtime, with no JavaScript: unkernel's kernel
(asyncified, patched by `kpatch.mjs`) and a host in Rust (`host/`), merged
into one 15 MB module whose imports are WASI preview 1 and wasi-threads
(`nixonwasm.wasm`; `nixonwasm-1t.wasm`: the same without threads).

- **wasmtime 45** (threads): works, interactive: systemd at 10 s, a shell
  on the console, `/data` kept across runs, `poweroff`.
- **wasmer 7.1** (threads, **`--llvm`**): works, interactive: systemd at
  7.6 s. Its default compiler (cranelift) is ~20x slower on this module.
  Its stdin: any read of an empty pipe or a TTY blocks every other WASI
  call of the guest (its file table is held), so the console is read by a
  thread of its own (wasi-threads); wasmer reads `thread-spawn`'s argument
  as a WASIX ThreadStart (64 bytes: stack top and size), so it is one.
- **Network** (wasmer `--net`, `nixonwasm.wasm`): DHCP (10.0.2.15/24, gateway
  10.0.2.2), DNS (10.0.2.3, WASIX `resolve`), TCP to anywhere through a
  user-mode gateway (`host/src/net.rs`, smoltcp): `getent hosts`, `/dev/tcp`,
  and Nix: `nix copy --from https://cache.nixos.org` of `hello` in 2 s, then
  it runs. No UDP besides DNS/DHCP, no ICMP, no IPv6; a connect blocks the
  machine for its round trip (to make asynchronous).
- **Several CPUs** (`nixonwasm.wasm`, `nixonwasm-wasi.wasm`: unkernel's SMP
  kernel, `-- --cpus N`, 4 by default, 16 at most): wasmtime and wasmer
  bring up 4 CPUs; 4 busy bash loops take 6.7 s on 4 CPUs against 26 s on
  one (wasmtime), 5.5 s under wasmer.
- **Persistence**: mount a directory at `/data` (`--volume ./nixonwasm-data:/data`);
  the first run makes `data.img` there (4 GiB, sparse) from unkernel's
  template; `/home`, `/root`, `/etc/nixos` and the Nix store cache are kept.
- **wasmi 1.0.9** (interpreter, `nixonwasm-1t.wasm`): runs, but ~15-30x
  slower: the kernel and initramfs in under a second, systemd at 140 s, and
  12 minutes were not enough to reach the console (the activation's user
  creation, in Perl, had not finished). `< /dev/null` makes it fail at /init
  ("Unknown OS error"): give it a pipe, a file or a TTY.

```bash
nix develop -c nixonwasm/build-wasmer.sh            # -> nixonwasm/out/w/{nixonwasm.wasm,nixonwasm-1t.wasm,boot/}
cd nixonwasm/out/w
wasmer run --llvm --net --volume boot:/boot --volume data:/data nixonwasm.wasm -- --cpus 4
wasmtime run -W threads=y,shared-memory=y,max-memory-size=4294967296 -S threads=y --dir boot::/boot nixonwasm-wasi.wasm  # (no network)
wasmi_cli --dir boot nixonwasm-1t.wasm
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
- `tools/threadify.mjs` (wasi-threads; every thread is a new instance on the
  same memory): the memory imported (`env.memory`) and shared; the data
  segments passive, copied once at `_start`; the kernel's start function
  (`__wasm_init_memory`, which clears its .bss) out of the start section and
  run once there (in a start section it ran in every new thread, over the
  running kernel: "BUG!"); `wasi_thread_start` sets the host's stack pointer
  (the only mutable i32 global above the RAM) from its argument. The host
  opens every file before the reader thread starts.

Found on the way: the boot directory is under wasmer's `/` preopen
(`--volume boot:/boot` -> `boot/…`), a link out of the volume is not
followed, a read-only file gives EPERM (wasmer opens host files read-write),
WASI buffers must be 8-byte aligned (wasmtime checks).

Known: stage 2 prints `init: line 114: /dev/fd/63: No such file or directory`
(harmless; not checked against the JS host).

Left: wasmer's console (above), the network (a user-mode stack on WASIX sockets),
kwtty, several CPUs, a `wasmer.toml` package (`wasmer run nixonwasm`).

## The network (`host/src/net.rs`, feature `net`)

A gateway on WASIX sockets, as unkernel's NetStack in JS: the kernel's NIC
(`wasm_driver_net_*`: raw Ethernet frames, IRQ value 4) talks to smoltcp
(gateway 10.0.2.2, `any_ip`: TCP to any address) plus a hand-written DHCP
server and a DNS answering A queries with WASIX `resolve`. At a guest SYN,
the host connects a real socket (WASIX `sock_open`/`sock_connect`; refused:
the guest gets a reset), smoltcp listens on that endpoint, and bytes go both
ways at each tick (each 20 ms idle slice, and each frame the guest sends).
The guest's NIC offloads checksums: smoltcp verifies none on the way in
(else it drops every TCP segment silently). WASIX ABI checked with
`probe/` (a socket probe): `__wasi_addr_port_t` = tag @0 (1 = inet4), port
little-endian @2, octets @4, 20 bytes; `resolve` entries 18 bytes, octets @2.

## Several CPUs (feature `smp`)

unkernel's bundle carries a patch from its one-CPU kernel to an SMP one;
`smpkernel.mjs` runs unkernel's own code to apply it. That kernel imports a
shared memory, copies its data once (its start function, under
`__wasm_init_memory_flag`), and starts CPU n with `wasm_cpu_start(n, idle)`:
the host spawns a thread (wasi-threads; every thread a new instance on the
same memory) that enters `kw_secondary_entry(idle)`. Each CPU runs its own
tasks as Asyncify coroutines, in its own table: the kernel resumes a task
only on the CPU that holds its stack, and moves one by starting it fresh
elsewhere (`ret_from_fork`) and telling the old CPU to drop its stack
(`wasm_stack_drop`), as unkernel's JS host does with JSPI stacks. A host
function knows its CPU by the host stack it runs on. Secondary CPUs idle in
`memory.atomic.wait32` (the kernel's own); CPU 0 idles in its poll loop on
`wait32` over its IRQ word, so an IPI wakes it at once. The host has no
atomics of its own (its `core` is built without them): `threadify.mjs`
swaps the bodies of two stubs (`nixonwasm_atomic_or`, `nixonwasm_wait32`)
for the real instructions. The one-thread module keeps the one-CPU kernel.

## The nested demo: nixontab served from inside nixonwasm

Linux on wasm serving Linux on wasm. The guest `core#image-server`
(`core/nix/server-guest.nix`: the bare guest plus `nixontab-relay`, cross-
compiled for aarch64, serving the demo site on port 8080) runs in nixonwasm
under wasmer; the host forwards a port to it (`-- --forward H:G`: it listens
on 127.0.0.1:H, or every address with `--listen-any`, and each connection
becomes a smoltcp client to 10.0.2.15:G). A browser on that port boots the
site's NixOS in the tab; its network goes through the relay inside the
guest, then nixonwasm's gateway, then wasmer's sockets.

```bash
IMAGE=image-server nix develop -c nixonwasm/build-wasmer.sh nixonwasm/out/server
cd nixonwasm/out/server
sleep infinity | wasmer run --llvm --net --volume boot:/boot nixonwasm.wasm -- --cpus 4 --forward 8080:8080 --kernel-arg nixontab.serve
# then http://127.0.0.1:8080 (core/tests/demo.mjs with BASE_URL=http://127.0.0.1:8080/)
```

Measured (2026-12-02, wasmer 7.1, 4 CPUs): the site answers ~65 s after
`wasmer run` (LLVM's compile included), the inner image is served at
~228 MB/s (50 MB), and in Chromium the tab's NixOS boots in 24 s, its
terminal answers and its network reaches cache.nixos.org (core/tests/demo.mjs:
ALL PASS). The server image (301 MB) is also the tab's: the relay serves its own /dev/wda.
The relay has no accounts: keep the forwarded port on loopback, or behind
an authentication.

### On Wasmer Edge (`package-nested.sh`)

`package-nested.sh` makes `out/pkg-nested`: the package
`westixy/nixontab-nested` and an `app.yaml` (proxy mode: nixonwasm forwards
Edge's port 80 to the guest's 8080 on every address; `nixontab.serve` on the
kernel's command line starts the relay). It asks for no credentials (the
owner's choice): /wisp/ is then an open TCP proxy from Edge's addresses.
To ask for some: `--kernel-arg nixontab.basic_auth=user:password` in
app.yaml's cli_args (`nixontab-relay --basic-auth`, HTTP Basic on the site
and /wisp/; read from /proc/cmdline by the service, never in the public
package; the kernel prints its command line in the boot log). Deploy: `cd nixonwasm/out/pkg-nested &&
wasmer deploy`. Edge's limits (memory, package size, compiler, instance
lifetime) are not documented; instances stop after a few idle minutes and
each start boots NixOS again.
