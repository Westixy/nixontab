// The module catalogue, from one manifest per module (format 2):
// ui/public/modules/index.json (the ids, in the Bureau's order) and
// ui/public/modules/<publisher>/<name>/module.json (schema: module.schema.json).
// Until the Bureau reads format 2 (M2 in doc/functionnalities/module-marketplace.md),
// the loader adapts each manifest to today's shape (format 1: `fields`,
// `secrets`, keyed by its legacyId), exactly what catalog.json gave:
// tests/catalog.mjs checks it against tests/fixtures/catalog-v1.json.

/** The manifest format this loader reads. */
export const MANIFEST_FORMAT = 2

type Text = string | { en: string; fr?: string }
export interface ValueParam {
  name: string; kind: 'value'; type: string; label: Text
  placeholder?: Text; default?: string; required?: boolean; pattern?: string
  options?: { value: string; label: Text }[]; when?: Record<string, string>
}
export interface SecretParam {
  name: string; kind: 'secret'; secret: string; label: Text; help?: Text
  required?: boolean; consumers: string[]; when?: Record<string, string>
}
export interface Manifest {
  manifest: 2; id: string; legacyId: string; version: string
  kind: 'provider' | 'agent' | 'project'; type?: string
  name: Text; summary: Text; icon: string; keywords: { en: string[]; fr?: string[] }
  space?: string; instances?: { label: Text; add: Text; idParam: string }
  params: (ValueParam | SecretParam)[]
  runs: 'vm' | 'server' | 'page'; network?: string[]; persist?: string[]
}

/** A catalogue module as the Bureau (shell/src/desk.rs, ModuleDef) and sessionconfig.ts read it (format 1). */
export interface CatalogModule { id: string; name: unknown; summary: unknown; [key: string]: unknown }
export interface Catalog { version: number; modules: CatalogModule[]; manifests: Manifest[] }

/** Reads a JSON file of the catalogue, by its path relative to the catalogue's root. */
export type FetchJson = (path: string) => Promise<unknown>

const ID = /^[a-z][a-z0-9-]{0,31}\/[a-z][a-z0-9-]{0,31}$/
/** Value types the Bureau draws as they are; the others (slug, hostport…) as text. */
const FORM_TYPES = new Set(['text', 'email', 'url', 'select'])

/** Format 2 → the Bureau's format 1 (legacy id, fields, secrets with {instance}). */
export function toCatalogModule(m: Manifest): CatalogModule {
  const idParam = m.instances?.idParam
  const fields = m.params.filter((p): p is ValueParam => p.kind === 'value').map((p) => {
    const f: Record<string, unknown> = { key: p.name, label: p.label, type: FORM_TYPES.has(p.type) ? p.type : 'text' }
    for (const k of ['placeholder', 'default', 'required', 'pattern', 'options'] as const) if (p[k] !== undefined) f[k] = p[k]
    return f
  })
  const secrets = m.params.filter((p): p is SecretParam => p.kind === 'secret').map((p) => {
    const s: Record<string, unknown> = { name: idParam ? p.secret.split(`{${idParam}}`).join('{instance}') : p.secret, label: p.label }
    if (p.help !== undefined) s.help = p.help
    return s
  })
  const out: CatalogModule = { id: m.legacyId, name: m.name, icon: m.icon, summary: m.summary, status: 'available' }
  if (m.space) out.space = m.space
  if (m.instances) out.instances = { label: m.instances.label, add: m.instances.add, idField: m.instances.idParam }
  if (fields.length) out.fields = fields
  if (secrets.length) out.secrets = secrets
  return out
}

/** One manifest, checked as the loader needs it (the schema is the full check: tests/catalog.mjs, the server). */
function checked(id: unknown, m: Record<string, unknown> | null): Manifest {
  if (typeof id !== 'string' || !ID.test(id)) throw new Error(`modules/index.json: bad id ${JSON.stringify(id)}`)
  if (!m || m.manifest !== MANIFEST_FORMAT) throw new Error(`modules/${id}/module.json: not a format ${MANIFEST_FORMAT} manifest`)
  if (m.id !== id) throw new Error(`modules/${id}/module.json: id ${JSON.stringify(m.id)}`)
  if (!Array.isArray(m.params)) throw new Error(`modules/${id}/module.json: no params`)
  const { $schema: _schema, ...manifest } = m
  return manifest as unknown as Manifest
}

/** The catalogue from its manifests; throws on a missing or malformed one (as a broken catalog.json did). */
export async function loadCatalogFrom(fetchJson: FetchJson): Promise<Catalog> {
  const index = await fetchJson('index.json') as { version?: unknown; modules?: unknown }
  if (typeof index?.version !== 'number' || !Array.isArray(index.modules)) throw new Error('modules/index.json: malformed')
  const manifests = await Promise.all(index.modules.map(async (id: unknown) =>
    checked(id, typeof id === 'string' && ID.test(id) ? await fetchJson(`${id}/module.json`) as Record<string, unknown> | null : null)))
  return { version: index.version, modules: manifests.map(toCatalogModule), manifests }
}

/** The catalogue as nixontabd serves it (`GET /api/catalog`: `{ version, manifests }`, one request). */
export function catalogFromApi(body: unknown): Catalog {
  const b = body as { version?: unknown; manifests?: unknown }
  if (typeof b?.version !== 'number' || !Array.isArray(b.manifests)) throw new Error('api/catalog: malformed')
  const manifests = b.manifests.map((m: Record<string, unknown>) => checked(m?.id, m))
  return { version: b.version, modules: manifests.map(toCatalogModule), manifests }
}

/** The catalogue: from nixontabd (the source of truth), else the files served with the page (a static server). */
export async function loadCatalog(base = 'modules/'): Promise<Catalog> {
  const api = await fetch('api/catalog').catch(() => null)
  if (api?.ok) return catalogFromApi(await api.json())
  return loadCatalogFrom(async (path) => {
    const r = await fetch(base + path)
    if (!r.ok) throw new Error(`${base}${path}: HTTP ${r.status}`)
    return r.json()
  })
}
