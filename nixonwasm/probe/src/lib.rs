//! Checks WASIX sockets under wasmer: (1) resolve + connect + send + recv
//! (outbound, see git history), (2) bind + listen + non-blocking accept
//! (inbound). Layouts: addr_port = tag u8 @0, port u16 LE @2, octets @4 (20 bytes).
#![no_std]

#[link(wasm_import_module = "wasi_snapshot_preview1")]
unsafe extern "C" {
    fn fd_write(fd: i32, iovs: i32, n: i32, nw: i32) -> i32;
    fn sock_send(fd: i32, iovs: i32, n: i32, flags: i32, sent: i32) -> i32;
    fn sock_accept(fd: i32, flags: i32, ro_fd: i32) -> i32;
    fn fd_fdstat_set_flags(fd: i32, flags: i32) -> i32;
    fn poll_oneoff(subs: i32, evs: i32, n: i32, got: i32) -> i32;
    fn proc_exit(c: i32) -> !;
}
#[link(wasm_import_module = "wasix_32v1")]
unsafe extern "C" {
    fn sock_open(af: i32, ty: i32, proto: i32, fd: i32) -> i32;
    fn sock_bind(fd: i32, addr: i32) -> i32;
    fn sock_listen(fd: i32, backlog: i32) -> i32;
}

fn out(s: &[u8]) { let iov = [s.as_ptr() as u32, s.len() as u32]; let mut n = 0u32; unsafe { fd_write(1, iov.as_ptr() as i32, 1, &mut n as *mut u32 as i32) }; }
fn num(v: i64) { if v < 0 { out(b"-"); } let mut v = v.unsigned_abs(); let mut b = [0u8; 20]; let mut i = 20; loop { i -= 1; b[i] = b'0' + (v % 10) as u8; v /= 10; if v == 0 { break } } out(&b[i..]); }
#[panic_handler] fn p(_: &core::panic::PanicInfo) -> ! { unsafe { proc_exit(9) } }
fn sleep_ms(ms: u64) {
    let mut sub = [0u64; 6]; let mut ev = [0u64; 4]; let mut got = 0u32;
    let s = sub.as_mut_ptr() as *mut u8;
    unsafe { *s.add(8) = 0; *(s.add(16) as *mut u32) = 1; *(s.add(24) as *mut u64) = ms * 1_000_000; poll_oneoff(s as i32, ev.as_mut_ptr() as i32, 1, &mut got as *mut u32 as i32) };
}

#[unsafe(no_mangle)]
pub extern "C" fn _start() {
    let mut fd = -1i32;
    out(b"sock_open "); num(unsafe { sock_open(1, 1, 6, &mut fd as *mut i32 as i32) } as i64); out(b" fd "); num(fd as i64); out(b"\n");
    let mut a = [0u8; 20];
    a[0] = 1; a[2..4].copy_from_slice(&18765u16.to_le_bytes()); a[4..8].copy_from_slice(&[127, 0, 0, 1]);
    out(b"sock_bind "); num(unsafe { sock_bind(fd, a.as_ptr() as i32) } as i64); out(b"\n");
    out(b"sock_listen "); num(unsafe { sock_listen(fd, 16) } as i64); out(b"\n");
    out(b"nonblock "); num(unsafe { fd_fdstat_set_flags(fd, 4) } as i64); out(b"\n");
    let mut tries = 0;
    loop {
        let mut c = -1i32;
        let r = unsafe { sock_accept(fd, 0, &mut c as *mut i32 as i32) };
        if r == 0 {
            out(b"accepted fd "); num(c as i64); out(b" after "); num(tries); out(b" tries\n");
            let msg = b"HTTP/1.0 200 OK\r\nContent-Length: 6\r\n\r\nhello\n";
            let iov = [msg.as_ptr() as u32, msg.len() as u32]; let mut n = 0u32;
            out(b"send "); num(unsafe { sock_send(c, iov.as_ptr() as i32, 1, 0, &mut n as *mut u32 as i32) } as i64); out(b"\n");
            break;
        }
        if tries == 0 { out(b"accept (nothing yet) errno "); num(r as i64); out(b"\n"); }
        tries += 1;
        if tries > 200 { out(b"no connection\n"); break }
        sleep_ms(50);
    }
}
