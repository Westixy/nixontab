//! The kernel's network: a user-mode gateway on WASIX sockets (wasmer --net),
//! as unkernel's NetStack does in JS. The guest sees 10.0.2.0/24:
//!   10.0.2.15  the guest (DHCP, answered here)
//!   10.0.2.2   the gateway (smoltcp: ARP, TCP to any address)
//!   10.0.2.3   DNS (A queries answered with WASIX `resolve`)
//! A guest TCP connection: at its SYN, the host connects a real socket to
//! the same address and port (refused: the guest gets a reset); smoltcp
//! listens on that endpoint and the bytes are pumped both ways at each tick.
//! No UDP besides DNS and DHCP, no ICMP, no IPv6.
extern crate alloc;

use alloc::collections::VecDeque;
use alloc::vec;
use alloc::vec::Vec;

use smoltcp::iface::{Config, Interface, SocketHandle, SocketSet};
use smoltcp::phy::{Checksum, Device, DeviceCapabilities, Medium, RxToken, TxToken};
use smoltcp::socket::{tcp, udp};
use smoltcp::time::Instant;
use smoltcp::wire::{EthernetAddress, HardwareAddress, IpAddress, IpCidr, IpListenEndpoint, Ipv4Address};

use crate::{now_ns, raise_irq, ESUCCESS};

