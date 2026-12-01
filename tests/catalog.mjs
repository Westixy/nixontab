// The module catalogue as format-2 manifests (ui/public/modules/<publisher>/<name>/,
// loader ui/src/catalog.ts): every manifest valid against its JSON schema, the
// rules a schema cannot say, and the loader's adapted output exactly today's
// catalogue (tests/fixtures/catalog-v1.json, the former catalog.json), so the
// Bureau and ~/.session-config/ see no change until M2.
// usage: node --experimental-strip-types tests/catalog.mjs
import fs from "node:fs";
import path from "node:path";
import assert from "node:assert/strict";

const root = path.join(path.dirname(new URL(import.meta.url).pathname), "..");
const dir = path.join(root, "ui/public/modules");
const read = (p) => JSON.parse(fs.readFileSync(p, "utf8"));
const { loadCatalogFrom } = await import(path.join(root, "ui/src/catalog.ts"));

// A small JSON Schema (2020-12) validator: the keywords the schemas use, and
// an error on any other, so a schema can not silently outgrow it.
const KNOWN = new Set(["$schema", "$id", "title", "description", "type", "required", "additionalProperties", "properties",
  "$defs", "$ref", "const", "enum", "pattern", "items", "minItems", "oneOf", "if", "then"]);
function validate(schema, value, at = "", rootSchema = schema) {
  const errs = [];
  for (const k of Object.keys(schema)) if (!KNOWN.has(k)) throw new Error(`validator: unsupported keyword ${k}`);
  if (schema.$ref) {
    const m = /^#\/\$defs\/(.+)$/.exec(schema.$ref);
    if (!m) throw new Error(`validator: unsupported $ref ${schema.$ref}`);
    errs.push(...validate(rootSchema.$defs[m[1]], value, at, rootSchema));
  }
  const type = Array.isArray(value) ? "array" : value === null ? "null" : typeof value;
  if (schema.type) {
    const ok = schema.type === type || (schema.type === "integer" && Number.isInteger(value));
    if (!ok) return [...errs, `${at || "/"}: ${type}, not ${schema.type}`];
  }
  if ("const" in schema && JSON.stringify(value) !== JSON.stringify(schema.const)) errs.push(`${at}: not ${JSON.stringify(schema.const)}`);
  if (schema.enum && !schema.enum.includes(value)) errs.push(`${at}: ${JSON.stringify(value)} not in ${schema.enum.join("|")}`);
  if (schema.pattern && type === "string" && !new RegExp(schema.pattern, "u").test(value)) errs.push(`${at}: ${JSON.stringify(value)} !~ ${schema.pattern}`);
  if (type === "object") {
    for (const k of schema.required ?? []) if (!(k in value)) errs.push(`${at}/${k}: required`);
    for (const [k, v] of Object.entries(value)) {
      if (schema.properties?.[k]) errs.push(...validate(schema.properties[k], v, `${at}/${k}`, rootSchema));
      else if (schema.additionalProperties === false) errs.push(`${at}/${k}: not allowed`);
    }
  }
  if (type === "array") {
    if (schema.minItems != null && value.length < schema.minItems) errs.push(`${at}: fewer than ${schema.minItems} items`);
    if (schema.items) value.forEach((v, i) => errs.push(...validate(schema.items, v, `${at}/${i}`, rootSchema)));
  }
  if (schema.oneOf) {
    const n = schema.oneOf.filter((s) => validate(s, value, at, rootSchema).length === 0).length;
    if (n !== 1) errs.push(`${at}: matches ${n} of oneOf, not 1`);
  }
  if (schema.if && validate(schema.if, value, at, rootSchema).length === 0 && schema.then) errs.push(...validate(schema.then, value, at, rootSchema));
  return errs;
}

// The validator itself refuses what it should.
const moduleSchema = read(path.join(dir, "module.schema.json"));
const indexSchema = read(path.join(dir, "index.schema.json"));
const good = { manifest: 2, id: "a/x", legacyId: "x", version: "1.0.0", kind: "provider", type: "mail", name: "X", summary: { en: "x" },
  icon: "x", keywords: { en: ["x"] }, runs: "vm",
  params: [{ name: "host", kind: "value", type: "hostport", label: "H" }, { name: "pw", kind: "secret", secret: "mail/x", label: "P", consumers: [] }] };
assert.deepEqual(validate(moduleSchema, good), []);
const param = (p) => ({ ...good, params: [p] });
for (const bad of [{ ...good, manifest: 1 }, { ...good, id: "x" }, { ...good, id: "A/x" }, { ...good, extra: 1 }, { ...good, summary: { fr: "x" } },
  { ...good, type: undefined }, { ...good, type: "llm-provider" }, { ...good, kind: "tool" }, { ...good, runs: "cloud" }, { ...good, keywords: { fr: ["x"] } },
  param({ name: "a", kind: "value", type: "select", label: "A" }), param({ name: "a", kind: "value", type: "colour", label: "A" }),
  param({ name: "pw", kind: "secret", secret: "Mail/x", label: "P", consumers: [] }), param({ name: "pw", kind: "secret", secret: "mail/x", label: "P" }),
  param({ name: "pw", kind: "secret", secret: "mail/x", label: "P", consumers: [], type: "text" }), { ...good, network: ["https://x"] }])
  assert.notDeepEqual(validate(moduleSchema, JSON.parse(JSON.stringify(bad))), [], `should be refused: ${JSON.stringify(bad)}`);
