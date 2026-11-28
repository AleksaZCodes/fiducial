import { toHtml, type Node } from './html.js'
import { AssetError, type Asset, type AssetManifest } from './model.js'
import { renderAsset, type RenderOptions } from './render.js'
import { assertValid } from './validate.js'

export interface RegistryOptions {
  baseUrl?: string
}

export type ViewOptions = Omit<RenderOptions, 'url'>

export interface AssetRegistry {
  baseUrl: string
  get(id: string): Asset
  has(id: string): boolean
  list(): Asset[]
  url(asset: Asset, file: string): string
  render(id: string, opts?: ViewOptions): Node
  html(id: string, opts?: ViewOptions): string
  manifest(): AssetManifest
}

export const REFERENCE = /\{\{\s*asset:([a-z0-9][a-z0-9-]*)\s*\}\}/g

export function findReferences(text: string): string[] {
  return [...text.matchAll(REFERENCE)].map((m) => m[1])
}

export function createRegistry(assets: unknown[], options: RegistryOptions = {}): AssetRegistry {
  const baseUrl = (options.baseUrl ?? '/assets').replace(/\/+$/, '')
  const byId = new Map<string, Asset>()
  for (const raw of assets) {
    const asset = assertValid(raw)
    if (byId.has(asset.id)) throw new AssetError('duplicate', `asset ${asset.id} is declared twice`)
    byId.set(asset.id, asset)
  }

  const url = (asset: Asset, file: string): string => `${baseUrl}/${asset.id}/${file}`

  const get = (id: string): Asset => {
    const asset = byId.get(id)
    if (!asset) throw new AssetError('unknown', `no asset with id ${id}`)
    if (asset.status !== 'published') {
      throw new AssetError('unpublished', `asset ${id} is ${asset.status}, not published`)
    }
    return asset
  }

  const render = (id: string, opts: ViewOptions = {}): Node => renderAsset(get(id), { ...opts, url })

  return {
    baseUrl,
    get,
    has: (id) => byId.get(id)?.status === 'published',
    list: () =>
      [...byId.values()]
        .filter((a) => a.status === 'published' && a.visibility === 'public')
        .sort((a, b) => a.id.localeCompare(b.id)),
    url,
    render,
    html: (id, opts) => toHtml(render(id, opts)),
    manifest: () => ({
      version: 1,
      baseUrl,
      assets: [...byId.values()]
        .filter((a) => a.status === 'published')
        .sort((a, b) => a.id.localeCompare(b.id)),
    }),
  }
}

export function renderContent(text: string, registry: AssetRegistry, opts: ViewOptions = {}): string {
  return text.replace(REFERENCE, (_match, id: string) => registry.html(id, opts))
}

export function checkReferences(text: string, registry: AssetRegistry): string[] {
  return findReferences(text).filter((id) => !registry.has(id))
}