// ---------------------------------------------------------------- the heap
// Only the main thread allocates (the stdin reader does not): no lock.
struct Heap(core::cell::UnsafeCell<linked_list_allocator::Heap>);
unsafe impl Sync for Heap {}
unsafe impl core::alloc::GlobalAlloc for Heap {
    unsafe fn alloc(&self, l: core::alloc::Layout) -> *mut u8 {
        unsafe { (*self.0.get()).allocate_first_fit(l).map(|p| p.as_ptr()).unwrap_or(core::ptr::null_mut()) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: core::alloc::Layout) {
        unsafe { (*self.0.get()).deallocate(core::ptr::NonNull::new_unchecked(p), l) }
    }
}
#[global_allocator]
static HEAP: Heap = Heap(core::cell::UnsafeCell::new(linked_list_allocator::Heap::empty()));
const HEAP_BYTES: usize = 32 << 20; // (Wasmer Edge limits an app's memory)

// ---------------------------------------------------------------- WASIX
mod sys {
    #[link(wasm_import_module = "wasix_32v1")]
    unsafe extern "C" {
        pub fn sock_open(af: i32, ty: i32, proto: i32, fd: i32) -> i32;
        pub fn sock_connect(fd: i32, addr: i32) -> i32;
        pub fn sock_bind(fd: i32, addr: i32) -> i32;
        pub fn sock_listen(fd: i32, backlog: i32) -> i32;
        pub fn resolve(host: i32, len: i32, port: i32, addrs: i32, n: i32, got: i32) -> i32;
    }
    #[link(wasm_import_module = "wasi_snapshot_preview1")]
    unsafe extern "C" {
        pub fn sock_send(fd: i32, iovs: i32, n: i32, flags: i32, sent: i32) -> i32;
        pub fn sock_recv(fd: i32, iovs: i32, n: i32, flags: i32, got: i32, oflags: i32) -> i32;
        pub fn sock_shutdown(fd: i32, how: i32) -> i32;
        pub fn fd_close(fd: i32) -> i32;
        pub fn sock_accept(fd: i32, flags: i32, ro_fd: i32) -> i32;
        pub fn fd_fdstat_set_flags(fd: i32, flags: i32) -> i32;
    }
}
const EAGAIN: i32 = 6;

// ---------------------------------------------------------------- port forwarding
// `-- --forward H:G`: the host listens on port H (127.0.0.1, or every address
// with --listen-any) and each connection goes to the guest's port G
// (smoltcp connects from 10.0.2.2), as a VM manager's port forwarding.
const MAX_FORWARDS: usize = 8;
static mut FORWARDS: [(u16, u16); MAX_FORWARDS] = [(0, 0); MAX_FORWARDS];
static mut NFORWARDS: usize = 0;
static mut LISTEN_ANY: bool = false;
/// A forward asked for on the command line (before the NIC starts).
pub fn forward(host: u16, guest: u16) {
    unsafe { if NFORWARDS < MAX_FORWARDS { FORWARDS[NFORWARDS] = (host, guest); NFORWARDS += 1 } }
}
pub fn listen_any() { unsafe { LISTEN_ANY = true } }

/// A listening socket on `port` (non-blocking accept), or None.
fn listen(port: u16) -> Option<i32> {
    let mut fd = -1i32;
    if unsafe { sys::sock_open(1, 1, 6, &mut fd as *mut i32 as i32) } != ESUCCESS { return None }
    let mut a = [0u8; 20];
    a[0] = 1;
    a[2..4].copy_from_slice(&port.to_le_bytes());
    a[4..8].copy_from_slice(if unsafe { LISTEN_ANY } { &[0, 0, 0, 0] } else { &[127, 0, 0, 1] });
    let ok = unsafe { sys::sock_bind(fd, a.as_ptr() as i32) } == ESUCCESS
        && unsafe { sys::sock_listen(fd, 64) } == ESUCCESS
        && unsafe { sys::fd_fdstat_set_flags(fd, 4) } == ESUCCESS;
    if !ok { unsafe { sys::fd_close(fd) }; return None }
    Some(fd)
}
const RECV_DONT_WAIT: i32 = 1 << 3;
const SHUT_WR: i32 = 2;

/// A TCP connection to `ip:port` (blocking connect), or None.
fn connect(ip: [u8; 4], port: u16) -> Option<i32> {
    let mut fd = -1i32;
    if unsafe { sys::sock_open(1, 1, 6, &mut fd as *mut i32 as i32) } != ESUCCESS { return None }
    // __wasi_addr_port_t: tag (1 = inet4) @0, port (little-endian) @2, octets @4; 20 bytes.
    let mut a = [0u8; 20];
    a[0] = 1;
    a[2..4].copy_from_slice(&port.to_le_bytes());
    a[4..8].copy_from_slice(&ip);
    if unsafe { sys::sock_connect(fd, a.as_ptr() as i32) } != ESUCCESS {
        unsafe { sys::fd_close(fd) };
        return None;
    }
    Some(fd)
}

fn send_all(fd: i32, mut data: &[u8]) -> bool {
    while !data.is_empty() {
        let iov = [data.as_ptr() as u32, data.len() as u32];
        let mut n = 0u32;
        if unsafe { sys::sock_send(fd, iov.as_ptr() as i32, 1, 0, &mut n as *mut u32 as i32) } != ESUCCESS || n == 0 { return false }
        data = &data[n as usize..];
    }
    true
}

enum Recv { Data(usize), Nothing, Eof }
fn recv_now(fd: i32, buf: &mut [u8]) -> Recv {
    let iov = [buf.as_mut_ptr() as u32, buf.len() as u32];
    let (mut n, mut fl) = (0u32, 0u32);
    match unsafe { sys::sock_recv(fd, iov.as_ptr() as i32, 1, RECV_DONT_WAIT, &mut n as *mut u32 as i32, &mut fl as *mut u32 as i32) } {
        ESUCCESS if n > 0 => Recv::Data(n as usize),
        ESUCCESS => Recv::Eof,
        EAGAIN => Recv::Nothing,
        _ => Recv::Eof,
    }
}

/// The IPv4 addresses of `name` (WASIX resolve), at most 8.
fn resolve(name: &[u8], out: &mut [[u8; 4]; 8]) -> Option<usize> {
    let mut addrs = [0u8; 18 * 8];
    let mut got = 0u32;
    if unsafe { sys::resolve(name.as_ptr() as i32, name.len() as i32, 0, addrs.as_mut_ptr() as i32, 8, &mut got as *mut u32 as i32) } != ESUCCESS {
        return None;
    }
    let mut k = 0;
    for i in 0..(got as usize).min(8) {
        let e = &addrs[18 * i..18 * i + 18];
        if e[0] == 1 { out[k].copy_from_slice(&e[2..6]); k += 1; } // __wasi_addr_t: tag @0, octets @2
    }
    Some(k)
}

// ---------------------------------------------------------------- the device
struct Dev<'a> { from_guest: &'a mut VecDeque<Vec<u8>>, to_guest: &'a mut VecDeque<Vec<u8>> }
struct Rx(Vec<u8>);
struct Tx<'a>(&'a mut VecDeque<Vec<u8>>);
impl RxToken for Rx {
    fn consume<R, F: FnOnce(&[u8]) -> R>(self, f: F) -> R { f(&self.0) }
}
impl TxToken for Tx<'_> {
    fn consume<R, F: FnOnce(&mut [u8]) -> R>(self, len: usize, f: F) -> R {
        let mut b = vec![0u8; len];
        let r = f(&mut b);
        self.0.push_back(b);
        r
    }
}
impl Device for Dev<'_> {
    type RxToken<'b> = Rx where Self: 'b;
    type TxToken<'b> = Tx<'b> where Self: 'b;
    fn receive(&mut self, _: Instant) -> Option<(Rx, Tx<'_>)> {
        let f = self.from_guest.pop_front()?;
        Some((Rx(f), Tx(self.to_guest)))
    }
    fn transmit(&mut self, _: Instant) -> Option<Tx<'_>> { Some(Tx(self.to_guest)) }
    fn capabilities(&self) -> DeviceCapabilities {
        let mut c = DeviceCapabilities::default();
        c.medium = Medium::Ethernet;
        c.max_transmission_unit = 1514;
        // The guest's NIC offloads checksums (its frames carry none): verify
        // nothing on the way in, compute everything on the way out.
        c.checksum.ipv4 = Checksum::Tx;
        c.checksum.tcp = Checksum::Tx;
        c.checksum.udp = Checksum::Tx;
        c.checksum.icmpv4 = Checksum::Tx;
        c
    }
}

