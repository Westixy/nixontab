// Prepare unkernel's kernel (unkernel.wasm) to be linked with the WASIX host
// (host/) into one module, for wasmer:
//   - every import goes to module "host": unkernel.X -> host.X,
//     wasi_snapshot_preview1.X -> host.kw_wasi_X, env.memory -> host.memory
//     (the host serves the kernel's WASI itself: its fds are not the process's);
//   - the kernel's RAM: _start's only `memory.size` reads a new constant global
//     instead (pages), so the host can live above that RAM in the same memory;
//   - the export _start becomes kw_start (the module's _start is the host's);
//   - its bundled boot (custom sections unkernel.initrd, unkernel.cmdline,
//     unkernel.datadisk: the data disk's template, kwsparse)
//     is written out as files, and the IRQ word's address is printed.
// usage: node kpatch.mjs unkernel.wasm out.wasm <ram-pages> <boot-dir>
import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";

const [inp, outp, pagesArg, bootDir] = process.argv.slice(2);
const pages = Number(pagesArg);
const b = fs.readFileSync(inp);
if (b.readUInt32LE(0) !== 0x6d736100) throw new Error("not wasm");

let p = 8;
const readU = () => { let r = 0n, s = 0n, x; do { x = b[p++]; r |= BigInt(x & 0x7f) << s; s += 7n; } while (x & 0x80); return Number(r); };
const readS64 = () => { let r = 0n, s = 0n, x; do { x = b[p++]; r |= BigInt(x & 0x7f) << s; s += 7n; } while (x & 0x80); if (s < 64n && (x & 0x40)) r -= 1n << s; return r; };
const uleb = (n) => { const o = []; n = BigInt(n); do { let x = Number(n & 0x7fn); n >>= 7n; if (n) x |= 0x80; o.push(x); } while (n); return Buffer.from(o); };
const sleb = (n) => { const o = []; n = BigInt(n); for (;;) { const x = Number(n & 0x7fn); n >>= 7n; if ((n === 0n && !(x & 0x40)) || (n === -1n && (x & 0x40))) { o.push(x); break; } o.push(x | 0x80); } return Buffer.from(o); };
const str = (s) => { const v = Buffer.from(s); return Buffer.concat([uleb(v.length), v]); };
const readStr = () => { const n = readU(); const s = b.subarray(p, p + n).toString(); p += n; return s; };

const sections = [];
while (p < b.length) {
  const id = b[p++]; const size = readU(); const start = p;
  sections.push({ id, start, end: start + size });
  p = start + size;
}
const sec = (id) => sections.find((s) => s.id === id);

// Imports.
let importedFuncs = 0, importedGlobals = 0;
let sharedMemory = false;
const imports = [];
{
  const s = sec(2); p = s.start;
  const n = readU();
  for (let i = 0; i < n; i++) {
    const mod = readStr(), name = readStr(); const descStart = p; const kind = b[p++];
    if (kind === 0) { readU(); importedFuncs++; }
    else if (kind === 1) { p++; const f = b[p++]; readU(); if (f & 1) readU(); }
    else if (kind === 2) {
      // A shared memory (the SMP kernel): imported unshared here, so wasm-merge
      // can link it to the host's; threadify.mjs makes the merged one shared.
      if (b[p] & 2) { b[p] &= ~2; sharedMemory = true; }
      const f = b[p++]; readU(); if (f & 1) readU();
    }
    else if (kind === 3) { p += 2; importedGlobals++; }
    else throw new Error(`import kind ${kind}`);
    imports.push({ mod, name, desc: b.subarray(descStart, p) });
  }
}
const newImports = Buffer.concat([uleb(imports.length), ...imports.map(({ mod, name, desc }) => {
  const [m, f] = mod === "unkernel" ? ["host", name]
    : mod === "wasi_snapshot_preview1" ? ["host", `kw_wasi_${name}`]
    : mod === "env" && name === "memory" ? ["host", "memory"]
    : (() => { throw new Error(`unexpected import ${mod}.${name}`); })();
  return Buffer.concat([str(m), str(f), desc]);
})]);

