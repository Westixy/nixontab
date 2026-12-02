// The port proxy end to end, without a VM: nixontabd (server/src/proxy.rs)
// and the page's side (ui/src/portproxy.ts), with kernel.connect() replaced
// by a TCP connection to a local server standing for the guest's.
// usage: node --experimental-strip-types tests/port-proxy.mjs <path/to/nixontabd>
//   (cargo build in server/: server/target/debug/nixontabd)
import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { Duplex } from "node:stream";
import assert from "node:assert/strict";

const root = path.join(path.dirname(new URL(import.meta.url).pathname), "..");
const bin = path.resolve(process.argv[2] ?? path.join(root, "server/target/debug/nixontabd"));
const { PortProxy } = await import(path.join(root, "ui/src/portproxy.ts"));

// The "guest": an HTTP server (GET, POST echo, SSE) and a WebSocket-like upgrade that echoes raw bytes.
const guest = http.createServer((req, res) => {
  if (req.url === "/sse") {
    res.writeHead(200, { "content-type": "text/event-stream" });
    let n = 0;
    const t = setInterval(() => { res.write(`data: ${n}\n\n`); if (++n === 3) { clearInterval(t); res.end(); } }, 20);
    return;
  }
  let body = "";
  req.on("data", (c) => (body += c));
  req.on("end", () => {
    res.writeHead(200, { "content-type": "text/plain", "x-guest": "yes" });
    res.end(`${req.method} ${req.url} host=${req.headers.host} body=${body}`);
  });
});
guest.on("upgrade", (req, sock) => {
  sock.write("HTTP/1.1 101 Switching Protocols\r\nUpgrade: echo\r\nConnection: Upgrade\r\n\r\n");
  sock.pipe(sock);
});
await new Promise((r) => guest.listen(0, "127.0.0.1", r));
const guestPort = guest.address().port;

// nixontabd on a free port, with an empty site and a throwaway state.
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "nixontab-proxy-"));
fs.mkdirSync(path.join(tmp, "site"));
const free = await new Promise((r) => { const s = net.createServer().listen(0, "127.0.0.1", () => { const p = s.address().port; s.close(() => r(p)); }); });
const host = `localhost:${free}`; // a host name: an IP address cannot have p<port>-<token> subdomains
const server = spawn(bin, ["--site", path.join(tmp, "site"), "--listen", `127.0.0.1:${free}`, "--state", path.join(tmp, "state"), "--network", "all"], { stdio: ["ignore", "inherit", "inherit"] });
const cleanup = () => { server.kill(); guest.close(); fs.rmSync(tmp, { recursive: true, force: true }); };
process.on("exit", cleanup);
for (let i = 0; ; i++) {
  try { await fetch(`http://${host}/api/session`, { method: "POST" }); break; } catch { if (i > 100) throw new Error("nixontabd did not start"); await new Promise((r) => setTimeout(r, 100)); }
}

// The page: its location, a vault that only opens proxies, and a kernel whose connect() is TCP to the "guest".
globalThis.location = { protocol: "http:", host };
const { token } = await (await fetch(`http://${host}/api/session`, { method: "POST" })).json();
const vault = {
  proxyOpen: async (port) => {
    const r = await fetch(`http://${host}/api/proxy`, { method: "POST", headers: { authorization: `Bearer ${token}`, "content-type": "application/json" }, body: JSON.stringify({ port }) });
    assert.equal(r.status, 200, await r.clone().text());
    return r.json();
  },
};
const kernel = {
  connect: (port) => new Promise((resolve, reject) => {
    if (port !== 3000) return reject(new Error(`ECONNREFUSED: nothing listens on ${port}`));
    const s = net.connect(guestPort, "127.0.0.1", () => {
      const { readable, writable } = Duplex.toWeb(s);
      resolve({ readable, writable, close: async () => s.destroy(), closed: new Promise((r) => s.on("close", () => r("closed"))) });
    });
    s.on("error", reject);
  }),
};
const ports = new PortProxy(kernel, vault);