// ---------------------------------------------------------------- the gateway
const GUEST_MAC: [u8; 6] = [0x52, 0x55, 0x0a, 0x00, 0x02, 0x0f];
const GW_MAC: [u8; 6] = [0x52, 0x55, 0x0a, 0x00, 0x02, 0x02];
const GUEST: [u8; 4] = [10, 0, 2, 15];
const GW: [u8; 4] = [10, 0, 2, 2];
const DNS: [u8; 4] = [10, 0, 2, 3];
const IRQ_NET: u32 = 4;
const TCP_BUF: usize = 256 * 1024;

struct Conn { key: (u16, [u8; 4], u16), handle: SocketHandle, fd: i32, host_eof: bool, shut: bool }
/// A forwarded port: the host's listening socket and the guest's port.
struct Listener { fd: i32, guest: u16 }

struct Net {
    iface: Interface,
    sockets: SocketSet<'static>,
    from_guest: VecDeque<Vec<u8>>,
    to_guest: VecDeque<Vec<u8>>,
    conns: Vec<Conn>,
    listeners: Vec<Listener>,
    next_port: u16,
    dns: SocketHandle,
}
static mut NET: Option<Net> = None;
#[allow(static_mut_refs)]
fn net() -> Option<&'static mut Net> { unsafe { NET.as_mut() } }

fn now() -> Instant { Instant::from_micros((now_ns() / 1000) as i64) }
fn v4(a: [u8; 4]) -> Ipv4Address { Ipv4Address::new(a[0], a[1], a[2], a[3]) }

