//! nixontab-guestd: multiplexes PTYs and exec channels over the VM's virtio
//! console, so the browser gets real terminals (one PTY each, with resize)
//! and a clean exec channel for the agent. Protocol: see PROTOCOL.md.
//!
//! Plain threads and blocking I/O: one reader on the console, one reader per
//! channel, a mutex-guarded writer. No async runtime in a 32-bit emulated VM.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use std::{env, thread};

use serde::Deserialize;

const MAGIC: u8 = 0xA5;
const MAX_PAYLOAD: usize = 64 * 1024;

// host -> guest
const OPEN_PTY: u8 = 0x01;
const DATA: u8 = 0x02;
const RESIZE: u8 = 0x03;
const CLOSE: u8 = 0x04;
const EXEC: u8 = 0x05;
const SIGNAL: u8 = 0x06;
const PING: u8 = 0x07;
// guest -> host
const HELLO: u8 = 0x80;
const OUT_DATA: u8 = 0x81;
const EXIT: u8 = 0x82;
const ERROR: u8 = 0x83;
const PONG: u8 = 0x84;

/// Serialized writer to the console: frames never interleave.
#[derive(Clone)]
struct Out(Arc<Mutex<File>>);

impl Out {
    fn send(&self, kind: u8, ch: u32, payload: &[u8]) {
        let mut out = self.0.lock().unwrap_or_else(|e| e.into_inner());
        for chunk in payload.chunks(MAX_PAYLOAD).chain(payload.is_empty().then_some(&[][..])) {
            let mut hdr = [0u8; 10];
            hdr[0] = MAGIC;
            hdr[1] = kind;
            hdr[2..6].copy_from_slice(&ch.to_le_bytes());
            hdr[6..10].copy_from_slice(&(chunk.len() as u32).to_le_bytes());
            let _ = out.write_all(&hdr).and_then(|_| out.write_all(chunk));
        }
        let _ = out.flush();
    }
}

struct Channel {
    /// Where DATA frames go: the PTY master, or nothing for exec.
    input: Option<File>,
    /// Process group to signal (the child is a session leader).
    pgid: i32,
}

type Channels = Arc<Mutex<HashMap<u32, Channel>>>;

#[derive(Deserialize)]
struct OpenPty {
    #[serde(default = "default_cols")]
    cols: u16,
    #[serde(default = "default_rows")]
    rows: u16,
    #[serde(default = "default_cwd")]
    cwd: String,
    #[serde(default)]
    argv: Vec<String>,
    #[serde(default)]
    env: HashMap<String, String>,
}

#[derive(Deserialize)]
struct Exec {
    command: String,
    #[serde(default = "default_cwd")]
    cwd: String,
}

fn default_cols() -> u16 { 80 }
fn default_rows() -> u16 { 24 }
fn default_cwd() -> String { "/root".into() }

