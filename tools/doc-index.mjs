// Regenerate the line-number index of each functionality page
// (doc/functionnalities/*.md, doc/ai-modules/*.md), between <!-- index --> and <!-- /index -->:
// every `## ` and `### ` heading with the line it is on, so that a reader (or
// an LLM) can jump straight to it. Run after editing a page:
//   node tools/doc-index.mjs [--check]
// --check: exit 1 if an index is out of date (CI).
import fs from "node:fs";
import path from "node:path";

const root = path.join(path.dirname(new URL(import.meta.url).pathname), "..", "doc");
const dirs = ["functionnalities", "ai-modules"].map((d) => path.join(root, d)).filter((d) => fs.existsSync(d));
const START = "<!-- index -->", END = "<!-- /index -->";
const check = process.argv.includes("--check");
let stale = [];

function render(lines, offset) {
  // offset: how many lines the index block will take minus what it takes now
  const out = [];
  let inFence = false;
  lines.forEach((l, i) => {
    if (l.startsWith("```")) inFence = !inFence;
    if (inFence) return;
    const m = /^(##|###) (.+)$/.exec(l);
    if (m) out.push({ depth: m[1].length, title: m[2].trim(), line: i + 1 });
  });
  return out;
}

for (const p of dirs.flatMap((d) => fs.readdirSync(d).filter((f) => f.endsWith(".md")).sort().map((f) => path.join(d, f)))) {
  const file = path.relative(root, p);
  const text = fs.readFileSync(p, "utf8");
  const lines = text.split("\n");
  const s = lines.indexOf(START), e = lines.indexOf(END);
  if (s < 0 || e < s) continue;
  // The index has one line per heading (plus a blank line before END); its
  // size does not depend on the line numbers, so one pass is enough.
  const without = [...lines.slice(0, s + 1), ...lines.slice(e)];
  const heads = render(without).filter((h) => h.line > s + 1);
  const block = heads.map((h) => `${h.depth === 3 ? "  " : ""}- L${h.line + heads.length + 1}: ${h.title}`);
  const next = [...lines.slice(0, s + 1), ...block, "", ...lines.slice(e)].join("\n");
  if (next !== text) {
    stale.push(file);
    if (!check) fs.writeFileSync(p, next);
  }
}
if (check && stale.length) { console.error(`stale indexes: ${stale.join(", ")}`); process.exit(1); }
console.log(stale.length ? `${check ? "stale" : "updated"}: ${stale.join(", ")}` : "indexes up to date");
