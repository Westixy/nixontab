// Baloo on IronClaw, in Chromium with the VM and the real nixontabd
// (ux-overhaul.md step B): with the assistant's engine set to IronClaw,
// Baloo's window starts `ironclaw serve` in the VM and shows its WebUI through
// the port proxy, logged in, although IronClaw refuses frames (the proxy lets
// the user's page, and only it, frame it).
// usage: node tests/ui-baloo.mjs <site-dir> <path/to/nixontabd> [out-dir]
//   env: as tests/vm-features.mjs (CHROMIUM, PUPPETEER; run under `env -u LD_LIBRARY_PATH`)
import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import net from "node:net";
import os from "node:os";
import path from "node:path";

const site = path.resolve(process.argv[2] ?? "result-site");
const bin = path.resolve(process.argv[3] ?? "server/target/debug/nixontabd");
const out = path.resolve(process.argv[4] ?? "ui-baloo-out");
fs.mkdirSync(out, { recursive: true });
const { default: puppeteer } = await import(process.env.PUPPETEER ?? "puppeteer-core");

const port = await new Promise((r) => { const s = net.createServer().listen(0, "127.0.0.1", () => { const p = s.address().port; s.close(() => r(p)); }); });
const state = fs.mkdtempSync(path.join(os.tmpdir(), "nixontab-baloo-"));
const server = spawn(bin, ["--site", site, "--listen", `127.0.0.1:${port}`, "--state", state], { stdio: ["ignore", "ignore", "inherit"] });
process.on("exit", () => { server.kill(); fs.rmSync(state, { recursive: true, force: true }); });
for (let i = 0; ; i++) {
  try { await fetch(`http://127.0.0.1:${port}/api/catalog`); break; } catch { if (i > 100) throw new Error("nixontabd did not start"); await new Promise((r) => setTimeout(r, 100)); }
}

const t0 = Date.now();
const ts = () => `${((Date.now() - t0) / 1000).toFixed(1)}s`;
const results = {};
const check = (name, ok, detail) => { results[name] = { ok: !!ok, detail }; console.log(ts(), ok ? "ok  " : "FAIL", name, ok ? "" : JSON.stringify(detail).slice(0, 600)); };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const browser = await puppeteer.launch({
  executablePath: process.env.CHROMIUM, headless: true, protocolTimeout: 900_000,
  args: ["--no-sandbox", "--window-size=1440,900", "--lang=en-US"], defaultViewport: { width: 1440, height: 900 },
});
const page = await browser.newPage();
page.on("pageerror", (e) => console.log(ts(), "PAGEERROR", String(e).slice(0, 300)));
await page.goto(`http://localhost:${port}/`, { waitUntil: "domcontentloaded" });
const token = await page.waitForFunction(() => localStorage.getItem("nixontab.token"), { timeout: 60_000 }).then((h) => h.jsonValue());
const put = await fetch(`http://127.0.0.1:${port}/api/modules`, { method: "PUT", headers: { authorization: `Bearer ${token}`, "content-type": "application/json" },
  body: JSON.stringify({ assistant: { enabled: true, values: { engine: "ironclaw" } } }) });
check("the assistant's engine set to IronClaw", put.status === 204, put.status);
await page.reload({ waitUntil: "domcontentloaded" });
for (let i = 0; i < 60 && !(await page.$("#splash .menu.who")); i++) await sleep(1000);
if (await page.$("#splash .menu.who")) await page.keyboard.press("Enter");
const booted = await page.waitForFunction(() => !document.getElementById("splash"), { timeout: 600_000, polling: 1000 }).then(() => true, () => false);
check("boot", booted);
if (!booted) process.exit(1);

// Baloo's window: a frame on p3000-<token>.localhost, at IronClaw's login.
const src = await page.waitForFunction(() => document.querySelector(".wm-dock .nx-guest iframe")?.src || null, { timeout: 180_000, polling: 1000 })
  .then((h) => h.jsonValue(), () => null);
check("Baloo's window frames IronClaw through the proxy", /^http:\/\/p3000-[0-9a-f]{32}\.localhost:\d+\/login\?token=[0-9a-f]{32,}/.test(src ?? ""), src);
if (!src) { await page.screenshot({ path: path.join(out, "no-frame.png") }); }

// The headers the proxy gives IronClaw's pages: framable by this page only.
if (src) {
  const u = new URL(src);
  const hdr = await new Promise((resolve) => http.get({ host: "127.0.0.1", port, path: "/", headers: { host: u.host } }, (res) => { res.resume(); resolve(res.headers); }).on("error", (e) => resolve({ error: String(e) })));
  check("X-Frame-Options removed, frame-ancestors = the user's page only",
    !hdr["x-frame-options"] && /frame-ancestors http:\/\/localhost:\d+(;|$)/.test(hdr["content-security-policy"] ?? ""), hdr["content-security-policy"]);
}

// IronClaw's app runs in the frame (logged in: not its login page any more).
await sleep(8000);
const frame = page.frames().find((f) => f.url().includes(".localhost:") && f.url().startsWith("http://p3000-"));
const inside = frame ? await frame.evaluate(() => ({ url: location.pathname, title: document.title, text: document.body?.innerText?.slice(0, 400) ?? "", app: !!document.querySelector("#root, #app, main") })).catch((e) => ({ error: String(e) })) : null;
check("IronClaw's WebUI is running in the frame", inside && inside.title === "IronClaw" && inside.app && (inside.text ?? "").length > 0, inside);
check("logged in (left the login page)", inside && inside.url !== "/login", inside?.url);
await page.screenshot({ path: path.join(out, "baloo-ironclaw.png") });

await browser.close();
fs.writeFileSync(path.join(out, "results.json"), JSON.stringify(results, null, 1));
const failed = Object.entries(results).filter(([, r]) => !r.ok).map(([k]) => k);
console.log(failed.length ? `FAIL: ${failed.join(", ")}` : `PASS (${Object.keys(results).length} checks)`);
process.exit(failed.length ? 1 : 0);
