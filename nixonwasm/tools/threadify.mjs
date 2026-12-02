// Make the merged nixonwasm module runnable with wasi-threads (wasmer,
// wasmtime -S threads): every thread is a new instance of the module on the
// same memory, so
//   - the memory is imported (env.memory) and shared, its max 4 GiB;
//   - the data segments are passive and copied once, by the first instance,
//     at the start of `_start` (a new instance would otherwise write them
//     over the running machine's memory);
//   - `wasi_thread_start(tid, arg)` sets the host's stack pointer (its i32
//     stack pointer, the only mutable i32 global above the RAM) to `arg`, the top of a stack the
//     host gave the thread, then calls the host's `nixonwasm_thread_main`.
// The memory and data changes are made on the binary (binaryen.js's
// setMemory fails on this module); the functions with binaryen.js.
// usage: node threadify.mjs in.wasm out.wasm
import fs from "node:fs";
import b from "binaryen";

const [inp, outp] = process.argv.slice(2);

// ---------------------------------------------------------------- binary pass
const src = fs.readFileSync(inp);
let p = 8;
const readU = () => { let r = 0, s = 0, x; do { x = src[p++]; r += (x & 0x7f) * 2 ** s; s += 7; } while (x & 0x80); return r; };
const uleb = (n) => { const o = []; do { let x = n % 128; n = Math.floor(n / 128); if (n) x |= 0x80; o.push(x); } while (n); return Buffer.from(o); };
const str = (s) => { const v = Buffer.from(s); return Buffer.concat([uleb(v.length), v]); };
const sections = [];
while (p < src.length) {
  const id = src[p++]; const size = readU(); sections.push({ id, start: p, end: p + size }); p += size;
}
const sec = (id) => sections.filter((s) => s.id === id);
if (sec(5).length !== 1) throw new Error("expected one memory section");
// The defined memory: its minimum.
p = sec(5)[0].start;
if (readU() !== 1) throw new Error("expected one memory");
const flags = src[p++]; const min = readU();
if (flags & ~1) throw new Error(`memory flags ${flags}`);
// Import section + env.memory (shared, max 65536 pages): it is memory 0 still.
const imp = sec(2)[0];
p = imp.start;
const nimp = readU();
const newImports = Buffer.concat([uleb(nimp + 1), src.subarray(p, imp.end),
  str("env"), str("memory"), Buffer.from([0x02, 0x03]), uleb(min), uleb(65536)]);
// Data: active (0x00, i32.const off, end) -> passive (0x01).
const d = sec(11)[0];
p = d.start;
const nseg = readU();
const segs = [];
const dataParts = [uleb(nseg)];
for (let i = 0; i < nseg; i++) {
  const kind = readU();
  if (kind === 1) {
    // Already passive (the SMP kernel's: its own start function copies them,
    // once, under its __wasm_init_memory_flag): kept as it is.
    const len = readU();
    dataParts.push(Buffer.from([0x01]), uleb(len), src.subarray(p, p + len));
    p += len;
    continue;
  }
  if (kind !== 0) throw new Error(`segment ${i}: kind ${kind}`);
  const at = p;
  if (src[p++] !== 0x41) throw new Error(`segment ${i}: offset is not i32.const`);
  let off = 0, s = 0, x;
  do { x = src[p++]; off += (x & 0x7f) * 2 ** s; s += 7; } while (x & 0x80);
  if (x & 0x40) off -= 2 ** s; // sign
  off >>>= 0;
  if (src[p++] !== 0x0b) throw new Error(`segment ${i}: offset expression`);
  const len = readU();
  segs.push({ index: i, offset: off, len });
  if (process.env.NOPASSIVE) dataParts.push(Buffer.from([0x00]), src.subarray(at, p + len)); // (debugging)
  else dataParts.push(Buffer.from([0x01]), uleb(len), src.subarray(p, p + len));
  p += len;
}
const parts = [src.subarray(0, 8)];
const emit = (id, body) => parts.push(Buffer.from([id]), uleb(body.length), body);
for (const s of sections) {
  if (s.id === 5) continue; // the memory is imported now
  if (s.id === 12) continue; // re-emitted below
  if (s.id === 10) emit(12, uleb(nseg)); // DataCount, before the code (memory.init needs it)
  if (s.id === 2) emit(2, newImports);
  else if (s.id === 11) emit(11, Buffer.concat(dataParts));
  else emit(s.id, src.subarray(s.start, s.end));
}
const patched = Buffer.concat(parts);
console.log(`memory: imported env.memory, shared, ${min}..65536 pages; ${segs.length} of ${nseg} data segments made passive`);

