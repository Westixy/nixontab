// Apply a module configuration (JSON, no secrets) to a nixontab account:
// signs in, merges the given modules into the account's configuration.
//   node tools/apply-modules.mjs <server> <username> <config.json>
// The password is read from NIXONTAB_PASSWORD (or asked on the terminal).
// Secrets (app passwords, keys) are not part of it: enter them in the Bureau.
import fs from "node:fs";
import readline from "node:readline/promises";

const [server, username, file] = process.argv.slice(2);
if (!server || !username || !file) {
  console.error("usage: node tools/apply-modules.mjs <server> <username> <config.json>");
  process.exit(2);
}
let password = process.env.NIXONTAB_PASSWORD;
if (!password) {
  const rl = readline.createInterface({ input: process.stdin, output: process.stderr, terminal: true });
  password = await rl.question(`password for ${username}: `);
  rl.close();
}
const api = (path, init = {}) => fetch(new URL(`api/${path}`, server.endsWith("/") ? server : `${server}/`), init);
const login = await api("account/login", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ username, password }) });
const who = await login.json();
if (!login.ok) { console.error(`sign-in: ${who.error}`); process.exit(1); }
const auth = { Authorization: `Bearer ${who.token}` };
const wanted = JSON.parse(fs.readFileSync(file, "utf8"));
delete wanted._comment;
const current = await (await api("modules", { headers: auth })).json();
const merged = { ...current, ...wanted };
const r = await api("modules", { method: "PUT", headers: { ...auth, "Content-Type": "application/json" }, body: JSON.stringify(merged) });
if (!r.ok) { console.error(`modules: ${(await r.json()).error}`); process.exit(1); }
const secrets = await (await api("secrets", { headers: auth })).json();
const names = new Set(secrets.map((s) => s.name));
console.log(`applied: ${Object.keys(wanted).join(", ")}`);
for (const inst of wanted.mail?.instances ?? []) {
  console.log(`  mail/${inst.id}: ${names.has(`mail/${inst.id}`) ? "password saved" : "password missing: enter it in the Bureau (Modules → Mail)"}`);
}
if (wanted.assistant?.enabled) console.log(`  llm/anthropic: ${names.has("llm/anthropic") ? "saved" : "missing: enter it in the Bureau (Modules → Assistant)"}`);
