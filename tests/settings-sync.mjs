// The user's settings follow them (ui/src/settings.ts, server/src/settings.rs),
// in Chromium under the real nixontabd, as two devices of one user: the first
// device's settings go up when the server has none; the second device gets
// them (and reloads once into the user's language); a window opened later
// changes the layout on the server; a bad document is refused.
// usage: node tests/settings-sync.mjs <site-dir> <path/to/nixontabd>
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
const state = fs.mkdtempSync(path.join(os.tmpdir(), "nixontab-settings-"));
const server = spawn(bin, ["--site", site, "--listen", `127.0.0.1:${port}`, "--state", state, "--network", "all"], { stdio: ["ignore", "ignore", "inherit"] });
process.on("exit", () => { server.kill(); fs.rmSync(state, { recursive: true, force: true }); });
for (let i = 0; ; i++) {
  try { await fetch(`http://127.0.0.1:${port}/api/catalog`); break; } catch { if (i > 100) throw new Error("nixontabd did not start"); await new Promise((r) => setTimeout(r, 100)); }
}
const base = `http://localhost:${port}/`;
const t0 = Date.now();
const ts = () => `${((Date.now() - t0) / 1000).toFixed(1)}s`;
const results = {};
const check = (name, ok, detail) => { results[name] = { ok: !!ok, detail }; console.log(ts(), ok ? "ok  " : "FAIL", name, ok ? "" : JSON.stringify(detail).slice(0, 500)); };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const browser = await puppeteer.launch({ executablePath: process.env.CHROMIUM, headless: true, protocolTimeout: 900_000, args: ["--no-sandbox", "--lang=en-US"] });

// Device A: settings made here before the server had any.
const a = await browser.createBrowserContext();
const pa = await a.newPage();
await pa.goto(base, { waitUntil: "domcontentloaded" });
const token = await pa.waitForFunction(() => localStorage.getItem("nixontab.token"), { timeout: 60_000 }).then((h) => h.jsonValue());
const getSettings = async () => (await fetch(`http://127.0.0.1:${port}/api/settings`, { headers: { authorization: `Bearer ${token}` } })).json();
check("no settings on the server at first", Object.keys(await getSettings()).length === 0);
await pa.evaluate(() => {
  localStorage.setItem("nixontab.lang", "fr");
  localStorage.setItem("nixontab.ui", "user");
  localStorage.setItem("nixontab.vm.settings", JSON.stringify({ cpus: 2, memoryMiB: 1024, keep: true }));
});
await pa.reload({ waitUntil: "domcontentloaded" });
let s = {};
for (let i = 0; i < 30 && !s.machine; i++) { await sleep(500); s = await getSettings(); }
check("device A's settings went up (none on the server)", s.version === 1 && s.language === "fr" && s.interface === "user" && s.machine?.cpus === 2 && s.machine?.memoryMiB === 1024, s);

// Device B: the same user, nothing local; gets them, and reloads into French once.
const b = await browser.createBrowserContext();
const pb = await b.newPage();
await pb.evaluateOnNewDocument((t) => { if (!localStorage.getItem("nixontab.token")) localStorage.setItem("nixontab.token", t); }, token);
let navigations = 0;
pb.on("framenavigated", (f) => { if (f === pb.mainFrame()) navigations++; });
await pb.goto(base, { waitUntil: "domcontentloaded" });
await pb.waitForFunction(() => localStorage.getItem("nixontab.lang") === "fr", { timeout: 60_000 }).catch(() => {});
await sleep(4000);
const local = await pb.evaluate(() => ({ lang: localStorage.getItem("nixontab.lang"), ui: localStorage.getItem("nixontab.ui"), vm: localStorage.getItem("nixontab.vm.settings"), htmlText: document.body.innerText.slice(0, 300) }));
check("device B got the language, interface and machine", local.lang === "fr" && local.ui === "user" && JSON.parse(local.vm ?? "{}").cpus === 2, local);
check("device B reloaded once into French", navigations === 2, { navigations });

// Device A boots; opening a window changes the layout on the server.
for (let i = 0; i < 60 && !(await pa.$("#splash .menu.who")); i++) await sleep(1000);
if (await pa.$("#splash .menu.who")) await pa.keyboard.press("Enter");
const booted = await pa.waitForFunction(() => !document.getElementById("splash"), { timeout: 600_000, polling: 1000 }).then(() => true, () => false);
check("device A boots on its machine choice", booted);
if (booted) {
  await pa.evaluate(() => window.nixontab.wm.open("terminal"));
  let layout = null;
  for (let i = 0; i < 20; i++) { await sleep(500); layout = (await getSettings()).layout; if (layout?.open?.includes("terminal")) break; }
  check("the window layout follows (terminal opened on A)", layout?.open?.includes("terminal"), layout);
}

// The server refuses what is not a settings document.
const bad = await fetch(`http://127.0.0.1:${port}/api/settings`, { method: "PUT", headers: { authorization: `Bearer ${token}`, "content-type": "application/json" },
  body: JSON.stringify({ version: 1, machine: { cpus: 999 } }) });
check("a bad document is refused (400)", bad.status === 400, bad.status);

await browser.close();
const failed = Object.entries(results).filter(([, r]) => !r.ok).map(([k]) => k);
console.log(failed.length ? `FAIL: ${failed.join(", ")}` : `PASS (${Object.keys(results).length} checks)`);
process.exit(failed.length ? 1 : 0);
