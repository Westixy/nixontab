// Live test of the agent against a real endpoint, with a fake VM bridge.
// Reads credentials from a file (never printed).
// usage: node tests/agent-live.mjs <site-dir> <secret-file>
//   secret file: "url: ...", "token: ...", "model: ...", optional "type: ..."
//   type: anthropic-key (default for an api.anthropic.com url), anthropic-oauth,
//   or openai-compatible (default otherwise)
import path from "node:path";
import fs from "node:fs";

const site = path.resolve(process.argv[2] ?? "result");
const conf = Object.fromEntries(fs.readFileSync(process.argv[3], "utf8").split("\n")
  .map((l) => l.match(/^\s*([A-Za-z_]+)\s*[:=]\s*(.*?)\s*$/)).filter(Boolean).map((m) => [m[1], m[2]]));
for (const k of ["url", "model"]) if (!conf[k]) { console.error(`missing ${k} in secret file`); process.exit(2); }

const dir = path.join(site, "vendor/agent");
const mod = await import(path.join(dir, "nixontab_agent.js"));
const calls = [];
globalThis.nixontab = {
  call: async (method, params) => {
    calls.push(method);
    if (method === "vm.exec") return { exitCode: 0, output: params.command.includes("uname") ? "aarch64\n" : "" };
    if (method === "fs.read") return "";
    return true;
  },
  emit: (kind, data) => { if (kind === "tool") console.log(`  [tool] ${data.name}: ${String(data.input).slice(0, 80)}`); },
};
mod.initSync({ module: fs.readFileSync(path.join(dir, "nixontab_agent_bg.wasm")) });
const type = conf.type ?? (new URL(conf.url).host === "api.anthropic.com" ? "anthropic-key" : "openai-compatible");
mod.init(
  type === "anthropic-key" ? { type, apiKey: conf.token ?? "", model: conf.model }
  : type === "anthropic-oauth" ? { type, accessToken: conf.token ?? "", model: conf.model }
  : { type, baseUrl: conf.url, apiKey: conf.token ?? "", model: conf.model });
console.log(`endpoint: ${new URL(conf.url).host} (${type})  model: ${conf.model}`);

const t0 = Date.now();
const a1 = await mod.chat("Reply with exactly the word: pong");
console.log(`1) simple reply (${((Date.now() - t0) / 1000).toFixed(1)}s): ${JSON.stringify(a1.slice(0, 200))}`);

mod.reset();
const t1 = Date.now();
const a2 = await mod.chat("Use the vm_exec tool to run `uname -m` in the VM, then tell me the CPU architecture in one short sentence.");
console.log(`2) tool turn (${((Date.now() - t1) / 1000).toFixed(1)}s): tools called: ${JSON.stringify(calls)}`);
console.log(`   answer: ${JSON.stringify(a2.slice(0, 300))}`);
const ok = /pong/i.test(a1) && calls.includes("vm.exec") && /aarch64|arm/i.test(a2);
console.log(ok ? "PASS" : "FAIL");
process.exit(ok ? 0 : 1);
