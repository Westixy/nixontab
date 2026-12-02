// The data disk (persistence: /data, the user's state and the Nix store
// cache, nix/persist.nix): a sparse raw file made once from unkernel's
// template (kwsparse, maybe gzip'd), as large as asked; the base initramfs
// grows its ext4 to the disk (kwbox growfs). An existing disk is kept.
// usage: node mkdata.mjs <template.kwsparse> <data.img> <GiB>
import fs from "node:fs";
import zlib from "node:zlib";

const [tpl, img, gib = "4"] = process.argv.slice(2);
if (fs.existsSync(img)) { console.log(`${img}: kept (${(fs.statSync(img).size / 2 ** 30).toFixed(1)} GiB)`); process.exit(0); }
let u8 = fs.readFileSync(tpl);
if (u8[0] === 0x1f && u8[1] === 0x8b) u8 = zlib.gunzipSync(u8);
if (u8.subarray(0, 8).toString() !== "KWSPARS1") throw new Error("not a kwsparse image");
const dv = new DataView(u8.buffer, u8.byteOffset, u8.byteLength);
const size = Number(dv.getBigUint64(8, true));
const bs = dv.getUint32(16, true);
const n = dv.getUint32(20, true);
const dataAt = 24 + 8 * n;
const want = Math.max(size, Number(gib) * 2 ** 30);
const fd = fs.openSync(img + ".tmp", "w");
fs.ftruncateSync(fd, want);
for (let i = 0; i < n; i++) {
  const b = Number(dv.getBigUint64(24 + 8 * i, true));
  fs.writeSync(fd, u8, dataAt + i * bs, bs, b * bs);
}
fs.closeSync(fd);
fs.renameSync(img + ".tmp", img);
console.log(`${img}: new, ${n} blocks of ${bs} from a ${Math.round(size / 2 ** 20)} MiB template, ${want / 2 ** 30} GiB`);
