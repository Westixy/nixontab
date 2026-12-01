// The page's allowlist of secrets for the guest (ui/src/guestsecrets.ts), from
// the modules' manifests (A7): reserved names refused, the enabled modules'
// secrets with guest consumers given, the others refused; and, with `--nix`,
// the same patterns as nixontab.secrets in the image (nix/secrets.nix, which
// reads the same manifests).
// usage: node --experimental-strip-types tests/guest-secrets.mjs [--nix]
import fs from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";
import assert from "node:assert/strict";

const root = path.join(path.dirname(new URL(import.meta.url).pathname), "..");
const { BASE_GUEST_SECRETS, guestMayRead, guestPatterns, secretPattern } = await import(path.join(root, "ui/src/guestsecrets.ts"));
const { loadCatalogFrom } = await import(path.join(root, "ui/src/catalog.ts"));
const dir = path.join(root, "ui/public/modules");
const { manifests } = await loadCatalogFrom((p) => Promise.resolve(JSON.parse(fs.readFileSync(path.join(dir, p), "utf8"))));

assert.equal(secretPattern("mail/{id}"), "mail/*");
assert.equal(secretPattern("compta/dolibarr"), "compta/dolibarr");

// Every module on: what the image declares.
const all = guestPatterns(manifests);
assert.deepEqual([...all].sort(), ["ftp/*", "git/*", "mail/*"]);
for (const name of ["git/github.com", "mail/gmail", "ftp/mysite"]) assert.ok(guestMayRead(name, all), `${name} should be given`);
for (const name of ["llm/anthropic", "ssh/id_ed25519", "compta/dolibarr", "vault", "",
  "mail/../llm/anthropic", "git/../ssh/id_ed25519", "/llm/anthropic", "mail/", "mail/a b", "mail/a\nb"])
  assert.ok(!guestMayRead(name, all), `${JSON.stringify(name)} should be refused`);

// Only the enabled modules: mail off → its passwords refused; git stays (the base).
const noMail = guestPatterns(manifests, (m) => m.legacyId !== "mail");
assert.ok(!guestMayRead("mail/gmail", noMail) && guestMayRead("ftp/mysite", noMail) && guestMayRead("git/github.com", noMail));
assert.deepEqual(guestPatterns(manifests, () => false), [...BASE_GUEST_SECRETS]);

// A manifest cannot open the reserved names to the guest.
const evil = { ...manifests[0], params: [{ name: "k", kind: "secret", secret: "llm/{x}", label: "k", consumers: ["curl"] },
  { name: "s", kind: "secret", secret: "ssh/id_ed25519", label: "s", consumers: ["ssh"] }] };
const withEvil = guestPatterns([evil]);
assert.ok(withEvil.includes("llm/*") && !guestMayRead("llm/anthropic", withEvil) && !guestMayRead("ssh/id_ed25519", withEvil));

// The image declares the same patterns (nix eval of the guest's nixontab.secrets).
if (process.argv.includes("--nix")) {
  const r = spawnSync("nix", ["eval", "--json", `${root}#nixosConfigurations.guest.config.nixontab.secrets`, "--apply", "builtins.attrNames"], { encoding: "utf8" });
  assert.equal(r.status, 0, r.stderr);
  assert.deepEqual(JSON.parse(r.stdout).sort(), [...all].sort(), "nix/secrets.nix and the page's allowlist differ");
}
console.log(`ok: guest secrets (${all.join(", ")}; enabled modules only)${process.argv.includes("--nix") ? ", same as the image" : ""}`);
