// unkernel's SMP kernel: its bundle carries a patch (custom section
// unkernel.kernel.smp.kwpatch) that unkernel's own host applies; this runs
// that code (dist/_chunks/core.mjs, smpKernelFromBundle) to write it out.
// usage: node smpkernel.mjs <unkernel dist> <out.wasm>
import fs from "node:fs";
const [dist, out] = process.argv.slice(2);
const core = await import(`${dist}/_chunks/core.mjs`);
const bundle = new Uint8Array(fs.readFileSync(`${dist}/unkernel.wasm`));
const smp = await core.smpKernelFromBundle(bundle, {});
if (!smp) throw new Error("this unkernel has no SMP patch");
fs.writeFileSync(out, smp);
console.log(`${out}: ${smp.length} bytes`);