fn init() -> Net {
    unsafe { (*HEAP.0.get()).init(crate::grow(HEAP_BYTES) as *mut u8, HEAP_BYTES) };
    let mut from_guest = VecDeque::new();
    let mut to_guest = VecDeque::new();
    let mut cfg = Config::new(HardwareAddress::Ethernet(EthernetAddress(GW_MAC)));
    cfg.random_seed = now_ns();
    let mut dev = Dev { from_guest: &mut from_guest, to_guest: &mut to_guest };
    let mut iface = Interface::new(cfg, &mut dev, now());
    iface.update_ip_addrs(|a| {
        let _ = a.push(IpCidr::new(IpAddress::Ipv4(v4(GW)), 24));
        let _ = a.push(IpCidr::new(IpAddress::Ipv4(v4(DNS)), 24));
    });
    // Any destination: routed through ourselves (smoltcp's any_ip).
    let _ = iface.routes_mut().add_default_ipv4_route(v4(GW));
    iface.set_any_ip(true);
    let mut sockets = SocketSet::new(vec![]);
    let mut udp = udp::Socket::new(
        udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 16], vec![0; 16 * 1024]),
        udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 16], vec![0; 16 * 1024]),
    );
    let _ = udp.bind(IpListenEndpoint { addr: Some(IpAddress::Ipv4(v4(DNS))), port: 53 });
    let dns = sockets.add(udp);
    let mut listeners = Vec::new();
    for &(h, g) in unsafe { &FORWARDS[..NFORWARDS] } {
        match listen(h) {
            Some(fd) => { listeners.push(Listener { fd, guest: g }); crate::log_num("[nixonwasm] forwarding host port ", h as u64); crate::log_num("  to the guest's port ", g as u64); }
            None => crate::log_num("[nixonwasm] cannot listen on host port ", h as u64),
        }
    }
    Net { iface, sockets, from_guest, to_guest, conns: Vec::new(), dns, listeners, next_port: 49152 }
}

static mut TRACE: u32 = 0;
fn trace(dir: &str, f: &[u8]) {
    if !TRACE_NET || unsafe { TRACE } >= 40 || f.len() < 34 { return }
    unsafe { TRACE += 1 }
    crate::log(dir);
    if f[12] == 0x08 && f[13] == 0x06 {
        crate::log_num(" ARP op ", u16::from_be_bytes([f[20], f[21]]) as u64);
        crate::log_num("  sender ", u32::from_be_bytes([f[28], f[29], f[30], f[31]]) as u64);
        crate::log_num("  target ", u32::from_be_bytes([f[38], f[39], f[40], f[41]]) as u64);
        return;
    }
    crate::log_num(" dstmac5 ", f[5] as u64);
    crate::log_num(" type ", u16::from_be_bytes([f[12], f[13]]) as u64);
    crate::log_num("  proto ", f[23] as u64);
    crate::log_num("  dst ", u32::from_be_bytes([f[30], f[31], f[32], f[33]]) as u64);
    crate::log_num("  len ", f.len() as u64);
}
const TRACE_NET: bool = false;

/// A frame from the guest.
fn from_guest(n: &mut Net, f: &[u8]) {
    trace("[net] guest->", f);
    if let Some(reply) = dhcp(f) {
        n.to_guest.push_back(reply);
        return;
    }
    // A new TCP connection (SYN without ACK): connect the host's side first.
    if f.len() >= 54 && f[12] == 0x08 && f[13] == 0x00 && f[14] >> 4 == 4 && f[23] == 6 {
        let ihl = ((f[14] & 15) as usize) * 4;
        let t = 14 + ihl;
        if f.len() >= t + 20 {
            let flags = f[t + 13];
            if flags & 0x02 != 0 && flags & 0x10 == 0 {
                let dst = [f[30], f[31], f[32], f[33]];
                let sport = u16::from_be_bytes([f[t], f[t + 1]]);
                let dport = u16::from_be_bytes([f[t + 2], f[t + 3]]);
                let key = (sport, dst, dport);
                if dst != GW && dst != DNS && !n.conns.iter().any(|c| c.key == key) {
                    let r = connect(dst, dport);
                    if TRACE_NET { crate::log_num("[net] host connect fd ", r.map(|x| x as u64).unwrap_or(u64::MAX)); }
                    if let Some(fd) = r {
                        let mut s = tcp::Socket::new(tcp::SocketBuffer::new(vec![0; TCP_BUF]), tcp::SocketBuffer::new(vec![0; TCP_BUF]));
                        if s.listen(IpListenEndpoint { addr: Some(IpAddress::Ipv4(v4(dst))), port: dport }).is_ok() {
                            let handle = n.sockets.add(s);
                            n.conns.push(Conn { key, handle, fd, host_eof: false, shut: false });
                        } else {
                            unsafe { sys::fd_close(fd) };
                        }
                    }
                    // Not connected: no socket listens, smoltcp answers with a reset.
                }
            }
        }
    }
    n.from_guest.push_back(f.to_vec());
}