assert.deepEqual(validate(moduleSchema, JSON.parse(JSON.stringify({ ...good, kind: "agent", type: undefined }))), [], "an agent needs no type");

// Every manifest: valid, and the rules a schema does not express.
const index = read(path.join(dir, "index.json"));
assert.deepEqual(validate(indexSchema, index), [], "index.json");
assert.equal(new Set(index.modules).size, index.modules.length, "index.json: duplicate ids");
const dirs = fs.readdirSync(dir, { withFileTypes: true }).filter((e) => e.isDirectory())
  .flatMap((p) => fs.readdirSync(path.join(dir, p.name), { withFileTypes: true }).filter((e) => e.isDirectory()).map((e) => `${p.name}/${e.name}`)).sort();
assert.deepEqual(dirs, [...index.modules].sort(), "every module directory is listed in index.json, and only those");
const legacy = new Set();
for (const id of index.modules) {
  const m = read(path.join(dir, id, "module.json"));
  assert.deepEqual(validate(moduleSchema, m), [], `${id}/module.json`);
  assert.equal(m.id, id, `${id}/module.json: id is the directory's path`);
  assert.ok(!legacy.has(m.legacyId), `${id}: legacyId ${m.legacyId} twice`); legacy.add(m.legacyId);
  const names = m.params.map((p) => p.name);
  assert.equal(new Set(names).size, names.length, `${id}: duplicate param names`);
  const values = new Map(m.params.filter((p) => p.kind === "value").map((p) => [p.name, p]));
  assert.ok(m.params.findIndex((p) => p.kind === "secret") === -1 || m.params.slice(m.params.findIndex((p) => p.kind === "secret")).every((p) => p.kind === "secret"), `${id}: values first, then secrets`);
  if (m.instances) assert.ok(values.has(m.instances.idParam), `${id}: instances.idParam is not a value param`);
  if (m.instances?.labelParam) assert.ok(values.has(m.instances.labelParam), `${id}: instances.labelParam is not a value param`);
  for (const a of m.test?.command ?? []) for (const [, ref] of a.matchAll(/\{([^}]+)\}/g)) assert.ok(values.has(ref), `${id}: test {${ref}} is not a value param`);
  for (const p of m.params) {
    if (p.options && p.default != null) assert.ok(p.options.some((o) => o.value === p.default), `${id}.${p.name}: default not an option`);
    if (p.pattern) new RegExp(p.pattern);
    for (const [k, v] of Object.entries(p.when ?? {})) {
      const sel = values.get(k);
      assert.ok(sel?.type === "select" && sel.options.some((o) => o.value === v), `${id}.${p.name}: when ${k}=${v} is not a select's option`);
    }
    if (p.kind === "secret") for (const [, ref] of p.secret.matchAll(/\{([^}]+)\}/g))
      assert.ok(ref === m.instances?.idParam, `${id}.${p.name}: {${ref}} in ${p.secret} is not the instances' idParam`);
  }
  for (const h of m.network ?? []) for (const [, ref] of h.matchAll(/\{([^}]+)\}/g)) assert.ok(values.has(ref), `${id}: network {${ref}} is not a value param`);
}

// The loader adapts them to exactly today's catalogue, and keeps the manifests.
const fromDisk = (p) => Promise.resolve(read(path.join(dir, p)));
const catalog = await loadCatalogFrom(fromDisk);
// Texts shown to the user (labels, help, placeholders) may be reworded since; the
// structure (ids, fields, types, options' values, secrets' names) is as frozen.
const noHelp = (v) => JSON.parse(JSON.stringify(v, (k, x) => (["help", "label", "placeholder"].includes(k) ? undefined : x)));
// The modules of catalog-v1.json are as they were; later ones (My secrets…) are new, not compared.
const fixture = read(path.join(root, "tests/fixtures/catalog-v1.json"));
const old = new Set(fixture.modules.map((m) => m.id));
assert.deepEqual(noHelp({ version: catalog.version, modules: catalog.modules.filter((m) => old.has(m.id)) }), noHelp(fixture), "the adapted catalogue differs from catalog-v1.json");
assert.deepEqual(catalog.manifests.map((m) => m.id), index.modules, "the manifests keep index.json's order");
assert.ok(catalog.manifests.every((m) => !("$schema" in m)), "the manifests without $schema");

// And refuses a broken one, as a broken catalog.json was refused.
const broken = (patch) => loadCatalogFrom((p) => p === "index.json" ? fromDisk(p) : fromDisk(p).then((m) => ({ ...m, ...patch(m) })));
await assert.rejects(broken((m) => ({ id: m.id + "x" })), /id/);
await assert.rejects(broken(() => ({ manifest: 1 })), /format 2/);
await assert.rejects(broken(() => ({ params: undefined })), /params/);
await assert.rejects(loadCatalogFrom((p) => p === "index.json" ? Promise.resolve({ version: 1, modules: ["../x"] }) : fromDisk(p)), /bad id/);

console.log(`ok: module catalogue (${index.modules.join(", ")}), format 2, adapted = catalog-v1.json`);
