// In Chromium, with the VM, under the real nixontabd: what can only be seen
// with the guest running. The bash prompt and the message of the day; the
// page's secret allowlist asked directly over vsock (bypassing secretd); the
// port proxy to a web server in the VM, and its window.
// usage: node tests/vm-features.mjs <site-dir> <path/to/nixontabd> [out-dir]
//   env: CHROMIUM=/path/to/chromium (nix build --inputs-from . nixpkgs#chromium)
//        PUPPETEER=/path/to/puppeteer-core/lib/esm/puppeteer/puppeteer-core.js (its ESM entry)
//   A stray LD_LIBRARY_PATH breaks Nix's chromium: run it under `env -u LD_LIBRARY_PATH`.
import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import net from "node:net";
import os from "node:os";
import path from "node:path";

const site = path.resolve(process.argv[2] ?? "result-site");
const bin = path.resolve(process.argv[3] ?? "server/target/debug/nixontabd");
const out = path.resolve(process.argv[4] ?? "vm-features-out");
fs.mkdirSync(out, { recursive: true });
const { default: puppeteer } = await import(process.env.PUPPETEER ?? "puppeteer-core");

const port = await new Promise((r) => { const s = net.createServer().listen(0, "127.0.0.1", () => { const p = s.address().port; s.close(() => r(p)); }); });
const state = fs.mkdtempSync(path.join(os.tmpdir(), "nixontab-vm-"));
const server = spawn(bin, ["--site", site, "--listen", `127.0.0.1:${port}`, "--state", state, "--network", "all"], { stdio: ["ignore", "ignore", "inherit"] });
process.on("exit", () => { server.kill(); fs.rmSync(state, { recursive: true, force: true }); });
for (let i = 0; ; i++) {
  try { await fetch(`http://127.0.0.1:${port}/api/catalog`); break; } catch { if (i > 100) throw new Error("nixontabd did not start"); await new Promise((r) => setTimeout(r, 100)); }
}

const t0 = Date.now();
const ts = () => `${((Date.now() - t0) / 1000).toFixed(1)}s`;
const results = {};
const check = (name, ok, detail) => { results[name] = { ok: !!ok, detail }; console.log(ts(), ok ? "ok  " : "FAIL", name, ok ? "" : JSON.stringify(detail).slice(0, 600)); };

const browser = await puppeteer.launch({
  executablePath: process.env.CHROMIUM, headless: true, protocolTimeout: 900_000,
  args: ["--no-sandbox", "--window-size=1440,900"], defaultViewport: { width: 1440, height: 900 },
});
const page = await browser.newPage();
page.on("pageerror", (e) => console.log(ts(), "PAGEERROR", String(e).slice(0, 300)));
// A host name, not 127.0.0.1: the proxy's p<port>-<token>.localhost subdomains need one.
await page.goto(`http://localhost:${port}/`, { waitUntil: "domcontentloaded" });
// The full image (secretd, python…) boots once a module is on: turn the assistant on
// (no guest secret; mail stays off, for the "disabled module" check), then reload.
const token = await page.waitForFunction(() => localStorage.getItem("nixontab.token"), { timeout: 60_000 }).then((h) => h.jsonValue());
const put = await fetch(`http://127.0.0.1:${port}/api/modules`, { method: "PUT", headers: { authorization: `Bearer ${token}`, "content-type": "application/json" },
  body: JSON.stringify({ assistant: { enabled: true } }) });
check("modules: the assistant turned on through the API", put.status === 204, put.status);
await page.reload({ waitUntil: "domcontentloaded" });
for (let i = 0; i < 60 && !(await page.$("#splash .menu.who")); i++) await new Promise((r) => setTimeout(r, 1000));
if (await page.$("#splash .menu.who")) await page.keyboard.press("Enter");
const booted = await page.waitForFunction(() => !document.getElementById("splash"), { timeout: 600_000, polling: 1000 }).then(() => true, () => false);
check("boot", booted);
if (!booted) { await page.screenshot({ path: path.join(out, "boot-timeout.png") }); process.exit(1); }
await page.waitForFunction(() => window.nixontab?.vm, { timeout: 60_000 });

const exec = (cmd, timeoutMs = 60_000) => page.evaluate((c, t) => window.nixontab.vm.exec(c, { timeoutMs: t }), cmd, timeoutMs);