// A request to a proxy host (Host header; *.localhost may not resolve here).
function request(url, { method = "GET", body, headers = {} } = {}) {
  const u = new URL(url);
  return new Promise((resolve, reject) => {
    const req = http.request({ host: "127.0.0.1", port: free, method, path: u.pathname + u.search, headers: { host: u.host, ...headers } }, (res) => {
      let data = "";
      res.on("data", (c) => (data += c));
      res.on("end", () => resolve({ status: res.statusCode, headers: res.headers, body: data }));
    });
    req.on("error", reject);
    req.end(body);
  });
}

const svc = await ports.service(3000);
assert.match(svc.url, new RegExp(`^http://p3000-[0-9a-f]{32}\\.${host.replace(/\./g, "\\.")}/$`));
assert.equal(await ports.service(3000), svc, "one service per port");

let r = await request(`${svc.url}hello?x=1`);
assert.equal(r.status, 200);
assert.equal(r.headers["x-guest"], "yes");
assert.equal(r.headers["cross-origin-embedder-policy"], "require-corp");
assert.equal(r.headers["cross-origin-resource-policy"], "cross-origin");
assert.equal(r.headers["cross-origin-opener-policy"], undefined, "the site's COOP is not added to guest responses");
assert.match(r.body, /^GET \/hello\?x=1 host=p3000-/);

r = await request(`${svc.url}form`, { method: "POST", body: "a=1&b=2", headers: { "content-type": "application/x-www-form-urlencoded" } });
assert.match(r.body, /^POST \/form .* body=a=1&b=2$/);

r = await request(`${svc.url}sse`);
assert.equal(r.body, "data: 0\n\ndata: 1\n\ndata: 2\n\n");

// Several at once.
const many = await Promise.all(Array.from({ length: 8 }, (_, i) => request(`${svc.url}n${i}`)));
many.forEach((m, i) => assert.match(m.body, new RegExp(`^GET /n${i} `)));

// An upgrade (WebSocket and the like): raw bytes both ways after the 101.
const echoed = await new Promise((resolve, reject) => {
  const u = new URL(svc.url);
  const req = http.request({ host: "127.0.0.1", port: free, path: "/ws", headers: { host: u.host, connection: "Upgrade", upgrade: "echo" } });
  req.on("upgrade", (res, sock) => {
    assert.equal(res.statusCode, 101);
    sock.once("data", (d) => { resolve(String(d)); sock.destroy(); });
    sock.write("ping through the proxy");
  });
  req.on("response", (res) => reject(new Error(`no upgrade: ${res.statusCode}`)));
  req.on("error", reject);
  req.end();
});
assert.equal(echoed, "ping through the proxy");

// Nothing listens on that port in the "guest": 502 with the reason.
const none = await ports.service(4000);
r = await request(`${none.url}`);
assert.equal(r.status, 502);
assert.match(r.body, /^nixontab: /);

// A wrong token, the site itself, and a closed proxy.
r = await request(`http://p3000-${"0".repeat(32)}.${host}/`);
assert.equal(r.status, 404);
r = await request(`http://${host}/api/proxy`, { method: "POST", body: "{\"port\":3000}", headers: { "content-type": "application/json" } });
assert.equal(r.status, 401, "opening needs the user's token");
r = await request(`http://127.0.0.1:${free}/api/proxy`, { method: "POST", body: "{\"port\":3000}", headers: { "content-type": "application/json", authorization: `Bearer ${token}` } });
assert.equal(r.status, 400, "no subdomain of an IP address");
svc.close();
await new Promise((res) => setTimeout(res, 200));
r = await request(`${svc.url}hello`);
assert.equal(r.status, 404, "closed with its control line");

console.log("ok: port proxy (GET, POST, SSE, 8 parallel, upgrade, 502, 404, 401, IP host, close)");
process.exit(0);