// ---------------------------------------------------------------- functions
// What the kernel and the host use, nothing newer (Features.All would emit,
// e.g., compact imports, which runtimes refuse).
const F = b.Features;
const features = F.MVP | F.Atomics | F.MutableGlobals | F.NontrappingFPToInt | F.SIMD128 | F.BulkMemory | F.BulkMemoryOpt
  | F.SignExt | F.ExceptionHandling | F.TailCall | F.ReferenceTypes | F.Multivalue | F.ExtendedConst;
const m = b.readBinary(patched);
m.setFeatures(features);
const exportTarget = (name) => {
  for (let i = 0; i < m.getNumExports(); i++) {
    const e = b.getExportInfo(m.getExportByIndex(i));
    if (e.name === name) return e.value;
  }
  throw new Error(`no export ${name}`);
};
const memName = exportTarget("memory");
const segName = (i) => m.getDataSegmentInfo(m.getDataSegmentByIndex(i)).name;

// The kernel's own start function (__wasm_init_memory: it clears its .bss)
// would run at every instantiation, so in every new thread, over the running
// kernel: it runs once, with the copy below, and the start section goes.
const startFn = m.getStart();
const kernelInit = startFn ? b.getFunctionInfo(startFn).name : null;
if (startFn) b._BinaryenSetStart(m.ptr, 0);

// Copy them once, first thing in _start (only the main thread runs _start).
const init = process.env.NOPASSIVE ? m.nop() : m.block(null, [
  ...segs.map((s) => m.memory.init(segName(s.index), m.i32.const(s.offset), m.i32.const(0), m.i32.const(s.len), memName)),
  ...segs.map((s) => m.data.drop(segName(s.index))),
  ...(kernelInit ? [m.call(kernelInit, [], b.none)] : []),
]);
m.addFunction("nixonwasm_init_memory", b.none, b.none, [], init);
const start = m.getFunction(exportTarget("_start"));
b.Function.setBody(start, m.block(null, [m.call("nixonwasm_init_memory", [], b.none), b.getFunctionInfo(start).body]));

// The host's stack pointer (names are gone after wasm-merge): the mutable i32
// global with the highest start (the host lives above the kernel's RAM;
// asyncify's own globals start at 0).
let sp = null, best = 0;
for (let i = 0; i < m.getNumGlobals(); i++) {
  const g = b.getGlobalInfo(m.getGlobalByIndex(i));
  if (g.type !== b.i32 || !g.mutable || !g.init) continue;
  const v = b.getExpressionInfo(g.init);
  if (v.id === b.ConstId && v.value > best) { best = v.value; sp = g.name; }
}
if (best < 2 ** 24) throw new Error("no host stack pointer above the kernel's RAM");
if (!sp) throw new Error("no host __stack_pointer");
m.addFunction("wasi_thread_start", b.createType([b.i32, b.i32]), b.none, [], m.block(null, [
  m.global.set(sp, m.local.get(1, b.i32)),
  m.call(exportTarget("nixonwasm_thread_main"), [m.local.get(0, b.i32), m.local.get(1, b.i32)], b.none),
]));
m.addFunctionExport("wasi_thread_start", "wasi_thread_start");

// The host's atomics (built without the atomics feature): their real bodies.
const setBody = (exp, body) => b.Function.setBody(m.getFunction(exportTarget(exp)), body);
setBody("nixonwasm_atomic_or", m.drop(m.i32.atomic.rmw.or(0, m.local.get(0, b.i32), m.local.get(1, b.i32), memName)));
setBody("nixonwasm_wait32", m.memory.atomic.wait32(m.local.get(0, b.i32), m.local.get(1, b.i32), m.local.get(2, b.i64), memName));

if (!m.validate()) throw new Error("the transformed module does not validate");
fs.writeFileSync(outp, m.emitBinary());
console.log(`${outp}: threads ready (host stack pointer: ${sp}; start function ${kernelInit ?? "none"} runs once)`);
