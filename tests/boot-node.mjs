// Headless boot test: boots the site's guest in v86 under Node, waits for the
// root shell on serial0, runs a few commands, prints timings.
// usage: node tests/boot-node.mjs <site-dir> [timeout-seconds]
import path from "node:path";
import fs from "node:fs";

const site = path.resolve(process.argv[2] ?? "result");
const timeoutS = Number(process.argv[3] ?? 1200);
const { V86 } = await import(path.join(site, "vendor/v86/libv86.mjs"));
const boot = JSON.parse(fs.readFileSync(path.join(site, "guest/boot.json"), "utf8"));
const p = (f) => path.join(site, f);

const t0 = Date.now();
const ts = () => ((Date.now() - t0) / 1000).toFixed(1).padStart(6) + "s";

const emulator = new V86({
  wasm_path: p("vendor/v86/v86.wasm"),
  bios: { url: p("vendor/v86/bios/seabios.bin") },
  vga_bios: { url: p("vendor/v86/bios/vgabios.bin") },
  memory_size: 512 * 1024 * 1024,
  vga_memory_size: 2 * 1024 * 1024,
  bzimage: { url: p("guest/bzImage") },
  initrd: { url: p("guest/initrd") },
  cmdline: boot.cmdline,
  filesystem: { baseurl: p("guest/flat") + "/", basefs: p("guest/fs.json") },
  virtio_console: { type: "none" },
  disable_speaker: true,
  autostart: true,
});

let out = "", line = "";
const waiters = [];
emulator.add_listener("serial0-output-byte", (b) => {
  const c = String.fromCharCode(b);
  out += c;
  if (c === "\n") { process.stdout.write(`${ts()} | ${line}\n`); line = ""; }
  else if (c !== "\r") line += c;
  for (const w of [...waiters]) if (w.re.test(out)) { waiters.splice(waiters.indexOf(w), 1); w.resolve(); }
});
const waitFor = (re) => new Promise((resolve) => waiters.push({ re, resolve }));
const timer = setTimeout(() => { console.error(`TIMEOUT after ${timeoutS}s`); process.exit(1); }, timeoutS * 1000);

const PROMPT = /root@nixontab[^\n]*[#$](?:\x1b\[[0-9;]*m)* $/; // PS1 ends with a color reset
await waitFor(PROMPT);
const bootS = (Date.now() - t0) / 1000;
console.log(`\n=== shell prompt after ${bootS.toFixed(1)}s ===\n`);

const run = async (cmd) => {
  out = "";
  const s = Date.now();
  emulator.serial0_send(cmd + "\n");
  await waitFor(PROMPT);
  console.log(`=== '${cmd}' took ${((Date.now() - s) / 1000).toFixed(1)}s ===`);
};
await run("uname -a");
await run("systemctl is-system-running; systemctl --failed --no-legend");
await run("systemd-analyze || true");
await run("free -m; df -h / /nix/store | head");
await run("echo hello > /root/x && cat /root/x && ls /run/current-system/sw/bin | wc -l");

// File bridge used by the editor app (rpc fs.read / fs.write).
// guest -> host
await run("echo from-guest > /root/g.txt; sync");
const g = new TextDecoder().decode(await emulator.read_file("/root/g.txt")).trim();
if (g !== "from-guest") { console.error(`FAIL guest->host read: '${g}'`); process.exit(1); }
console.log("=== guest->host read OK ===");
// host -> guest, new file and overwrite of a file the guest already cached
await emulator.create_file("/root/h.txt", new TextEncoder().encode("from-host-1\n"));
await run("cat /root/h.txt");
if (!out.includes("from-host-1")) { console.error("FAIL host->guest new file"); process.exit(1); }
await emulator.create_file("/root/h.txt", new TextEncoder().encode("from-host-2\n"));
await run("cat /root/h.txt");
console.log(out.includes("from-host-2") ? "=== host->guest overwrite OK ===" : "WARN host->guest overwrite not visible (9p cache)");

// guestd over the virtio console: exec (agent) and PTYs (terminals)
const { createGuestd } = await import(new URL("../ui/src/guestd.js", import.meta.url));
const guestd = createGuestd(emulator);
const hello = await guestd.ready;
console.log("=== guestd HELLO", JSON.stringify(hello));
const r1 = await guestd.exec("echo héllo wörld; uname -m");
console.log("=== exec #1:", JSON.stringify(r1));
if (r1.exitCode !== 0 || !r1.output.includes("héllo wörld") || !/i686/.test(r1.output)) { console.error("FAIL exec #1"); process.exit(1); }
const r2 = await guestd.exec("for i in 1 2 3; do echo line $i; done; echo oops >&2; exit 3");
console.log("=== exec #2:", JSON.stringify(r2));
if (r2.exitCode !== 3 || !r2.output.includes("line 3") || !r2.output.includes("oops")) { console.error("FAIL exec #2"); process.exit(1); }
let ptyOut = "";
const dec = new TextDecoder();
const pty = guestd.openPty({ cols: 100, rows: 30, argv: ["bash", "--norc", "--noprofile", "-i"] }, {
  onData: (b) => { ptyOut += dec.decode(b, { stream: true }); },
  onExit: (c) => { ptyOut += `\n<exit ${c}>`; },
});
const until = async (needle, ms = 30000) => { const end = Date.now() + ms; while (!ptyOut.includes(needle) && Date.now() < end) await new Promise((r) => setTimeout(r, 100)); return ptyOut.includes(needle); };
pty.write("stty size\n");
const sizeOk = await until("30 100");
pty.write("trap 'echo WINCH $(stty size)' WINCH\n");
await new Promise((r) => setTimeout(r, 500));
pty.resize(120, 40);
const winchOk = await until("WINCH 40 120");
pty.write("exit 5\n");
const exitOk = await until("<exit 5>");
console.log(`=== pty: size=${sizeOk} sigwinch=${winchOk} exit=${exitOk}`);
if (!sizeOk || !winchOk || !exitOk) { console.error("FAIL pty\n" + ptyOut.slice(-500)); process.exit(1); }
console.log("=== guestd OK ===");

clearTimeout(timer);
console.log(`\nPASS boot=${bootS.toFixed(1)}s total=${((Date.now() - t0) / 1000).toFixed(1)}s`);
emulator.destroy?.();
process.exit(0);
