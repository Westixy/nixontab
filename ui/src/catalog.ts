// The built-in module catalogue, from one manifest per module:
// ui/public/modules/index.json (the ids, in the Bureau's order) and
// ui/public/modules/<id>/module.json (schema: ui/public/modules/module.schema.json).
// The loader gives exactly what catalog.json gave before (step 1 of
// doc/functionnalities/module-marketplace.md): `{ version, modules }`, each
// module without the manifest's own keys (`$schema`, `manifest`).
// tests/catalog.mjs checks it against the frozen catalogue (tests/fixtures/catalog-v1.json).

/** The manifest format this loader reads. */
export const MANIFEST_FORMAT = 1

/** A catalogue module as the Bureau (shell/src/desk.rs, ModuleDef) and sessionconfig.ts read it. */
export interface CatalogModule { id: string; name: unknown; summary: unknown; [key: string]: unknown }
export interface Catalog { version: number; modules: CatalogModule[] }

/** Reads a JSON file of the catalogue, by its path relative to the catalogue's root. */
export type FetchJson = (path: string) => Promise<unknown>

/** The catalogue from its manifests; throws on a missing or malformed one (as a broken catalog.json did). */
export async function loadCatalogFrom(fetchJson: FetchJson): Promise<Catalog> {
  const index = await fetchJson('index.json') as { version?: unknown; modules?: unknown }
  if (typeof index?.version !== 'number' || !Array.isArray(index.modules)) throw new Error('modules/index.json: malformed')
  const modules = await Promise.all(index.modules.map(async (id: unknown): Promise<CatalogModule> => {
    if (typeof id !== 'string' || !/^[a-z][a-z0-9-]{0,31}$/.test(id)) throw new Error(`modules/index.json: bad id ${JSON.stringify(id)}`)
    const m = await fetchJson(`${id}/module.json`) as Record<string, unknown> | null
    if (!m || m.manifest !== MANIFEST_FORMAT) throw new Error(`modules/${id}/module.json: not a format ${MANIFEST_FORMAT} manifest`)
    if (m.id !== id) throw new Error(`modules/${id}/module.json: id ${JSON.stringify(m.id)}`)
    const { $schema: _schema, manifest: _format, ...module } = m
    return module as CatalogModule
  }))
  return { version: index.version, modules }
}

/** The catalogue served with the page (ui/public/modules/). */
export function loadCatalog(base = 'modules/'): Promise<Catalog> {
  return loadCatalogFrom(async (path) => {
    const r = await fetch(base + path)
    if (!r.ok) throw new Error(`${base}${path}: HTTP ${r.status}`)
    return r.json()
  })
}
