// Host side of the guestd protocol (see guestd/PROTOCOL.md): PTYs and exec
// channels multiplexed over the VM's virtio console (/dev/hvc0).
// Plain JS (with JSDoc) so the Node tests can import it directly.

const MAGIC = 0xa5;
const T = { OPEN_PTY: 0x01, DATA: 0x02, RESIZE: 0x03, CLOSE: 0x04, EXEC: 0x05, SIGNAL: 0x06, PING: 0x07,
  HELLO: 0x80, OUT: 0x81, EXIT: 0x82, ERROR: 0x83, PONG: 0x84 };
const enc = new TextEncoder();

/**
 * @param {any} emulator a V86 instance created with `virtio_console: { type: "none" }`
 */
export function createGuestd(emulator) {
  /** @type {Map<number, {onData?: (b: Uint8Array) => void, onExit?: (code: number) => void, onError?: (m: string) => void}>} */
  const channels = new Map();
  let nextId = 1;
  let rx = new Uint8Array(0);
  /** Frame counters by direction and type, for debugging (devtools: nixontab.vm.guestd.stats). */
  const stats = { sent: {}, received: {} };
  let resolveReady;
  const ready = new Promise((r) => { resolveReady = r; });

  const send = (kind, ch, payload = new Uint8Array(0)) => {
    const frame = new Uint8Array(10 + payload.length);
    const v = new DataView(frame.buffer);
    frame[0] = MAGIC; frame[1] = kind;
    v.setUint32(2, ch, true); v.setUint32(6, payload.length, true);
    frame.set(payload, 10);
    stats.sent[kind] = (stats.sent[kind] ?? 0) + 1;
    emulator.bus.send("virtio-console0-input-bytes", frame);
  };

  emulator.add_listener("virtio-console0-output-bytes", (bytes) => {
    const merged = new Uint8Array(rx.length + bytes.length);
    merged.set(rx); merged.set(bytes, rx.length);
    rx = merged;
    let off = 0;
    while (rx.length - off >= 10) {
      if (rx[off] !== MAGIC) { off++; continue; } // resync
      const v = new DataView(rx.buffer, rx.byteOffset + off);
      const kind = rx[off + 1], ch = v.getUint32(2, true), len = v.getUint32(6, true);
      if (rx.length - off - 10 < len) break;
      const payload = rx.slice(off + 10, off + 10 + len);
      off += 10 + len;
      dispatch(kind, ch, payload);
    }
    rx = rx.slice(off);
  });

  // guestd says HELLO once, when it starts. A client attached later (or a VM
  // restored from a snapshot) probes with PING until a PONG comes back.
  let isReady = false;
  const markReady = (info) => { if (!isReady) { isReady = true; clearInterval(prober); resolveReady(info); } };
  const prober = setInterval(() => send(T.PING, 0, enc.encode("probe")), 1000);

  function dispatch(kind, ch, payload) {
    stats.received[kind] = (stats.received[kind] ?? 0) + 1;
    if (kind === T.HELLO) { markReady(JSON.parse(new TextDecoder().decode(payload))); return; }
    if (kind === T.PONG && ch === 0) { markReady({ version: "unknown (probed)" }); return; }
    const c = channels.get(ch);
    if (!c) return;
    if (kind === T.OUT) c.onData?.(payload);
    else if (kind === T.EXIT) { channels.delete(ch); c.onExit?.(new DataView(payload.buffer, payload.byteOffset).getInt32(0, true)); }
    else if (kind === T.ERROR) { channels.delete(ch); c.onError?.(new TextDecoder().decode(payload)); }
    else if (kind === T.PONG) c.onData?.(payload);
  }

  const json = (o) => enc.encode(JSON.stringify(o));

  return {
    /** Resolves with guestd's HELLO once it is up. */
    ready,
    stats,
    channels,

    /**
     * Open a shell on a fresh PTY.
     * @param {{cols?: number, rows?: number, cwd?: string, argv?: string[], env?: Record<string,string>}} opts
     * @param {{onData: (b: Uint8Array) => void, onExit?: (code: number) => void, onError?: (m: string) => void}} handlers
     */
    openPty(opts, handlers) {
      const ch = nextId++;
      channels.set(ch, handlers);
      send(T.OPEN_PTY, ch, json({ cols: 80, rows: 24, cwd: "/root", ...opts }));
      return {
        write: (data) => send(T.DATA, ch, typeof data === "string" ? enc.encode(data) : data),
        resize: (cols, rows) => {
          const p = new Uint8Array(4); const v = new DataView(p.buffer);
          v.setUint16(0, cols, true); v.setUint16(2, rows, true);
          send(T.RESIZE, ch, p);
        },
        signal: (sig) => send(T.SIGNAL, ch, new Uint8Array([sig])),
        close: () => { send(T.CLOSE, ch); channels.delete(ch); },
      };
    },

    /**
     * Run `bash -c command`, stdin /dev/null, stdout+stderr merged.
     * @returns {Promise<{exitCode: number, output: string}>}
     */
    exec(command, { cwd = "/root", timeoutMs = 120_000, maxOutput = 30_000 } = {}) {
      return new Promise((resolve, reject) => {
        const ch = nextId++;
        const chunks = [];
        const timer = setTimeout(() => {
          send(T.CLOSE, ch); channels.delete(ch);
          reject(new Error(`timeout after ${timeoutMs / 1000}s`));
        }, timeoutMs);
        channels.set(ch, {
          onData: (b) => chunks.push(b),
          onExit: (exitCode) => {
            clearTimeout(timer);
            let output = new TextDecoder().decode(concat(chunks));
            if (output.length > maxOutput) {
              const half = Math.floor(maxOutput / 2);
              output = output.slice(0, half) + "\n[... truncated ...]\n" + output.slice(-half);
            }
            resolve({ exitCode, output });
          },
          onError: (m) => { clearTimeout(timer); reject(new Error(m)); },
        });
        send(T.EXEC, ch, json({ command, cwd }));
      });
    },
  };
}

function concat(chunks) {
  const out = new Uint8Array(chunks.reduce((n, c) => n + c.length, 0));
  let o = 0;
  for (const c of chunks) { out.set(c, o); o += c.length; }
  return out;
}
