// The Bureau's window can be closed and reopened (window-manager.md), in
// Chromium with the VM: closed from its title bar, the empty desktop says so
// and offers it back; "Mowgli" in the bar reopens it, as it was.
// usage: node tests/wm-close.mjs <site-dir> <path/to/nixontabd>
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
const state = fs.mkdtempSync(path.join(os.tmpdir(), "nixontab-wm-"));
const server = spawn(bin, ["--site", site, "--listen", `127.0.0.1:${port}`, "--state", state, "--network", "all"], { stdio: ["ignore", "ignore", "inherit"] });
process.on("exit", () => { server.kill(); fs.rmSync(state, { recursive: true, force: true }); });
for (let i = 0; ; i++) {
  try { await fetch(`http://127.0.0.1:${port}/api/catalog`); break; } catch { if (i > 100) throw new Error("nixontabd did not start"); await new Promise((r) => setTimeout(r, 100)); }
}
const results = {};
const check = (name, ok, detail) => { results[name] = { ok: !!ok, detail }; console.log(ok ? "ok  " : "FAIL", name, ok ? "" : JSON.stringify(detail)); };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const browser = await puppeteer.launch({ executablePath: process.env.CHROMIUM, headless: true, protocolTimeout: 900_000,
  args: ["--no-sandbox", "--lang=en-US", "--window-size=1440,900"], defaultViewport: { width: 1440, height: 900 } });
const page = await browser.newPage();
await page.goto(`http://localhost:${port}/`, { waitUntil: "domcontentloaded" });
await page.waitForFunction(() => localStorage.getItem("nixontab.token"), { timeout: 60_000 });
await page.evaluate(() => localStorage.setItem("nixontab.onboarded", "true"));
await page.reload({ waitUntil: "domcontentloaded" });
for (let i = 0; i < 60 && !(await page.$("#splash .menu.who")); i++) await sleep(1000);
if (await page.$("#splash .menu.who")) await page.keyboard.press("Enter");
check("boot", await page.waitForFunction(() => !document.getElementById("splash"), { timeout: 600_000, polling: 1000 }).then(() => true, () => false));
await sleep(2000);

const bureauShown = () => page.evaluate(() => { const d = document.querySelector(".desk"); const w = d?.closest(".wm-win"); return !!w && !w.hidden; });
check("the Bureau is open", await bureauShown());
const closed = await page.evaluate(() => { const w = document.querySelector(".desk")?.closest(".wm-win"); const b = w?.querySelector(".wm-close"); b?.click(); return !!b; });
await sleep(500);
check("it has a close button, and closes", closed && !(await bureauShown()));
const empty = await page.evaluate(() => { const e = document.querySelector(".wm-empty"); return e && !e.hidden ? e.innerText : null; });
check("the empty desktop says how to get a window back", /No window open/.test(empty ?? "") && /Open · Wizard/.test(empty ?? ""), empty);
await page.click(".wm-brand");
await sleep(500);
check("\"Mowgli\" in the bar reopens it", await bureauShown());
check("as it was (not mounted again)", await page.evaluate(() => document.querySelectorAll(".desk").length === 1));
await browser.close();
const failed = Object.entries(results).filter(([, r]) => !r.ok).map(([k]) => k);
console.log(failed.length ? `FAIL: ${failed.join(", ")}` : `PASS (${Object.keys(results).length} checks)`);
process.exit(failed.length ? 1 : 0);
