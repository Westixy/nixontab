// Baloo on IronClaw (doc/ai-modules/agent-ironclaw.md, module-architecture.md
// "agent engines"): IronClaw's WebUI, served in the VM by `ironclaw serve`
// (127.0.0.1:3000), shown in Baloo's window through the port proxy
// (port-proxy.md) on its own origin. Its login token is IronClaw's own
// (~/.ironclaw/reborn/webui-token, made by its onboarding in the VM): the page
// reads it to open `/login?token=…` and keeps it nowhere else.
import type { Vm } from './vm'
import type { GuestService, PortProxy } from './portproxy'

export const IRONCLAW_PORT = 3000
const LOG = '~/.cache/ironclaw-serve.log'

/** Is something answering on IronClaw's port in the VM? */
async function listening(vm: Vm): Promise<boolean> {
  const r = await vm.exec(`curl -s -o /dev/null -m 2 http://127.0.0.1:${IRONCLAW_PORT}/`, { timeoutMs: 5000 }).catch(() => null)
  return r?.exitCode === 0
}

/**
 * IronClaw's WebUI, started if it is not running, and its login path.
 * Started from the home (its wrapper works in ~/ironclaw), detached, its log in ~/.cache.
 */
export async function startIronClaw(vm: Vm, ports: PortProxy, onStep?: (s: string) => void): Promise<{ service: GuestService; path: string }> {
  await vm.booted
  if (!(await listening(vm))) {
    onStep?.('starting')
    const r = await vm.exec(`mkdir -p ~/.cache && cd ~ && (setsid ironclaw serve --host 127.0.0.1 --port ${IRONCLAW_PORT} >${LOG} 2>&1 < /dev/null &)`, { timeoutMs: 10_000 })
    if (r.exitCode !== 0) throw new Error(`ironclaw serve: ${r.output.slice(-300)}`)
    let up = false
    for (let i = 0; i < 90 && !up; i++) {
      await new Promise((res) => setTimeout(res, 1000))
      up = await listening(vm)
    }
    if (!up) {
      const log = await vm.exec(`tail -5 ${LOG} | sed 's/\\x1b\\[[0-9;]*m//g'`, { timeoutMs: 5000 }).catch(() => null)
      throw new Error(`IronClaw did not start${log?.output ? `: ${log.output.trim()}` : ''}`)
    }
  }
  const tok = await vm.exec('cat ~/.ironclaw/reborn/webui-token', { timeoutMs: 5000 })
  const token = tok.output.trim()
  if (tok.exitCode !== 0 || token.length < 32) throw new Error('IronClaw has no login token (~/.ironclaw/reborn/webui-token)')
  onStep?.('ready')
  return { service: await ports.service(IRONCLAW_PORT), path: `/login?token=${encodeURIComponent(token)}` }
}

/** Stop IronClaw's WebUI (Baloo's "Restart"); the next startIronClaw starts it again. */
export async function stopIronClaw(vm: Vm): Promise<void> {
  await vm.exec(`pkill -f 'ironclaw [s]erve' ; for i in $(seq 20); do curl -s -o /dev/null -m 1 http://127.0.0.1:${IRONCLAW_PORT}/ || exit 0; sleep 0.5; done`, { timeoutMs: 20_000 }).catch(() => {})
}
