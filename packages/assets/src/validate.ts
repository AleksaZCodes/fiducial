import type { Asset, ImageVariant } from './model.js'

export interface Problem {
  severity: 'error' | 'warning'
  path: string
  message: string
}

const ID = /^[a-z0-9][a-z0-9-]*$/
const LANGUAGE = /^[a-z]{2,3}(-[A-Za-z0-9]{2,8})*$/
const FILE = /^[A-Za-z0-9][A-Za-z0-9._-]*$/
const KINDS = ['image', 'video', 'document', 'preview']
const STATUSES = ['draft', 'published', 'archived']
const VISIBILITIES = ['public', 'unlisted']
const IMAGE_FORMATS = ['avif', 'webp', 'jpeg', 'png', 'gif', 'svg']
const FALLBACK_FORMATS = ['jpeg', 'png', 'gif', 'svg']
const VIDEO_FORMATS = ['mp4', 'hls', 'webm']

const positive = (n: unknown): boolean => Number.isInteger(n) && (n as number) > 0
const text = (s: unknown): boolean => typeof s === 'string' && s.trim().length > 0

export function validateAsset(input: unknown): Problem[] {
  const out: Problem[] = []
  const error = (path: string, message: string) => out.push({ severity: 'error', path, message })
  const warn = (path: string, message: string) => out.push({ severity: 'warning', path, message })

  if (typeof input !== 'object' || input === null) {
    error('', 'an asset must be an object')
    return out
  }
  const a = input as Record<string, any>

  if (!text(a.id) || !ID.test(a.id)) error('id', 'id must be lowercase letters, digits and hyphens')
  if (!KINDS.includes(a.kind)) error('kind', `kind must be one of ${KINDS.join(', ')}`)
  if (!STATUSES.includes(a.status)) error('status', `status must be one of ${STATUSES.join(', ')}`)
  if (!VISIBILITIES.includes(a.visibility)) {
    error('visibility', `visibility must be one of ${VISIBILITIES.join(', ')}`)
  }
  if (!text(a.language) || !LANGUAGE.test(a.language)) {
    error('language', 'language must be a BCP 47 tag such as en or sr-Latn')
  }
  if (!text(a.description)) {
    error(
      'description',
      a.kind === 'image' || a.kind === 'preview'
        ? 'alt text is required: describe what the picture shows'
        : 'a description is required',
    )
  }
  if (!Array.isArray(a.variants) || a.variants.length === 0) {
    error('variants', 'at least one variant is required')
    return out
  }

  const checkFile = (path: string, file: unknown) => {
    if (typeof file !== 'string' || !FILE.test(file)) error(`${path}.file`, 'file must be a plain file name')
  }
  const checkImage = (path: string, v: ImageVariant) => {
    checkFile(path, v?.file)
    if (!IMAGE_FORMATS.includes(v?.format)) error(`${path}.format`, `format must be one of ${IMAGE_FORMATS.join(', ')}`)
    if (!positive(v?.width) || !positive(v?.height)) {
      error(`${path}`, 'width and height are required, so the layout does not shift')
    }
  }

  switch (a.kind) {
    case 'image':
    case 'preview': {
      a.variants.forEach((v: ImageVariant, i: number) => checkImage(`variants[${i}]`, v))
      const formats = a.variants.map((v: ImageVariant) => v?.format)
      if (!formats.some((f: string) => FALLBACK_FORMATS.includes(f))) {
        error('variants', 'a fallback format (jpeg, png, gif or svg) is required for browsers without AVIF or WebP')
      }
      if (a.kind === 'image' && !formats.some((f: string) => f === 'avif' || f === 'webp') && !formats.includes('svg')) {
        warn('variants', 'no AVIF or WebP variant: the picture will be larger than it needs to be')
      }
      if (a.kind === 'preview') {
        if (!text(a.request?.href) || !text(a.request?.label)) {
          error('request', 'a preview needs a request control: href and label')
        }
        if (!text(a.title)) warn('title', 'a preview should have a title')
      }
      break
    }
    case 'video': {
      a.variants.forEach((v: any, i: number) => {
        checkFile(`variants[${i}]`, v?.file)
        if (!VIDEO_FORMATS.includes(v?.format)) error(`variants[${i}].format`, `format must be one of ${VIDEO_FORMATS.join(', ')}`)
      })
      if (!a.variants.some((v: any) => v?.format === 'mp4')) {
        warn('variants', 'no H.264 MP4 variant: some browsers will not play this')
      }
      if (!a.poster) error('poster', 'a poster frame is required')
      else checkImage('poster', a.poster)
      const captions: any[] = Array.isArray(a.captions) ? a.captions : []
      captions.forEach((c, i) => {
        checkFile(`captions[${i}]`, c?.file)
        if (!text(c?.label)) error(`captions[${i}].label`, 'a caption track needs a label')
        if (!text(c?.language) || !LANGUAGE.test(c.language)) error(`captions[${i}].language`, 'a caption track needs a language')
      })
      const hasTranscript = text(a.transcript?.file) || text(a.transcript?.text)
      if (captions.length === 0 && !hasTranscript) {
        error('captions', 'a video needs captions or a transcript')
      } else if (captions.length === 0) {
        warn('captions', 'no WebVTT captions: add a track so deaf and hard-of-hearing viewers can follow along')
      } else if (!hasTranscript) {
        warn('transcript', 'no transcript')
      }
      if (a.duration !== undefined && !(typeof a.duration === 'number' && a.duration > 0)) {
        error('duration', 'duration must be a positive number of seconds')
      }
      break
    }
    case 'document': {
      a.variants.forEach((v: any, i: number) => {
        checkFile(`variants[${i}]`, v?.file)
        if (v?.format !== 'pdf') error(`variants[${i}].format`, 'a document is a pdf')
        if (!positive(v?.bytes)) error(`variants[${i}].bytes`, 'bytes is required')
        if (!positive(v?.pages)) error(`variants[${i}].pages`, 'pages is required')
      })
      if (a.thumbnail) checkImage('thumbnail', a.thumbnail)
      else warn('thumbnail', 'no thumbnail: the link card will have no picture')
      if (!text(a.title)) warn('title', 'the document has no title')
      if (!Array.isArray(a.tags) || a.tags.length === 0) warn('tags', 'the document has no tags')
      break
    }
    default:
      break
  }
  return out
}

export function errorsOf(problems: Problem[]): Problem[] {
  return problems.filter((p) => p.severity === 'error')
}

export function assertValid(input: unknown): Asset {
  const problems = errorsOf(validateAsset(input))
  if (problems.length > 0) {
    const id = (input as { id?: unknown } | null)?.id
    throw new Error(
      `asset ${typeof id === 'string' ? id : '?'} is invalid: ${problems.map((p) => `${p.path}: ${p.message}`).join('; ')}`,
    )
  }
  return input as Asset
}
