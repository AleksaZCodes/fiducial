export type Attrs = Record<string, string | number | boolean | undefined>

export interface Element {
  tag: string
  attrs?: Attrs
  children?: Node[]
}

export type Node = string | Element

const VOID = new Set(['img', 'source', 'track', 'br', 'hr', 'input', 'meta', 'link'])

const escapeText = (s: string): string => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
const escapeAttr = (s: string): string => escapeText(s).replace(/"/g, '&quot;')

export function el(tag: string, attrs: Attrs = {}, ...children: Array<Node | undefined | false>): Element {
  return { tag, attrs, children: children.filter((c): c is Node => c !== undefined && c !== false) }
}

export function toHtml(node: Node): string {
  if (typeof node === 'string') return escapeText(node)
  const attrs = Object.entries(node.attrs ?? {})
    .filter(([, v]) => v !== undefined && v !== false)
    .map(([k, v]) => (v === true ? ` ${k}` : ` ${k}="${escapeAttr(String(v))}"`))
    .join('')
  if (VOID.has(node.tag)) return `<${node.tag}${attrs}>`
  return `<${node.tag}${attrs}>${(node.children ?? []).map(toHtml).join('')}</${node.tag}>`
}
