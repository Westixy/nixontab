// JSPI (WebAssembly.Suspending / WebAssembly.promising) emulated with
// Binaryen's Asyncify, for a kernel transformed with
//   wasm-opt --asyncify --pass-arg=asyncify-imports@<the Suspending imports>
// Each promising() call is a coroutine with its own saved stack; one runs at
// a time (JS is single-threaded): a Suspending import that returns a promise
// unwinds the current one, and its resolution rewinds it (the root export is
// called again in rewind mode).
//
// Where the saved stacks go: a secondary memory if the module has one
// (asyncify-in-secondary-memory, exported as asyncify_memory), else the
// kernel's own memory above the RAM it sized at boot (wasmer has no
// multi-memory): the kernel's memory is created with room to grow.
//
// Load it before unkernel (node --import). It shows that the kernel needs no
// stack switching from its host: a pure-wasm host (wasmer) can do the same.

const STACK_BYTES = Number(process.env.ASYNCIFY_STACK ?? 64 * 1024)
const RESERVE_PAGES = Number(process.env.ASYNCIFY_RESERVE_PAGES ?? 4096)
const UNWINDING = 1, REWINDING = 2
// Suspending imports whose result is an i64 (the dummy result while unwinding must be a BigInt).
const I64_RESULT = new Set(['unkernel.wasm_switch_to'])

const NativeInstance = WebAssembly.Instance
const NativeMemory = WebAssembly.Memory
const nativeInstantiate = WebAssembly.instantiate

let ex = null            // the asyncified instance's exports
let amem = null          // the memory the saved stacks are in
let kernelMemory = null  // env.memory of the instance
let mem = null           // DataView of amem
let current = null       // the coroutine running now
const free = []          // freed stack slices
let next = 0             // first never-used byte for stacks
export const stats = { mode: '', unwinds: 0, rewinds: 0, coroutines: 0, live: 0, maxStack: 0, stackBytes: STACK_BYTES }

class Suspending {
  constructor(fn) {
    if (typeof fn !== 'function') throw new TypeError('Suspending: not a function')
    this.fn = fn
  }
}

function wrapSuspending(fn, dummy) {
  return function (...args) {
    if (ex.asyncify_get_state() === REWINDING) {
      ex.asyncify_stop_rewind()
      const c = current
      if (c.rejected) { const e = c.error; c.rejected = false; c.error = undefined; throw e }
      const v = c.value
      c.value = undefined
      return v
    }
    const r = fn(...args)
    if (!r || typeof r.then !== 'function') return r // not a promise: no suspension (as JSPI)
    if (!current) throw new Error('Suspending import called outside promising()')
    current.pending = r
    if (current.buf < 0) current.buf = allocStack()
    const at = current.buf
    mem = new DataView(amem.buffer)
    mem.setUint32(at, at + 8, true)               // current position
    mem.setUint32(at + 4, at + STACK_BYTES, true)  // end
    stats.unwinds++
    ex.asyncify_start_unwind(at)
    return dummy // ignored (unwinding), but of the import's result type
  }
}

function allocStack() {
  if (free.length) return free.pop()
  const at = next
  next += STACK_BYTES
  const need = next - amem.buffer.byteLength
  if (need > 0) amem.grow(Math.ceil(need / 65536)) // in the kernel's memory: pages it never sized
  return at
}

function promising(fn) {
  return async function (...args) {
    // Its stack slice is taken at its first suspension: the kernel's first one (_start)
    // must size its RAM before the memory grows.
    const c = { buf: -1, pending: null, value: undefined, rejected: false, error: undefined, rewinding: false }
    stats.coroutines++; stats.live++
    try {
      for (;;) {
        if (current) throw new Error('promising(): another coroutine is running')
        current = c
        if (c.rewinding) { stats.rewinds++; ex.asyncify_start_rewind(c.buf) }
        let r
        try {
          r = fn(...args)
        } finally {
          current = null
        }
        if (ex.asyncify_get_state() === UNWINDING) {
          ex.asyncify_stop_unwind()
          mem = new DataView(amem.buffer)
          const used = mem.getUint32(c.buf, true) - c.buf
          if (used > stats.maxStack) stats.maxStack = used
          const p = c.pending
          c.pending = null
          try { c.value = await p } catch (e) { c.rejected = true; c.error = e }
          c.rewinding = true
          continue
        }
        return r
      }
    } finally {
      stats.live--
      if (c.buf >= 0) free.push(c.buf)
    }
  }
}

function wrapImports(imports) {
  if (!imports) return null
  const out = {}
  let any = false
  for (const [mod, fields] of Object.entries(imports)) {
    out[mod] = {}
    for (const [name, v] of Object.entries(fields)) {
      if (v instanceof Suspending) { out[mod][name] = wrapSuspending(v.fn, I64_RESULT.has(`${mod}.${name}`) ? 0n : 0); any = true }
      else out[mod][name] = v
    }
  }
  return { imports: out, any, memory: imports.env?.memory }
}

function attach(instance, w) {
  if (!w?.any) return instance
  if (typeof instance.exports.asyncify_start_unwind !== 'function') throw new Error('Suspending imports, but the module is not asyncified')
  ex = instance.exports
  kernelMemory = w.memory instanceof NativeMemory ? w.memory : null
  amem = ex.asyncify_memory instanceof NativeMemory ? ex.asyncify_memory : kernelMemory
  if (!amem) throw new Error('no memory for asyncify')
  next = amem === kernelMemory ? amem.buffer.byteLength : 0
  stats.mode = amem === kernelMemory ? `single memory, stacks from ${next / 2 ** 20} MiB` : 'secondary memory'
  mem = new DataView(amem.buffer)
  return instance
}

WebAssembly.Instance = function Instance(module, imports) {
  const w = wrapImports(imports)
  return attach(new NativeInstance(module, w ? w.imports : imports), w)
}
WebAssembly.Instance.prototype = NativeInstance.prototype
WebAssembly.instantiate = async function (source, imports) {
  const w = wrapImports(imports)
  const r = await nativeInstantiate(source, w ? w.imports : imports)
  if (r instanceof NativeInstance) return attach(r, w)
  attach(r.instance, w)
  return r
}
// The kernel's memory is made with maximum = initial: leave room above it
// for the saved stacks (the kernel sizes its RAM from the initial size).
WebAssembly.Memory = function Memory(d) {
  if (d && typeof d.initial === 'number' && d.maximum === d.initial && d.initial >= 4096)
    d = { ...d, maximum: Math.min(65536, d.initial + RESERVE_PAGES) }
  return new NativeMemory(d)
}
WebAssembly.Memory.prototype = NativeMemory.prototype
WebAssembly.Suspending = Suspending
WebAssembly.promising = promising
globalThis.__jspiAsyncify = stats
if (process.env.ASYNCIFY_STATS) setInterval(() => { if (ex) console.error('[asyncify]', JSON.stringify(stats)) }, 10_000).unref()
