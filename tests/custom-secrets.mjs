// "My secrets" (ui/src/customsecrets.ts), without a VM: which entries are
// written (a malformed one is skipped, never written), the file-path rule (the
// server's: server/src/catalog.rs), and the variables' file read back by a
// real shell (values with quotes, newlines, $ and backticks stay literal).
// usage: node --experimental-strip-types tests/custom-secrets.mjs
import path from "node:path";
import { spawnSync } from "node:child_process";
import assert from "node:assert/strict";

const root = path.join(path.dirname(new URL(import.meta.url).pathname), "..");
const { customSecrets, envFile, isFilePath } = await import(path.join(root, "ui/src/customsecrets.ts"));

for (const p of ["/tmp/x", "/home/user/.config/gh/token", "/run/app/key.pem", "/etc/app.conf"]) assert.ok(isFilePath(p), p);
for (const p of ["tmp/x", "/nix/store/x", "/proc/1/mem", "/sys/x", "/dev/sda", "/home/user/../../etc/shadow", "/tmp/./x", "/tmp/x/", "/nix", "/tmp/a\nb", ""])
  assert.ok(!isFilePath(p), JSON.stringify(p));

const cfg = { secrets: { enabled: true, instances: [
  { id: "gh", as: "file", target: "/tmp/x", mode: "640" },
  { id: "api", as: "env", variable: "API_TOKEN" },
  { id: "bad-path", as: "file", target: "/nix/store/evil" },
  { id: "bad-mode", as: "file", target: "/tmp/y", mode: "999" },
  { id: "bad-var", as: "env", variable: "1X" },
  { id: "Bad Id", as: "file", target: "/tmp/z" },
  { id: "dflt", target: "/tmp/d" },
] } };
assert.deepEqual(customSecrets(cfg), [
  { id: "gh", as: "file", target: "/tmp/x", mode: "640" },
  { id: "api", as: "env", variable: "API_TOKEN" },
  { id: "dflt", as: "file", target: "/tmp/d", mode: "600" },
]);
assert.deepEqual(customSecrets({ secrets: { ...cfg.secrets, enabled: false } }), [], "module off: nothing");
assert.deepEqual(customSecrets({}), []);

const tricky = "it's \"quoted\"\nline 2 $HOME `id` $(id) \\ end";
const file = envFile([{ variable: "A", value: tricky }, { variable: "B", value: "" }]);
const r = spawnSync("sh", ["-c", `${file}printf '%s|%s' "$A" "$B"`], { encoding: "utf8" });
assert.equal(r.status, 0, r.stderr);
assert.equal(r.stdout, `${tricky}|`, "a shell reads the values back exactly");
console.log("ok: my secrets (entries, paths, the variables' file read back by sh)");
