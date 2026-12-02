// The user's own secrets in the machine (the "My secrets" module,
// ui/public/modules/mowgli/secrets/): each one a file (a path, octal
// permissions, owned by user) or an environment variable, its value from the
// vault (`custom/<id>`), put in place at each session start (boot, resume)
// and after each save in the Bureau. Unlike the modules' secrets (read by
// declared programs through nixontab-secret, guest-secrets.md), these are
// meant to be in the machine: the user asked for them there.
//
// - A file: written as root through stdin (never on a command line), into a
//   temporary file then renamed; its parent directory made if missing.
// - The variables: /run/nixontab/user-env (tmpfs, 0600, user's), `export
//   NAME='value'` lines, sourced by every login shell (nix/mowgli.nix,
//   environment.extraInit).
// - Removed entries: the files written before (listed in
//   /run/nixontab/custom-files, root's) and no longer configured are deleted.
import type { Vm } from './vm'
import type { Vault } from './vault'

export interface CustomSecret { id: string; as: 'file' | 'env'; target?: string; mode?: string; variable?: string }

/** As root, with the system's PATH (vm.ts's AS_ROOT; not imported: tests load this file alone). */
const AS_ROOT = { user: 'root', env: { PATH: '/run/wrappers/bin:/run/current-system/sw/bin' } }

const LIST = '/run/nixontab/custom-files'
const ENV = '/run/nixontab/user-env'
const FORBIDDEN = ['/nix', '/proc', '/sys', '/dev']

/** The same rule as the server's (server/src/catalog.rs, is_file_path). */
export function isFilePath(v: string): boolean {
  return v.startsWith('/') && !v.endsWith('/') && v.length <= 512
    && !v.split('/').some((p) => p === '..' || p === '.')
    && !FORBIDDEN.some((p) => v === p || v.startsWith(`${p}/`))
    && !/[\x00-\x1f\x7f]/.test(v)
}

/** The configured entries, checked (anything malformed is skipped, not written). */
export function customSecrets(config: unknown): CustomSecret[] {
  const m = (config as any)?.secrets
  if (!m?.enabled || !Array.isArray(m.instances)) return []
  return (m.instances as any[]).flatMap((i): CustomSecret[] => {
    const id = String(i?.id ?? '')
    if (!/^[a-z0-9-]{1,32}$/.test(id)) return []
    if ((i.as ?? 'file') === 'env') {
      const variable = String(i.variable ?? '')
      return /^[A-Za-z_][A-Za-z0-9_]{0,63}$/.test(variable) ? [{ id, as: 'env', variable }] : []
    }
    const target = String(i.target ?? '')
    const mode = String(i.mode || '600')
    return isFilePath(target) && /^0?[0-7]{3}$/.test(mode) ? [{ id, as: 'file', target, mode }] : []
  })
}

/** A shell single-quoted word. */
const sq = (s: string) => `'${s.replace(/'/g, `'\\''`)}'`

/** The variables' file: `export NAME='value'` lines (values may hold anything, newlines included). */
export function envFile(vars: { variable: string; value: string }[]): string {
  return vars.map((v) => `export ${v.variable}=${sq(v.value)}\n`).join('')
}

async function asRoot(vm: Vm, script: string, args: string[], input?: Uint8Array): Promise<void> {
  const r = await vm.kernel.exec('/bin/sh', ['-c', script, 'sh', ...args], { ...AS_ROOT, input, timeout: 20_000 })
  if (r.exitCode !== 0) throw new Error(String(r.stderr || r.stdout).trim().slice(-300) || `exit ${r.exitCode}`)
}

// $1 the path, $2 the mode; the content on stdin.
const WRITE_FILE = `set -eu
d=$(dirname "$1")
[ -d "$d" ] || install -d -o user -g users -m 0700 "$d"
umask 077
t="$1.nixontab.$$"
cat > "$t"
chown user:users "$t"
chmod "$2" "$t"
mv -f "$t" "$1"`

// $1 the env file; the content on stdin.
const WRITE_ENV = `set -eu
install -d -m 0755 /run/nixontab
umask 077
cat > "$1.new"
chown user:users "$1.new"
chmod 600 "$1.new"
mv -f "$1.new" "$1"`

// $1 the list of files written before, the files written now on stdin: delete the others, keep the list.
const CLEAN = `set -eu
install -d -m 0755 /run/nixontab
now=$(cat)
if [ -f "$1" ]; then
  while IFS= read -r f; do
    [ -n "$f" ] || continue
    printf '%s\\n' "$now" | grep -qxF -- "$f" || rm -f -- "$f"
  done < "$1"
fi
printf '%s\\n' "$now" > "$1"
chmod 600 "$1"`

/**
 * Put the user's secrets in place. Returns what was done (for the console);
 * a locked vault (key held by the user, not unlocked) writes nothing.
 */
export async function applyCustomSecrets(vm: Vm, vault: Vault, config: unknown): Promise<{ files: number; vars: number; skipped: string[] }> {
  const entries = customSecrets(config)
  const skipped: string[] = []
  if (!vault.unlocked) return { files: 0, vars: 0, skipped: entries.map((e) => e.id) }
  const names = new Set((await vault.list().catch(() => [])).map((s) => s.name))
  const value = async (e: CustomSecret) =>
    names.has(`custom/${e.id}`) ? vault.reveal(`custom/${e.id}`, `session start: ${e.as === 'env' ? `$${e.variable}` : e.target}`) : null
  const written: string[] = []
  const vars: { variable: string; value: string }[] = []
  for (const e of entries) {
    const v = await value(e).catch(() => null)
    if (!v) { skipped.push(e.id); continue }
    if (e.as === 'env') vars.push({ variable: e.variable!, value: new TextDecoder().decode(v) })
    else {
      try { await asRoot(vm, WRITE_FILE, [e.target!, e.mode!.padStart(3, '0')], v); written.push(e.target!) }
      catch (err) { console.warn(`my secrets: ${e.target}:`, err); skipped.push(e.id) }
    }
  }
  await asRoot(vm, WRITE_ENV, [ENV], new TextEncoder().encode(envFile(vars)))
  await asRoot(vm, CLEAN, [LIST], new TextEncoder().encode(written.join('\n')))
  return { files: written.length, vars: vars.length, skipped }
}
