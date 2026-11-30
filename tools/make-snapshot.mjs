// Boot the guest headless, wait until guestd answers, quiesce, save the whole
// machine state. The browser can then resume from it instead of booting.
// usage: node tools/make-snapshot.mjs <site-dir> <out-state.bin> [timeout-seconds]
import fs from "node:fs";
import path from "node:path";
import { machineOptions } from "../ui/src/vmconfig.js";
import { createGuestd } from "../ui/src/guestd.js";

const site = path.resolve(process.argv[2]);
const outFile = path.resolve(process.argv[3]);
const timeoutS = Number(process.argv[4] ?? 1200);
const { V86 } = await import(path.join(site, "vendor/v86/libv86.mjs"));
const boot = JSON.parse(fs.readFileSync(path.join(site, "guest/boot.json"), "utf8"));

const t0 = Date.now();
const log = (...a) => console.log(`${((Date.now() - t0) / 1000).toFixed(1).padStart(6)}s`, ...a);
setTimeout(() => { console.error(`TIMEOUT after ${timeoutS}s`); process.exit(1); }, timeoutS * 1000).unref();

const emulator = new V86(machineOptions((p) => path.join(site, p) + (p.endsWith("/") ? "/" : ""), { cmdline: boot.cmdline, relayUrl: "ws://127.0.0.1:9/wisp/" /* never reached: same devices as the browser */ }));
// Mirror the serial console (boot log) to stderr when asked.
// (\r stripped: build logs treat it as "rewrite the line" and lose the text)
if (process.env.SNAPSHOT_VERBOSE) emulator.add_listener("serial0-output-byte", (b) => { if (b !== 13) process.stderr.write(String.fromCharCode(b)); });
const guestd = createGuestd(emulator);
await guestd.ready;
log("guestd is up");

// Let the boot settle (late units, timers), then shrink what RAM carries.
await new Promise((r) => setTimeout(r, 5000));
const r = await guestd.exec("systemctl is-system-running --wait >/dev/null 2>&1; sync; echo 3 > /proc/sys/vm/drop_caches; systemctl is-system-running; free -m | sed -n 2p");
log("guest state:", r.output.trim().replace(/\n/g, " | "));
await new Promise((r) => setTimeout(r, 1000));

await emulator.stop();
const state = new Uint8Array(await emulator.save_state());
fs.writeFileSync(outFile, state);
log(`saved ${(state.length / 1e6).toFixed(1)} MB to ${outFile}`);
emulator.destroy?.();
process.exit(0);
