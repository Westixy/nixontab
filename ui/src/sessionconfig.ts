// The session's whole configuration as plain files in the VM:
// ~/.session-config/ (doc/functionnalities/module-protocol.md). Written by
// the page after the boot or a resume and after each change in the Bureau;
// never a secret value (secrets appear as {"secret": "<vault name>"}).
import { HOUSE_RULES, personality } from './personas'
import { PROTOCOL } from './protocol'
import type { Lang } from './i18n'
import type { Vm } from './vm'

export type Scope = 'orga' | 'user' | 'session'
export interface Directive { id: string; text: string }
export interface Profile { personality?: string; directives?: Directive[] }

interface CatalogSecret { name: string }
interface CatalogModule {
  id: string; name: unknown; summary: unknown; space?: string
  instances?: { idField: string }
  secrets?: CatalogSecret[]
}

export interface SessionConfigInput {
  lang: Lang
  ui: 'user' | 'code'
  user: { id: string; username: string | null; mode: string }
  machine: { cpus: number; memoryMiB: number; diskGiB?: number; persistence: string; image?: string }
  profile: Profile
  session: Directive[]
  catalog: CatalogModule[]
  modules: Record<string, any>
}

const SESSION_KEY = 'nixontab.session.directives'

/** This session's directives (the tab's session: gone when it closes). */
export function sessionDirectives(): Directive[] {
  try { return JSON.parse(sessionStorage.getItem(SESSION_KEY) ?? '[]') } catch { return [] }
}
export function setSessionDirectives(d: Directive[]) {
  try { sessionStorage.setItem(SESSION_KEY, JSON.stringify(d)) } catch {}
}

const text = (t: unknown, lang: Lang): string =>
  typeof t === 'string' ? t : (t as Record<string, string> | undefined)?.[lang] ?? (t as Record<string, string> | undefined)?.en ?? ''
const slug = (s: string) => s.toLowerCase().replace(/[^a-z0-9._-]+/g, '-').slice(0, 48) || 'directive'

/** The enabled modules, one file each (instances apart), secrets by name only. */
function moduleFiles(input: SessionConfigInput): { files: Record<string, string>; index: string[] } {
  const files: Record<string, string> = {}
  const index: string[] = []
  for (const m of input.catalog) {
    const cfg = input.modules[m.id]
    if (!cfg?.enabled) continue
    const name = text(m.name, input.lang)
    const instances: Record<string, any>[] = m.instances ? (cfg.instances ?? []) : [cfg.values ?? {}]
    for (const values of instances) {
      const inst = m.instances ? String(values[m.instances.idField] ?? '') : ''
      const secrets = Object.fromEntries((m.secrets ?? []).map((s) => [s.name, { secret: s.name.replace('{instance}', inst) }]))
      const file = `modules/${m.id}${inst ? `.${inst}` : ''}.json`
      files[file] = JSON.stringify({ module: m.id, instance: inst || undefined, params: values, secrets }, null, 2) + '\n'
      const sendTo = String(values.sendTo ?? '').split(/[,\s]+/).filter(Boolean)
      const how = m.id === 'mail' && inst ? ` Use: \`himalaya envelope list -a ${inst}\`, \`himalaya message read <id> -a ${inst}\`; sending: \`himalaya message send -a ${inst}\` (ask first)` +
        (sendTo.length ? `, and only to: ${sendTo.join(', ')}.` : (values.smtp ? '.' : '; this account has no SMTP: read and draft only.')) : ''
      // The assistant is the agent itself: no tool to list (its blurb would read as capabilities).
      if (m.id === 'assistant') continue
      index.push(`- **${name}${inst ? ` (${inst})` : ''}** — ${text(m.summary, input.lang)}${how}` +
        (Object.keys(secrets).length ? ` Secrets: ${Object.values(secrets).map((s) => `\`${s.secret}\``).join(', ')}.` : '') +
        ` Config: \`~/.session-config/${file}\`.`)
    }
  }
  return { files, index }
}

/** The assistant's instructions after the base preamble (agent/src/lib.rs). */
export function agentInstructions(input: SessionConfigInput): string {
  const lang = input.lang
  // The protocol first (base directive), then who the agent is, then the rules.
  const parts = [PROTOCOL, personality(input.profile.personality).text[lang], HOUSE_RULES[lang]]
  const user = input.profile.directives ?? []
  if (user.length) parts.push(`${lang === 'fr' ? 'Directives de l\'utilisateur' : 'The user\'s directives'}:\n${user.map((d) => `- ${d.text}`).join('\n')}`)
  if (input.session.length) parts.push(`${lang === 'fr' ? 'Directives de cette session (prioritaires)' : 'This session\'s directives (they win)'}:\n${input.session.map((d) => `- ${d.text}`).join('\n')}`)
  const { index } = moduleFiles(input)
  parts.push(`${lang === 'fr' ? 'Modules de cette machine' : 'This machine\'s modules'}:\n${index.length ? index.join('\n') : '- (none)'}\n` +
    (lang === 'fr' ? 'Toute la configuration est dans `~/.session-config/`.' : 'The whole configuration is in `~/.session-config/`.'))
  return parts.join('\n\n')
}

/** host:port → [host, port], with a default port. */
function hostPort(v: string | undefined, port: number): [string, number] | null {
  const s = (v ?? "").trim()
  if (!s) return null
  const i = s.lastIndexOf(":")
  return i > 0 ? [s.slice(0, i), Number(s.slice(i + 1)) || port] : [s, port]
}

const toml = (s: string) => JSON.stringify(s) // TOML basic strings are JSON strings

