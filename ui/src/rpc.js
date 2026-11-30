// Host side of the app RPC: apps (iframes, later pop-out tabs) post
// {rpc, id, method, params} and get {rpc, id, result|error} back.
// The agent Web Worker uses the same methods. This is the "system API".
const enc = new TextEncoder();

import { AS_USER } from "./vm";

/** @param {import('./vm').Vm} vm */
export function createHost(vm) {
  const agent = makeAgentRelay();
  const file = (script, path, opts = {}) =>
    vm.kernel.exec("/bin/sh", ["-c", script, "sh", path], { ...AS_USER, ...opts }).then((r) => {
      if (r.exitCode !== 0) throw new Error(r.stderr.trim() || `${path}: exit ${r.exitCode}`);
      return r.stdout;
    });

  const methods = {
    "fs.read": ({ path }) => file('cat -- "$1"', path),
    "fs.write": async ({ path, text }) => { await file('mkdir -p -- "$(dirname -- "$1")" && cat > "$1"', path, { input: enc.encode(text) }); return true; },
    "vm.exec": ({ command, cwd, timeoutMs }) => vm.exec(command, { cwd, timeoutMs }),
    "agent.init": (params) => agent.request("init", params),
    "agent.prompt": (params) => agent.request("prompt", params),
    "agent.reset": () => agent.request("reset"),
    "agent.status": () => agent.request("status"),
  };
  const handle = async (method, params) => {
    if (!methods[method]) throw new Error(`unknown method ${method}`);
    return methods[method](params ?? {});
  };
  agent.setHandler(handle);

  window.addEventListener("message", async (e) => {
    if (e.origin !== location.origin || e.data?.rpc !== "nixontab") return;
    const { id, method, params } = e.data;
    if (method === "agent.subscribe") agent.subscribe(e.source);
    const reply = (msg) => e.source.postMessage({ rpc: "nixontab", id, ...msg }, e.origin);
    try {
      reply({ result: method === "agent.subscribe" ? true : await handle(method, params) });
    } catch (err) {
      reply({ error: String(err?.message ?? err) });
    }
  });
  return {
    handle,
    /** In-page subscribers (the Leptos agent view): cb(kind, data). Returns an unsubscribe function. */
    onAgentEvent: (cb) => agent.listen(cb),
  };
}

// --- agent worker relay --------------------------------------------------------
// The agent (Rust/WASM) lives in a Web Worker owned by this page, so it
// survives its window being closed. Windows talk to it through the host.
function makeAgentRelay() {
  let worker = null;
  let handler = null;
  let seq = 0;
  const pending = new Map();
  const subscribers = new Set();
  const listeners = new Set();

  const broadcast = (event) => {
    for (const cb of listeners) { try { cb(event.kind, event.data); } catch (e) { console.error(e); } }
    for (const w of subscribers) {
      try { w.postMessage({ rpc: "nixontab-event", ...event }, location.origin); }
      catch { subscribers.delete(w); }
    }
  };

  const start = () => {
    if (worker) return worker;
    worker = new Worker(new URL("agent/worker.js", document.baseURI), { type: "module" });
    worker.onmessage = async ({ data }) => {
      if (data.type === "rpc") { // tool call from the agent
        try { worker.postMessage({ type: "rpc-reply", id: data.id, result: await handler(data.method, data.params) }); }
        catch (err) { worker.postMessage({ type: "rpc-reply", id: data.id, error: String(err?.message ?? err) }); }
      } else if (data.type === "reply") {
        const p = pending.get(data.id);
        pending.delete(data.id);
        "error" in data ? p?.reject(new Error(data.error)) : p?.resolve(data.result);
      } else if (data.type === "event") {
        broadcast({ kind: data.kind, data: data.data });
      }
    };
    worker.onerror = (e) => broadcast({ kind: "error", data: { message: e.message } });
    return worker;
  };

  return {
    setHandler: (h) => { handler = h; },
    subscribe: (win) => subscribers.add(win),
    listen: (cb) => { listeners.add(cb); return () => listeners.delete(cb); },
    request: (op, params) => new Promise((resolve, reject) => {
      const id = ++seq;
      pending.set(id, { resolve, reject });
      start().postMessage({ type: op, id, ...(params ?? {}) });
    }),
  };
}
