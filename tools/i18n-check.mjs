// Every string the interface translates (tr("…") / trf("…", …) in shell/src)
// has a French entry in shell/src/i18n.rs; and no entry is left unused.
//   node tools/i18n-check.mjs        (exit 1 when a translation is missing)
import fs from "node:fs";
import path from "node:path";

const dir = new URL("../shell/src/", import.meta.url).pathname;
const table = fs.readFileSync(path.join(dir, "i18n.rs"), "utf8");
// Rust string literal: "…" with \" and \\ escapes.
const lit = String.raw`"((?:[^"\\]|\\.)*)"`;
const unescape = (s) => s.replace(/\\(.)/g, (_, c) => (c === "n" ? "\n" : c));

const fr = new Set([...table.matchAll(new RegExp(String.raw`^\s*${lit}\s*=>`, "gm"))].map((m) => unescape(m[1])));
const used = new Map(); // key → first place used
for (const file of fs.readdirSync(dir).filter((f) => f.endsWith(".rs"))) {
  // Comments (//, //!, ///) only show examples: not strings of the interface.
  const src = fs.readFileSync(path.join(dir, file), "utf8").replace(/^\s*\/\/.*$/gm, "");
  for (const m of src.matchAll(new RegExp(String.raw`\btrf?\(\s*${lit}`, "g"))) {
    const key = unescape(m[1]);
    if (!used.has(key)) used.set(key, `${file}:${src.slice(0, m.index).split("\n").length}`);
  }
}
// Step labels are translated through tr(s.label): count the STEPS tables too.
for (const m of fs.readFileSync(path.join(dir, "splash.rs"), "utf8").matchAll(new RegExp(String.raw`label:\s*${lit}`, "g"))) {
  const key = unescape(m[1]);
  if (!used.has(key)) used.set(key, "splash.rs (step)");
}

const missing = [...used].filter(([k]) => !fr.has(k));
const unused = [...fr].filter((k) => !used.has(k));
for (const [k, where] of missing) console.log(`missing fr: ${JSON.stringify(k)}  (${where})`);
if (process.argv.includes("--unused")) for (const k of unused) console.log(`unused fr: ${JSON.stringify(k)}`);
console.log(`${used.size} strings, ${missing.length} missing in French, ${unused.length} French entries not found in tr() calls (some are server messages, tr_msg)`);
process.exit(missing.length ? 1 : 0);