/**
 * Files the session's modules put in the home (not in ~/.session-config/):
 * himalaya's configuration for the mail accounts. Passwords are read by
 * himalaya through nixontab-secret (auth.cmd), never written here.
 */
export function homeFiles(input: SessionConfigInput): Record<string, string> {
  const files: Record<string, string> = {}
  const mail = input.modules.mail
  const accounts: Record<string, any>[] = mail?.enabled ? (mail.instances ?? []).filter((a: any) => a.id && a.address) : []
  if (accounts.length) {
    const enc = (port: number, sec: string) => sec === "none" ? "none" : port === 993 || port === 465 ? "tls" : "start-tls"
    const blocks = accounts.map((a, i) => {
      const imap = hostPort(a.imap, 993), smtp = hostPort(a.smtp, 587)
      const login = a.login || a.address
      const auth = `nixontab-secret get mail/${a.id}`
      const lines = [`[accounts.${a.id}]`, `default = ${i === 0}`, `email = ${toml(a.address)}`, `display-name = ${toml(input.user.username ?? a.address)}`,
        `folder.aliases.inbox = "INBOX"`]
      if (imap) lines.push(`backend.type = "imap"`, `backend.host = ${toml(imap[0])}`, `backend.port = ${imap[1]}`,
        `backend.encryption.type = "${enc(imap[1], a.security)}"`, `backend.login = ${toml(login)}`,
        `backend.auth.type = "password"`, `backend.auth.cmd = ${toml(auth)}`)
      if (smtp) lines.push(`message.send.backend.type = "smtp"`, `message.send.backend.host = ${toml(smtp[0])}`, `message.send.backend.port = ${smtp[1]}`,
        `message.send.backend.encryption.type = "${enc(smtp[1], a.security)}"`, `message.send.backend.login = ${toml(login)}`,
        `message.send.backend.auth.type = "password"`, `message.send.backend.auth.cmd = ${toml(auth)}`, `message.send.save-copy = false`)
      return lines.join("\n")
    })
    files[".config/himalaya/config.toml"] = `# Written by nixontab from the mail module (~/.session-config/modules/mail.*.json).\n# Passwords: himalaya runs \`nixontab-secret get mail/<account>\`.\n\n${blocks.join("\n\n")}\n`
  }
  return files
}

export function buildSessionConfig(input: SessionConfigInput): Record<string, string> {
  const p = personality(input.profile.personality)
  const { files: modules, index } = moduleFiles(input)
  const files: Record<string, string> = {
    'README.md': `# ~/.session-config

This session's configuration, written by nixontab (the page) after the boot
and after each change in the Bureau: modules, directives by scope, the
assistant's personality, the agents' index. No secret values: secrets appear
as \`{"secret": "<name>"}\`, read by the programs allowed to through
\`nixontab-secret get <name>\`.

Generated: edits here are overwritten (syncing them back is planned).
Spec: doc/functionnalities/module-protocol.md.
`,
    'session.json': JSON.stringify({
      user: input.user, language: input.lang, interface: input.ui, machine: input.machine,
      personality: p.id, generatedAt: new Date().toISOString()
    }, null, 2) + '\n',
    'personality.md': `# ${p.name[input.lang]}\n\n${p.text[input.lang]}\n`,
    'directives/base/protocol.md': PROTOCOL,
    'directives/orga/README.md': 'Organisation directives (none yet: there are no organisations).\n',
    'directives/house-rules.md': `${HOUSE_RULES[input.lang]}\n`,
    'index.md': `# What the agents can use here\n\n${index.length ? index.join('\n') : '- (no module enabled)'}\n`,
    'agent.md': `# The assistant's instructions (after the base preamble)\n\n${agentInstructions(input)}\n`,
    ...modules
  }
  for (const d of input.profile.directives ?? []) files[`directives/user/${slug(d.id)}.md`] = `${d.text}\n`
  for (const d of input.session) files[`directives/session/${slug(d.id)}.md`] = `${d.text}\n`
  return files
}

/** Write the tree into the VM, as the user, in one go (a fresh tree swapped in), and the modules' files in the home. */
export async function writeSessionConfig(vm: Vm, files: Record<string, string>, home: Record<string, string> = {}): Promise<void> {
  const b64 = (s: string) => btoa(String.fromCharCode(...new TextEncoder().encode(s)))
  const q = (s: string) => `'${s.replace(/'/g, `'\\''`)}'`
  const lines = ['set -e', 'cd "$HOME"', 'rm -rf .session-config.new', 'mkdir -p .session-config.new']
  for (const [path, content] of Object.entries(files)) {
    if (path.includes('..') || path.startsWith('/')) continue
    const p = `.session-config.new/${path}`
    lines.push(`mkdir -p ${q(p.slice(0, p.lastIndexOf('/')))}`, `printf %s ${q(b64(content))} | base64 -d > ${q(p)}`)
  }
  lines.push('rm -rf .session-config.old', '[ -e .session-config ] && mv .session-config .session-config.old || true',
    'mv .session-config.new .session-config', 'rm -rf .session-config.old')
  for (const [path, content] of Object.entries(home)) {
    if (path.includes('..') || path.startsWith('/')) continue
    lines.push(`mkdir -p ${q(path.slice(0, path.lastIndexOf('/')))}`, `printf %s ${q(b64(content))} | base64 -d > ${q(path)}.tmp`, `mv ${q(path)}.tmp ${q(path)}`)
  }
  const r = await vm.exec(lines.join('\n'), { timeoutMs: 30_000 })
  if (r.exitCode !== 0) throw new Error(`~/.session-config: ${r.output.slice(-300)}`)
}
