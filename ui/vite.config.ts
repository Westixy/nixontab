import { defineConfig, type Plugin } from 'vite'
import fs from 'node:fs'
import path from 'node:path'

// Runtime assets that are not bundled: unkernel, the agent and shell wasm and
// the guest image. In production they sit next to the bundle (see
// nix/site.nix); in dev they are served from a built site (NIXONTAB_SITE,
// default ../result), with Range requests (the image is read lazily).
const site = process.env.NIXONTAB_SITE ?? path.resolve(import.meta.dirname, '../result')
// nixontab's web library (the VM, its saved session, the terminal):
// ../.nixontab is nixontab's source (in this repository, a link to core/;
// in the Nix build, the flake input: nix/ui.nix), or NIXONTAB_WEB, a
// checkout's web/.
const nixontabWeb = process.env.NIXONTAB_WEB ?? path.resolve(import.meta.dirname, '../.nixontab/web')
const RUNTIME = ['/vendor/', '/guest/']
const TYPES: Record<string, string> = {
  '.mjs': 'text/javascript', '.js': 'text/javascript', '.wasm': 'application/wasm', '.json': 'application/json'
}
// Cross-origin isolation: shared memory for the kernel's CPUs (as nixontabd sends).
const ISOLATION = { 'Cross-Origin-Opener-Policy': 'same-origin', 'Cross-Origin-Embedder-Policy': 'require-corp' }

function serveRuntimeAssets(): Plugin {
  return {
    name: 'nixontab-runtime-assets',
    apply: 'serve',
    configureServer(server) {
      server.middlewares.use((req, res, next) => {
        const url = (req.url ?? '').split('?')[0]
        if (!RUNTIME.some((p) => url.startsWith(p))) return next()
        const file = path.join(site, decodeURIComponent(url))
        if (!file.startsWith(site) || !fs.existsSync(file)) { res.statusCode = 404; return res.end() }
        const size = fs.statSync(file).size
        res.setHeader('Content-Type', TYPES[path.extname(file)] ?? 'application/octet-stream')
        res.setHeader('Accept-Ranges', 'bytes')
        const m = /^bytes=(\d*)-(\d*)$/.exec(req.headers.range ?? '')
        if (!m) { res.setHeader('Content-Length', size); return fs.createReadStream(file).pipe(res) }
        const start = m[1] ? Number(m[1]) : size - Number(m[2])
        const end = m[1] && m[2] ? Math.min(Number(m[2]), size - 1) : size - 1
        if (start > end || start >= size) { res.statusCode = 416; res.setHeader('Content-Range', `bytes */${size}`); return res.end() }
        res.statusCode = 206
        res.setHeader('Content-Range', `bytes ${start}-${end}/${size}`)
        res.setHeader('Content-Length', end - start + 1)
        fs.createReadStream(file, { start, end }).pipe(res)
      })
    }
  }
}

export default defineConfig({
  build: { target: 'esnext', assetsInlineLimit: 0, chunkSizeWarningLimit: 20_000 },
  worker: { format: 'es' },
  plugins: [serveRuntimeAssets()],
  resolve: {
    alias: [{ find: /^@nixontab\/web\/(.*)$/, replacement: `${nixontabWeb}/src/$1` }],
    // Its imports (xterm) come from this package's node_modules.
    dedupe: ['@xterm/xterm', '@xterm/addon-webgl']
  },
  optimizeDeps: {
    include: [
      '@codingame/monaco-vscode-api',
      '@codingame/monaco-vscode-api/extensions',
      '@codingame/monaco-vscode-api/monaco',
      'vscode/localExtensionHost'
    ]
  },
  server: { port: 5173, host: '127.0.0.1', headers: ISOLATION, fs: { allow: ['.', nixontabWeb] } },
  preview: { headers: ISOLATION }
})
