// Browser smoke test: serve the site, open it in headless Chromium, collect
// JS errors, screenshot the splash and the booted workbench, check that the
// explorer lists the VM's files and a terminal is open.
// usage: node tests/ui-smoke.mjs <site-dir> <out-dir>
//   env: CHROMIUM=/path/to/chromium  PUPPETEER=/path/to/node_modules/puppeteer-core
//        BOOT=scratch|snapshot   HEADED=1 (visible window, WSLg ok)   KEEP_OPEN=1 (leave it open)
//        BASE_URL=http://127.0.0.1:8080/ (test a running nixontabd instead of the built-in static server)
import http from "node:http";
import fs from "node:fs";
import path from "node:path";

const site = path.resolve(process.argv[2] ?? "result");
const out = path.resolve(process.argv[3] ?? "smoke-out");
fs.mkdirSync(out, { recursive: true });
const { default: puppeteer } = await import(process.env.PUPPETEER ?? "puppeteer-core");

const TYPES = { ".html": "text/html", ".js": "text/javascript", ".mjs": "text/javascript", ".css": "text/css",
  ".wasm": "application/wasm", ".json": "application/json", ".svg": "image/svg+xml", ".ttf": "font/ttf" };
const server = http.createServer((req, res) => {
  let p = decodeURIComponent(new URL(req.url, "http://x").pathname);
  if (p.endsWith("/")) p += "index.html";
  const file = path.join(site, p);
  if (!file.startsWith(site) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) { res.writeHead(404); return res.end(); }
  res.writeHead(200, { "Content-Type": TYPES[path.extname(file)] ?? "application/octet-stream" });
  fs.createReadStream(file).pipe(res);
}).listen(0, "127.0.0.1");
await new Promise((r) => server.once("listening", r));
const boot = process.env.BOOT ?? "scratch"; // scratch | snapshot
const base = process.env.BASE_URL ?? `http://127.0.0.1:${server.address().port}/`;
const url = `${base}?boot=${boot}`;
const headed = !!process.env.HEADED;

const t0 = Date.now();
const ts = () => `${((Date.now() - t0) / 1000).toFixed(1)}s`;
const browser = await puppeteer.launch({
  executablePath: process.env.CHROMIUM,
  headless: !headed,
  args: ["--no-sandbox", "--window-size=1440,900", ...(headed ? ["--ozone-platform=wayland"] : [])],
  protocolTimeout: 900_000,
  defaultViewport: headed ? null : { width: 1440, height: 900 },
});
const page = await browser.newPage();
const errors = [];
page.on("pageerror", (e) => { errors.push(String(e)); console.log(ts(), "PAGEERROR", String(e).slice(0, 300)); });
page.on("console", (m) => { if (m.type() === "error") { errors.push(m.text()); console.log(ts(), "console.error", m.text().slice(0, 300)); } });
page.on("requestfailed", (r) => console.log(ts(), "REQFAIL", r.url().slice(0, 120), r.failure()?.errorText));

await page.goto(url, { waitUntil: "domcontentloaded" });
await new Promise((r) => setTimeout(r, 15000));
await page.screenshot({ path: path.join(out, "1-splash.png") });
await page.click("#splash .toggle").catch(() => {});
await new Promise((r) => setTimeout(r, 1500));
await page.screenshot({ path: path.join(out, "2-splash-log.png") });
console.log(ts(), "splash screenshots taken");

const ok = await page.waitForFunction(() => !document.getElementById("splash"), { timeout: 360_000, polling: 1000 })
  .then(() => true, () => false);
console.log(ts(), ok ? "splash gone: booted" : "TIMEOUT waiting for boot");
await new Promise((r) => setTimeout(r, 4000));
await page.screenshot({ path: path.join(out, "3-workbench.png") });

// Open the agent view (Leptos, in the sidebar)
await page.click('.activitybar .action-label[aria-label="Agent"]').catch((e) => console.log(ts(), "no agent icon", e.message));
await new Promise((r) => setTimeout(r, 1500));
await page.screenshot({ path: path.join(out, "4-agent.png") });

const guestdProbe = await page.evaluate(async () => {
  const g = window.nixontab?.vm?.guestd;
  if (!g) return { error: "no window.nixontab" };
  const exec = await g.exec("echo exec-ok; tty || true", { timeoutMs: 20000 }).catch((e) => ({ error: String(e) }));
  const net = await g.exec("ip -4 -brief addr show | grep -v '^lo'; curl -sS -m 30 -o /dev/null -w 'github %{http_code}' https://github.com; echo; nix --version; ls /etc/nixos",
    { timeoutMs: 60000 }).catch((e) => ({ error: String(e) }));
  return { stats: g.stats, openChannels: [...g.channels.keys()], exec, net };
});
console.log(ts(), "guestd:", JSON.stringify(guestdProbe));

const report = await page.evaluate(() => ({
  agentView: !!document.querySelector(".nx-agent"),
  agentForm: !!document.querySelector(".nx-agent .nx-form select"),
  workbench: !!document.querySelector(".monaco-workbench"),
  explorerRows: [...document.querySelectorAll(".explorer-folders-view .monaco-list-row")].map((r) => r.textContent?.trim()).slice(0, 20),
  terminals: document.querySelectorAll(".terminal-wrapper, .xterm").length,
  activityBar: [...document.querySelectorAll(".activitybar .action-label")].map((a) => a.getAttribute("aria-label")).filter(Boolean),
}));
console.log(ts(), JSON.stringify(report, null, 1));
fs.writeFileSync(path.join(out, "report.json"), JSON.stringify({ ok, report, errors }, null, 1));
if (process.env.KEEP_OPEN) {
  console.log(ts(), "KEEP_OPEN: close the browser window to end the test");
  await new Promise((r) => browser.once("disconnected", r));
} else {
  await browser.close();
}
server.close();
const netOk = /github (200|301|302)/.test(guestdProbe.net?.output ?? "");
console.log(ts(), "network:", netOk ? "ok" : "no", process.env.BASE_URL ? "" : "(no /wisp/ on the built-in server: not required)");
const pass = ok && guestdProbe.exec?.exitCode === 0 && (netOk || !process.env.BASE_URL) && report.workbench && report.terminals > 0 && report.agentView && report.agentForm;
console.log(pass ? "PASS" : "FAIL", `errors=${errors.length}`);
process.exit(pass ? 0 : 1);
