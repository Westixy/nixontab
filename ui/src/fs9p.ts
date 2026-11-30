// `nixontab://` file system: the VM's root filesystem as v86 serves it over
// 9p, read and written host-side (no round trip through the guest). The tree
// is known as soon as v86 has loaded fs.json, before the guest even boots.
//
// Caveat (9p cache=loose in the guest): files the guest already cached do not
// see host-side rewrites until evicted. New files are fine.
import {
  FileSystemProviderCapabilities,
  FileSystemProviderError,
  FileSystemProviderErrorCode,
  FileType,
  type IFileSystemProviderWithFileReadWriteCapability
} from '@codingame/monaco-vscode-files-service-override'
import * as vscode from 'vscode'
import type { V86 } from './vm'

const S_IFMT = 0xf000, S_IFDIR = 0x4000, S_IFLNK = 0xa000
const MAX_HOPS = 40

interface Inode { mode: number; size: number; mtime: number; ctime?: number; symlink?: string }
interface Fs9p {
  SearchPath(path: string): { id: number; parentid: number; name: string }
  GetInode(id: number): Inode
  read_dir(path: string): string[] | undefined
  CreateDirectory(name: string, parentid: number): number
  DeleteNode(path: string): number
  Rename(olddirid: number, oldname: string, newdirid: number, newname: string): Promise<number> | number
}

const err = (msg: string, code: FileSystemProviderErrorCode) => FileSystemProviderError.create(msg, code)
const notFound = (p: string) => err(`${p} not found`, FileSystemProviderErrorCode.FileNotFound)

function normalize(path: string): string {
  const out: string[] = []
  for (const part of path.split('/')) {
    if (part === '' || part === '.') continue
    if (part === '..') out.pop(); else out.push(part)
  }
  return '/' + out.join('/')
}

export class Nix9pFileSystem implements IFileSystemProviderWithFileReadWriteCapability {
  readonly capabilities = FileSystemProviderCapabilities.FileReadWrite | FileSystemProviderCapabilities.PathCaseSensitive
  private readonly changes = new vscode.EventEmitter<readonly never[]>()
  readonly onDidChangeCapabilities = new vscode.EventEmitter<void>().event
  readonly onDidChangeFile = this.changes.event as never

  constructor(private readonly emulator: V86) {}

  private get fs(): Fs9p { return (this.emulator as unknown as { fs9p: Fs9p }).fs9p }

  /** Follow symlinks in every path component (the 9p server does not). */
  private resolve(path: string, followLast = true): { path: string; inode: Inode; id: number } {
    let p = normalize(path)
    for (let hop = 0; hop < MAX_HOPS; hop++) {
      const parts = p.split('/').filter(Boolean)
      let cur = ''
      let restarted = false
      for (let i = 0; i < parts.length; i++) {
        cur += '/' + parts[i]
        const r = this.fs.SearchPath(cur)
        if (r.id === -1) throw notFound(path)
        const inode = this.fs.GetInode(r.id)
        const isLast = i === parts.length - 1
        if ((inode.mode & S_IFMT) === S_IFLNK && inode.symlink != null && (!isLast || followLast)) {
          const target = inode.symlink.startsWith('/')
            ? inode.symlink
            : cur.slice(0, cur.lastIndexOf('/')) + '/' + inode.symlink
          p = normalize(target + '/' + parts.slice(i + 1).join('/'))
          restarted = true
          break
        }
        if (isLast) return { path: cur, inode, id: r.id }
      }
      if (!restarted) {
        const r = this.fs.SearchPath('/')
        return { path: '/', inode: this.fs.GetInode(r.id), id: r.id }
      }
    }
    throw err(`too many symlinks: ${path}`, FileSystemProviderErrorCode.Unknown)
  }

  private typeOf(inode: Inode): FileType {
    return (inode.mode & S_IFMT) === S_IFDIR ? FileType.Directory : FileType.File
  }

  watch() { return { dispose() {} } }

  async stat(uri: vscode.Uri) {
    const link = this.resolve(uri.path, false)
    const isLink = (link.inode.mode & S_IFMT) === S_IFLNK
    const { inode } = isLink ? this.resolve(uri.path) : link
    const ms = (s?: number) => (s ?? 0) * 1000
    return {
      type: this.typeOf(inode) | (isLink ? FileType.SymbolicLink : 0),
      size: inode.size,
      mtime: ms(inode.mtime),
      ctime: ms(inode.ctime ?? inode.mtime)
    }
  }

  async readdir(uri: vscode.Uri): Promise<[string, FileType][]> {
    const dir = this.resolve(uri.path)
    const names = this.fs.read_dir(dir.path)
    if (names == null) throw notFound(uri.path)
    return names.map((name) => {
      const child = `${dir.path === '/' ? '' : dir.path}/${name}`
      try {
        const l = this.resolve(child, false)
        const isLink = (l.inode.mode & S_IFMT) === S_IFLNK
        let t = this.typeOf(l.inode)
        if (isLink) {
          try { t = this.typeOf(this.resolve(child).inode) | FileType.SymbolicLink } catch { t = FileType.SymbolicLink }
        }
        return [name as string, t] as [string, FileType]
      } catch {
        return [name as string, FileType.Unknown] as [string, FileType]
      }
    })
  }

  async readFile(uri: vscode.Uri): Promise<Uint8Array> {
    const { path, inode } = this.resolve(uri.path)
    if (this.typeOf(inode) === FileType.Directory) throw err(`${uri.path} is a directory`, FileSystemProviderErrorCode.FileIsADirectory)
    const data = await this.emulator.read_file(path)
    if (data == null) throw notFound(uri.path)
    return data
  }

  async writeFile(uri: vscode.Uri, content: Uint8Array, opts: { create: boolean; overwrite: boolean }) {
    let exists = true
    try { this.resolve(uri.path) } catch { exists = false }
    if (!exists && !opts.create) throw notFound(uri.path)
    if (exists && !opts.overwrite) throw err(`${uri.path} exists`, FileSystemProviderErrorCode.FileExists)
    await this.emulator.create_file(normalize(uri.path), content)
  }

  async mkdir(uri: vscode.Uri) {
    const path = normalize(uri.path)
    const parent = this.resolve(path.slice(0, path.lastIndexOf('/')) || '/')
    this.fs.CreateDirectory(path.slice(path.lastIndexOf('/') + 1), parent.id)
  }

  async delete(uri: vscode.Uri) {
    const { path } = this.resolve(uri.path, false)
    const rc = this.fs.DeleteNode(path)
    if (rc < 0) throw err(`cannot delete ${uri.path}`, FileSystemProviderErrorCode.NoPermissions)
  }

  async rename(from: vscode.Uri, to: vscode.Uri) {
    const src = normalize(from.path), dst = normalize(to.path)
    const srcDir = this.resolve(src.slice(0, src.lastIndexOf('/')) || '/')
    const dstDir = this.resolve(dst.slice(0, dst.lastIndexOf('/')) || '/')
    await this.fs.Rename(srcDir.id, src.slice(src.lastIndexOf('/') + 1), dstDir.id, dst.slice(dst.lastIndexOf('/') + 1))
  }
}
