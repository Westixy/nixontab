//! Checks the WASIX socket ABI under wasmer: resolve a name, connect TCP,
//! send an HTTP request, read the answer. Layouts under test:
//! addr_port = tag u8 @0, pad @1, port u16 LE @2, octets @4.. (20 bytes);
//! addr (resolve) = tag u8 @0, pad @1, octets @2.. (18 bytes).
#![no_std]
use core::ptr;

#[link(wasm_import_module = "wasi_snapshot_preview1")]
unsafe extern "C" {
    fn fd_write(fd: i32, iovs: i32, n: i32, nw: i32) -> i32;
    fn sock_send(fd: i32, iovs: i32, n: i32, flags: i32, sent: i32) -> i32;
    fn sock_recv(fd: i32, iovs: i32, n: i32, flags: i32, got: i32, oflags: i32) -> i32;
    fn proc_exit(c: i32) -> !;
}
#[link(wasm_import_module = "wasix_32v1")]
unsafe extern "C" {
    fn sock_open(af: i32, ty: i32, proto: i32, fd: i32) -> i32;
    fn sock_connect(fd: i32, addr: i32) -> i32;
    fn resolve(host: i32, len: i32, port: i32, addrs: i32, n: i32, got: i32) -> i32;
}

fn out(s: &[u8]) { let iov = [s.as_ptr() as u32, s.len() as u32]; let mut n = 0u32; unsafe { fd_write(1, iov.as_ptr() as i32, 1, &mut n as *mut u32 as i32) }; }
fn num(v: u64) { let mut b = [0u8; 20]; let mut i = 20; let mut v = v; loop { i -= 1; b[i] = b'0' + (v % 10) as u8; v /= 10; if v == 0 { break } } out(&b[i..]); }
#[panic_handler] fn p(_: &core::panic::PanicInfo) -> ! { unsafe { proc_exit(9) } }

#[unsafe(no_mangle)]
pub extern "C" fn _start() {
    let host = b"cache.nixos.org";
    let mut addrs = [0u8; 18 * 8];
    let mut got = 0u32;
    let r = unsafe { resolve(host.as_ptr() as i32, host.len() as i32, 0, addrs.as_mut_ptr() as i32, 8, &mut got as *mut u32 as i32) };
    out(b"resolve errno "); num(r as u64); out(b" n "); num(got as u64); out(b"\n");
    let mut ip = [0u8; 4];
    for i in 0..got as usize {
        let e = &addrs[i * 18..i * 18 + 18];
        out(b"  tag "); num(e[0] as u64); out(b" ");
        for j in 0..4 { num(e[2 + j] as u64); out(b"."); }
        out(b"\n");
        if e[0] == 1 && ip == [0; 4] { ip.copy_from_slice(&e[2..6]); }
    }
    let mut fd = -1i32;
    let r = unsafe { sock_open(1, 1, 6, &mut fd as *mut i32 as i32) };
    out(b"sock_open errno "); num(r as u64); out(b" fd "); num(fd as u64); out(b"\n");
    let mut ap = [0u8; 20];
    ap[0] = 1;
    ap[2..4].copy_from_slice(&80u16.to_le_bytes());
    ap[4..8].copy_from_slice(&ip);
    let r = unsafe { sock_connect(fd, ap.as_ptr() as i32) };
    out(b"sock_connect errno "); num(r as u64); out(b"\n");
    let req = b"HEAD / HTTP/1.1\r\nHost: cache.nixos.org\r\nConnection: close\r\n\r\n";
    let iov = [req.as_ptr() as u32, req.len() as u32];
    let mut n = 0u32;
    let r = unsafe { sock_send(fd, iov.as_ptr() as i32, 1, 0, &mut n as *mut u32 as i32) };
    out(b"sock_send errno "); num(r as u64); out(b" sent "); num(n as u64); out(b"\n");
    let mut buf = [0u8; 512];
    let iov = [buf.as_mut_ptr() as u32, buf.len() as u32];
    let mut n = 0u32; let mut f = 0u16;
    let r = unsafe { sock_recv(fd, iov.as_ptr() as i32, 1, 0, &mut n as *mut u32 as i32, &mut f as *mut u16 as i32) };
    out(b"sock_recv errno "); num(r as u64); out(b" got "); num(n as u64); out(b"\n");
    out(&buf[..(n as usize).min(80)]); out(b"\n");
    let _ = ptr::null::<u8>();
}
