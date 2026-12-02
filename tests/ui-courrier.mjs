// The Courrier space (ux-overhaul.md step E), in Chromium with the VM and the
// real nixontabd, against a real IMAP server (dovecot, started here, two
// messages): the latest messages listed with the unread ones marked; one read
// (its text, then marked read); a mailbox that does not answer says so in
// plain words.
// usage: node tests/ui-courrier.mjs <site-dir> <path/to/nixontabd> <path/to/dovecot> [out-dir]
//   (dovecot: nix build --inputs-from . nixpkgs#dovecot, then …/sbin/dovecot)
//   env: as tests/vm-features.mjs (CHROMIUM, PUPPETEER; run under `env -u LD_LIBRARY_PATH`)
import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";

const site = path.resolve(process.argv[2] ?? "result-site");
const bin = path.resolve(process.argv[3] ?? "server/target/debug/nixontabd");
const dovecot = path.resolve(process.argv[4]);
const out = path.resolve(process.argv[5] ?? "ui-courrier-out");
fs.mkdirSync(out, { recursive: true });
const { default: puppeteer } = await import(process.env.PUPPETEER ?? "puppeteer-core");
const freePort = () => new Promise((r) => { const s = net.createServer().listen(0, "127.0.0.1", () => { const p = s.address().port; s.close(() => r(p)); }); });

// The VM reaches the host through nixontabd's WISP relay: a LAN address (not loopback).
const hostIp = Object.values(os.networkInterfaces()).flat().find((a) => a.family === "IPv4" && !a.internal)?.address;
if (!hostIp) throw new Error("no non-loopback IPv4 address for the test IMAP server");

// dovecot, as this user, in a short directory (its unix sockets' paths are limited).
const imapDir = fs.mkdtempSync("/tmp/nxi-");
const imapPort = await freePort();
const user = os.userInfo().username, group = spawnSync("id", ["-gn"], { encoding: "utf8" }).stdout.trim();
for (const d of ["run", "state", "home"]) fs.mkdirSync(path.join(imapDir, d));
fs.writeFileSync(path.join(imapDir, "dovecot.conf"), `dovecot_config_version = 2.4.0
dovecot_storage_version = 2.4.0
protocols = imap
listen = *
base_dir = ${imapDir}/run
state_dir = ${imapDir}/state
log_path = ${imapDir}/dovecot.log
default_internal_user = ${user}
default_internal_group = ${group}
default_login_user = ${user}
ssl = no
auth_allow_cleartext = yes
auth_mechanisms = plain login
passdb static {
  password = test
}
userdb static {
  fields {
    uid = ${user}
    gid = ${group}
    home = ${imapDir}/home/%{user}
  }
}
mail_driver = maildir
mail_path = ~/Maildir
service imap-login {
  chroot =
  inet_listener imap {
    port = ${imapPort}
  }
}
service imap {
  chroot =
}
`);
// It daemonises: no pipes to it (they would stay open), then wait for its port.
const dv = spawnSync(dovecot, ["-c", path.join(imapDir, "dovecot.conf")], { stdio: "ignore" });
if (dv.status !== 0) throw new Error(`dovecot failed: ${fs.readFileSync(path.join(imapDir, "dovecot.log"), "utf8").slice(-500)}`);
for (let i = 0; ; i++) {
  const up = await new Promise((r) => { const s = net.connect(imapPort, "127.0.0.1", () => { s.end(); r(true); }); s.on("error", () => r(false)); });
  if (up) break;
  if (i > 50) throw new Error("dovecot did not listen");
  await new Promise((r) => setTimeout(r, 100));
}

// Two messages, through IMAP APPEND.
async function imap(lines) {
  const s = net.connect(imapPort, "127.0.0.1");
  let buf = "";
  s.on("data", (d) => (buf += d));
  const until = async (re) => { for (let i = 0; i < 100 && !re.test(buf); i++) await new Promise((r) => setTimeout(r, 50)); if (!re.test(buf)) throw new Error(`imap: ${buf}`); };
  await until(/^\* OK/m);
  for (const [i, l] of lines.entries()) {
    if (typeof l === "string") { s.write(`t${i} ${l}\r\n`); await until(new RegExp(`^t${i} OK`, "m")); continue; }
    s.write(`t${i} APPEND INBOX {${Buffer.byteLength(l.msg)}}\r\n`); await until(/^\+/m); buf = buf.replace(/^\+.*$/m, "");
    s.write(l.msg + "\r\n"); await until(new RegExp(`^t${i} OK`, "m"));
  }
  s.end();
}
const msg = (from, subject, body) => ({ msg: `From: ${from}\r\nTo: me@example.ch\r\nSubject: ${subject}\r\nDate: Mon, 30 Nov 2026 09:00:00 +0100\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n${body}\r\n` });
await imap(["LOGIN me@example.ch test", msg("Fiduciaire Dupont <compta@dupont.ch>", "Facture de mars", "Bonjour,\r\nVoici la facture de mars.\r\nCordialement"),
  msg("Marie <marie@example.ch>", "Rendez-vous jeudi", "Salut, on se voit jeudi a 10h ?"), "LOGOUT"]);

