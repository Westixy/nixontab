// The built-in module catalogue as manifests (ui/public/modules/, loader
// ui/src/catalog.ts): every manifest valid against its JSON schema, a few
// rules a schema cannot say, and the loader's output exactly today's
// catalogue (tests/fixtures/catalog-v1.json, the former catalog.json), so the
// Bureau and ~/.session-config/ see no change.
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
const good = { manifest: 1, id: "x", name: "X", icon: "x", summary: { en: "x" }, status: "available" };
assert.deepEqual(validate(moduleSchema, good), []);
for (const bad of [{ ...good, manifest: 2 }, { ...good, id: "X" }, { ...good, extra: 1 }, { ...good, summary: { fr: "x" } },
  { ...good, fields: [{ key: "a", label: "A", type: "select" }] }, { ...good, secrets: [{ name: "Mail/x", label: "x" }] }])
  assert.notDeepEqual(validate(moduleSchema, bad), [], `should be refused: ${JSON.stringify(bad)}`);

// Every manifest: valid, and the rules a schema does not express.
const index = read(path.join(dir, "index.json"));
assert.deepEqual(validate(indexSchema, index), [], "index.json");
assert.equal(new Set(index.modules).size, index.modules.length, "index.json: duplicate ids");
const dirs = fs.readdirSync(dir, { withFileTypes: true }).filter((e) => e.isDirectory()).map((e) => e.name).sort();
assert.deepEqual(dirs, [...index.modules].sort(), "every module directory is listed in index.json, and only those");
for (const id of index.modules) {
  const m = read(path.join(dir, id, "module.json"));
  assert.deepEqual(validate(moduleSchema, m), [], `${id}/module.json`);
  assert.equal(m.id, id, `${id}/module.json: id is the directory's name`);
  const keys = (m.fields ?? []).map((f) => f.key);
  assert.equal(new Set(keys).size, keys.length, `${id}: duplicate field keys`);
  if (m.instances) assert.ok(keys.includes(m.instances.idField), `${id}: instances.idField is not a field`);
  for (const s of m.secrets ?? []) assert.ok(!s.name.includes("{instance}") || m.instances, `${id}: ${s.name} without instances`);
  for (const f of m.fields ?? []) {
    if (f.options && f.default != null) assert.ok(f.options.some((o) => o.value === f.default), `${id}.${f.key}: default not an option`);
    if (f.pattern) new RegExp(f.pattern);
  }
}

// The loader gives exactly today's catalogue.
const fromDisk = (p) => Promise.resolve(read(path.join(dir, p)));
const catalog = await loadCatalogFrom(fromDisk);
assert.deepEqual(catalog, read(path.join(root, "tests/fixtures/catalog-v1.json")), "the loader's catalogue differs from catalog-v1.json");
assert.deepEqual(catalog.modules.map((m) => m.id), index.modules, "the catalogue keeps index.json's order");

// And refuses a broken one, as a broken catalog.json was refused.
const broken = (patch) => loadCatalogFrom((p) => p === "index.json" ? fromDisk(p) : fromDisk(p).then((m) => ({ ...m, ...patch(m) })));
await assert.rejects(broken((m) => ({ id: m.id + "x" })), /id/);
await assert.rejects(broken(() => ({ manifest: 2 })), /format 1/);
await assert.rejects(loadCatalogFrom((p) => p === "index.json" ? Promise.resolve({ version: 1, modules: ["../x"] }) : fromDisk(p)), /bad id/);

console.log(`ok: module catalogue (${index.modules.join(", ")}), same as catalog-v1.json`);
