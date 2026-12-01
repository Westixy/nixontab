// The page's allowlist of secrets for the guest (ui/src/guestsecrets.ts):
// reserved names refused, declared ones given, and the list in step with
// nixontab.secrets in nix/secrets.nix.
// usage: node --experimental-strip-types tests/guest-secrets.mjs
import fs from "node:fs";
import path from "node:path";
import assert from "node:assert/strict";

const root = path.join(path.dirname(new URL(import.meta.url).pathname), "..");
const { GUEST_SECRETS, guestMayRead } = await import(path.join(root, "ui/src/guestsecrets.ts"));

for (const name of ["git/github.com", "mail/gmail", "mail/sotil"]) assert.ok(guestMayRead(name), `${name} should be given`);
for (const name of ["llm/anthropic", "ssh/id_ed25519", "compta/dolibarr", "ftp/site", "vault", "",
  "mail/../llm/anthropic", "git/../ssh/id_ed25519", "/llm/anthropic", "mail/", "mail/a b", "mail/a\nb"])
  assert.ok(!guestMayRead(name), `${JSON.stringify(name)} should be refused`);

const nix = fs.readFileSync(path.join(root, "nix/secrets.nix"), "utf8");
const declared = [...nix.matchAll(/nixontab\.secrets\."([^"]+)"\s*=/g)].map((m) => m[1]).sort();
assert.deepEqual([...GUEST_SECRETS].sort(), declared, "GUEST_SECRETS and nix/secrets.nix declare different names");
console.log(`ok: guest secrets (${declared.join(", ")})`);