/// One step: smoltcp, the connections, DNS. True if frames wait for the guest.
pub fn tick() -> bool {
    let Some(n) = net() else { return false };
    let mut buf = [0u8; 16384];
    // Forwarded ports: new connections become smoltcp clients to the guest.
    for l in 0..n.listeners.len() {
        loop {
            let mut c = -1i32;
            if unsafe { sys::sock_accept(n.listeners[l].fd, 0, &mut c as *mut i32 as i32) } != ESUCCESS { break }
            let mut s = tcp::Socket::new(tcp::SocketBuffer::new(vec![0; TCP_BUF]), tcp::SocketBuffer::new(vec![0; TCP_BUF]));
            let port = n.next_port;
            n.next_port = if port >= 65000 { 49152 } else { port + 1 };
            let guest = n.listeners[l].guest;
            if s.connect(n.iface.context(), (IpAddress::Ipv4(v4(GUEST)), guest), port).is_ok() {
                let handle = n.sockets.add(s);
                n.conns.push(Conn { key: (port, GUEST, guest), handle, fd: c, host_eof: false, shut: false });
            } else {
                unsafe { sys::fd_close(c) };
            }
        }
    }
    for _ in 0..2 {
        {
            let mut dev = Dev { from_guest: &mut n.from_guest, to_guest: &mut n.to_guest };
            n.iface.poll(now(), &mut dev, &mut n.sockets);
        }
        // TCP: both ways.
        let mut i = 0;
        while i < n.conns.len() {
            let c = &mut n.conns[i];
            let s = n.sockets.get_mut::<tcp::Socket>(c.handle);
            while s.can_recv() {
                let Ok(k) = s.recv_slice(&mut buf) else { break };
                if k == 0 || !send_all(c.fd, &buf[..k]) { s.abort(); break }
            }
            while !c.host_eof && s.may_send() {
                let room = s.send_capacity() - s.send_queue();
                if room == 0 { break }
                let want = room.min(buf.len());
                match recv_now(c.fd, &mut buf[..want]) {
                    Recv::Data(k) => { let _ = s.send_slice(&buf[..k]); }
                    Recv::Nothing => break,
                    Recv::Eof => { c.host_eof = true; s.close(); }
                }
            }
            // The guest closed its side: so does the host's.
            if !c.shut && s.state() == tcp::State::CloseWait {
                unsafe { sys::sock_shutdown(c.fd, SHUT_WR) };
                c.shut = true;
                if c.host_eof { s.close(); }
            }
            let done = matches!(s.state(), tcp::State::Closed | tcp::State::TimeWait);
            if done {
                unsafe { sys::fd_close(c.fd) };
                n.sockets.remove(c.handle);
                n.conns.swap_remove(i);
            } else {
                i += 1;
            }
        }
        // DNS.
        let u = n.sockets.get_mut::<udp::Socket>(n.dns);
        while let Ok((k, meta)) = u.recv_slice(&mut buf) {
            let mut out = [0u8; 512];
            if let Some(len) = dns_answer(&buf[..k], &mut out) {
                let _ = u.send_slice(&out[..len], meta.endpoint);
            }
        }
    }
    let ready = !n.to_guest.is_empty();
    if ready { raise_irq(IRQ_NET) }
    ready
}

