// VS Code terminals, one guestd PTY each: a real login shell per terminal,
// with resize (TIOCSWINSZ → SIGWINCH). Until the VM is up, the terminal shows
// a waiting line and buffers what you type.
import {
  SimpleTerminalBackend,
  SimpleTerminalProcess,
  type ITerminalChildProcess
} from '@codingame/monaco-vscode-terminal-service-override'
import * as vscode from 'vscode'
import type { Vm } from './vm'

export class GuestTerminalBackend extends SimpleTerminalBackend {
  constructor(private readonly vm: Vm) { super() }

  override getDefaultSystemShell = async (): Promise<string> => 'bash'

  override createProcess = async (): Promise<ITerminalChildProcess> => {
    const vm = this.vm
    const data = new vscode.EventEmitter<string>()
    const exited = new vscode.EventEmitter<number>()
    let size = { cols: 80, rows: 24 }
    let pty: ReturnType<Vm['guestd']['openPty']> | null = null
    let queued: string[] = []

    class GuestProcess extends SimpleTerminalProcess {
      async start(): Promise<undefined> {
        let waiting = false
        const notice = setTimeout(() => { waiting = true; data.fire('\x1b[2mwaiting for the VM to boot…\x1b[0m') }, 300)
        void vm.booted.then(() => {
          clearTimeout(notice)
          if (waiting) data.fire('\r\x1b[K')
          // The first output can take a few seconds (emulated CPU, cold 9p cache).
          let started = false
          const slow = setTimeout(() => { if (!started) data.fire('\x1b[2mstarting shell…\x1b[0m\r') }, 800)
          const stream = new TextDecoder()
          pty = vm.guestd.openPty({ cols: size.cols, rows: size.rows, cwd: '/root' }, {
            onData: (b) => {
              if (!started) { started = true; clearTimeout(slow); data.fire('\r\x1b[K') }
              data.fire(stream.decode(b, { stream: true }))
            },
            onExit: (code) => exited.fire(code),
            onError: (m) => data.fire(`\r\n\x1b[31mcannot open a shell: ${m}\x1b[0m\r\n`)
          })
          for (const q of queued) pty.write(q)
          queued = []
        })
        return undefined
      }

      override onProcessExit = exited.event

      override input(text: string): void {
        if (pty) pty.write(text); else queued.push(text)
      }

      resize(cols: number, rows: number): void {
        size = { cols, rows }
        pty?.resize(cols, rows)
      }

      override shutdown(): void { pty?.close() }
      override clearBuffer(): void {}
      override sendSignal(signal: string): void {
        const n = ({ SIGINT: 2, SIGQUIT: 3, SIGKILL: 9, SIGTERM: 15 } as Record<string, number>)[signal]
        if (n) pty?.signal(n)
      }
    }
    return new GuestProcess(1, 1, '/root', data.event)
  }
}
