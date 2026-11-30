// `nixontab://` file system: the guest's files, through exec() as the user (the
// guest's root is an overlay on a block device: the host cannot read it
// directly). Paths go to the guest as arguments, never into the script.
import {
  FileSystemProviderCapabilities,
  FileSystemProviderError,
  FileSystemProviderErrorCode,
  FileType,
  type IFileSystemProviderWithFileReadWriteCapability
} from '@codingame/monaco-vscode-files-service-override'
import * as vscode from 'vscode'
import { AS_USER, type Kernel } from './vm'

const err = (msg: string, code: FileSystemProviderErrorCode) => FileSystemProviderError.create(msg, code)

// Exit codes the scripts below use, mapped to provider errors.
const ENOENT = 2, EISDIR = 21, EEXIST = 17, ENOTDIR = 20
const codes: Record<number, FileSystemProviderErrorCode> = {
  [ENOENT]: FileSystemProviderErrorCode.FileNotFound,
  [EISDIR]: FileSystemProviderErrorCode.FileIsADirectory,
  [EEXIST]: FileSystemProviderErrorCode.FileExists,
  [ENOTDIR]: FileSystemProviderErrorCode.FileNotADirectory
}

// find -printf %y: f file, d directory, l symlink (with %Y the target's type).
function typeOf(y: string, target: string): FileType {
  const base = (c: string) => c === 'd' ? FileType.Directory : c === 'f' ? FileType.File : FileType.Unknown
  if (y === 'l') return (target === 'N' || target === 'L' ? FileType.Unknown : base(target)) | FileType.SymbolicLink
  return base(y)
}

export class GuestFileSystem implements IFileSystemProviderWithFileReadWriteCapability {
  readonly capabilities = FileSystemProviderCapabilities.FileReadWrite | FileSystemProviderCapabilities.PathCaseSensitive
  private readonly changes = new vscode.EventEmitter<readonly never[]>()
  readonly onDidChangeCapabilities = new vscode.EventEmitter<void>().event
  readonly onDidChangeFile = this.changes.event as never

  constructor(private readonly kernel: Kernel, private readonly booted: Promise<void>) {}

  /** Run `script` with the paths as $1, $2…; returns stdout, or throws the mapped error. */
  private async sh(script: string, paths: string[], opts: { input?: Uint8Array; buffer?: boolean } = {}): Promise<any> {
    await this.booted
    const r = await this.kernel.exec('/bin/sh', ['-c', script, 'sh', ...paths],
      { ...AS_USER, input: opts.input, ...(opts.buffer ? { encoding: 'buffer' } : {}) } as any)
    if (r.exitCode === 0) return r.stdout
    const msg = (typeof r.stderr === 'string' ? r.stderr : new TextDecoder().decode(r.stderr)).trim() || `${paths[0]}: error ${r.exitCode}`
    throw err(msg, codes[r.exitCode ?? -1] ?? FileSystemProviderErrorCode.Unknown)
  }

  watch() { return { dispose() {} } }

  async stat(uri: vscode.Uri) {
    const out: string = await this.sh(
      `[ -e "$1" ] || [ -L "$1" ] || exit ${ENOENT}; find "$1" -maxdepth 0 -printf '%y %Y %s %T@ %C@\\n'`, [uri.path])
    const [y, t, size, mtime, ctime] = out.trim().split(' ')
    const type = typeOf(y, t)
    return { type, size: Number(size), mtime: Math.round(Number(mtime) * 1000), ctime: Math.round(Number(ctime) * 1000) }
  }

  async readdir(uri: vscode.Uri): Promise<[string, FileType][]> {
    const out: string = await this.sh(
      `[ -d "$1" ] || exit ${ENOTDIR}; find "$1"/ -mindepth 1 -maxdepth 1 -printf '%y%Y%f\\0'`, [uri.path])
    return out.split('\0').filter(Boolean).map((e) => [e.slice(2), typeOf(e[0], e[1])] as [string, FileType])
  }

  async readFile(uri: vscode.Uri): Promise<Uint8Array> {
    return this.sh(`[ -e "$1" ] || exit ${ENOENT}; [ -d "$1" ] && exit ${EISDIR}; cat -- "$1"`, [uri.path], { buffer: true })
  }

  async writeFile(uri: vscode.Uri, content: Uint8Array, opts: { create: boolean; overwrite: boolean }) {
    const checks = [
      opts.create ? '' : `[ -e "$1" ] || exit ${ENOENT};`,
      opts.overwrite ? '' : `[ -e "$1" ] && exit ${EEXIST};`
    ].join(' ')
    await this.sh(`${checks} [ -d "$1" ] && exit ${EISDIR}; cat > "$1"`, [uri.path], { input: content })
  }

  async mkdir(uri: vscode.Uri) {
    await this.sh(`[ -e "$1" ] && exit ${EEXIST}; mkdir -- "$1"`, [uri.path])
  }

  async delete(uri: vscode.Uri, opts: { recursive: boolean }) {
    await this.sh(`[ -e "$1" ] || [ -L "$1" ] || exit ${ENOENT}; rm -f${opts.recursive ? 'r' : ''} -- "$1" || rmdir -- "$1"`, [uri.path])
  }

  async rename(from: vscode.Uri, to: vscode.Uri, opts: { overwrite: boolean }) {
    await this.sh(`${opts.overwrite ? '' : `[ -e "$2" ] && exit ${EEXIST};`} mv -f -- "$1" "$2"`, [from.path, to.path])
  }
}