// ---------------------------------------------------------------- the kernel's NIC
pub fn net_init(mac: i64) -> i64 {
    unsafe {
        NET = Some(init());
        core::ptr::copy_nonoverlapping(GUEST_MAC.as_ptr(), mac as usize as *mut u8, 6);
    }
    0
}
pub fn net_send(buf: i64, len: i64) -> i64 {
    let Some(n) = net() else { return -19 };
    let f = unsafe { core::slice::from_raw_parts(buf as usize as *const u8, len as usize) };
    from_guest(n, f);
    tick();
    len
}
pub fn net_rx_len() -> i64 {
    net().and_then(|n| n.to_guest.front().map(|f| f.len() as i64)).unwrap_or(0)
}
pub fn net_recv(buf: i64, max: i64) -> i64 {
    let Some(n) = net() else { return 0 };
    let Some(f) = n.to_guest.pop_front() else { return 0 };
    trace("[net] ->guest", &f);
    if buf != 0 {
        let k = f.len().min(max as usize);
        unsafe { core::ptr::copy_nonoverlapping(f.as_ptr(), buf as usize as *mut u8, k) };
    }
    f.len() as i64
}

// ---------------------------------------------------------------- DHCP
/// The answer to a DHCP DISCOVER (OFFER) or REQUEST (ACK) from the guest.
fn dhcp(f: &[u8]) -> Option<Vec<u8>> {
    if f.len() < 14 + 20 + 8 + 240 || f[12] != 0x08 || f[13] != 0x00 || f[23] != 17 { return None }
    let ihl = ((f[14] & 15) as usize) * 4;
    let u = 14 + ihl;
    if u16::from_be_bytes([f[u + 2], f[u + 3]]) != 67 { return None }
    let b = &f[u + 8..];
    if b.len() < 240 || b[0] != 1 || b[236..240] != [0x63, 0x82, 0x53, 0x63] { return None }
    let mut kind = 0u8;
    let mut i = 240;
    while i + 1 < b.len() && b[i] != 255 {
        if b[i] == 0 { i += 1; continue }
        let l = b[i + 1] as usize;
        if b[i] == 53 && l >= 1 && i + 2 < b.len() { kind = b[i + 2] }
        i += 2 + l;
    }
    let reply = match kind { 1 => 2, 3 => 5, _ => return None }; // DISCOVER -> OFFER, REQUEST -> ACK
    let mut p = vec![0u8; 300];
    p[0] = 2; p[1] = 1; p[2] = 6;
    p[4..8].copy_from_slice(&b[4..8]);   // xid
    p[10..12].copy_from_slice(&b[10..12]); // flags
    p[16..20].copy_from_slice(&GUEST);   // yiaddr
    p[20..24].copy_from_slice(&GW);      // siaddr
    p[28..44].copy_from_slice(&b[28..44]); // chaddr
    p[236..240].copy_from_slice(&[0x63, 0x82, 0x53, 0x63]);
    let opts: [&[u8]; 7] = [
        &[53, 1, reply],
        &[54, 4, GW[0], GW[1], GW[2], GW[3]],
        &[51, 4, 0, 1, 0x51, 0x80], // a day
        &[1, 4, 255, 255, 255, 0],
        &[3, 4, GW[0], GW[1], GW[2], GW[3]],
        &[6, 4, DNS[0], DNS[1], DNS[2], DNS[3]],
        &[255],
    ];
    let mut o = 240;
    for x in opts { p[o..o + x.len()].copy_from_slice(x); o += x.len(); }
    Some(udp_frame(GW, [255; 4], 67, 68, &p))
}

