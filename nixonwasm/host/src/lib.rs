//! nixonwasm's host: what unkernel's JavaScript host does for its kernel,
//! for a WASI runtime (wasmer), linked with the kernel into one module
//! (wasm-merge; see ../build-wasmer.sh and ../kpatch.mjs).
//!
//! - The kernel's tasks: each is a coroutine on Asyncify (the kernel is
//!   asyncified on `wasm_switch_to`): a switch unwinds the current task into
//!   its saved stack and rewinds the next one (or starts `ret_from_fork`).
//! - The kernel's WASI (args, its preopened "/" with `initrd`, stdio, clocks,
//!   poll): served here; stdin is never read blocking (EAGAIN), its input
//!   raises the console's IRQ.
//! - Block device 0: the distro image (erofs), a file read with fd_pread.
//! - Every other device: absent (-ENODEV); no JIT (kwemu interprets).
//!
//! Memory: one, shared with the kernel. The kernel's RAM is [0, RAM) (its
//! `memory.size` patched to a constant); this crate is linked above it
//! (--global-base), and the saved stacks are grown above everything.
//!
//! Boot files: the first preopened directory holds `initrd` (unkernel's
//! base initramfs), `cmdline` and the image `nixos.erofs`.
#![no_std]

#[cfg(feature = "net")]
mod net;

use core::arch::wasm32;
use core::ptr;

// ---------------------------------------------------------------- the kernel
#[link(wasm_import_module = "kernel")]
unsafe extern "C" {
    fn kw_start();
    fn ret_from_fork(prev: i64, next: i64);
    fn asyncify_start_unwind(data: i32);
    fn asyncify_stop_unwind();
    fn asyncify_start_rewind(data: i32);
    fn asyncify_stop_rewind();
    fn asyncify_get_state() -> i32;
}
// Only the SMP kernel has it (feature "smp").
#[cfg(feature = "smp")]
#[link(wasm_import_module = "kernel")]
unsafe extern "C" {
    fn kw_secondary_entry(idle: i64);
}
#[cfg(not(feature = "smp"))]
unsafe fn kw_secondary_entry(_: i64) { die("no SMP kernel") }

// ---------------------------------------------------------------- real WASI
mod wasi {
    #[link(wasm_import_module = "wasi_snapshot_preview1")]
    unsafe extern "C" {
        pub fn fd_write(fd: i32, iovs: i32, n: i32, nwritten: i32) -> i32;
        pub fn fd_read(fd: i32, iovs: i32, n: i32, nread: i32) -> i32;
        pub fn fd_pread(fd: i32, iovs: i32, n: i32, off: i64, nread: i32) -> i32;
        pub fn fd_pwrite(fd: i32, iovs: i32, n: i32, off: i64, nwritten: i32) -> i32;
        pub fn fd_datasync(fd: i32) -> i32;
        pub fn args_sizes_get(argc: i32, size: i32) -> i32;
        pub fn args_get(argv: i32, buf: i32) -> i32;
        pub fn fd_filestat_set_size(fd: i32, size: i64) -> i32;
        pub fn fd_close(fd: i32) -> i32;
        pub fn fd_fdstat_set_flags(fd: i32, flags: i32) -> i32;
        pub fn fd_filestat_get(fd: i32, buf: i32) -> i32;
        pub fn fd_prestat_get(fd: i32, buf: i32) -> i32;
        pub fn path_open(dirfd: i32, dirflags: i32, path: i32, len: i32, oflags: i32, rb: i64, ri: i64, fdflags: i32, fd: i32) -> i32;
        pub fn poll_oneoff(subs: i32, events: i32, n: i32, nevents: i32) -> i32;
        pub fn clock_time_get(id: i32, precision: i64, time: i32) -> i32;
        pub fn random_get(buf: i32, len: i32) -> i32;
        pub fn proc_exit(code: i32) -> !;
    }
}

const ESUCCESS: i32 = 0;
const EAGAIN: i32 = 6;
const EBADF: i32 = 8;
const EINVAL: i32 = 28;
const ENOENT: i32 = 44;
const ENOTDIR: i32 = 54;
const EROFS: i32 = 69;
const ENODEV: i32 = -19;
const EIO: i32 = -5;
const EOPNOTSUPP: i32 = -95;

const DEBUG: bool = false;
const UNWINDING: i32 = 1;
const REWINDING: i32 = 2;

/// The kernel's addresses, from kpatch.mjs at build (build-wasmer.sh): CPU 0's
/// IRQ word (its export wasm_host_irqs) and, SMP only, the word that says
/// its data is in place (__wasm_init_memory_flag; 0: none).
const IRQ_ADDR: usize = parse(env!("KW_IRQ_ADDR"));
const KW_INIT_FLAG: usize = parse(env!("KW_INIT_FLAG"));
const fn parse(s: &str) -> usize {
    let b = s.as_bytes();
    let mut i = 0;
    let mut n = 0usize;
    while i < b.len() { n = n * 10 + (b[i] - b'0') as usize; i += 1 }
    n
}
const IRQ_CONSOLE: u32 = 2;

/// A saved stack (at most ~2.6 KiB measured; asyncify traps past the end).
const STACK_BYTES: usize = 64 * 1024;
const MAX_TASKS: usize = 4096;

// ---------------------------------------------------------------- small helpers
unsafe fn rd32(a: usize) -> u32 { unsafe { ptr::read_unaligned(a as *const u32) } }
unsafe fn rd64(a: usize) -> u64 { unsafe { ptr::read_unaligned(a as *const u64) } }
unsafe fn wr32(a: usize, v: u32) { unsafe { ptr::write_unaligned(a as *mut u32, v) } }
unsafe fn wr64(a: usize, v: u64) { unsafe { ptr::write_unaligned(a as *mut u64, v) } }
unsafe fn wr16(a: usize, v: u16) { unsafe { ptr::write_unaligned(a as *mut u16, v) } }

