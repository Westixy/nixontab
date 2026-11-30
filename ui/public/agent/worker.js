// Agent Web Worker: loads the Rust/WASM agent and bridges it to the host page.
// Provider credentials only ever live here, in memory.
import init, * as agent from "../vendor/agent/nixontab_agent.js";

let seq = 0;
const pending = new Map();

// The bridge the Rust side calls (js_namespace = nixontab).
self.nixontab = {
  call: (method, params) => new Promise((resolve, reject) => {
    const id = ++seq;
    pending.set(id, { resolve, reject });
    postMessage({ type: "rpc", id, method, params });
  }),
  emit: (kind, data) => postMessage({ type: "event", kind, data }),
};

const loaded = init();

// Endpoints without CORS go through the page's own server (/llm-relay/<host>/...).
function viaRelay(config) {
  if (!config?.relay || !config.baseUrl) return config;
  const u = new URL(config.baseUrl);
  const { relay, ...rest } = config;
  return { ...rest, baseUrl: `${self.location.origin}/llm-relay/${u.host}${u.pathname.replace(/\/$/, "")}` };
}
let busy = false;

self.onmessage = async ({ data }) => {
  if (data.type === "rpc-reply") {
    const p = pending.get(data.id);
    pending.delete(data.id);
    "error" in data ? p?.reject(data.error) : p?.resolve(data.result);
    return;
  }
  const reply = (msg) => postMessage({ type: "reply", id: data.id, ...msg });
  try {
    await loaded;
    switch (data.type) {
      case "init":
        agent.init(viaRelay(data.config));
        self.nixontab.emit("ready", true);
        return reply({ result: true });
      case "status":
        return reply({ result: { ready: agent.ready(), busy } });
      case "reset":
        agent.reset();
        return reply({ result: true });
      case "prompt": {
        if (busy) throw new Error("the agent is already working");
        busy = true;
        self.nixontab.emit("busy", true);
        try {
          const text = await agent.chat(data.text);
          self.nixontab.emit("assistant", { text });
          return reply({ result: text });
        } finally {
          busy = false;
          self.nixontab.emit("busy", false);
        }
      }
      default:
        throw new Error(`unknown op ${data.type}`);
    }
  } catch (err) {
    const message = typeof err === "string" ? err : String(err?.message ?? err);
    self.nixontab.emit("error", { message });
    reply({ error: message });
  }
};
