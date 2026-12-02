// Réglages › Connexions from the format 2 manifests, in Chromium with the VM
// and the real nixontabd (doc/functionnalities/ux-overhaul.md, step A):
// services and projects grouped; an instance named by its meaning (the
// mailbox's address) and its secret too, never the vault name; a field shown
// by its `when` (the FTP password only when publishing over FTP); "Test the
// connection" runs the manifest's command in the VM.
// usage: node tests/ui-connections.mjs <site-dir> <path/to/nixontabd> [out-dir]
//   env: as tests/vm-features.mjs (CHROMIUM, PUPPETEER; run under `env -u LD_LIBRARY_PATH`)
import { spawn } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";

const site = path.resolve(process.argv[2] ?? "result-site");
const bin = path.resolve(process.argv[3] ?? "server/target/debug/nixontabd");
const out = path.resolve(process.argv[4] ?? "ui-connections-out");
fs.mkdirSync(out, { recursive: true });
const { default: puppeteer } = await import(process.env.PUPPETEER ?? "puppeteer-core");

const port = await new Promise((r) => { const s = net.createServer().listen(0, "127.0.0.1", () => { const p = s.address().port; s.close(() => r(p)); }); });
const state = fs.mkdtempSync(path.join(os.tmpdir(), "nixontab-ui-"));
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

const browser = await puppeteer.launch({
  executablePath: process.env.CHROMIUM, headless: true, protocolTimeout: 900_000,
  args: ["--no-sandbox", "--window-size=1440,900", "--lang=en-US"], defaultViewport: { width: 1440, height: 900 },
});
const page = await browser.newPage();
page.on("pageerror", (e) => console.log(ts(), "PAGEERROR", String(e).slice(0, 300)));
await page.goto(`http://localhost:${port}/`, { waitUntil: "domcontentloaded" });

// A user with a mailbox (its server does not exist: the test must fail, from the VM) and a site on GitHub.
const token = await page.waitForFunction(() => localStorage.getItem("nixontab.token"), { timeout: 60_000 }).then((h) => h.jsonValue());
const put = await fetch(`http://127.0.0.1:${port}/api/modules`, { method: "PUT", headers: { authorization: `Bearer ${token}`, "content-type": "application/json" },
  body: JSON.stringify({
    mail: { enabled: true, instances: [{ id: "perso", address: "me@example.ch", imap: "127.0.0.1:1993", security: "none" }] },
    sites: { enabled: true, instances: [{ id: "blog", publish: "github", source: "github.com/me/blog" }] },
  }) });
check("configuration saved (checked by the server)", put.status === 204, put.status);
await page.reload({ waitUntil: "domcontentloaded" });
for (let i = 0; i < 60 && !(await page.$("#splash .menu.who")); i++) await sleep(1000);
if (await page.$("#splash .menu.who")) await page.keyboard.press("Enter");
const booted = await page.waitForFunction(() => !document.getElementById("splash"), { timeout: 600_000, polling: 1000 }).then(() => true, () => false);
check("boot", booted);
if (!booted) process.exit(1);
await page.waitForFunction(() => window.nixontab?.openSettings, { timeout: 60_000 });

// Connexions › Mail.
await page.evaluate(() => window.nixontab.openSettings("connections", "mail"));
await page.waitForSelector(".modules-groups .group-title", { timeout: 30_000 });
await sleep(1500);
const mail = await page.evaluate(() => ({
  groups: [...document.querySelectorAll(".modules-groups .group-title")].map((h) => h.firstChild?.textContent?.trim()),
  cards: [...document.querySelectorAll(".modules-groups .modules-grid")].map((g) => [...g.querySelectorAll(".module b")].map((b) => b.textContent)),
  instance: document.querySelector(".card.detail .instance header b")?.textContent,
  secrets: [...document.querySelectorAll(".card.detail .field.secret label")].map((l) => l.textContent),
  text: document.querySelector(".card.detail")?.innerText ?? "",
}));
check("services and projects grouped", JSON.stringify(mail.groups) === JSON.stringify(["Services", "Projects"]) && mail.cards[0].includes("Mail") && mail.cards[0].includes("Accounting") && !mail.cards[0].includes("Websites") && JSON.stringify(mail.cards[1]) === JSON.stringify(["Websites"]), mail);
check("the mailbox named by its address", /me@example\.ch/.test(mail.instance ?? ""), mail.instance);
check("its secret named by its meaning, not the vault name", mail.secrets.some((s) => /· me@example\.ch/.test(s)) && !/mail\/perso/.test(mail.text), mail.secrets);
await page.screenshot({ path: path.join(out, "1-mail.png") });

// Test the connection: himalaya in the VM, against a server that is not there.
const testBtn = await page.$(".card.detail .test-connection button");
check("a test button (the manifest has a test)", !!testBtn);
if (testBtn) {
  await testBtn.click();
  const res = await page.waitForSelector(".card.detail .test-connection .chip", { timeout: 60_000 }).then((h) => h.evaluate((e) => ({
    chip: e.textContent, output: document.querySelector(".card.detail .test-output")?.textContent ?? "" })), () => null);
  check("the test ran in the VM and failed with the reason", res?.chip === "Failed" && res.output.length > 0 && !/command not found/.test(res.output), res);
  await page.screenshot({ path: path.join(out, "2-test.png") });
}

// Connexions › Websites: the FTP password only when publishing over FTP.
await page.evaluate(() => window.nixontab.openSettings("connections", "sites"));
await sleep(1500);
const ftpBefore = await page.$$eval(".card.detail .field.secret", (l) => l.length);
check("no FTP password while publishing on GitHub", ftpBefore === 0, ftpBefore);
const sel = await page.evaluateHandle(() => [...document.querySelectorAll(".card.detail select")].find((s) => [...s.options].some((o) => o.value === "ftp")));
await sel.asElement()?.select("ftp");
await sleep(800);
const ftpAfter = await page.$$eval(".card.detail .field.secret label", (l) => l.map((x) => x.textContent));
check("the FTP password once FTP is chosen (when)", ftpAfter.length === 1 && /FTP/.test(ftpAfter[0]), ftpAfter);
await page.screenshot({ path: path.join(out, "3-sites-ftp.png") });

// Réglages' list: "Find a setting" filters the sections (English and French words); Enter opens the first.
await page.evaluate(() => window.nixontab.openSettings("me"));
await sleep(800);
const search = await page.$(".settings-search input");
await search.type("imap");
await sleep(300);
const found = await page.$$eval(".settings-tab", (l) => l.map((t) => t.textContent.trim()));
await search.press("Enter");
await sleep(600);
const opened = await page.$eval(".subhead h2", (h) => h.textContent);
await search.click({ clickCount: 3 });
await search.type("disque");
await sleep(300);
const found2 = await page.$$eval(".settings-tab", (l) => l.map((t) => t.textContent.trim()));
check("settings search: filters, Enter opens the first match", JSON.stringify(found) === '["Connections"]' && opened === "Connections"
  && JSON.stringify(found2) === '["Machine"]', { found, opened, found2 });

await browser.close();
fs.writeFileSync(path.join(out, "results.json"), JSON.stringify(results, null, 1));
const failed = Object.entries(results).filter(([, r]) => !r.ok).map(([k]) => k);
console.log(failed.length ? `FAIL: ${failed.join(", ")}` : `PASS (${Object.keys(results).length} checks)`);
process.exit(failed.length ? 1 : 0);