fn write_fd(fd: i32, s: &[u8]) {
    let iov = [s.as_ptr() as u32, s.len() as u32];
    let mut n = 0u32;
    unsafe { wasi::fd_write(fd, iov.as_ptr() as i32, 1, &mut n as *mut u32 as i32) };
}
fn log(s: &str) { write_fd(2, s.as_bytes()); }
fn log_num(prefix: &str, n: u64) {
    let mut buf = [0u8; 20];
    let mut i = buf.len();
    let mut v = n;
    loop { i -= 1; buf[i] = b'0' + (v % 10) as u8; v /= 10; if v == 0 { break } }
    log(prefix);
    write_fd(2, &buf[i..]);
    log("\n");
}
fn die(s: &str) -> ! {
    log("[nixonwasm] ");
    log(s);
    log("\n");
    unsafe { wasi::proc_exit(1) }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! { die("host panic") }

/// Pages above everything (the kernel never reads memory.size again).
fn grow(bytes: usize) -> usize {
    let pages = bytes.div_ceil(65536);
    let old = wasm32::memory_grow(0, pages);
    if old == usize::MAX { die("out of memory (memory.grow)") }
    old * 65536
}

// ---------------------------------------------------------------- tasks, per CPU
// Each CPU (CPU 0: the main thread; the others: a thread each, a new
// instance of this module) runs its kernel tasks as Asyncify coroutines. A
// task's saved stack belongs to the CPU that runs it: the kernel moves a
// task only by starting it fresh on the other CPU (ret_from_fork) and
// telling the old one to drop its stack (wasm_stack_drop), as unkernel's
// host does with JSPI stacks.
#[derive(Clone, Copy)]
enum Root { Start, Fork(i64, i64), Secondary(i64) }

#[derive(Clone, Copy)]
struct Task {
    key: i64,       // the kernel's task pointer (0: not known yet)
    root: Root,
    buf: usize,     // its saved stack
    resume: i64,    // what wasm_switch_to returns when it is rewound
    live: bool,
}

struct Sched {
    tasks: [Task; MAX_TASKS],
    current: usize,
    free_bufs: [usize; MAX_TASKS],
    nfree: usize,
    /// The switch the current task asked for (set while it unwinds).
    pending: Option<(i64, i64, bool, bool)>,
    switches: u64,
}

const MAX_CPUS: usize = 16;
const IDLE_TASK: Task = Task { key: 0, root: Root::Start, buf: 0, resume: 0, live: false };
const NEW_SCHED: Sched = Sched { tasks: [IDLE_TASK; MAX_TASKS], current: 0, free_bufs: [0; MAX_TASKS], nfree: 0, pending: None, switches: 0 };
static mut SCHEDS: [Sched; MAX_CPUS] = [NEW_SCHED; MAX_CPUS];
/// Each secondary CPU's host stack (lo, hi): how a host function knows its CPU.
static mut CPU_STACKS: [(usize, usize); MAX_CPUS] = [(0, 0); MAX_CPUS];
/// The CPUs offered to the kernel (--cpus N; 1 without threads).
static mut CPUS: usize = 1;
const CPU_STACK: usize = 256 * 1024;

/// The CPU this code runs on: the one whose host stack holds this frame.
#[allow(static_mut_refs)]
fn cpu() -> usize {
    let probe = 0u8;
    let sp = &probe as *const u8 as usize;
    unsafe { (1..MAX_CPUS).find(|&c| CPU_STACKS[c].0 <= sp && sp < CPU_STACKS[c].1).unwrap_or(0) }
}

#[allow(static_mut_refs)]
fn sched() -> &'static mut Sched { unsafe { &mut SCHEDS[cpu()] } }

fn new_buf() -> usize {
    let s = sched();
    if s.nfree > 0 { s.nfree -= 1; return s.free_bufs[s.nfree] }
    grow(STACK_BYTES)
}

fn new_task(root: Root) -> usize {
    let s = sched();
    let i = s.tasks.iter().position(|t| !t.live).unwrap_or_else(|| die("too many kernel tasks"));
    s.tasks[i] = Task { key: 0, root, buf: new_buf(), resume: 0, live: true };
    i
}

/// Forget a task's saved stack on this CPU (it starts afresh elsewhere, or here).
fn drop_task(key: i64, except: usize) {
    let s = sched();
    for i in 0..MAX_TASKS {
        if i != except && s.tasks[i].live && s.tasks[i].key == key {
            s.tasks[i].live = false;
            s.free_bufs[s.nfree] = s.tasks[i].buf;
            s.nfree += 1;
        }
    }
}

fn find(key: i64) -> usize {
    sched().tasks.iter().position(|t| t.live && t.key == key).unwrap_or_else(|| die("switch to an unknown task"))
}

/// A CPU runs here: one task at a time, each to its next switch.
fn run(first: Root) -> ! {
    let s = sched();
    s.current = new_task(first);
    let mut rewinding = false;
    loop {
        let t = s.tasks[s.current];
        // (Its saved stack is read back from where the unwind left it.)
        if rewinding { unsafe { asyncify_start_rewind(t.buf as i32) } }
        match t.root {
            Root::Start => unsafe { kw_start() },
            Root::Fork(prev, next) => unsafe { ret_from_fork(prev, next) },
            Root::Secondary(idle) => unsafe { kw_secondary_entry(idle) },
        }
        if unsafe { asyncify_get_state() } != UNWINDING {
            die(match t.root {
                Root::Start => "kw_start returned",
                Root::Fork(..) => "a task returned from ret_from_fork",
                Root::Secondary(_) => "kw_secondary_entry returned",
            });
        }
        unsafe { asyncify_stop_unwind() };
        let (prev, next, is_new, prev_dead) = s.pending.take().unwrap_or_else(|| die("unwound without a switch"));
        s.switches += 1;
        // The task that switched away: known by its kernel pointer from now on.
        let cur = s.current;
        s.tasks[cur].key = prev;
        if prev_dead {
            s.tasks[cur].live = false;
            let b = s.tasks[cur].buf;
            s.free_bufs[s.nfree] = b;
            s.nfree += 1;
        }
        if is_new {
            // A fresh start: an older stack of the same task here never runs again.
            drop_task(next, usize::MAX);
            let i = new_task(Root::Fork(prev, next));
            s.tasks[i].key = next;
            s.current = i;
            rewinding = false;
        } else {
            let i = find(next);
            s.tasks[i].resume = prev;
            s.current = i;
            rewinding = true;
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn wasm_switch_to(prev: i64, next: i64, is_new: i32, prev_dead: i32) -> i64 {
    let s = sched();
    if unsafe { asyncify_get_state() } == REWINDING {
        unsafe { asyncify_stop_rewind() };
        return s.tasks[s.current].resume;
    }
    s.pending = Some((prev, next, is_new != 0, prev_dead != 0));
    let buf = s.tasks[s.current].buf;
    unsafe {
        wr32(buf, (buf + 8) as u32);
        wr32(buf + 4, (buf + STACK_BYTES) as u32);
        asyncify_start_unwind(buf as i32);
    }
    0
}

/// The task started on a fresh stack on another CPU: its old one here never runs again.
#[unsafe(no_mangle)]
pub extern "C" fn wasm_stack_drop(task: i64) {
    let cur = sched().current;
    drop_task(task, cur);
}

#[unsafe(no_mangle)]
pub extern "C" fn wasm_cpu_count() -> i32 { unsafe { CPUS as i32 } }

/// The SMP kernel's word that says its data is in place (2): secondaries check it.
#[unsafe(no_mangle)]
pub extern "C" fn wasm_init_flag() -> i64 { KW_INIT_FLAG as i64 }

/// Start CPU `cpu` on the idle task `idle`: a thread (wasi-threads) that
/// enters kw_secondary_entry. -ENOSYS (-38) when it cannot.
#[unsafe(no_mangle)]
#[allow(static_mut_refs)]
pub extern "C" fn wasm_cpu_start(cpu: i32, idle: i64) -> i32 {
    let c = cpu as usize;
    if cpu < 1 || c >= unsafe { CPUS } || c >= MAX_CPUS || KW_INIT_FLAG == 0 { return -38 }
    if unsafe { rd32(KW_INIT_FLAG) } != 2 { log("[nixonwasm] a CPU before the kernel's data is in place\n"); return -38 }
    let stack = grow(CPU_STACK);
    unsafe { CPU_STACKS[c] = (stack, stack + CPU_STACK) };
    let ts = thread_start(stack, CPU_STACK, THREAD_CPU, c as u32, idle);
    if spawn(ts) > 0 { 0 } else { unsafe { CPU_STACKS[c] = (0, 0) }; -38 }
}

// The start argument of a thread (wasi-threads): a WASIX ThreadStart (64
// bytes, wasm32) at the top of its stack, which wasmer reads (stack_upper
// @0, stack_size @56; wasmtime passes it as it is), and ours in its
// reserved words: what the thread is (@16), its CPU (@20), the idle task (@24).
const THREAD_READER: u32 = 1;
const THREAD_CPU: u32 = 2;
fn thread_start(stack: usize, size: usize, kind: u32, cpu: u32, idle: i64) -> usize {
    let ts = stack + size - 64;
    unsafe {
        for i in (0..64).step_by(4) { wr32(ts + i, 0) }
        wr32(ts, ts as u32);
        wr32(ts + 56, (size - 64) as u32);
        wr32(ts + 16, kind);
        wr32(ts + 20, cpu);
        wr64(ts + 24, idle as u64);
    }
    ts
}

fn spawn(ts: usize) -> i32 {
    #[cfg(feature = "threads")]
    return unsafe { threads::thread_spawn(ts as i32) };
    #[cfg(not(feature = "threads"))]
    { let _ = ts; -1 }
}

// ---------------------------------------------------------------- boot files
struct Files {
    dir: i32,      // the first preopened directory
    initrd: i32,   // the real file, opened at setup
    initrd_open: bool, // the kernel has it open (its fd 4)
    initrd_pos: u64,
    cmdline: [u8; 1024],
    cmdline_len: usize,
}
static mut F: Files = Files { dir: -1, initrd: -1, initrd_open: false, initrd_pos: 0, cmdline: [0; 1024], cmdline_len: 0 };
#[allow(static_mut_refs)]
fn files() -> &'static mut Files { unsafe { &mut F } }

/// fd_read, fd_seek, fd_tell, fd_filestat_get (wasmer refuses rights it does not know).
const RIGHTS_READ: i64 = (1 << 1) | (1 << 2) | (1 << 5) | (1 << 21);
/// Also fd_datasync, fd_write, fd_sync.
const RIGHTS_RW: i64 = RIGHTS_READ | (1 << 0) | (1 << 6) | (1 << 4);

static mut LAST_ERR: i32 = 0;
/// Where the boot files are, under the boot directory's preopen: "" or "boot/"
/// (wasmer mounts `--volume <dir>:/boot` under its "/" preopen).
static mut PREFIX: &str = "";
fn open_rw(name: &str) -> i32 { open_with(name, RIGHTS_RW) }
fn open(name: &str) -> i32 { open_with(name, RIGHTS_READ) }
fn open_with(name: &str, rights: i64) -> i32 {
    let mut path = [0u8; 128];
    let pre = unsafe { PREFIX }.as_bytes();
    let n = pre.len() + name.len();
    if n > path.len() { return -1 }
    path[..pre.len()].copy_from_slice(pre);
    path[pre.len()..n].copy_from_slice(name.as_bytes());
    let mut fd = -1i32;
    let r = unsafe {
        wasi::path_open(files().dir, 1, path.as_ptr() as i32, n as i32, 0, rights, rights, 0, &mut fd as *mut i32 as i32)
    };
    if r != ESUCCESS { unsafe { LAST_ERR = r } -1 } else { fd }
}

fn size_of(fd: i32) -> u64 {
    let mut st = [0u64; 8]; // (WASI wants its structures aligned)
    if unsafe { wasi::fd_filestat_get(fd, st.as_mut_ptr() as i32) } != ESUCCESS { die("filestat") }
    unsafe { rd64(st.as_ptr() as usize + 32) }
}

fn now_ns() -> u64 { let mut t = 0u64; unsafe { wasi::clock_time_get(1, 0, &mut t as *mut u64 as i32) }; t }
fn slow(what: &str, t0: u64) { if DEBUG { let d = now_ns() - t0; if d > 20_000_000 { log("[nixonwasm] slow "); log(what); log_num(" (ms): ", d / 1_000_000); } } }

fn pread(fd: i32, buf: usize, len: usize, off: u64) -> bool {
    let t0 = now_ns();
    let r = pread_inner(fd, buf, len, off);
    slow("pread", t0);
    r
}
fn pread_inner(fd: i32, buf: usize, len: usize, off: u64) -> bool {
    let mut done = 0usize;
    while done < len {
        let iov = [(buf + done) as u32, (len - done) as u32];
        let mut n = 0u32;
        let r = unsafe { wasi::fd_pread(fd, iov.as_ptr() as i32, 1, (off + done as u64) as i64, &mut n as *mut u32 as i32) };
        if r != ESUCCESS || n == 0 { return false }
        done += n as usize;
    }
    true
}

fn setup() {
    let f = files();
    let mut pre = [0u32; 2];
    // The boot directory: the first preopen holding `cmdline` (or `boot/cmdline`).
    let mut c = -1;
    'found: for fd in 3..64 {
        if unsafe { wasi::fd_prestat_get(fd, pre.as_mut_ptr() as i32) } == ESUCCESS && pre[0] == 0 {
            f.dir = fd;
            for p in ["", "boot/"] {
                unsafe { PREFIX = p };
                c = open("cmdline");
                if c >= 0 { break 'found }
            }
        }
    }
    if c < 0 { die("no boot directory with a cmdline (wasmer run --volume <boot>:/boot)") }
    let n = (size_of(c) as usize).min(f.cmdline.len() - 1);
    if !pread(c, f.cmdline.as_mut_ptr() as usize, n, 0) { die("cannot read cmdline") }
    unsafe { wasi::fd_close(c) };
    let mut n = n;
    while n > 0 && (f.cmdline[n - 1] == b'\n' || f.cmdline[n - 1] == b' ') { n -= 1 }
    f.cmdline_len = n;
    // Every file is opened here, before the stdin reader thread starts: under
    // wasmer, a blocking read of stdin holds its file table, and a later
    // path_open or fd_close would wait for the next keystroke.
    f.initrd = open("initrd");
    let root = open("nixos.erofs");
    if root < 0 { log_num("[nixonwasm] nixos.erofs: errno ", unsafe { LAST_ERR } as u64); die("no nixos.erofs in the boot directory") }
    unsafe { DISKS[0] = Disk { fd: root, size: size_of(root), rw: false } }
    // The data disk, if there is one (else: the changes are lost at exit).
    match open_data() {
        Some(data) => unsafe { DISKS[1] = Disk { fd: data, size: size_of(data), rw: true } },
        None => log("[nixonwasm] no data disk: nothing is kept (mount a directory at /data to keep it)\n"),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn _start() {
    // The console's input: a thread of its own reads stdin, blocking (wasi-threads);
    // without threads, a non-blocking stdin, else a zero-timeout poll before each read.
    setup(); // (every file opened first: see setup)
    cpus_from_args();
    let stack = grow(READER_STACK);
    let tid = spawn(thread_start(stack, READER_STACK, THREAD_READER, 0, 0));
    if tid > 0 { unsafe { READER_ON = true } }
    else if unsafe { wasi::fd_fdstat_set_flags(0, 4) } != ESUCCESS { unsafe { STDIN_NB = false } }
    if DEBUG { log_num("[nixonwasm] stdin reader thread: ", tid as u64); }
    log_num("[nixonwasm] booting the kernel (unkernel, interpreted); CPUs: ", unsafe { CPUS } as u64);
    run(Root::Start)
}

// ---------------------------------------------------------------- the kernel's WASI
// Its fds: 0-2 stdio, 3 its "/" (holding only `initrd`), 4 the initrd once opened.
const K_DIR: i32 = 3;
const K_INITRD: i32 = 4;
const ARG0: &[u8] = b"vmlinux\0";

#[unsafe(export_name = "kw_wasi_args_sizes_get")]
pub extern "C" fn k_args_sizes_get(argc: i32, size: i32) -> i32 {
    let f = files();
    unsafe {
        wr32(argc as usize, 2);
        wr32(size as usize, (ARG0.len() + f.cmdline_len + 1) as u32);
    }
    ESUCCESS
}

#[unsafe(export_name = "kw_wasi_args_get")]
pub extern "C" fn k_args_get(argv: i32, buf: i32) -> i32 {
    let f = files();
    let (argv, buf) = (argv as usize, buf as usize);
    unsafe {
        ptr::copy_nonoverlapping(ARG0.as_ptr(), buf as *mut u8, ARG0.len());
        let b2 = buf + ARG0.len();
        ptr::copy_nonoverlapping(f.cmdline.as_ptr(), b2 as *mut u8, f.cmdline_len);
        *((b2 + f.cmdline_len) as *mut u8) = 0;
        wr32(argv, buf as u32);
        wr32(argv + 4, b2 as u32);
    }
    ESUCCESS
}

#[unsafe(export_name = "kw_wasi_clock_time_get")]
pub extern "C" fn k_clock_time_get(id: i32, precision: i64, time: i32) -> i32 {
    stat_tick();
    unsafe { wasi::clock_time_get(id, precision, time) }
}

#[unsafe(export_name = "kw_wasi_random_get")]
pub extern "C" fn k_random_get(buf: i32, len: i32) -> i32 { let t0 = now_ns(); let r = unsafe { wasi::random_get(buf, len) }; slow("random_get", t0); r }

#[unsafe(export_name = "kw_wasi_proc_exit")]
pub extern "C" fn k_proc_exit(code: i32) {
    if code == 253 { log("\n[nixonwasm] kernel panic\n") } else { log_num("\n[nixonwasm] the kernel halted: ", code as u64) }
    log_num("[nixonwasm] task switches: ", sched().switches);
    unsafe { wasi::proc_exit(code) }
}

#[unsafe(export_name = "kw_wasi_sched_yield")]
pub extern "C" fn k_sched_yield() -> i32 { ESUCCESS }

#[unsafe(export_name = "kw_wasi_fd_write")]
pub extern "C" fn k_fd_write(fd: i32, iovs: i32, n: i32, nwritten: i32) -> i32 {
    if fd != 1 && fd != 2 { return EBADF }
    let t0 = now_ns();
    let r = unsafe { wasi::fd_write(fd, iovs, n, nwritten) };
    slow("fd_write", t0);
    r
}

static mut C_STDIN: u64 = 0;
static mut C_POLL: u64 = 0;
static mut C_CLOCK: u64 = 0;
static mut NEXT_STAT: u64 = 0;
/// Every ~10 s (DEBUG): how often the kernel calls us.
fn stat_tick() {
    unsafe { C_CLOCK += 1 }
    if !DEBUG || unsafe { C_CLOCK } % 4096 != 0 { return }
    let mut t = 0u64;
    unsafe { wasi::clock_time_get(1, 0, &mut t as *mut u64 as i32) };
    if t < unsafe { NEXT_STAT } { return }
    unsafe { NEXT_STAT = t + 10_000_000_000 }
    log_num("[nixonwasm] t(s)=", t / 1_000_000_000);
    log_num("  clock calls ", unsafe { C_CLOCK });
    log_num("  stdin reads ", unsafe { C_STDIN });
    log_num("  idle polls ", unsafe { C_POLL });
    log_num("  task switches ", sched().switches);
}

// ---- the console's input
// With threads: the reader thread (nixonwasm_thread_main) appends to RING,
// this thread takes from it (single producer, single consumer; volatile
// accesses on the shared memory).
const RING_SIZE: usize = 65536;
const READER_STACK: usize = 256 * 1024;
static mut RING: [u8; RING_SIZE] = [0; RING_SIZE];
static mut RING_HEAD: usize = 0; // bytes written (by the reader)
static mut RING_TAIL: usize = 0; // bytes taken (here)
static mut READER_ON: bool = false;
static mut READER_EOF: bool = false;

#[cfg(feature = "threads")]
mod threads {
    #[link(wasm_import_module = "wasi")]
    unsafe extern "C" {
        #[link_name = "thread-spawn"]
        pub fn thread_spawn(start_arg: i32) -> i32;
    }
}

#[allow(static_mut_refs)]
fn pump_ring() -> bool {
    unsafe {
        let head = ptr::read_volatile(&raw const RING_HEAD);
        let tail = RING_TAIL;
        if head == tail {
            if ptr::read_volatile(&raw const READER_EOF) { STDIN_EOF = true }
            return false;
        }
        let n = (head - tail).min(INBUF.len());
        for i in 0..n { INBUF[i] = ptr::read_volatile(&raw const RING[(tail + i) % RING_SIZE]) }
        ptr::write_volatile(&raw mut RING_TAIL, tail + n);
        IN_POS = 0;
        IN_LEN = n;
    }
    raise_irq(IRQ_CONSOLE);
    true
}

#[cfg(feature = "threads")]
/// The stdin reader thread (wasi_thread_start, added by threadify.mjs, sets
/// its stack, then calls this): blocking reads into RING until EOF.
#[unsafe(no_mangle)]
#[allow(static_mut_refs)]
pub extern "C" fn nixonwasm_thread_main(_tid: i32, arg: i32) {
    // A CPU (wasm_cpu_start), or the stdin reader.
    let ts = arg as usize;
    if unsafe { rd32(ts + 16) } == THREAD_CPU {
        run(Root::Secondary(unsafe { rd64(ts + 24) } as i64));
    }
    let mut buf = [0u8; 1024];
    loop {
        let iov = [buf.as_mut_ptr() as u32, buf.len() as u32];
        let mut n = 0u32;
        let r = unsafe { wasi::fd_read(0, iov.as_ptr() as i32, 1, &mut n as *mut u32 as i32) };
        if r != ESUCCESS || n == 0 {
            unsafe { ptr::write_volatile(&raw mut READER_EOF, true) };
            return;
        }
        for &b in &buf[..n as usize] {
            unsafe {
                let head = RING_HEAD;
                while head - ptr::read_volatile(&raw const RING_TAIL) >= RING_SIZE { sleep_ns(10_000_000) }
                ptr::write_volatile(&raw mut RING[head % RING_SIZE], b);
                ptr::write_volatile(&raw mut RING_HEAD, head + 1);
            }
        }
    }
}

// stdin is never polled nor read blocking: wasmer answers a poll on an
// empty pipe with a blocking read on one of its worker threads, and the
// guest's next WASI calls wait behind it (the boot stalled ~2 minutes).
// It is non-blocking (set at start) and read into a buffer here, between
// slices of the kernel's idle waits; its arrival raises the console IRQ.
static mut INBUF: [u8; 4096] = [0; 4096];
static mut IN_POS: usize = 0;
static mut IN_LEN: usize = 0;
static mut STDIN_EOF: bool = false;
/// stdin accepted O_NONBLOCK (wasmer); else (wasmtime) a zero-timeout poll says when to read.
static mut STDIN_NB: bool = true;

/// Is stdin readable now (a poll with a zero timeout; wasmtime answers it without blocking)?
fn stdin_ready() -> bool {
    let mut subs = [0u64; 12];
    let mut evs = [0u64; 8];
    let s = subs.as_mut_ptr() as usize;
    unsafe {
        wr64(s, 1);
        *((s + 8) as *mut u8) = 1; // fd_read
        wr32(s + 16, 0);
        wr64(s + 48, 2);
        *((s + 56) as *mut u8) = 0; // clock, now
        wr32(s + 64, 1);
        wr64(s + 72, 0);
        wr16(s + 88, 0);
    }
    let mut n = 0u32;
    if unsafe { wasi::poll_oneoff(s as i32, evs.as_mut_ptr() as i32, 2, &mut n as *mut u32 as i32) } != ESUCCESS { return false }
    let e = evs.as_ptr() as usize;
    (0..n as usize).any(|i| unsafe { rd64(e + 32 * i) == 1 && rd32(e + 32 * i + 8) & 0xffff == 0 })
}

#[allow(static_mut_refs)]
fn pump_stdin() -> bool {
    unsafe {
        if IN_POS < IN_LEN { return true }
        if READER_ON { return pump_ring() }
        if STDIN_EOF { return false }
        if !STDIN_NB && !stdin_ready() { return false }
        let iov = [INBUF.as_mut_ptr() as u32, INBUF.len() as u32];
        let mut n = 0u32;
        let r = wasi::fd_read(0, iov.as_ptr() as i32, 1, &mut n as *mut u32 as i32);
        if r != ESUCCESS { return false } // EAGAIN: nothing yet
        if n == 0 { STDIN_EOF = true; return false }
        IN_POS = 0;
        IN_LEN = n as usize;
    }
    raise_irq(IRQ_CONSOLE);
    true
}

#[unsafe(export_name = "kw_wasi_fd_read")]
#[allow(static_mut_refs)]
pub extern "C" fn k_fd_read(fd: i32, iovs: i32, n: i32, nread: i32) -> i32 {
    let f = files();
    match fd {
        0 => {
            unsafe { C_STDIN += 1 }
            if !pump_stdin() { return EAGAIN }
            let mut total = 0usize;
            unsafe {
                for i in 0..n as usize {
                    let (p, len) = (rd32(iovs as usize + 8 * i) as usize, rd32(iovs as usize + 8 * i + 4) as usize);
                    let take = len.min(IN_LEN - IN_POS);
                    ptr::copy_nonoverlapping(INBUF.as_ptr().add(IN_POS), p as *mut u8, take);
                    IN_POS += take;
                    total += take;
                    if IN_POS == IN_LEN { break }
                }
                wr32(nread as usize, total as u32);
            }
            ESUCCESS
        }
        K_INITRD if f.initrd_open => {
            let mut total = 0u32;
            for i in 0..n as usize {
                let (p, len) = unsafe { (rd32(iovs as usize + 8 * i) as usize, rd32(iovs as usize + 8 * i + 4) as usize) };
                let iov = [p as u32, len as u32];
                let mut got = 0u32;
                let r = unsafe { wasi::fd_pread(f.initrd, iov.as_ptr() as i32, 1, f.initrd_pos as i64, &mut got as *mut u32 as i32) };
                if r != ESUCCESS { return r }
                f.initrd_pos += got as u64;
                total += got;
                if (got as usize) < len { break }
            }
            unsafe { wr32(nread as usize, total) };
            ESUCCESS
        }
        _ => EBADF,
    }
}

#[unsafe(export_name = "kw_wasi_fd_close")]
pub extern "C" fn k_fd_close(fd: i32) -> i32 {
    let f = files();
    if fd == K_INITRD && f.initrd_open {
        f.initrd_open = false; // (the real file stays open: see setup)
        return ESUCCESS;
    }
    EBADF
}

#[unsafe(export_name = "kw_wasi_fd_filestat_get")]
pub extern "C" fn k_fd_filestat_get(fd: i32, buf: i32) -> i32 {
    let f = files();
    let b = buf as usize;
    unsafe { for j in (0..64).step_by(8) { wr64(b + j, 0) } }
    let (ty, size) = match fd {
        0..=2 => (2u8, 0u64), // character device
        K_DIR => (3, 0),      // directory
        K_INITRD if f.initrd_open => (4, size_of(f.initrd)),
        _ => return EBADF,
    };
    unsafe {
        *((b + 16) as *mut u8) = ty;
        wr64(b + 24, 1);
        wr64(b + 32, size);
    }
    ESUCCESS
}

#[unsafe(export_name = "kw_wasi_fd_prestat_get")]
pub extern "C" fn k_fd_prestat_get(fd: i32, buf: i32) -> i32 {
    if fd != K_DIR { return EBADF }
    unsafe {
        wr32(buf as usize, 0);
        wr32(buf as usize + 4, 1); // "/"
    }
    ESUCCESS
}

#[unsafe(export_name = "kw_wasi_path_open")]
pub extern "C" fn k_path_open(dirfd: i32, _df: i32, path: i32, len: i32, oflags: i32, _rb: i64, _ri: i64, _ff: i32, opened: i32) -> i32 {
    let f = files();
    if dirfd != K_DIR { return if dirfd <= 2 { ENOTDIR } else { EBADF } }
    if oflags & 9 != 0 { return EROFS }
    let name = unsafe { core::slice::from_raw_parts(path as usize as *const u8, len as usize) };
    let mut name = name;
    while let [b'.', b'/', rest @ ..] | [b'/', rest @ ..] = name { name = rest }
    if name != b"initrd" { return ENOENT }
    if oflags & 2 != 0 { return ENOTDIR }
    if f.initrd < 0 { return ENOENT }
    f.initrd_open = true;
    f.initrd_pos = 0;
    unsafe { wr32(opened as usize, K_INITRD as u32) };
    ESUCCESS
}

/// The kernel's idle wait: until one of its clocks is due or the console
/// has input (a slice of at most 20 ms at a time, then stdin is read).
#[unsafe(export_name = "kw_wasi_poll_oneoff")]
#[allow(static_mut_refs)]
pub extern "C" fn k_poll_oneoff(inp: i32, out: i32, nsubs: i32, nevents: i32) -> i32 {
    unsafe { C_POLL += 1 }
    if nsubs <= 0 || nsubs > 16 { return EINVAL }
    let n = nsubs as usize;
    let inp = inp as usize;
    // Each clock subscription's deadline, absolute in its clock.
    let mut deadline = [u64::MAX; 16];
    for i in 0..n {
        let b = inp + 48 * i;
        if unsafe { *((b + 8) as *const u8) } == 0 {
            let (clk, to, fl) = unsafe { (rd32(b + 16), rd64(b + 24), *((b + 40) as *const u16)) };
            deadline[i] = if fl & 1 != 0 { to } else { clock(clk).saturating_add(to) };
        }
    }
    loop {
        let input = pump_stdin();
        // The network's frames for the guest wake it too (their IRQ is raised).
        #[cfg(feature = "net")]
        let input = net::tick() | input;
        // What is ready now.
        let mut k = 0usize;
        let mut wait = SLICE_NS;
        for i in 0..n {
            let b = inp + 48 * i;
            let tag = unsafe { *((b + 8) as *const u8) };
            let (ready, err) = match tag {
                0 => {
                    let now = clock(unsafe { rd32(b + 16) });
                    if now < deadline[i] { wait = wait.min(deadline[i] - now) }
                    (now >= deadline[i], 0u16)
                }
                1 if unsafe { rd32(b + 16) } == 0 => (input, 0),
                _ => (true, EBADF as u16),
            };
            if !ready { continue }
            let e = out as usize + 32 * k;
            unsafe {
                for j in (0..32).step_by(8) { wr64(e + j, 0) }
                wr64(e, rd64(b));
                wr16(e + 8, err);
                *((e + 10) as *mut u8) = tag;
                if tag == 1 && err == 0 { wr64(e + 16, (IN_LEN - IN_POS) as u64) }
            }
            k += 1;
        }
        if k > 0 || input {
            unsafe { wr32(nevents as usize, k as u32) };
            return ESUCCESS;
        }
        // Asleep until the next deadline or slice, or until another CPU (or the
        // host) raises one of CPU 0's interrupts.
        if unsafe { rd32(IRQ_ADDR) } != 0 { unsafe { wr32(nevents as usize, k as u32) }; return ESUCCESS }
        nixonwasm_wait32(IRQ_ADDR as i32, 0, wait as i64);
    }
}

const SLICE_NS: u64 = 20_000_000;

fn clock(id: u32) -> u64 {
    let mut t = 0u64;
    unsafe { wasi::clock_time_get(id as i32, 1, &mut t as *mut u64 as i32) };
    t
}

/// A real wait on one relative monotonic clock (nothing else subscribed).
fn sleep_ns(ns: u64) {
    let mut sub = [0u64; 6];
    let mut ev = [0u64; 4];
    let s = sub.as_mut_ptr() as usize;
    unsafe {
        wr64(s, 0);
        *((s + 8) as *mut u8) = 0;  // clock
        wr32(s + 16, 1);            // CLOCK_MONOTONIC
        wr64(s + 24, ns);
        wr64(s + 32, 0);
        wr16(s + 40, 0);            // relative
    }
    let mut got = 0u32;
    unsafe { wasi::poll_oneoff(s as i32, ev.as_mut_ptr() as i32, 1, &mut got as *mut u32 as i32) };
}

fn raise_irq(bits: u32) {
    atomic_or(IRQ_ADDR as i32, bits as i32)
}

// Atomics: this crate is built without the atomics feature (its core is not),
// so threadify.mjs replaces these two bodies with the real instructions
// (i32.atomic.rmw.or; memory.atomic.wait32) once the memory is shared. As
// they are (one thread, unshared memory): plain code.
#[unsafe(no_mangle)]
#[inline(never)]
pub extern "C" fn nixonwasm_atomic_or(addr: i32, bits: i32) {
    unsafe { ptr::write_volatile(addr as usize as *mut u32, ptr::read_volatile(addr as usize as *const u32) | bits as u32) }
}
#[unsafe(no_mangle)]
#[inline(never)]
pub extern "C" fn nixonwasm_wait32(addr: i32, expected: i32, timeout_ns: i64) -> i32 {
    if unsafe { ptr::read_volatile(addr as usize as *const i32) } != expected { return 1 }
    sleep_ns(timeout_ns as u64);
    2
}
fn atomic_or(addr: i32, bits: i32) { nixonwasm_atomic_or(addr, bits) }

/// The arguments: `--cpus N` (default 4 with threads, at most 16; 1 without),
/// `--forward H:G` and `--listen-any` (net.rs).
#[allow(static_mut_refs)]
fn cpus_from_args() {
    let mut want = if cfg!(all(feature = "threads", feature = "smp")) { 4 } else { 1 };
    let (mut argc, mut size) = (0u32, 0u32);
    unsafe { wasi::args_sizes_get(&mut argc as *mut u32 as i32, &mut size as *mut u32 as i32) };
    if argc <= 32 && size <= 4096 {
        let mut argv = [0u32; 32];
        let mut buf = [0u8; 4096];
        unsafe { wasi::args_get(argv.as_mut_ptr() as i32, buf.as_mut_ptr() as i32) };
        let arg = |i: usize| { let p = argv[i] as usize; let s = unsafe { core::slice::from_raw_parts(p as *const u8, 512) }; &s[..s.iter().position(|&c| c == 0).unwrap_or(0)] };
        for i in 0..argc as usize {
            if arg(i) == b"--cpus" && i + 1 < argc as usize {
                want = parse_bytes(arg(i + 1)).unwrap_or(want);
            }
            // --forward H:G (the network's port forwarding), --listen-any.
            #[cfg(feature = "net")]
            if arg(i) == b"--forward" && i + 1 < argc as usize {
                let v = arg(i + 1);
                if let Some(c) = v.iter().position(|&x| x == b':') {
                    if let (Some(h), Some(g)) = (parse_port(&v[..c]), parse_port(&v[c + 1..])) { net::forward(h, g) }
                }
            }
            #[cfg(feature = "net")]
            if arg(i) == b"--listen-any" { net::listen_any() }
            // --kernel-arg A: appended to the kernel's command line (the guest reads
            // /proc/cmdline: e.g. nixontab.basic_auth=user:password for the nested demo).
            if arg(i) == b"--kernel-arg" && i + 1 < argc as usize {
                let f = files();
                let a = arg(i + 1);
                if f.cmdline_len + 1 + a.len() < f.cmdline.len() {
                    f.cmdline[f.cmdline_len] = b' ';
                    f.cmdline[f.cmdline_len + 1..f.cmdline_len + 1 + a.len()].copy_from_slice(a);
                    f.cmdline_len += 1 + a.len();
                }
            }
        }
    }
    if !cfg!(all(feature = "threads", feature = "smp")) { want = 1 }
    unsafe { CPUS = want.clamp(1, MAX_CPUS) }
}
#[allow(dead_code)]
fn parse_port(b: &[u8]) -> Option<u16> {
    if b.is_empty() || b.len() > 5 || !b.iter().all(u8::is_ascii_digit) { return None }
    let n = b.iter().fold(0u32, |n, &c| n * 10 + (c - b'0') as u32);
    if n == 0 || n > 65535 { None } else { Some(n as u16) }
}
fn parse_bytes(b: &[u8]) -> Option<usize> {
    if b.is_empty() || b.len() > 3 || !b.iter().all(u8::is_ascii_digit) { return None }
    Some(b.iter().fold(0, |n, &c| n * 10 + (c - b'0') as usize))
}

// ---------------------------------------------------------------- unkernel's host functions
#[unsafe(no_mangle)]
pub extern "C" fn wasm_snapshot_point(_r: i32, _b: i64, _m: i64, _bits: i64) -> i32 { -16 }
#[unsafe(no_mangle)]
pub extern "C" fn wasm_dump_stacktrace(buf: i64, max: i64) {
    if max > 0 { unsafe { *(buf as usize as *mut u8) = 0 } }
}
#[unsafe(no_mangle)]
pub extern "C" fn wasm_driver_console_size() -> i32 { ((24 << 16) | 80) as i32 }

// Block devices (unkernel's ABI): wda = the distro image (read-only),
// wdb = the data disk (read-write, persistent). Requests:
// u32 dev, u32 op, u64 sector, u64 bytes, u32 nseg, i32 status @28, segs @32 (u64 addr, u64 len).
// Every request completes here, synchronously (0).
#[derive(Clone, Copy)]
struct Disk { fd: i32, size: u64, rw: bool }
static mut DISKS: [Disk; 2] = [Disk { fd: -1, size: 0, rw: false }; 2];
#[allow(static_mut_refs)]
fn disk(dev: i32) -> Option<Disk> {
    let d = *unsafe { DISKS.get(dev as usize)? };
    if d.fd < 0 { None } else { Some(d) }
}

const F_RO: u32 = 1;
const F_FLUSH: u32 = 2;

#[unsafe(no_mangle)]
pub extern "C" fn wasm_driver_block_info(dev: i32, info: i64) -> i32 {
    let Some(d) = disk(dev) else { return ENODEV };
    let p = info as usize;
    unsafe {
        wr64(p, d.size);
        wr32(p + 8, if d.rw { F_FLUSH } else { F_RO });
        wr32(p + 12, 512);
    }
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn wasm_driver_block_submit(req: i64) -> i32 {
    let p = req as usize;
    let (dev, op, off, bytes, nseg) = unsafe { (rd32(p) as i32, rd32(p + 4), rd64(p + 8) * 512, rd64(p + 16), rd32(p + 24)) };
    let Some(d) = disk(dev) else { return ENODEV };
    let seg = |i: usize| unsafe { (rd64(p + 32 + 16 * i) as usize, rd64(p + 32 + 16 * i + 8) as usize) };
    match op {
        0 | 1 => {
            if off + bytes > d.size { return EIO }
            if op == 1 && !d.rw { return -30 } // EROFS
            let mut o = off;
            for i in 0..nseg as usize {
                let (a, l) = seg(i);
                let ok = if op == 0 { pread(d.fd, a, l, o) } else { pwrite(d.fd, a, l, o) };
                if !ok { return EIO }
                o += l as u64;
            }
            0
        }
        2 => {
            if d.rw && unsafe { wasi::fd_datasync(d.fd) } != ESUCCESS { return EIO }
            0
        }
        _ => EOPNOTSUPP, // discard, write zeroes: not offered
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn wasm_driver_block_reap() -> i64 { 0 }

fn pwrite(fd: i32, buf: usize, len: usize, off: u64) -> bool {
    let mut done = 0usize;
    while done < len {
        let iov = [(buf + done) as u32, (len - done) as u32];
        let mut n = 0u32;
        let r = unsafe { wasi::fd_pwrite(fd, iov.as_ptr() as i32, 1, (off + done as u64) as i64, &mut n as *mut u32 as i32) };
        if r != ESUCCESS || n == 0 { return false }
        done += n as usize;
    }
    true
}

// No JIT: kwemu interprets.
#[unsafe(no_mangle)]
pub extern "C" fn kw_host_jit_caps() -> i32 { 0 }
#[unsafe(no_mangle)]
pub extern "C" fn kw_host_jit_free(_: i32) {}
#[unsafe(no_mangle)]
pub extern "C" fn kw_host_jit_compile(_: i64, _: i64, _: i32, _: i32) -> i32 { -1 }

// Absent devices: their init answers -ENODEV, so the kernel registers nothing
// and never calls the rest (which would be a bug: we stop).
macro_rules! absent {
    ($($name:ident($($a:ident: $t:ty),*) -> $r:ty = $v:expr;)*) => {$(
        #[unsafe(no_mangle)]
        pub extern "C" fn $name($($a: $t),*) -> $r { $(let _ = $a;)* $v }
    )*};
}
fn not_here(what: &str) -> ! { die(what) }
absent! {
    wasm_driver_fb_init() -> i64 = ENODEV as i64;
    wasm_driver_fb_mode() -> i32 = not_here("fb_mode");
    wasm_driver_fb_attach(a: i64, b: i32, c: i32, d: i32, e: i32) -> i32 = not_here("fb_attach");
    wasm_driver_virtio_init(a: i32) -> i32 = ENODEV;
    wasm_driver_virtio_features(a: i32) -> i64 = 0;
    wasm_driver_virtio_set_features(a: i32, b: i64) -> i32 = ENODEV;
    wasm_driver_virtio_queue_max(a: i32, b: i32) -> i32 = 0;
    wasm_driver_virtio_queue_set(a: i32, b: i32, c: i32, d: i64, e: i64, f: i64) -> i32 = ENODEV;
    wasm_driver_virtio_interrupt(a: i32) -> i32 = 0;
    wasm_driver_serial_init() -> i32 = ENODEV;
    wasm_driver_serial_status(a: i32) -> i32 = 0;
    wasm_driver_serial_read(a: i32, b: i64, c: i32) -> i32 = ENODEV;
    wasm_driver_serial_write(a: i32, b: i64, c: i32) -> i32 = ENODEV;
    wasm_driver_serial_open(a: i32) -> i32 = ENODEV;
    wasm_driver_shm_init(a: i32) -> i32 = ENODEV;
    wasm_driver_shm_request(a: i64, b: i32) -> i32 = ENODEV;
    wasm_driver_usb_init() -> i32 = ENODEV;
    wasm_driver_usb_port(a: i32) -> i32 = 0;
    wasm_driver_usb_port_op(a: i32, b: i32) -> i32 = ENODEV;
    wasm_driver_usb_reap(a: i64, b: i32) -> i32 = 0;
    wasm_driver_usb_changed() -> i32 = 0;
    wasm_driver_usb_submit(a: i64) -> i32 = ENODEV;
    wasm_driver_input_init() -> i64 = ENODEV as i64;
    wasm_driver_input_read(a: i64, b: i64) -> i64 = 0;
    wasm_driver_camera_init() -> i64 = ENODEV as i64;
    wasm_driver_camera_frame(a: i64, b: i64, c: i64, d: i64) -> i64 = ENODEV as i64;
    wasm_driver_bt_init() -> i32 = ENODEV;
    wasm_driver_bt_status() -> i32 = 0;
    wasm_driver_bt_info(a: i32) -> i32 = ENODEV;
    wasm_driver_bt_rx_len(a: i32) -> i32 = 0;
    wasm_driver_bt_recv(a: i32, b: i64, c: i32) -> i32 = ENODEV;
    wasm_driver_bt_open(a: i32) -> i32 = ENODEV;
    wasm_driver_bt_send(a: i32, b: i64, c: i32) -> i32 = ENODEV;
    wasm_driver_sound_init() -> i64 = ENODEV as i64;
    wasm_driver_sound_read(a: i64, b: i64) -> i64 = ENODEV as i64;
    wasm_driver_sound_write(a: i64, b: i64) -> i64 = ENODEV as i64;
    wasm_driver_vsock_init(a: i32, b: i32) -> i32 = ENODEV;
    wasm_driver_vsock_send(a: i64, b: i64, c: i32) -> i32 = ENODEV;
    wasm_driver_vsock_rx_len() -> i32 = 0;
    wasm_driver_vsock_recv(a: i64, b: i32) -> i32 = 0;
    wasm_driver_vsock_keep(a: i32, b: i32) -> i32 = 0;
}
// Ones with no result.
#[unsafe(no_mangle)] pub extern "C" fn wasm_driver_virtio_config(_: i32, _: i32, _: i64, _: i32, _: i32) {}
#[unsafe(no_mangle)] pub extern "C" fn wasm_driver_virtio_status(_: i32, _: i32) {}
#[unsafe(no_mangle)] pub extern "C" fn wasm_driver_virtio_notify(_: i32, _: i32) {}
#[unsafe(no_mangle)] pub extern "C" fn wasm_driver_serial_set_signals(_: i32, _: i32) {}
#[unsafe(no_mangle)] pub extern "C" fn wasm_driver_serial_close(_: i32) {}
#[unsafe(no_mangle)] pub extern "C" fn wasm_driver_serial_config(_: i32, _: i32, _: i32) {}
#[unsafe(no_mangle)] pub extern "C" fn wasm_driver_shm_reply(_: i32, _: i32) {}
#[unsafe(no_mangle)] pub extern "C" fn wasm_driver_shm_detach(_: i32) {}
#[unsafe(no_mangle)] pub extern "C" fn wasm_driver_shm_attach(_: i32, _: i32, _: i32, _: i64, _: i64, _: i32) {}
#[unsafe(no_mangle)] pub extern "C" fn wasm_driver_usb_cancel(_: i32) {}
#[unsafe(no_mangle)] pub extern "C" fn wasm_driver_input_state(_: i32) {}
#[unsafe(no_mangle)] pub extern "C" fn wasm_driver_camera_stream(_: i32, _: i32, _: i32, _: i32, _: i32, _: i32, _: i32) {}
#[unsafe(no_mangle)] pub extern "C" fn wasm_driver_bt_close(_: i32) {}
#[unsafe(no_mangle)] pub extern "C" fn wasm_driver_sound_capture_event(_: i32, _: i32, _: i32, _: i32) {}
#[unsafe(no_mangle)] pub extern "C" fn wasm_driver_sound_event(_: i32, _: i32, _: i32, _: i32) {}

// The NIC: the user-mode gateway (net.rs, feature "net": WASIX sockets), else absent.
#[unsafe(no_mangle)]
pub extern "C" fn wasm_driver_net_init(mac: i64) -> i64 {
    #[cfg(feature = "net")]
    return net::net_init(mac);
    #[cfg(not(feature = "net"))]
    { let _ = mac; ENODEV as i64 }
}
#[unsafe(no_mangle)]
pub extern "C" fn wasm_driver_net_send(buf: i64, len: i64) -> i64 {
    #[cfg(feature = "net")]
    return net::net_send(buf, len);
    #[cfg(not(feature = "net"))]
    { let _ = (buf, len); ENODEV as i64 }
}
#[unsafe(no_mangle)]
pub extern "C" fn wasm_driver_net_rx_len() -> i64 {
    #[cfg(feature = "net")]
    return net::net_rx_len();
    #[cfg(not(feature = "net"))]
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn wasm_driver_net_recv(buf: i64, max: i64) -> i64 {
    #[cfg(feature = "net")]
    return net::net_recv(buf, max);
    #[cfg(not(feature = "net"))]
    { let _ = (buf, max); 0 }
}

// ---------------------------------------------------------------- the data disk
/// A path under a preopen, raw (no boot prefix): the fd, or -1.
fn open_at(dir: i32, path: &[u8], oflags: i32, rights: i64) -> i32 {
    let mut fd = -1i32;
    let r = unsafe { wasi::path_open(dir, 1, path.as_ptr() as i32, path.len() as i32, oflags, rights, rights, 0, &mut fd as *mut i32 as i32) };
    if r != ESUCCESS { unsafe { LAST_ERR = r } -1 } else { fd }
}

const O_CREAT: i32 = 1;
const O_DIRECTORY: i32 = 2;
const O_EXCL: i32 = 4;
/// Read-write, and set its size.
const RIGHTS_DATA: i64 = RIGHTS_RW | (1 << 22);
const DATA_BYTES: u64 = 4 << 30;
static mut BLOCK: [u8; 65536] = [0; 65536];

/// The data disk (wda's companion, /data in the guest: the user's state and
/// the Nix store cache): `data.img` in a `data/` directory the user mounted
/// (`wasmer run … --volume <dir>:/data`), made there from the template
/// (boot/datadisk.kwsparse, unkernel's, gunzipped at build) the first time;
/// else `data.img` next to the boot files (build-wasmer.sh's mkdata.mjs).
/// None: the changes are lost at exit.
fn open_data() -> Option<i32> {
    let mut pre = [0u32; 2];
    for dir in 3..64 {
        if unsafe { wasi::fd_prestat_get(dir, pre.as_mut_ptr() as i32) } != ESUCCESS || pre[0] != 0 { continue }
        let fd = open_at(dir, b"data/data.img", 0, RIGHTS_DATA);
        if fd >= 0 { return Some(fd) }
        let d = open_at(dir, b"data", O_DIRECTORY, RIGHTS_READ);
        if d < 0 { continue }
        unsafe { wasi::fd_close(d) };
        let fd = open_at(dir, b"data/data.img", O_CREAT | O_EXCL, RIGHTS_DATA);
        if fd < 0 { log_num("[nixonwasm] cannot make data/data.img: errno ", unsafe { LAST_ERR } as u64); continue }
        if make_data(fd) { return Some(fd) }
        unsafe { wasi::fd_close(fd) };
        return None;
    }
    let fd = open_rw("data.img");
    if fd >= 0 { Some(fd) } else { None }
}

/// A new data disk: the template's blocks, in a sparse file of DATA_BYTES
/// (the base initramfs grows its ext4 to the disk).
#[allow(static_mut_refs)]
fn make_data(out: i32) -> bool {
    let t = open("datadisk.kwsparse");
    if t < 0 { log("[nixonwasm] no datadisk.kwsparse in the boot files\n"); return false }
    let mut h = [0u8; 24];
    if !pread(t, h.as_mut_ptr() as usize, 24, 0) || &h[0..8] != b"KWSPARS1" { log("[nixonwasm] datadisk.kwsparse: not a kwsparse image\n"); return false }
    let size = u64::from_le_bytes(h[8..16].try_into().unwrap());
    let bs = u32::from_le_bytes(h[16..20].try_into().unwrap()) as usize;
    let n = u32::from_le_bytes(h[20..24].try_into().unwrap()) as u64;
    if bs == 0 || bs > 65536 { return false }
    let total = size.max(DATA_BYTES);
    if unsafe { wasi::fd_filestat_set_size(out, total as i64) } != ESUCCESS { log("[nixonwasm] data.img: cannot set its size\n"); return false }
    let data_at = 24 + 8 * n;
    for i in 0..n {
        let mut ix = [0u8; 8];
        if !pread(t, ix.as_mut_ptr() as usize, 8, 24 + 8 * i) { return false }
        let block = u64::from_le_bytes(ix);
        let buf = unsafe { BLOCK.as_mut_ptr() } as usize;
        if !pread(t, buf, bs, data_at + i * bs as u64) { return false }
        if !pwrite(out, buf, bs, block * bs as u64) { return false }
    }
    unsafe { wasi::fd_close(t) };
    log_num("[nixonwasm] data/data.img made (GiB): ", total >> 30);
    true
}
