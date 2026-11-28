import { createElement, type ReactElement } from 'react'
import type { Node } from './html.js'
import type { AssetRegistry, ViewOptions } from './registry.js'

const PROPS: Record<string, string> = {
  class: 'className',
  srcset: 'srcSet',
  srclang: 'srcLang',
  hreflang: 'hrefLang',
  playsinline: 'playsInline',
}

export function toReact(node: Node, key?: string | number): ReactElement | string {
  if (typeof node === 'string') return node
  const props: Record<string, unknown> = { key }
  for (const [name, value] of Object.entries(node.attrs ?? {})) {
    if (value === undefined || value === false) continue
    props[PROPS[name] ?? name] = value
  }
  return createElement(node.tag, props, ...(node.children ?? []).map((c, i) => toReact(c, i)))
}

export interface AssetProps extends ViewOptions {
  registry: AssetRegistry
  id: string
}

export function Asset({ registry, id, ...view }: AssetProps): ReactElement | string {
  return toReact(registry.render(id, view))
}