// Globals: append the RAM size (i32 pages, immutable).
let ramGlobal, irqAddr, initFlag;
const globalsInit = [];
const newGlobals = (() => {
  const s = sec(6); p = s.start;
  const n = readU();
  for (let i = 0; i < n; i++) {
    const t = b[p++]; p++; // type, mut
    const op = b[p++];
    let v = null;
    if (op === 0x42) v = readS64(); else if (op === 0x41) v = readS64(); else throw new Error(`global init op ${op}`);
    if (b[p++] !== 0x0b) throw new Error("global init: not a constant");
    globalsInit.push(v);
  }
  ramGlobal = importedGlobals + n;
  if (ramGlobal > 127) throw new Error("the RAM global's index needs a 2-byte LEB");
  return Buffer.concat([uleb(n + 1), b.subarray(s.start + uleb(n).length, s.end), Buffer.from([0x7f, 0x00, 0x41]), sleb(pages), Buffer.from([0x0b])]);
})();

// Exports: _start -> kw_start; find _start's index and wasm_host_irqs.
let startFunc = -1;
const newExports = (() => {
  const s = sec(7); p = s.start;
  const n = readU(); const out = [uleb(n)];
  for (let i = 0; i < n; i++) {
    const name = readStr(); const kind = b[p++]; const idx = readU();
    if (name === "_start" && kind === 0) startFunc = idx;
    if (name === "wasm_host_irqs" && kind === 3) irqAddr = globalsInit[idx - importedGlobals];
    if (name === "__wasm_init_memory_flag" && kind === 3) initFlag = globalsInit[idx - importedGlobals];
    out.push(str(name === "_start" ? "kw_start" : name), Buffer.from([kind]), uleb(idx));
  }
  return Buffer.concat(out);
})();
if (startFunc < 0) throw new Error("no _start");

// Code: in _start's body, memory.size 0 (3f 00) -> global.get ram (23 ram).
const newCode = (() => {
  const s = sec(10); p = s.start;
  const n = readU();
  const code = Buffer.from(b.subarray(s.start, s.end));
  for (let i = 0; i < n; i++) {
    const size = readU(); const body = p; p += size;
    if (i + importedFuncs !== startFunc) continue;
    const hits = [];
    for (let j = body; j + 1 < body + size; j++) if (b[j] === 0x3f && b[j + 1] === 0x00) hits.push(j);
    if (hits.length !== 1) throw new Error(`_start: ${hits.length} memory.size candidates (expected 1)`);
    code[hits[0] - s.start] = 0x23;
    code[hits[0] - s.start + 1] = ramGlobal;
  }
  return code;
})();

// Bundled boot -> files.
fs.mkdirSync(bootDir, { recursive: true });
for (const s of sections.filter((s) => s.id === 0)) {
  p = s.start; const name = readStr();
  if (name === "unkernel.initrd") fs.writeFileSync(path.join(bootDir, "initrd"), b.subarray(p, s.end));
  if (name === "unkernel.cmdline") fs.writeFileSync(path.join(bootDir, "cmdline.bundled"), b.subarray(p, s.end));
  // The data disk's template, gunzipped: the host reads it as it is (no_std, no zlib).
  if (name === "unkernel.datadisk") {
    const t = b.subarray(p, s.end);
    fs.writeFileSync(path.join(bootDir, "datadisk.kwsparse"), t[0] === 0x1f && t[1] === 0x8b ? zlib.gunzipSync(t) : t);
  }
}

const replaced = { 2: newImports, 6: newGlobals, 7: newExports, 10: newCode };
const parts = [b.subarray(0, 8)];
for (const s of sections) {
  if (s.id === 0) {
    p = s.start; const name = readStr();
    if (name.startsWith("unkernel.")) continue; // the bundled boot is in files now
  }
  const body = replaced[s.id] ?? b.subarray(s.start, s.end);
  parts.push(Buffer.from([s.id]), uleb(body.length), body);
}
fs.writeFileSync(outp, Buffer.concat(parts));
console.log(JSON.stringify({ ramPages: pages, ramGlobal, irqAddr: Number(irqAddr), initFlag: initFlag === undefined ? 0 : Number(initFlag), sharedMemory, importedFuncs, startFunc }));
