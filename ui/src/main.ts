// nixontab: Leptos splash over the boot log, then the VS Code workbench on
// the VM (unkernel running NixOS), with the Leptos agent view in the sidebar.
import './splash.css'
import './agent.css'
import { createHost } from './rpc.js'
import { startVm } from './vm'
import { startWorkbench } from './workbench'
import { loadShell } from './shell'

const shell = await loadShell()
const splash = new shell.Splash(document.body)

// Snapshots (resume a booted machine) are not wired to unkernel yet: boot.
const mode = 'scratch'
splash.set_mode(mode)
splash.step('emulator')

const vm = await startVm(mode, { onStep: (id) => splash.step(id) })
  .catch((e) => { splash.fail(`Cannot start the VM: ${e.message}`); throw e })
const host = createHost(vm) // RPC for the agent worker and apps (fs.*, vm.exec, agent.*)
;(window as any).nixontab = { vm, host, mode } // devtools

splash.log(vm.history())
vm.onConsole((bytes) => splash.log(bytes))
void vm.kernel.exited.then((e) => splash.fail(`The VM stopped: ${e.reason ?? `code ${e.code}`}`))
if (vm.persistence === 'memory') console.warn('nixontab is open in another tab: changes in this one are not kept')

// The workbench loads behind the splash while the guest boots.
const workbench = startWorkbench(document.getElementById('workbench')!, vm, {
  mountAgent: (el) => new shell.AgentView(el, {
    call: (method: string, params: unknown) => host.handle(method, params),
    onEvent: (cb: (kind: string, data: unknown) => void) => host.onAgentEvent(cb)
  })
}).catch((e) => { splash.fail(`Workbench failed: ${e.message}`); throw e })

await Promise.all([vm.booted, workbench])
splash.done()
