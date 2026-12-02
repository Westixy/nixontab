// nixontabd's abuse limits end to end (doc/audit/security-server.md): WISP
// needs a grant, refuses other sites' pages and too many tabs, never reaches
// the host's own network; sign-ins are capped.
// usage: node tests/server-hardening.mjs [path/to/nixontabd]
//   (cargo build in server/: server/target/debug/nixontabd)
import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import assert from "node:assert/strict";

const root = path.join(path.dirname(new URL(import.meta.url).pathname), "..");
const bin = path.resolve(process.argv[2] ?? path.join(root, "server/target/debug/nixontabd"));

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "nixontab-hardening-"));
fs.mkdirSync(path.join(tmp, "site"));
const free = await new Promise((r) => { const s = net.createServer().listen(0, "127.0.0.1", () => { const p = s.address().port; s.close(() => r(p)); }); });
const host = `localhost:${free}`;
const server = spawn(bin, ["--site", path.join(tmp, "site"), "--listen", `127.0.0.1:${free}`, "--state", path.join(tmp, "state"), "--network", "all"], { stdio: ["ignore", "ignore", "inherit"] });
process.on("exit", () => { server.kill(); fs.rmSync(tmp, { recursive: true, force: true }); });
let token;
for (let i = 0; ; i++) {
  try { token = (await (await fetch(`http://${host}/api/session`, { method: "POST" })).json()).token; break; }
  catch { if (i > 100) throw new Error("nixontabd did not start"); await new Promise((r) => setTimeout(r, 100)); }
}
const session = (t) => fetch(`http://${host}/api/session`, { method: "POST", headers: { authorization: `Bearer ${t}` } }).then((r) => r.json());
const grant = async () => (await (await fetch(`http://${host}/api/llm/grant`, { method: "POST", headers: { authorization: `Bearer ${token}` } })).json()).grant;

/** A WebSocket handshake: the status, and the socket if it was accepted. */
function upgrade(urlPath, headers = {}) {
  return new Promise((resolve, reject) => {
    const req = http.request({ host: "127.0.0.1", port: free, path: urlPath, headers: {
      host, connection: "Upgrade", upgrade: "websocket", "sec-websocket-version": "13", "sec-websocket-key": "dGhlIHNhbXBsZSBub25jZQ==", ...headers } });
    req.on("upgrade", (res, socket) => resolve({ status: res.statusCode, socket }));
    req.on("response", (res) => { res.resume(); resolve({ status: res.statusCode }); });
    req.on("error", reject);
    req.end();
  });
}

// No grant: no relay.
assert.equal((await upgrade("/wisp/")).status, 401, "wisp without a grant");
assert.equal((await upgrade("/wisp/?grant=nope")).status, 401, "wisp with a bad grant");

// Another site's page: refused, grant or not.
const g = await grant();
assert.equal((await upgrade(`/wisp/?grant=${g}`, { origin: "https://evil.example" })).status, 403, "cross-site wisp");
assert.equal((await upgrade("/api/proxy/x/control", { origin: "https://evil.example" })).status, 403, "cross-site proxy control");

// The site's own page: accepted; a few tabs per user, not more.
const open = [];
for (let i = 0; i < 4; i++) {
  const r = await upgrade(`/wisp/?grant=${await grant()}`, { origin: `http://${host}` });
  assert.equal(r.status, 101, `wisp ${i + 1}`);
  open.push(r.socket);
}
assert.equal((await upgrade(`/wisp/?grant=${g}`)).status, 429, "a fifth wisp connection");
open.forEach((s) => s.destroy());
await new Promise((r) => setTimeout(r, 200));

// The page's way: the grant as a cookie (HttpOnly, Strict, on /wisp/ only), not in the URL.
const gr = await fetch(`http://${host}/api/llm/grant`, { method: "POST", headers: { authorization: `Bearer ${token}` } });
const cookie = gr.headers.get("set-cookie") ?? "";
assert.match(cookie, /^nixontab-grant=[0-9a-f]{48}; Path=\/wisp\/; HttpOnly; SameSite=Strict/, cookie);
const byCookie = await upgrade("/wisp/", { origin: `http://${host}`, cookie: cookie.split(";")[0] });
assert.equal(byCookie.status, 101, "wisp with the grant's cookie");
byCookie.socket.destroy();
await new Promise((r) => setTimeout(r, 200));

// The relay itself: a connection to the host's loopback is blocked (CLOSE 0x48).
const ws = new WebSocket(`ws://${host}/wisp/?grant=${g}`);
ws.binaryType = "arraybuffer";
const reason = await new Promise((resolve, reject) => {
  ws.onerror = () => reject(new Error("wisp: no connection"));
  ws.onmessage = (e) => {
    const b = new Uint8Array(e.data);
    if (b[0] === 0x04 && b[1] === 7) resolve(b[5]);
  };
  ws.onopen = () => {
    const hostname = new TextEncoder().encode("127.0.0.1");
    const f = new Uint8Array(5 + 3 + hostname.length);
    f[0] = 0x01; new DataView(f.buffer).setUint32(1, 7, true);
    f[5] = 0x01; new DataView(f.buffer).setUint16(6, free, true);
    f.set(hostname, 8);
    ws.send(f);
  };
});
ws.close();
assert.equal(reason, 0x48, "loopback blocked");

// A new password: checked, this browser stays signed in, the others are signed out.
const json = { "content-type": "application/json" };
const me = { ...json, authorization: `Bearer ${token}` };
assert.equal((await fetch(`http://${host}/api/account/register`, { method: "POST", headers: me, body: JSON.stringify({ username: "carla", password: "correct horse battery" }) })).status, 200);
const signin = await fetch(`http://${host}/api/account/login`, { method: "POST", headers: json, body: JSON.stringify({ username: "carla", password: "correct horse battery" }) });
assert.equal(signin.status, 200, "sign in");
const other = (await signin.json()).token;
assert.equal((await session(other)).username, "carla", "the other browser is signed in");
const change = (current) => fetch(`http://${host}/api/account/password`, { method: "POST", headers: me, body: JSON.stringify({ current, new: "a brand new password" }) });
assert.equal((await change("not the password")).status, 400, "wrong current password");
assert.equal((await change("correct horse battery")).status, 204, "password changed");
assert.equal((await session(token)).username, "carla", "this browser stays signed in");
assert.equal((await session(other)).username, null, "another browser is signed out (a new guest)");

// Sign-ins: ten tries per name and address in ten minutes, then 429 (last: it uses up this address's tries).
const statuses = [];
for (let i = 0; i < 11; i++) {
  const r = await fetch(`http://${host}/api/account/login`, { method: "POST", headers: json, body: JSON.stringify({ username: "nobody", password: "wrong password" }) });
  statuses.push(r.status);
}
assert.ok(statuses.slice(0, 9).every((s) => s === 400), `first tries: ${statuses}`);
assert.equal(statuses[10], 429, "past ten tries");

// Hardening headers on the site.
const r = await fetch(`http://${host}/`);
assert.equal(r.headers.get("x-content-type-options"), "nosniff");
assert.equal(r.headers.get("referrer-policy"), "same-origin");

console.log("ok: server hardening (wisp grant by cookie or query, origin, per-user cap, loopback blocked, login cap, password change, headers)");
process.exit(0);
