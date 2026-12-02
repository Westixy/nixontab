// Who may reach the Internet through the WISP relay (--network granted, the
// default): admins, and the users an admin granted it to; the others keep
// their WISP connection (llm.internal) but nothing goes out.
// usage: node tests/network-grant.mjs [path/to/nixontabd]
//   (cargo build in server/: server/target/debug/nixontabd)
import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import assert from "node:assert/strict";

const root = path.join(path.dirname(new URL(import.meta.url).pathname), "..");
const bin = path.resolve(process.argv[2] ?? path.join(root, "server/target/debug/nixontabd"));

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "nixontab-network-"));
fs.mkdirSync(path.join(tmp, "site"));
const state = path.join(tmp, "state");
// The admin, made on the server (as in production).
const made = spawnSync(bin, ["--state", state, "--create-user", "boss"], { env: { ...process.env, NIXONTAB_PASSWORD: "correct horse battery" } });
assert.equal(made.status, 0, `create the admin: ${made.stderr}`);

const freePort = () => new Promise((r) => { const s = net.createServer().listen(0, "127.0.0.1", () => { const p = s.address().port; s.close(() => r(p)); }); });
const port = await freePort();
const host = `localhost:${port}`;
// Private addresses allowed: the destination is a listener on this machine.
const server = spawn(bin, ["--site", path.join(tmp, "site"), "--listen", `127.0.0.1:${port}`, "--state", state, "--admin", "boss", "--wisp-allow-private"], { stdio: ["ignore", "ignore", "inherit"] });
let accepted = 0;
const target = net.createServer((c) => { accepted++; c.end(); }).listen(0, "127.0.0.1");
await new Promise((r) => target.once("listening", r));
const targetPort = target.address().port;
process.on("exit", () => { server.kill(); target.close(); fs.rmSync(tmp, { recursive: true, force: true }); });

const json = { "content-type": "application/json" };
let guest;
for (let i = 0; ; i++) {
  try { guest = await (await fetch(`http://${host}/api/session`, { method: "POST" })).json(); break; }
  catch { if (i > 100) throw new Error("nixontabd did not start"); await new Promise((r) => setTimeout(r, 100)); }
}
const auth = (t) => ({ authorization: `Bearer ${t}` });
const session = (t) => fetch(`http://${host}/api/session`, { method: "POST", headers: auth(t) }).then((r) => r.json());
const grant = async (t) => (await (await fetch(`http://${host}/api/llm/grant`, { method: "POST", headers: auth(t) })).json()).grant;
const setNetwork = (t, id, allowed) => fetch(`http://${host}/api/admin/network`, { method: "POST", headers: { ...json, ...auth(t) }, body: JSON.stringify({ id, allowed }) });

/** One WISP connection: open a TCP stream to the target; "blocked" (CLOSE 0x48) or "open" (the target accepted it). */
async function tryConnect(token) {
  const before = accepted;
  const ws = new WebSocket(`ws://${host}/wisp/?grant=${await grant(token)}`, { headers: { origin: `http://${host}` } });
  ws.binaryType = "arraybuffer";
  const result = await new Promise((resolve, reject) => {
    const timer = setTimeout(() => resolve(accepted > before ? "open" : "nothing"), 3000);
    ws.onerror = () => { clearTimeout(timer); reject(new Error("wisp: no connection")); };
    ws.onmessage = (e) => {
      const b = new Uint8Array(e.data);
      if (b[0] === 0x04 && b[1] === 7 && b[5] === 0x48) { clearTimeout(timer); resolve("blocked"); }
    };
    ws.onopen = () => {
      const name = new TextEncoder().encode("127.0.0.1");
      const f = new Uint8Array(8 + name.length);
      f[0] = 0x01; new DataView(f.buffer).setUint32(1, 7, true);
      f[5] = 0x01; new DataView(f.buffer).setUint16(6, targetPort, true);
      f.set(name, 8);
      ws.send(f);
    };
  });
  ws.close();
  if (result === "nothing" && accepted > before) return "open";
  return result;
}

// A guest: no network by default, the relay still answers (blocked, not refused).
assert.equal((await session(guest.token)).network, false, "a guest has no network");
assert.equal(await tryConnect(guest.token), "blocked", "a guest's connection is blocked");

// The admin: always.
const login = await (await fetch(`http://${host}/api/account/login`, { method: "POST", headers: json, body: JSON.stringify({ username: "boss", password: "correct horse battery" }) })).json();
const admin = login.token;
assert.ok(admin, "the admin signs in");
assert.equal((await session(admin)).network, true, "an admin has the network");
assert.equal(await tryConnect(admin), "open", "an admin's connection goes out");

// Only an admin grants it.
assert.equal((await setNetwork(guest.token, guest.id, true)).status, 403, "a guest cannot grant itself the network");
const ok = await setNetwork(admin, guest.id, true);
assert.equal(ok.status, 200, "the admin grants it");
assert.deepEqual(await ok.json(), { id: guest.id, network: true });
assert.equal((await session(guest.token)).network, true, "granted");
assert.equal(await tryConnect(guest.token), "open", "a granted guest's connection goes out");
const list = await (await fetch(`http://${host}/api/admin/users`, { headers: auth(admin) })).json();
assert.equal(list.find((u) => u.id === guest.id)?.network, true, "the admin's list shows it");

// Revoked: blocked again, from the next connection.
assert.equal((await setNetwork(admin, guest.id, false)).status, 200, "the admin revokes it");
assert.equal(await tryConnect(guest.token), "blocked", "a revoked guest's connection is blocked");
const log = fs.readFileSync(path.join(state, "users", guest.id, "access.log"), "utf8");
assert.match(log, /network granted by admin boss/);
assert.match(log, /network revoked by admin boss/);

console.log("ok: network grant (guests blocked by default, admins always, granted and revoked by an admin, logged)");
process.exit(0);
