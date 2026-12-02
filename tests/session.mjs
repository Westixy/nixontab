// The user's session across boots, on a persistent data disk (as the
// browser's OPFS one), under Bun (or Node):
//   1. boot the image: the user writes files, installs a package with Nix
//   2. power off, boot again: the files are there
//   3. power off, boot the NEXT release of the image on the same disk: the
//      files are still there, the new system is sound (its store paths are
//      valid, its new package runs), and Nix still works
// usage: bun tests/session.mjs <site-dir> <next-image.erofs> [workdir]
import fs from "node:fs/promises";
import path from "node:path";

const [site = "result", nextImage, work = "/tmp/nixontab-session-test"] = process.argv.slice(2);
if (!nextImage) { console.error("usage: bun tests/session.mjs <site-dir> <next-image.erofs> [workdir]"); process.exit(2); }
const dist = `${await fs.realpath(`${site}/vendor/unkernel`)}/dist`;
const uk = await import(`${dist}/node.mjs`);

// A fresh data disk (ext4, LABEL=kwdata) from the template bundled in the kernel.
await fs.mkdir(work, { recursive: true });
const disk = path.join(work, "data.img");
await fs.rm(disk, { force: true });
const { datadisk } = uk.bundledBoot(new WebAssembly.Module(await fs.readFile(`${dist}/unkernel.wasm`)));
await uk.createImageFromKwsparse(disk, datadisk);

const t0 = performance.now();
const ts = () => `${((performance.now() - t0) / 1000).toFixed(1)}s`;
const results = [];
const check = (name, ok, detail = "") => {
  results.push(ok);
  console.log(`${ok ? "ok  " : "FAIL"} [${ts()}] ${name}${detail ? `\n${String(detail).trim().replace(/^/gm, "     ")}` : ""}`);
};

// The kernel command line the image wants (kw.root=initramfs: see core/nix/image.nix).
const { cmdline } = JSON.parse(await fs.readFile(`${site}/guest/manifest.json`, "utf8"));

async function boot(distro, label) {
  const vm = await uk.createKernel({
    distro, cmdline, cpus: 2, disks: [{ kind: "file", path: disk }],
    net: { kind: "net", backend: { kind: "direct" } },
  });
  let log = "";
  vm.onOutput((b) => { log += new TextDecoder().decode(b); });
  const sh = async (cmd, user = "root", timeout = 300) => {
    const r = await vm.exec("/bin/sh", ["-lc", cmd], { user, timeout: timeout * 1000 })
      .catch((e) => ({ stdout: "", stderr: String(e.message ?? e), exitCode: -1 }));
    return { ok: r.exitCode === 0, out: (r.stdout + r.stderr).trim() };
  };
  const up = await sh("systemctl is-system-running --wait; systemctl --failed --no-legend");
  check(`${label}: boots (${up.out.split("\n")[0]})`, /running|degraded/.test(up.out), up.out.includes("failed") ? up.out : "");
  const off = async () => {
    await sh("sync");
    await vm.sync({ timeout: 10_000 });
    await vm.stop();
  };
  return { vm, sh, off, log: () => log };
}

const hello = "/nix/store/67xf635fy5p8pryn15rwfc5iz63gk0kx-hello-2.12.3"; // aarch64, nixpkgs 9aa1957

// 1. first boot: the user's files and a package
let s = await boot(`${site}/guest/nixos.erofs`, "v1 first boot");
const mark = `mark-${Date.now()}`;
let r = await s.sh(`echo ${mark} > ~/mark && nix-store -r ${hello} --add-root ~/hello >/dev/null && ~/hello/bin/hello`);
check("v1: write a file, install a package", r.ok, r.out);
await s.off();

// 2. same image again
s = await boot(`${site}/guest/nixos.erofs`, "v1 second boot");
r = await s.sh("cat ~/mark");
check("v1 again: the file is kept", r.out === mark, r.out);
await s.off();

// 3. the next release on the same disk
s = await boot(nextImage, "v2 on the v1 disk");
r = await s.sh("cat ~/mark");
check("v2: the file is kept", r.out === mark, r.out);
r = await s.sh("nix-store --check-validity $(readlink -f /run/current-system)");
check("v2: the new system's store paths are valid", r.ok, r.out);
r = await s.sh("jq --version");
check("v2: the new package runs", r.ok, r.out);
r = await s.sh("nix-store --verify 2>&1 | tail -3; nix-store -q --references /run/current-system >/dev/null && echo db-ok");
check("v2: the Nix database knows the new system", r.out.endsWith("db-ok") && !/disappeared/.test(r.out), r.out);
r = await s.sh(`[ -x ${hello}/bin/hello ] && nix-store --check-validity ${hello} && echo kept`);
check("v2: the package the user added is still in the store cache", r.out === "kept", r.out);
r = await s.sh("findmnt -n -o SOURCE,FSTYPE / ; findmnt -n -o FSTYPE /nix; findmnt -n -o SOURCE /home");
check("v2: root is throwaway, /nix is the cache, /home is the user's state", /overlay/.test(r.out) && /\/data\/nixontab\/state\/home|wdb/.test(r.out), r.out);
await s.off();

const passed = results.filter(Boolean).length;
console.log(`\n${passed}/${results.length} passed in ${ts()}`);
process.exit(passed === results.length ? 0 : 1);