fn main() {
    let path = env::args().nth(1).unwrap_or_else(|| "/dev/hvc0".into());
    // The device appears once the virtio_console module is loaded.
    let console = loop {
        match OpenOptions::new().read(true).write(true).open(&path) {
            Ok(f) => break f,
            Err(_) => thread::sleep(Duration::from_millis(250)),
        }
    };
    make_raw(console.as_raw_fd());
    let out = Out(Arc::new(Mutex::new(console.try_clone().expect("dup console"))));
    let channels: Channels = Arc::default();

    out.send(HELLO, 0, format!(r#"{{"version":"{}"}}"#, env!("CARGO_PKG_VERSION")).as_bytes());
    eprintln!("guestd: ready on {path}");

    let mut reader = io::BufReader::new(console);
    loop {
        let Some((kind, ch, payload)) = read_frame(&mut reader) else {
            eprintln!("guestd: console closed");
            std::process::exit(1);
        };
        handle(kind, ch, payload, &out, &channels);
    }
}

fn read_frame(r: &mut impl Read) -> Option<(u8, u32, Vec<u8>)> {
    let mut b = [0u8; 1];
    // Resync on the magic byte.
    loop {
        r.read_exact(&mut b).ok()?;
        if b[0] == MAGIC { break; }
    }
    let mut hdr = [0u8; 9];
    r.read_exact(&mut hdr).ok()?;
    let kind = hdr[0];
    let ch = u32::from_le_bytes(hdr[1..5].try_into().unwrap());
    let len = u32::from_le_bytes(hdr[5..9].try_into().unwrap()) as usize;
    if len > MAX_PAYLOAD {
        return Some((0, 0, Vec::new())); // garbage: drop it, keep reading
    }
    let mut payload = vec![0u8; len];
    r.read_exact(&mut payload).ok()?;
    Some((kind, ch, payload))
}

fn handle(kind: u8, ch: u32, payload: Vec<u8>, out: &Out, channels: &Channels) {
    match kind {
        OPEN_PTY => match serde_json::from_slice::<OpenPty>(&payload) {
            Ok(req) => {
                if let Err(e) = open_pty(ch, req, out, channels) {
                    out.send(ERROR, ch, format!("open_pty: {e}").as_bytes());
                }
            }
            Err(e) => out.send(ERROR, ch, format!("bad OPEN_PTY: {e}").as_bytes()),
        },
        EXEC => match serde_json::from_slice::<Exec>(&payload) {
            Ok(req) => {
                if let Err(e) = exec(ch, req, out, channels) {
                    out.send(ERROR, ch, format!("exec: {e}").as_bytes());
                }
            }
            Err(e) => out.send(ERROR, ch, format!("bad EXEC: {e}").as_bytes()),
        },
        DATA => {
            let mut map = channels.lock().unwrap();
            if let Some(input) = map.get_mut(&ch).and_then(|c| c.input.as_mut()) {
                let _ = input.write_all(&payload);
            }
        }
        RESIZE if payload.len() >= 4 => {
            let cols = u16::from_le_bytes([payload[0], payload[1]]);
            let rows = u16::from_le_bytes([payload[2], payload[3]]);
            let map = channels.lock().unwrap();
            if let Some(input) = map.get(&ch).and_then(|c| c.input.as_ref()) {
                set_winsize(input.as_raw_fd(), cols, rows);
            }
        }
        CLOSE => {
            if let Some(c) = channels.lock().unwrap().remove(&ch) {
                unsafe { libc::kill(-c.pgid, libc::SIGHUP) };
                unsafe { libc::kill(-c.pgid, libc::SIGKILL) };
            }
        }
        SIGNAL if !payload.is_empty() => {
            if let Some(c) = channels.lock().unwrap().get(&ch) {
                unsafe { libc::kill(-c.pgid, payload[0] as i32) };
            }
        }
        PING => out.send(PONG, ch, &payload),
        _ => {}
    }
}

fn open_pty(ch: u32, req: OpenPty, out: &Out, channels: &Channels) -> io::Result<()> {
    let (mut master, mut slave) = (0, 0);
    let ws = libc::winsize { ws_row: req.rows, ws_col: req.cols, ws_xpixel: 0, ws_ypixel: 0 };
    if unsafe { libc::openpty(&mut master, &mut slave, std::ptr::null_mut(), std::ptr::null(), &ws) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let master = unsafe { File::from_raw_fd(master) };
    let slave = unsafe { File::from_raw_fd(slave) };

    let argv = if req.argv.is_empty() { vec!["bash".into(), "-l".into()] } else { req.argv };
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..])
        .current_dir(&req.cwd)
        .env("TERM", "xterm-256color")
        .env("COLORTERM", "truecolor")
        .env("HOME", "/root")
        .env("USER", "root")
        .env("LANG", "C.UTF-8")
        .envs(&req.env)
        .stdin(Stdio::from(slave.try_clone()?))
        .stdout(Stdio::from(slave.try_clone()?))
        .stderr(Stdio::from(slave));
    unsafe {
        cmd.pre_exec(|| {
            if libc::setsid() < 0 { return Err(io::Error::last_os_error()); }
            if libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0 { return Err(io::Error::last_os_error()); }
            Ok(())
        });
    }
    let child = cmd.spawn()?;
    let pgid = child.id() as i32;
    let reader = master.try_clone()?;
    channels.lock().unwrap().insert(ch, Channel { input: Some(master), pgid });
    pump(ch, reader, child, out.clone(), channels.clone());
    Ok(())
}

fn exec(ch: u32, req: Exec, out: &Out, channels: &Channels) -> io::Result<()> {
    // One pipe for stdout and stderr, so the output keeps its order.
    let mut fds = [0; 2];
    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let (read_end, write_end) = unsafe { (File::from_raw_fd(fds[0]), File::from_raw_fd(fds[1])) };
    let mut cmd = Command::new("bash");
    cmd.arg("-c")
        .arg(&req.command)
        .current_dir(&req.cwd)
        .env("HOME", "/root")
        .env("TERM", "dumb")
        .env("LANG", "C.UTF-8")
        .stdin(Stdio::null())
        .stdout(Stdio::from(write_end.try_clone()?))
        .stderr(Stdio::from(write_end));
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let child = cmd.spawn()?; // drops our copies of the write end
    let pgid = child.id() as i32;
    channels.lock().unwrap().insert(ch, Channel { input: None, pgid });
    pump(ch, read_end, child, out.clone(), channels.clone());
    Ok(())
}

/// Forward a channel's output until EOF, then report its exit code.
fn pump(ch: u32, mut from: File, mut child: Child, out: Out, channels: Channels) {
    thread::spawn(move || {
        let mut buf = vec![0u8; 16 * 1024];
        loop {
            match from.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => out.send(OUT_DATA, ch, &buf[..n]),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => break, // EIO on a PTY master once the shell exits
            }
        }
        let code = match child.wait() {
            Ok(st) => st.code().unwrap_or_else(|| 128 + st.signal().unwrap_or(0)),
            Err(_) => -1,
        };
        channels.lock().unwrap().remove(&ch);
        out.send(EXIT, ch, &code.to_le_bytes());
    });
}

fn set_winsize(fd: i32, cols: u16, rows: u16) {
    let ws = libc::winsize { ws_row: rows, ws_col: cols, ws_xpixel: 0, ws_ypixel: 0 };
    unsafe { libc::ioctl(fd, libc::TIOCSWINSZ as _, &ws) };
}

fn make_raw(fd: i32) {
    unsafe {
        let mut t: libc::termios = std::mem::zeroed();
        if libc::tcgetattr(fd, &mut t) == 0 {
            libc::cfmakeraw(&mut t);
            libc::tcsetattr(fd, libc::TCSANOW, &t);
        }
    }
}
