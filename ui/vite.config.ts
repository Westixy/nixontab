import { defineConfig, type Plugin } from 'vite'
import fs from 'node:fs'
import path from 'node:path'

// Runtime assets that are not bundled: the v86 emulator, the agent wasm and
// the guest rootfs. In production they sit next to the bundle (see
// nix/site.nix); in dev they are served from a built site (NIXONTAB_SITE,
// default ../result).
const site = process.env.NIXONTAB_SITE ?? path.resolve(import.meta.dirname, '../result')
const RUNTIME = ['/vendor/v86/', '/vendor/agent/', '/guest/']
const TYPES: Record<string, string> = {
  '.mjs': 'text/javascript', '.js': 'text/javascript', '.wasm': 'application/wasm',
  '.json': 'application/json', '.bin': 'application/octet-stream', '.zst': 'application/octet-stream'
}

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
        res.setHeader('Content-Type', TYPES[path.extname(file)] ?? 'application/octet-stream')
        fs.createReadStream(file).pipe(res)
      })
    }
  }
}

export default defineConfig({
  build: { target: 'esnext', assetsInlineLimit: 0, chunkSizeWarningLimit: 20_000 },
  worker: { format: 'es' },
  plugins: [serveRuntimeAssets()],
  optimizeDeps: {
    include: [
      '@codingame/monaco-vscode-api',
      '@codingame/monaco-vscode-api/extensions',
      '@codingame/monaco-vscode-api/monaco',
      'vscode/localExtensionHost'
    ]
  },
  server: { port: 5173, host: '127.0.0.1' }
})
