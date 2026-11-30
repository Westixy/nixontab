// Resume the guest from a saved state (no boot) and check it works.
// usage: node tests/snapshot-node.mjs <site-dir> <state.bin[.zst]>
import fs from "node:fs";
import path from "node:path";
import { machineOptions } from "../ui/src/vmconfig.js";
import { createGuestd } from "../ui/src/guestd.js";

const site = path.resolve(process.argv[2]);
const state = path.resolve(process.argv[3]);
const { V86 } = await import(path.join(site, "vendor/v86/libv86.mjs"));
const boot = JSON.parse(fs.readFileSync(path.join(site, "guest/boot.json"), "utf8"));
const t0 = Date.now();
const log = (...a) => console.log(`${((Date.now() - t0) / 1000).toFixed(1).padStart(6)}s`, ...a);
setTimeout(() => { console.error("TIMEOUT"); process.exit(1); }, 300_000).unref();

const emulator = new V86(machineOptions((p) => path.join(site, p) + (p.endsWith("/") ? "/" : ""), { cmdline: boot.cmdline, initialState: state, relayUrl: "ws://127.0.0.1:9/wisp/" }));
emulator.add_listener("emulator-ready", () => log("emulator ready (state loaded)"));
const guestd = createGuestd(emulator);
await guestd.ready;
log("guestd answered", JSON.stringify(await guestd.ready));
const r = await guestd.exec(`date -s @${Math.floor(Date.now() / 1000)} >/dev/null; uptime; systemctl is-system-running; ls /run/current-system/sw/bin | wc -l; echo resumed > /root/resumed; cat /root/resumed`);
log("exec:", JSON.stringify(r));
let out = "";
const pty = guestd.openPty({ cols: 90, rows: 20, argv: ["bash", "--norc", "-i"] }, { onData: (b) => { out += new TextDecoder().decode(b); } });
pty.write("stty size; exit\n");
while (!out.includes("20 90") && Date.now() - t0 < 60_000) await new Promise((r) => setTimeout(r, 100));
log("pty:", out.includes("20 90") ? "ok" : "FAILED");
const ok = r.exitCode === 0 && /running/.test(r.output) && r.output.includes("resumed") && out.includes("20 90");
console.log(ok ? `PASS resume=${((Date.now() - t0) / 1000).toFixed(1)}s` : "FAIL");
process.exit(ok ? 0 : 1);
