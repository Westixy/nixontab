// The onboarding (ux-overhaul.md step D), in Chromium with the VM and the
// real nixontabd: a new user lands on it instead of Home; picks Mail; the
// module is on (saved on the server); connects it "later"; meets Baloo
// (the assistant's form); finishes on Home; it is remembered in their
// settings, so it does not come back.
// usage: node tests/ui-onboarding.mjs <site-dir> <path/to/nixontabd> [out-dir]
//   env: as tests/vm-features.mjs (CHROMIUM, PUPPETEER; run under `env -u LD_LIBRARY_PATH`)
import { spawn } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";

const site = path.resolve(process.argv[2] ?? "result-site");
const bin = path.resolve(process.argv[3] ?? "server/target/debug/nixontabd");
const out = path.resolve(process.argv[4] ?? "ui-onboarding-out");
fs.mkdirSync(out, { recursive: true });
const { default: puppeteer } = await import(process.env.PUPPETEER ?? "puppeteer-core");

const port = await new Promise((r) => { const s = net.createServer().listen(0, "127.0.0.1", () => { const p = s.address().port; s.close(() => r(p)); }); });
const state = fs.mkdtempSync(path.join(os.tmpdir(), "nixontab-onb-"));
const server = spawn(bin, ["--site", site, "--listen", `127.0.0.1:${port}`, "--state", state, "--network", "all"], { stdio: ["ignore", "ignore", "inherit"] });
process.on("exit", () => { server.kill(); fs.rmSync(state, { recursive: true, force: true }); });
for (let i = 0; ; i++) {
  try { await fetch(`http://127.0.0.1:${port}/api/catalog`); break; } catch { if (i > 100) throw new Error("nixontabd did not start"); await new Promise((r) => setTimeout(r, 100)); }
}
const t0 = Date.now();
const ts = () => `${((Date.now() - t0) / 1000).toFixed(1)}s`;
const results = {};
const check = (name, ok, detail) => { results[name] = { ok: !!ok, detail }; console.log(ts(), ok ? "ok  " : "FAIL", name, ok ? "" : JSON.stringify(detail).slice(0, 500)); };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const browser = await puppeteer.launch({ executablePath: process.env.CHROMIUM, headless: true, protocolTimeout: 900_000,
  args: ["--no-sandbox", "--window-size=1440,900", "--lang=en-US"], defaultViewport: { width: 1440, height: 900 } });
const page = await browser.newPage();
page.on("pageerror", (e) => console.log(ts(), "PAGEERROR", String(e).slice(0, 300)));
const boot = async () => {
  for (let i = 0; i < 60 && !(await page.$("#splash .menu.who")); i++) await sleep(1000);
  if (await page.$("#splash .menu.who")) await page.keyboard.press("Enter");
  return page.waitForFunction(() => !document.getElementById("splash"), { timeout: 600_000, polling: 1000 }).then(() => true, () => false);
};
const clickText = (sel, text) => page.evaluate((sel, text) => {
  const b = [...document.querySelectorAll(sel)].find((e) => e.textContent.trim().includes(text));
  if (b) b.click();
  return !!b;
}, sel, text);
const title = () => page.$eval(".onboarding h1", (h) => h.textContent).catch(() => null);

await page.goto(`http://localhost:${port}/`, { waitUntil: "domcontentloaded" });
const token = await page.waitForFunction(() => localStorage.getItem("nixontab.token"), { timeout: 60_000 }).then((h) => h.jsonValue());
const api = async (p) => (await fetch(`http://127.0.0.1:${port}/api/${p}`, { headers: { authorization: `Bearer ${token}` } })).json();
check("boot", await boot());

const onb = await page.waitForSelector(".onboarding", { timeout: 30_000 }).then(() => true, () => false);
check("a new user lands on the onboarding", onb && (await title()) === "Welcome", await title());
await page.screenshot({ path: path.join(out, "1-welcome.png") });

await clickText(".onboarding footer button", "Continue");
await sleep(500);
check("step 2: what do you want to do", (await title()) === "What do you want to do?", await title());
await clickText(".onboarding .card.choice", "Mail");
await page.screenshot({ path: path.join(out, "2-choose.png") });
await clickText(".onboarding footer button", "Continue");
await page.waitForFunction(() => /^Connect /.test(document.querySelector(".onboarding h1")?.textContent ?? ""), { timeout: 30_000 }).catch(() => {});
check("step 3: connect the chosen module", /^Connect Mail/.test((await title()) ?? ""), await title());
const mods = await api("modules");
check("Mail is on, saved on the server", mods.mail?.enabled === true, mods);
await page.screenshot({ path: path.join(out, "3-connect.png") });

await clickText(".onboarding footer button", "Later");
await sleep(500);
check("step 4: meet Baloo, with the assistant's form", (await title()) === "Meet Baloo" && !!(await page.$(".onboarding .card.detail")), await title());
await page.screenshot({ path: path.join(out, "4-baloo.png") });
await clickText(".onboarding footer button", "Finish");
await sleep(1000);
check("finished on Home", !(await page.$(".onboarding")) && !!(await page.$(".desk .main h1")), await page.$eval(".desk .main h1", (h) => h.textContent).catch(() => null));

let s = {};
for (let i = 0; i < 20 && !s.onboarded; i++) { await sleep(500); s = await api("settings"); }
check("remembered in the user's settings", s.onboarded === true, s);
await page.reload({ waitUntil: "domcontentloaded" });
await boot();
await sleep(3000);
check("it does not come back", !(await page.$(".onboarding")), null);

await browser.close();
const failed = Object.entries(results).filter(([, r]) => !r.ok).map(([k]) => k);
console.log(failed.length ? `FAIL: ${failed.join(", ")}` : `PASS (${Object.keys(results).length} checks)`);
process.exit(failed.length ? 1 : 0);