// The prompt and the message of the day (an interactive login bash, as a terminal).
check("the full image", (await exec("systemctl is-active nixontab-secretd")).output.trim() === "active");
const sh = await exec(`TERM=xterm-256color bash -lic '__nx_prompt; printf "PS1=%s\\n" "\${PS1@P}"' 2>&1 | sed 's/\\x1b\\[[0-9;]*m//g' | tail -12`);
check("motd", /Mowgli · nixontab/.test(sh.output) && /NixOS 26\.05 · aarch64/.test(sh.output), sh.output);
check("prompt", /PS1=.*/.test(sh.output) && /~/.test(sh.output), sh.output);
const quiet = await exec(`bash -ic 'true' 2>&1 | grep -c Mowgli || true`);
check("motd only in login shells", quiet.output.trim() === "0", quiet.output);

// The guest's secrets, asked straight over vsock (no secretd): the page's allowlist decides.
const py = `$(sed -n '1s/^#!//p' $(systemctl show -P ExecStart nixontab-secretd | grep -o '/nix/store/[^ ;]*nixontab-secretd' | head -1))`;
const ask = (name) => `${py} -c 'import socket,sys; s=socket.socket(socket.AF_VSOCK,socket.SOCK_STREAM); s.connect((2,6420)); s.sendall(b"{\\"name\\":\\"${name}\\",\\"program\\":\\"test\\"}\\n"); print(s.makefile().readline().strip())'`;
const sec = await exec([ask("llm/anthropic"), ask("ssh/id_ed25519"), ask("mail/perso"), ask("git/github.com")].join("; "));
const lines = sec.output.trim().split("\n");
check("vsock: llm/* refused by the page", /not for the guest/.test(lines[0]), lines[0]);
check("vsock: ssh/* refused by the page", /not for the guest/.test(lines[1]), lines[1]);
check("vsock: a disabled module's secret refused", /not for the guest/.test(lines[2]), lines[2]);
check("vsock: git/* passes the allowlist (then: no such secret)", lines[3] && !/not for the guest/.test(lines[3]) && /error/.test(lines[3]), lines[3]);

// The port proxy: a web server in the VM, through nixontabd, on its own origin.
await exec(`mkdir -p /tmp/www && echo 'hello from the VM' > /tmp/www/index.html && (setsid ${py} -m http.server 3000 --bind 127.0.0.1 --directory /tmp/www >/tmp/www.log 2>&1 &) ; sleep 3; cat /tmp/www.log`);
const svc = await page.evaluate(async () => { const s = await window.nixontab.ports.service(3000); return { url: s.url }; });
check("proxy: a URL of its own", /^http:\/\/p3000-[0-9a-f]{32}\.localhost:\d+\/$/.test(svc.url), svc);
const viaProxy = await new Promise((resolve) => {
  const u = new URL(svc.url);
  http.get({ host: "127.0.0.1", port, path: "/", headers: { host: u.host } }, (res) => {
    let d = ""; res.on("data", (c) => (d += c)); res.on("end", () => resolve({ status: res.statusCode, body: d, coep: res.headers["cross-origin-embedder-policy"] }));
  }).on("error", (e) => resolve({ error: String(e) }));
});
check("proxy: GET through nixontabd and the page", viaProxy.status === 200 && /hello from the VM/.test(viaProxy.body) && viaProxy.coep === "require-corp", viaProxy);
await page.evaluate(() => window.nixontab.openGuestPort(3000, { title: "test" }));
const framed = await page.waitForFunction(() => {
  const f = document.querySelector(".nx-guest iframe");
  return f && f.src.startsWith("http://p3000-");
}, { timeout: 30_000 }).then(() => true, () => false);
await new Promise((r) => setTimeout(r, 4000));
const frame = page.frames().find((f) => f.url().startsWith("http://p3000-"));
const frameText = frame ? await frame.evaluate(() => document.body?.innerText ?? "").catch((e) => String(e)) : "(no frame)";
check("proxy: the window's frame shows it (COEP)", framed && /hello from the VM/.test(frameText), { framed, frameText });
await page.screenshot({ path: path.join(out, "proxy-window.png") });

await browser.close();
fs.writeFileSync(path.join(out, "results.json"), JSON.stringify(results, null, 1));
const failed = Object.entries(results).filter(([, r]) => !r.ok).map(([k]) => k);
console.log(failed.length ? `FAIL: ${failed.join(", ")}` : `PASS (${Object.keys(results).length} checks)`);
process.exit(failed.length ? 1 : 0);
