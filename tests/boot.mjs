// Boot the guest image with unkernel under Bun (or Node), headless, and check
// the system: systemd up, exec as root, a pty with resize, network, Nix
// fetching from cache.nixos.org.
// usage: bun tests/boot.mjs <site-dir> [cpus]
//   env: JIT=0  interpreter only (no runtime wasm compilation: nixonwasm/)
//        WISP=ws://127.0.0.1:8080/wisp/?grant=<g>  network through a running nixontabd
//        (as in the browser) instead of host sockets; the grant: POST /api/session,
//        then POST /api/llm/grant with its token (nixontabd refuses /wisp/ without one)
const [site = "result", cpus = "4"] = process.argv.slice(2);
const { createKernel } = await import(`${await realpath(`${site}/vendor/unkernel`)}/dist/node.mjs`);

const t0 = performance.now();
const ts = () => `${((performance.now() - t0) / 1000).toFixed(1)}s`;
const net = process.env.WISP
  ? { kind: "net", backend: { kind: "wisp", servers: process.env.WISP } }
  : { kind: "net", backend: { kind: "direct" } };
const { cmdline } = JSON.parse(await (await import("node:fs/promises")).readFile(`${site}/guest/manifest.json`, "utf8"));
// JIT=0: interpreter only (kwemu), as a host without runtime wasm compilation (nixonwasm/).
const vm = await createKernel({ distro: `${site}/guest/nixos.erofs`, cmdline, cpus: Number(cpus), net, jit: process.env.JIT !== "0" });
let log = "";
vm.onOutput((b) => { log += new TextDecoder().decode(b); });
const fail = async (why) => {
  console.log(`FAIL ${ts()}: ${why}\n--- console (tail) ---\n${log.slice(-5000)}`);
  await vm.stop();
  process.exit(1);
};
vm.exited.then((e) => e.kind !== "stopped" && fail(`kernel exited: ${JSON.stringify(e)}`));

const results = [];
async function check(name, cmd, ok, timeout = 120) {
  const r = await Promise.race([
    vm.exec("/bin/sh", ["-lc", cmd], { user: "root", timeout: timeout * 1000 }),
    new Promise((_, rej) => setTimeout(() => rej(new Error("timeout")), timeout * 1000)),
  ]).catch((e) => ({ stdout: "", stderr: String(e.message ?? e), exitCode: -1 }));
  const out = (r.stdout + r.stderr).trim();
  const pass = r.exitCode === 0 && (!ok || ok(out));
  results.push(pass);
  console.log(`${pass ? "ok  " : "FAIL"} [${ts()}] ${name}\n${out.replace(/^/gm, "     ")}`);
  return out;
}

await check("boot: systemd answers", "cat /proc/1/comm; uname -m; nproc", (o) => /systemd/.test(o) && /aarch64/.test(o), 300);
await check("multi-user, failed units", "systemctl is-system-running --wait; systemctl --failed --no-legend; systemd-analyze | head -1",
  (o) => /running|degraded/.test(o), 300);
await check("root: whoami / home", "id -un; pwd", (o) => /^root\n\/root$/.test(o));
const asUser = async (cmd) => { const r = await vm.exec("/bin/sh", ["-lc", cmd], { user: "user" }).catch((e) => ({ stdout: "", stderr: String(e), exitCode: -1 })); return { ...r, out: (r.stdout + r.stderr).trim() }; };
{
  const r = await asUser("id -un; pwd; sudo -n true && echo sudo-ok");
  const pass = r.exitCode === 0 && /^user\n\/home\/user\nsudo-ok$/.test(r.out);
  results.push(pass);
  console.log(`${pass ? "ok  " : "FAIL"} [${ts()}] user: whoami / home / sudo\n${r.out.replace(/^/gm, "     ")}`);
}
await check("network: DHCP", "ip -4 -br addr show eth0", (o) => /10\.0\.2\./.test(o));
await check("network: HTTPS", "curl -sS -o /dev/null -w '%{http_code}' https://cache.nixos.org/nix-cache-info", (o) => o === "200");
const hello = "/nix/store/67xf635fy5p8pryn15rwfc5iz63gk0kx-hello-2.12.3"; // aarch64, nixpkgs 9aa1957
await check("nix: substitute from cache", `nix-store -r ${hello} >/dev/null 2>&1; ${hello}/bin/hello`, (o) => /Hello, world!/.test(o), 300);

// A pty: what the workbench's terminals use.
const pty = await vm.spawn("/run/current-system/sw/bin/bash", ["-l"], { user: "root", cols: 100, rows: 30 });
let shown = "";
const reader = pty.output.getReader();
void (async () => { for (;;) { const { value, done } = await reader.read(); if (done) break; shown += new TextDecoder().decode(value); } })();
await pty.write("stty size; exit\n");
const end = await pty.ended;
const ptyOk = /30 100/.test(shown) && end.type === "exit";
results.push(ptyOk);
console.log(`${ptyOk ? "ok  " : "FAIL"} [${ts()}] pty: stty size = ${shown.match(/\d+ \d+/)?.[0]}, ${JSON.stringify(end)}`);

await vm.stop();
const passed = results.filter(Boolean).length;
console.log(`\n${passed}/${results.length} passed in ${ts()}`);
process.exit(passed === results.length ? 0 : 1);

async function realpath(p) {
  const fs = await import("node:fs/promises");
  return fs.realpath(p);
}