/// An Ethernet frame (to the broadcast address) with IPv4/UDP around `payload`.
fn udp_frame(src: [u8; 4], dst: [u8; 4], sport: u16, dport: u16, payload: &[u8]) -> Vec<u8> {
    let ulen = 8 + payload.len();
    let tlen = 20 + ulen;
    let mut f = vec![0u8; 14 + tlen];
    f[0..6].copy_from_slice(&[0xff; 6]);
    f[6..12].copy_from_slice(&GW_MAC);
    f[12] = 0x08;
    let ip = &mut f[14..34];
    ip[0] = 0x45;
    ip[2..4].copy_from_slice(&(tlen as u16).to_be_bytes());
    ip[8] = 64;
    ip[9] = 17;
    ip[12..16].copy_from_slice(&src);
    ip[16..20].copy_from_slice(&dst);
    let mut sum = 0u32;
    for k in (0..20).step_by(2) { sum += u16::from_be_bytes([ip[k], ip[k + 1]]) as u32 }
    while sum >> 16 != 0 { sum = (sum & 0xffff) + (sum >> 16) }
    ip[10..12].copy_from_slice(&(!(sum as u16)).to_be_bytes());
    let u = &mut f[34..42];
    u[0..2].copy_from_slice(&sport.to_be_bytes());
    u[2..4].copy_from_slice(&dport.to_be_bytes());
    u[4..6].copy_from_slice(&(ulen as u16).to_be_bytes()); // checksum 0: none (IPv4)
    f[42..].copy_from_slice(payload);
    f
}

// ---------------------------------------------------------------- DNS
/// The answer to one DNS query: A records from WASIX resolve; other types:
/// no answer; a name that does not resolve: NXDOMAIN.
fn dns_answer(q: &[u8], out: &mut [u8; 512]) -> Option<usize> {
    if q.len() < 12 || q[2] & 0x80 != 0 || u16::from_be_bytes([q[4], q[5]]) != 1 { return None }
    // The question: labels, then type and class.
    let mut name = [0u8; 256];
    let (mut nl, mut i) = (0usize, 12usize);
    loop {
        let l = *q.get(i)? as usize;
        i += 1;
        if l == 0 { break }
        if l > 63 || i + l > q.len() || nl + l + 1 > name.len() { return None }
        if nl > 0 { name[nl] = b'.'; nl += 1 }
        name[nl..nl + l].copy_from_slice(&q[i..i + l]);
        nl += l;
        i += l;
    }
    if i + 4 > q.len() { return None }
    let qtype = u16::from_be_bytes([q[i], q[i + 1]]);
    let qend = i + 4;
    let mut ips = [[0u8; 4]; 8];
    let (rcode, count) = if qtype == 1 {
        match resolve(&name[..nl], &mut ips) { Some(k) => (0u8, k), None => (3, 0) }
    } else {
        (0, 0)
    };
    let mut o = 0;
    out[0..2].copy_from_slice(&q[0..2]); // id
    out[2] = 0x81 | (q[2] & 0x01);       // QR, RD as asked
    out[3] = 0x80 | rcode;               // RA
    out[4..6].copy_from_slice(&1u16.to_be_bytes());
    out[6..8].copy_from_slice(&(count as u16).to_be_bytes());
    out[8..12].fill(0);
    o += 12;
    let ql = qend - 12;
    out[o..o + ql].copy_from_slice(&q[12..qend]);
    o += ql;
    for ip in &ips[..count] {
        if o + 16 > out.len() { break }
        out[o..o + 2].copy_from_slice(&[0xc0, 0x0c]); // the question's name
        out[o + 2..o + 4].copy_from_slice(&1u16.to_be_bytes());
        out[o + 4..o + 6].copy_from_slice(&1u16.to_be_bytes());
        out[o + 6..o + 10].copy_from_slice(&60u32.to_be_bytes());
        out[o + 10..o + 12].copy_from_slice(&4u16.to_be_bytes());
        out[o + 12..o + 16].copy_from_slice(ip);
        o += 16;
    }
    Some(o)
}
