// The modules API end to end (server/src/catalog.rs, api.rs): the catalogue
// served from the site's manifests, a version 1 configuration migrated to
// version 2 when first read (the original kept), saves checked against the
// manifests, both shapes. And the page's loader reads /api/catalog to the
// same catalogue as the files (ui/src/catalog.ts).
// usage: node --experimental-strip-types tests/modules-api.mjs <path/to/nixontabd>
import { spawn } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import assert from "node:assert/strict";

const root = path.join(path.dirname(new URL(import.meta.url).pathname), "..");
const bin = path.resolve(process.argv[2] ?? path.join(root, "server/target/debug/nixontabd"));
const { catalogFromApi } = await import(path.join(root, "ui/src/catalog.ts"));

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "nixontab-modules-"));
const site = path.join(tmp, "site"), state = path.join(tmp, "state");
fs.cpSync(path.join(root, "ui/public/modules"), path.join(site, "modules"), { recursive: true });
const port = await new Promise((r) => { const s = net.createServer().listen(0, "127.0.0.1", () => { const p = s.address().port; s.close(() => r(p)); }); });
const base = `http://127.0.0.1:${port}`;
const server = spawn(bin, ["--site", site, "--listen", `127.0.0.1:${port}`, "--state", state, "--network", "all"], { stdio: ["ignore", "ignore", "inherit"] });
process.on("exit", () => { server.kill(); fs.rmSync(tmp, { recursive: true, force: true }); });
for (let i = 0; ; i++) {
  try { await fetch(`${base}/api/catalog`); break; } catch { if (i > 100) throw new Error("nixontabd did not start"); await new Promise((r) => setTimeout(r, 100)); }
}

const { id, token } = await (await fetch(`${base}/api/session`, { method: "POST" })).json();
const api = (p, init = {}) => fetch(`${base}/api/${p}`, { ...init, headers: { authorization: `Bearer ${token}`, "content-type": "application/json", ...init.headers } });
const put = (p, body) => api(p, { method: "PUT", body: JSON.stringify(body) });

// The catalogue: the site's manifests, and the page's loader gives the same catalogue as from the files.
const cat = await (await fetch(`${base}/api/catalog`)).json();
assert.deepEqual(cat.manifests.map((m) => m.id), ["mowgli/assistant", "mowgli/himalaya", "mowgli/dolibarr", "mowgli/website", "mowgli/secrets"]);
const v1ids = JSON.parse(fs.readFileSync(path.join(root, "tests/fixtures/catalog-v1.json"), "utf8")).modules.map((m) => m.id);
assert.deepEqual(catalogFromApi(cat).modules.slice(0, v1ids.length).map((m) => m.id), v1ids);

// A user whose configuration is still version 1 (as saved before M2).
const v1 = {
  mail: { enabled: true, instances: [{ id: "perso", address: "me@example.ch", imap: "imap.example.ch:993" }] },
  sites: { enabled: false, instances: [{ id: "blog", publish: "ftp", source: "ftp.host.ch" }] },
  gone: { enabled: true },
};
const userDir = path.join(state, "users", id);
fs.writeFileSync(path.join(userDir, "modules.json"), JSON.stringify(v1));

let r = await api("modules");
assert.equal(r.status, 200);
const { gone: _gone, ...known } = v1;
assert.deepEqual(await r.json(), known, "version 1 for the Bureau, the unknown module left out");
const stored = JSON.parse(fs.readFileSync(path.join(userDir, "modules.json"), "utf8"));
assert.deepEqual(stored, { version: 2, modules: { "mowgli/himalaya": v1.mail, "mowgli/website": v1.sites }, unknown: { gone: v1.gone } }, "migrated to version 2");
assert.deepEqual(JSON.parse(fs.readFileSync(path.join(userDir, "modules.v1.json"), "utf8")), v1, "the original kept");
assert.deepEqual(await (await api("modules/v2")).json(), stored);

// Saves: version 1 (the Bureau's) checked and stored as version 2, `unknown` kept.
const next = { ...known, assistant: { enabled: true, values: { engine: "claude-code", model: "claude-sonnet-5-5" } } };
assert.equal((await put("modules", next)).status, 204);
const after = JSON.parse(fs.readFileSync(path.join(userDir, "modules.json"), "utf8"));
assert.deepEqual(after.modules["mowgli/assistant"], next.assistant);
assert.deepEqual(after.unknown, { gone: v1.gone });
assert.deepEqual(JSON.parse(fs.readFileSync(path.join(userDir, "modules.v1.json"), "utf8")), v1, "the backup is not overwritten");

for (const [bad, why] of [
  [{ mail: { enabled: true, instances: [{ id: "perso", password: "hunter2" }] } }, /secret has no place/],
  [{ mail: { instances: [{ address: "not-an-email" }] } }, /not a valid email/],
  [{ nope: { enabled: true } }, /no such module/],
  [{ compta: { values: { url: "javascript:alert(1)" } } }, /not a valid url/],
]) {
  r = await put("modules", bad);
  assert.equal(r.status, 400, JSON.stringify(bad));
  assert.match((await r.json()).error, why);
}
assert.deepEqual(JSON.parse(fs.readFileSync(path.join(userDir, "modules.json"), "utf8")), after, "a refused save changes nothing");

// Version 2 saves.
assert.equal((await put("modules/v2", { version: 2, modules: { "mowgli/dolibarr": { enabled: true, values: { url: "https://compta.example.ch" } } } })).status, 204);
assert.deepEqual(await (await api("modules")).json(), { compta: { enabled: true, values: { url: "https://compta.example.ch" } } });
assert.equal((await put("modules/v2", { mail: {} })).status, 400, "version 2 needs its version");
assert.equal((await put("modules/v2", { version: 2, modules: { mail: {} } })).status, 400, "version 2 is keyed by namespaced ids");

// Without a token: refused.
assert.equal((await fetch(`${base}/api/modules`)).status, 401);
console.log("ok: modules API (catalogue, v1 → v2 migration with backup, checked saves v1 and v2, unknown kept, 401)");
process.exit(0);
