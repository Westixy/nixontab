// VS Code terminals, one unkernel pty each: a real login shell per terminal,
// with resize (SIGWINCH). Until the VM is up, the terminal shows a waiting
// line and buffers what you type.
import {
  SimpleTerminalBackend,
  SimpleTerminalProcess,
  type ITerminalChildProcess
} from '@codingame/monaco-vscode-terminal-service-override'
import * as vscode from 'vscode'
import type { Pty, Vm } from './vm'

export class GuestTerminalBackend extends SimpleTerminalBackend {
  constructor(private readonly vm: Vm) { super() }

  override getDefaultSystemShell = async (): Promise<string> => 'bash'

  override createProcess = async (): Promise<ITerminalChildProcess> => {
    const vm = this.vm
    const data = new vscode.EventEmitter<string>()
    const exited = new vscode.EventEmitter<number>()
    let size = { cols: 80, rows: 24 }
    let pty: Pty | null = null
    let queued: string[] = []
    let closed = false

    class GuestProcess extends SimpleTerminalProcess {
      async start(): Promise<undefined> {
        let waiting = false
        const notice = setTimeout(() => { waiting = true; data.fire('\x1b[2mwaiting for the VM to boot…\x1b[0m') }, 300)
        void vm.booted.then(async () => {
          clearTimeout(notice)
          if (waiting) data.fire('\r\x1b[K')
          if (closed) return
          try {
            pty = await vm.openPty({ cols: size.cols, rows: size.rows, cwd: '/root' })
          } catch (e) {
            data.fire(`\r\n\x1b[31mcannot open a shell: ${(e as Error).message}\x1b[0m\r\n`)
            return
          }
          pty.resize(size.cols, size.rows) // in case it changed while spawning
          for (const q of queued) void pty.write(q)
          queued = []
          void pty.ended.then(
            (end) => exited.fire(end.type === 'exit' ? end.code : end.type === 'signal' ? 128 + end.signal : 0),
            () => exited.fire(1)
          )
          // Keep reading: the guest program blocks once the vsock window is full.
          const stream = new TextDecoder()
          const reader = pty.output.getReader()
          for (;;) {
            const { value, done } = await reader.read().catch(() => ({ value: undefined, done: true }))
            if (done) break
            data.fire(stream.decode(value, { stream: true }))
          }
        })
        return undefined
      }

      override onProcessExit = exited.event

      override input(text: string): void {
        if (pty) void pty.write(text); else queued.push(text)
      }

      resize(cols: number, rows: number): void {
        size = { cols, rows }
        pty?.resize(cols, rows)
      }

      override shutdown(): void { closed = true; void pty?.close() }
      override clearBuffer(): void {}
      override sendSignal(signal: string): void { pty?.kill(signal) }
    }
    return new GuestProcess(1, 1, '/root', data.event)
  }
}
