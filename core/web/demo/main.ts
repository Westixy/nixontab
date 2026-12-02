// The demo: a bare NixOS in the tab. The boot log, then a login shell as
// `user` (root through sudo). The machine's changes are kept in this
// browser (OPFS) and the running machine is saved when the tab is hidden:
// the next visit resumes it. `?fresh` boots from a clean disk.
import './style.css'
import { prepareVm, startVm } from '../src/vm'
import { mountTerminal } from '../src/term'

const status = document.getElementById('status')!
const screen = document.getElementById('screen')!
const say = (s: string) => { status.textContent = s }

try {
  const prepared = await prepareVm()
  const { cpus, memoryMiB, diskGiB, keep } = prepared.menu
  const fresh = new URLSearchParams(location.search).has('fresh')
  say(prepared.session && !fresh ? 'resuming…' : 'booting…')
  const vm = await startVm(prepared, {
    cpus: cpus.value, memoryMiB: memoryMiB.value, diskGiB: diskGiB?.value, keep,
    reset: fresh, resume: prepared.session != null && !fresh
  }, { onResumeFailed: (why) => say(`could not resume (${why}): booting…`) })
  ;(window as any).vm = vm // devtools

  // The console until the machine is up.
  const log = document.createElement('pre')
  log.className = 'console'
  screen.append(log)
  const dec = new TextDecoder()
  const strip = (s: string) => s.replace(/\x1b\[[0-9;?]*[A-Za-z]/g, '')
  log.textContent = strip(dec.decode(vm.history()))
  const off = vm.onConsole((b) => { log.textContent += strip(dec.decode(b, { stream: true })); log.scrollTop = log.scrollHeight })
  await vm.booted
  off()
  log.remove()
  say(`${prepared.menu.label} · ${cpus.value} CPUs · ${memoryMiB.value} MiB · ${vm.persistence === 'opfs' ? 'kept in this browser' : 'throwaway'}${vm.resumed ? ' · resumed' : ''}`)
  mountTerminal(screen, vm, { bodyClass: 'term-body', hostClass: 'term' }).focus()
} catch (e) {
  say(`failed: ${(e as Error)?.message ?? e}`)
  console.error(e)
}
