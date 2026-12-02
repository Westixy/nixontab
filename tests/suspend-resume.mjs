// Suspend and resume (suspend-resume.md), in Chromium with the VM: a state
// only in memory (a file in /tmp's tmpfs, a running process), the session
// saved (gzip'd then encrypted: its size checked), the page reloaded: the
// machine resumes (no boot) with that state, and fast.
// usage: node tests/suspend-resume.mjs <site-dir> <path/to/nixontabd>
//   env: as tests/vm-features.mjs (CHROMIUM, PUPPETEER; run under `env -u LD_LIBRARY_PATH`)
import { spawn } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";

const site = path.resolve(process.argv[2] ?? "result-site");
const bin = path.resolve(process.argv[3] ?? "server/target/debug/nixontabd");
const { default: puppeteer } = await import(process.env.PUPPETEER ?? "puppeteer-core");
const port = await new Promise((r) => { const s = net.createServer().listen(0, "127.0.0.1", () => { const p = s.address().port; s.close(() => r(p)); }); });
const state = fs.mkdtempSync(path.join(os.tmpdir(), "nixontab-sr-"));
const server = spawn(bin, ["--site", site, "--listen", `127.0.0.1:${port}`, "--state", state, "--network", "all"], { stdio: ["ignore", "ignore", "inherit"] });
process.on("exit", () => { server.kill(); fs.rmSync(state, { recursive: true, force: true }); });
for (let i = 0; ; i++) {
  try { await fetch(`http://127.0.0.1:${port}/api/catalog`); break; } catch { if (i > 100) throw new Error("nixontabd did not start"); await new Promise((r) => setTimeout(r, 100)); }
}
const t0 = Date.now();
const ts = () => `${((Date.now() - t0) / 1000).toFixed(1)}s`;
const results = {};
const check = (name, ok, detail) => { results[name] = { ok: !!ok, detail }; console.log(ts(), ok ? "ok  " : "FAIL", name, ok ? "" : JSON.stringify(detail).slice(0, 400)); };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const browser = await puppeteer.launch({ executablePath: process.env.CHROMIUM, headless: true, protocolTimeout: 900_000, args: ["--no-sandbox", "--lang=en-US"] });
const page = await browser.newPage();
page.on("console", (m) => { if (/session saved|resum/i.test(m.text())) console.log(ts(), "console:", m.text().slice(0, 200)); });
await page.goto(`http://localhost:${port}/`, { waitUntil: "domcontentloaded" });
await page.waitForFunction(() => localStorage.getItem("nixontab.token"), { timeout: 60_000 });
await page.evaluate(() => localStorage.setItem("nixontab.onboarded", "true"));
await page.reload({ waitUntil: "domcontentloaded" });
const start = async () => {
  for (let i = 0; i < 60 && !(await page.$("#splash .menu.who")); i++) await sleep(1000);
  if (await page.$("#splash .menu.who")) await page.keyboard.press("Enter");
  const t = Date.now();
  const ok = await page.waitForFunction(() => !document.getElementById("splash") && window.nixontab?.vm, { timeout: 600_000, polling: 500 }).then(() => true, () => false);
  return { ok, ms: Date.now() - t };
};
const first = await start();
check("boot", first.ok);
const exec = (c) => page.evaluate((c) => window.nixontab.vm.exec(c, { timeoutMs: 30_000 }), c);
await exec("echo only-in-memory > /tmp/proof; (setsid sleep 100000 >/dev/null 2>&1 &); sleep 1");
check("kept persistently (OPFS)", await page.evaluate(() => window.nixontab.vm.persistence) === "opfs");
const tSave = Date.now();
const meta = await page.evaluate(() => window.nixontab.vm.save());
const saveMs = Date.now() - tSave;
const MiB = (meta?.bytes ?? 0) / 2 ** 20;
check(`saved, compressed (${MiB.toFixed(1)} MiB in ${(saveMs / 1000).toFixed(1)} s)`, meta && MiB > 1 && MiB < 60, meta);

await page.reload({ waitUntil: "domcontentloaded" });
const again = await start();
check("the page comes back", again.ok);
const resumed = await page.evaluate(() => window.nixontab.vm.resumed);
check(`it resumed, no boot (${(again.ms / 1000).toFixed(1)} s after "who")`, resumed === true, { resumed });
const st = await exec("cat /tmp/proof; pgrep -x sleep >/dev/null && echo sleeping");
check("the state in memory is there (tmpfs file, process)", st.output.trim() === "only-in-memory\nsleeping", st.output);

await browser.close();
const failed = Object.entries(results).filter(([, r]) => !r.ok).map(([k]) => k);
console.log(failed.length ? `FAIL: ${failed.join(", ")}` : `PASS (${Object.keys(results).length} checks)`);
process.exit(failed.length ? 1 : 0);
