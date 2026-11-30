// Loads the agent WASM in Node with a fake host bridge and a bogus API key:
// checks the wasm boots, reaches api.anthropic.com through fetch with the
// browser opt-in header, and reports the auth error cleanly. No tokens spent.
// usage: node tests/agent-node.mjs <site-dir>
import path from "node:path";
import fs from "node:fs";

const site = path.resolve(process.argv[2] ?? "result");
const dir = path.join(site, "vendor/agent");
const mod = await import(path.join(dir, "nixontab_agent.js"));
globalThis.nixontab = {
  call: async (method) => { throw `unexpected tool call ${method}`; },
  emit: (kind, data) => console.log("event", kind, JSON.stringify(data)),
};
mod.initSync({ module: fs.readFileSync(path.join(dir, "nixontab_agent_bg.wasm")) });
console.log("ready before init:", mod.ready());

// Each mode with bogus credentials must reach its endpoint and fail cleanly.
const cases = [
  ["anthropic-key", { type: "anthropic-key", apiKey: "sk-ant-invalid-test-key" }, /401|authentication|invalid x-api-key/i],
  ["anthropic-oauth", { type: "anthropic-oauth", accessToken: "invalid-oauth-token" }, /401|authentication|oauth|token/i],
  ["openai-compatible", { type: "openai-compatible", baseUrl: "http://127.0.0.1:9/v1", apiKey: "x", model: "m" }, /error|refused|fetch|connect|send/i],
];
let failed = 0;
for (const [name, config, expected] of cases) {
  mod.init(config);
  try {
    await mod.chat("hello");
    console.error(`FAIL ${name}: unexpected success`); failed++;
  } catch (e) {
    const msg = String(e);
    const ok = expected.test(msg);
    console.log(`${ok ? "ok  " : "FAIL"} ${name}: ${msg.slice(0, 220)}`);
    if (!ok) failed++;
  }
}
// Invalid configs are rejected up front.
for (const bad of [{ type: "anthropic-key", apiKey: " " }, { type: "nope" }]) {
  try { mod.init(bad); console.error("FAIL bad config accepted", bad); failed++; }
  catch (e) { console.log("ok   rejected config:", String(e).slice(0, 80)); }
}
console.log(failed ? `FAIL (${failed})` : "PASS");
process.exit(failed ? 1 : 0);
