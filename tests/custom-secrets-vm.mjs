// "My secrets" in Chromium with the VM and the real nixontabd: a file with its
// permissions and owner, another under the home (its directory made), an
// environment variable seen by a login shell; then an entry removed from the
// configuration: its file deleted at the next session refresh.
// usage: node tests/custom-secrets-vm.mjs <site-dir> <path/to/nixontabd>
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
const state = fs.mkdtempSync(path.join(os.tmpdir(), "nixontab-cs-"));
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

const browser = await puppeteer.launch({ executablePath: process.env.CHROMIUM, headless: true, protocolTimeout: 900_000, args: ["--no-sandbox", "--lang=en-US"] });
const page = await browser.newPage();
page.on("pageerror", (e) => console.log(ts(), "PAGEERROR", String(e).slice(0, 300)));
await page.goto(`http://localhost:${port}/`, { waitUntil: "domcontentloaded" });
const token = await page.waitForFunction(() => localStorage.getItem("nixontab.token"), { timeout: 60_000 }).then((h) => h.jsonValue());
const auth = { authorization: `Bearer ${token}` };
const putModules = (cfg) => fetch(`http://127.0.0.1:${port}/api/modules`, { method: "PUT", headers: { ...auth, "content-type": "application/json" }, body: JSON.stringify(cfg) });
const both = { secrets: { enabled: true, instances: [
  { id: "tmpfile", as: "file", target: "/tmp/nx-secret", mode: "640" },
  { id: "token", as: "file", target: "/home/user/.config/app/token" },
  { id: "api", as: "env", variable: "API_TOKEN" }] } };
check("configuration accepted by the server", (await putModules(both)).status === 204);
const tricky = "s3cr3t 'quoted' $HOME `id`";
for (const [n, v] of [["custom/tmpfile", "file content\nline 2"], ["custom/token", "ghp_example"], ["custom/api", tricky]])
  await fetch(`http://127.0.0.1:${port}/api/secrets/${n}`, { method: "PUT", headers: auth, body: v });
await page.evaluate(() => localStorage.setItem("nixontab.onboarded", "true"));
await page.reload({ waitUntil: "domcontentloaded" });
for (let i = 0; i < 60 && !(await page.$("#splash .menu.who")); i++) await sleep(1000);
if (await page.$("#splash .menu.who")) await page.keyboard.press("Enter");
check("boot", await page.waitForFunction(() => !document.getElementById("splash"), { timeout: 600_000, polling: 1000 }).then(() => true, () => false));

const exec = (c) => page.evaluate((c) => window.nixontab.vm.exec(c, { timeoutMs: 60_000 }), c);
let r;
for (let i = 0; i < 30; i++) { r = await exec("test -f /tmp/nx-secret && stat -c '%a %U' /tmp/nx-secret && cat /tmp/nx-secret"); if (r.exitCode === 0) break; await sleep(1000); }
check("a file, its permissions and owner, its content", r.output === "640 user\nfile content\nline 2", r.output);
r = await exec("stat -c '%a %U' /home/user/.config/app/token && cat /home/user/.config/app/token && echo && stat -c '%U' /home/user/.config/app");
check("a file under the home, its directory made, 600 by default", r.output.trim() === "600 user\nghp_example\nuser", r.output);
r = await exec("bash -lc 'printf %s \"$API_TOKEN\"'");
check("an environment variable in a login shell, its value literal", r.output === tricky, r.output);
r = await exec("stat -c '%a %U' /run/nixontab/user-env");
check("the variables' file: 600, the user's", r.output.trim() === "600 user", r.output);

// Remove the first entry: its file goes at the next refresh, the others stay.
await putModules({ secrets: { ...both.secrets, instances: both.secrets.instances.slice(1) } });
await page.evaluate(() => window.nixontab.refreshSession());
r = await exec("test -e /tmp/nx-secret && echo still || echo gone; test -f /home/user/.config/app/token && echo kept");
check("a removed entry's file is deleted, the others kept", r.output.trim() === "gone\nkept", r.output);

await browser.close();
const failed = Object.entries(results).filter(([, r]) => !r.ok).map(([k]) => k);
console.log(failed.length ? `FAIL: ${failed.join(", ")}` : `PASS (${Object.keys(results).length} checks)`);
process.exit(failed.length ? 1 : 0);
