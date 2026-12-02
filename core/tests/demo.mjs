// The demo page in headless Chromium: served by nixontab-relay (the site and
// /wisp/), it boots the bare NixOS, opens a terminal, and a command typed
// there runs in the guest (with the network, through the relay).
// usage: node tests/demo.mjs <site-dir> <nixontab-relay> [out-dir]
//   env: BASE_URL=http://127.0.0.1:8080/  a server already running (the nested demo:
//        nixonwasm serving the site from its guest), instead of starting one;
//        BOOT_TIMEOUT=<s> (default 300)
//        BASIC_AUTH=user:password  the server's credentials (HTTP Basic)
//   env: CHROMIUM=/path/to/chromium  PUPPETEER=/path/to/puppeteer-core (ESM entry)
//        run under `env -u LD_LIBRARY_PATH` (nixpkgs' Chromium)
import { spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const [site = "result", relay = "result-1/bin/nixontab-relay", out = "demo-out"] = process.argv.slice(2);
fs.mkdirSync(out, { recursive: true });
const { default: puppeteer } = await import(process.env.PUPPETEER ?? "puppeteer-core");

const port = 18000 + Math.floor(Math.random() * 1000);
const base = process.env.BASE_URL ?? `http://127.0.0.1:${port}/`;
const server = process.env.BASE_URL ? null : spawn(relay, ["--site", path.resolve(site), "--listen", `127.0.0.1:${port}`], { stdio: ["ignore", "inherit", "inherit"] });
if (server) await new Promise((r) => setTimeout(r, 1000));

const t0 = Date.now();
const ts = () => `${((Date.now() - t0) / 1000).toFixed(1)}s`;
const browser = await puppeteer.launch({
  executablePath: process.env.CHROMIUM,
  headless: true,
  args: ["--no-sandbox", "--window-size=1200,800"],
  protocolTimeout: 600_000,
  defaultViewport: { width: 1200, height: 800 },
});
const errors = [];
let ok = false;
try {
  const page = await browser.newPage();
  if (process.env.BASIC_AUTH) {
    const [username, ...rest] = process.env.BASIC_AUTH.split(":");
    await page.authenticate({ username, password: rest.join(":") });
  }
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("console", (m) => { if (m.type() === "error" && !/^\[(host|net)\] /.test(m.text())) errors.push(m.text()); }); // unkernel logs its own lines as errors
  await page.goto(`${base}?fresh`, { waitUntil: "domcontentloaded" });
  await page.waitForSelector(".term .xterm", { timeout: Number(process.env.BOOT_TIMEOUT ?? 300) * 1000 });
  console.log(ts(), "booted:", await page.$eval("#status", (e) => e.textContent));
  await new Promise((r) => setTimeout(r, 2000));
  // Typed in the terminal; its output read back with vm.exec (xterm draws on WebGL: no text in the DOM).
  await page.keyboard.type("{ echo DEMO-$(id -un)-$(uname -m); curl -sI https://cache.nixos.org | head -1; } > /tmp/demo.out\n");
  const text = () => page.evaluate(() => window.vm.exec("cat /tmp/demo.out 2>/dev/null").then((r) => r.output));
  for (let i = 0; i < 60 && !(/DEMO-user-aarch64/.test(await text()) && /HTTP\/\S+ 200/.test(await text())); i++) await new Promise((r) => setTimeout(r, 1000));
  const t = await text();
  await page.screenshot({ path: path.join(out, "demo.png") });
  console.log(ts(), /DEMO-user-aarch64/.test(t) ? "PASS terminal (user, aarch64)" : "FAIL terminal");
  console.log(ts(), /HTTP\/\S+ 200/.test(t) ? "PASS network through the relay" : "FAIL network");
  ok = /DEMO-user-aarch64/.test(t) && /HTTP\/\S+ 200/.test(t) && errors.length === 0;
  if (errors.length) console.log("page errors:", errors.slice(0, 5));
} finally {
  await browser.close();
  server?.kill();
}
console.log(ok ? "ALL PASS" : "FAILED");
process.exit(ok ? 0 : 1);
