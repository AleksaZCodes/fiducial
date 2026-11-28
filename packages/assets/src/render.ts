import { el, type Element, type Node } from './html.js'
import type {
  Asset,
  DocumentAsset,
  ImageAsset,
  ImageFormat,
  ImageVariant,
  PreviewAsset,
  VideoAsset,
} from './model.js'

export interface RenderOptions {
  url: (asset: Asset, file: string) => string
  sizes?: string
  loading?: 'lazy' | 'eager'
  caption?: string
  className?: string
}

const MIME: Record<ImageFormat, string> = {
  avif: 'image/avif',
  webp: 'image/webp',
  jpeg: 'image/jpeg',
  png: 'image/png',
  gif: 'image/gif',
  svg: 'image/svg+xml',
}

const FALLBACK_ORDER: ImageFormat[] = ['jpeg', 'png', 'gif', 'svg', 'webp', 'avif']
const SOURCE_ORDER: ImageFormat[] = ['avif', 'webp']

const cls = (base: string, extra?: string): string => (extra ? `${base} ${extra}` : base)

function byWidth(variants: ImageVariant[]): ImageVariant[] {
  return [...variants].sort((a, b) => a.width - b.width)
}

function picture(
  asset: Asset,
  variants: ImageVariant[],
  alt: string,
  opts: RenderOptions,
  extra?: { eager?: boolean },
): Element {
  const sizes = opts.sizes ?? '100vw'
  const sources: Element[] = []
  for (const format of SOURCE_ORDER) {
    const group = byWidth(variants.filter((v) => v.format === format))
    if (group.length === 0) continue
    sources.push(
      el('source', {
        type: MIME[format],
        srcset: group.map((v) => `${opts.url(asset, v.file)} ${v.width}w`).join(', '),
        sizes,
      }),
    )
  }
  const fallbackFormat = FALLBACK_ORDER.find((f) => variants.some((v) => v.format === f))
  const fallbackGroup = byWidth(variants.filter((v) => v.format === fallbackFormat))
  const largest = fallbackGroup[fallbackGroup.length - 1]
  const multiple = fallbackGroup.length > 1 && fallbackFormat !== 'svg'
  const img = el('img', {
    src: opts.url(asset, largest.file),
    srcset: multiple ? fallbackGroup.map((v) => `${opts.url(asset, v.file)} ${v.width}w`).join(', ') : undefined,
    sizes: multiple ? sizes : undefined,
    width: largest.width,
    height: largest.height,
    alt,
    loading: extra?.eager ? 'eager' : (opts.loading ?? 'lazy'),
    decoding: 'async',
  })
  return el('picture', {}, ...sources, img)
}

function renderImage(asset: ImageAsset, opts: RenderOptions): Node {
  const pic = picture(asset, asset.variants, asset.description, opts)
  if (!opts.caption) return el('div', { class: cls('fid-asset fid-image', opts.className), 'data-asset': asset.id }, pic)
  return el(
    'figure',
    { class: cls('fid-asset fid-image', opts.className), 'data-asset': asset.id },
    pic,
    el('figcaption', {}, opts.caption),
  )
}

const VIDEO_MIME = { mp4: 'video/mp4', webm: 'video/webm', hls: 'application/vnd.apple.mpegurl' } as const

function renderVideo(asset: VideoAsset, opts: RenderOptions): Node {
  const poster = asset.poster
  const playable = asset.variants.find((v) => v.format === 'mp4') ?? asset.variants[0]
  const fallbackLink = el(
    'p',
    { class: 'fid-video-fallback' },
    'This video cannot be played in your browser. ',
    el('a', { href: opts.url(asset, playable.file) }, 'Download the video'),
    '.',
  )
  const video = el(
    'video',
    {
      controls: true,
      preload: 'metadata',
      playsinline: true,
      poster: poster ? opts.url(asset, poster.file) : undefined,
      width: playable.width ?? poster?.width,
      height: playable.height ?? poster?.height,
      'aria-label': asset.title ?? asset.description,
    },
    ...asset.variants.map((v) =>
      el('source', { src: opts.url(asset, v.file), type: VIDEO_MIME[v.format] }),
    ),
    ...(asset.captions ?? []).map((c) =>
      el('track', {
        kind: 'captions',
        src: opts.url(asset, c.file),
        srclang: c.language,
        label: c.label,
        default: c.default === true,
      }),
    ),
    fallbackLink,
  )
  const transcript = asset.transcript
  const transcriptNode = transcript?.text
    ? el(
        'details',
        { class: 'fid-transcript' },
        el('summary', {}, 'Transcript'),
        ...transcript.text.split(/\n{2,}/).map((p) => el('p', {}, p.trim())),
      )
    : transcript?.file
      ? el('p', { class: 'fid-transcript-link' }, el('a', { href: opts.url(asset, transcript.file) }, 'Read the transcript'))
      : undefined
  return el(
    'figure',
    { class: cls('fid-asset fid-video', opts.className), 'data-asset': asset.id },
    video,
    el('figcaption', {}, opts.caption ?? asset.description),
    transcriptNode,
  )
}

function size(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
}

function renderDocument(asset: DocumentAsset, opts: RenderOptions): Node {
  const file = asset.variants[0]
  const title = asset.title ?? asset.description
  const meta = `PDF · ${size(file.bytes)} · ${file.pages} ${file.pages === 1 ? 'page' : 'pages'}`
  return el(
    'article',
    { class: cls('fid-asset fid-document', opts.className), 'data-asset': asset.id },
    asset.thumbnail
      ? el('img', {
          class: 'fid-document-thumb',
          src: opts.url(asset, asset.thumbnail.file),
          width: asset.thumbnail.width,
          height: asset.thumbnail.height,
          alt: '',
          loading: opts.loading ?? 'lazy',
          decoding: 'async',
        })
      : undefined,
    el(
      'div',
      { class: 'fid-document-body' },
      el(
        'p',
        { class: 'fid-document-title' },
        el(
          'a',
          { href: opts.url(asset, file.file), type: 'application/pdf', hreflang: asset.language, download: true },
          title,
          el('span', { class: 'fid-visually-hidden' }, ` (${meta})`),
        ),
      ),
      el('p', { class: 'fid-document-meta', 'aria-hidden': 'true' }, meta),
      asset.title ? el('p', { class: 'fid-document-description' }, asset.description) : undefined,
    ),
  )
}

function renderPreview(asset: PreviewAsset, opts: RenderOptions): Node {
  const title = asset.title ?? asset.description
  return el(
    'article',
    { class: cls('fid-asset fid-preview', opts.className), 'data-asset': asset.id, 'aria-label': `Preview: ${title}` },
    el('p', { class: 'fid-preview-label' }, 'Preview'),
    picture(asset, asset.variants, asset.description, opts),
    el('p', { class: 'fid-preview-description' }, asset.description),
    el('a', { class: 'fid-request', href: asset.request.href }, asset.request.label),
  )
}

export function renderAsset(asset: Asset, opts: RenderOptions): Node {
  switch (asset.kind) {
    case 'image':
      return renderImage(asset, opts)
    case 'video':
      return renderVideo(asset, opts)
    case 'document':
      return renderDocument(asset, opts)
    case 'preview':
      return renderPreview(asset, opts)
  }
}