const port = await freePort();
const state = fs.mkdtempSync(path.join(os.tmpdir(), "nixontab-mail-"));
const server = spawn(bin, ["--site", site, "--listen", `127.0.0.1:${port}`, "--state", state, "--wisp-allow-private", "--network", "all"], { stdio: ["ignore", "ignore", "inherit"] });
process.on("exit", () => {
  server.kill();
  spawnSync(path.join(path.dirname(dovecot), "doveadm"), ["-c", path.join(imapDir, "dovecot.conf"), "stop"]);
  fs.rmSync(state, { recursive: true, force: true });
  fs.rmSync(imapDir, { recursive: true, force: true });
});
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
await page.goto(`http://localhost:${port}/`, { waitUntil: "domcontentloaded" });
const token = await page.waitForFunction(() => localStorage.getItem("nixontab.token"), { timeout: 60_000 }).then((h) => h.jsonValue());
const auth = { authorization: `Bearer ${token}` };
await fetch(`http://127.0.0.1:${port}/api/modules`, { method: "PUT", headers: { ...auth, "content-type": "application/json" }, body: JSON.stringify({
  mail: { enabled: true, instances: [
    { id: "perso", address: "me@example.ch", imap: `${hostIp}:${imapPort}`, security: "none", login: "me@example.ch" },
    { id: "nope", address: "nobody@example.ch", imap: `${hostIp}:1`, security: "none" }] } }) });
await fetch(`http://127.0.0.1:${port}/api/secrets/mail/perso`, { method: "PUT", headers: auth, body: "test" });
await fetch(`http://127.0.0.1:${port}/api/secrets/mail/nope`, { method: "PUT", headers: auth, body: "x" });
await page.evaluate(() => localStorage.setItem("nixontab.onboarded", "true"));
await page.reload({ waitUntil: "domcontentloaded" });
for (let i = 0; i < 60 && !(await page.$("#splash .menu.who")); i++) await sleep(1000);
if (await page.$("#splash .menu.who")) await page.keyboard.press("Enter");
check("boot", await page.waitForFunction(() => !document.getElementById("splash"), { timeout: 600_000, polling: 1000 }).then(() => true, () => false));
await sleep(3000); // the session's files (himalaya's configuration) are written after the boot

// Courrier, from the sidebar.
await page.evaluate(() => [...document.querySelectorAll(".desk .nav-item")].find((b) => /Mail/.test(b.textContent))?.click());
const rows = await page.waitForFunction(() => {
  const r = [...document.querySelectorAll(".courrier .mail-row")];
  return r.length ? r.map((x) => ({ who: x.querySelector(".who")?.textContent, subject: x.querySelector(".subject")?.textContent, unread: x.classList.contains("unread") })) : null;
}, { timeout: 120_000, polling: 1000 }).then((h) => h.jsonValue(), () => null);
check("the latest messages, unread marked", rows?.length === 2 && rows.some((r) => r.subject === "Facture de mars" && r.who === "Fiduciaire Dupont" && r.unread), rows);
await page.screenshot({ path: path.join(out, "1-list.png") });

await page.evaluate(() => [...document.querySelectorAll(".courrier .mail-row")].find((x) => /Facture de mars/.test(x.textContent))?.click());
const text = await page.waitForFunction(() => document.querySelector(".courrier .mail-text")?.textContent || null, { timeout: 60_000 }).then((h) => h.jsonValue(), () => null);
check("a message read", /Voici la facture de mars/.test(text ?? ""), text);
const nowRead = await page.evaluate(() => [...document.querySelectorAll(".courrier .mail-row")].find((x) => /Facture de mars/.test(x.textContent))?.classList.contains("unread"));
check("then marked read", nowRead === false, nowRead);
await page.screenshot({ path: path.join(out, "2-read.png") });

// The other mailbox does not answer: said in plain words, with a way to its settings.
await page.evaluate(() => [...document.querySelectorAll(".courrier .mail-accounts .tab")].find((t) => /nobody@example\.ch/.test(t.textContent))?.click());
const prob = await page.waitForFunction(() => document.querySelector(".courrier .mail-problem")?.innerText || null, { timeout: 90_000 }).then((h) => h.jsonValue(), () => null);
check("a mailbox that does not answer says so", /did not answer/.test(prob ?? "") && /Check its settings/.test(prob ?? ""), prob);
await page.screenshot({ path: path.join(out, "3-problem.png") });

await browser.close();
const failed = Object.entries(results).filter(([, r]) => !r.ok).map(([k]) => k);
console.log(failed.length ? `FAIL: ${failed.join(", ")}` : `PASS (${Object.keys(results).length} checks)`);
process.exit(failed.length ? 1 : 0);
