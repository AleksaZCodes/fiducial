export type AssetKind = 'image' | 'video' | 'document' | 'preview'
export type AssetStatus = 'draft' | 'published' | 'archived'
export type AssetVisibility = 'public' | 'unlisted'
export type ImageFormat = 'avif' | 'webp' | 'jpeg' | 'png' | 'gif' | 'svg'
export type VideoFormat = 'mp4' | 'hls' | 'webm'

export interface ImageVariant {
  file: string
  format: ImageFormat
  width: number
  height: number
  bytes?: number
}

export interface VideoVariant {
  file: string
  format: VideoFormat
  codec?: string
  width?: number
  height?: number
  bytes?: number
}

export interface Caption {
  file: string
  language: string
  label: string
  default?: boolean
}

export interface Transcript {
  file?: string
  text?: string
}

export interface DocumentVariant {
  file: string
  format: 'pdf'
  bytes: number
  pages: number
}

export interface PreviewRequest {
  href: string
  label: string
}

interface AssetBase {
  id: string
  status: AssetStatus
  visibility: AssetVisibility
  description: string
  language: string
  title?: string
  tags?: string[]
}

export interface ImageAsset extends AssetBase {
  kind: 'image'
  variants: ImageVariant[]
}

export interface VideoAsset extends AssetBase {
  kind: 'video'
  variants: VideoVariant[]
  poster?: ImageVariant
  captions?: Caption[]
  transcript?: Transcript
  duration?: number
}

export interface DocumentAsset extends AssetBase {
  kind: 'document'
  variants: DocumentVariant[]
  thumbnail?: ImageVariant
}

export interface PreviewAsset extends AssetBase {
  kind: 'preview'
  variants: ImageVariant[]
  request: PreviewRequest
}

export type Asset = ImageAsset | VideoAsset | DocumentAsset | PreviewAsset

export interface AssetManifest {
  version: 1
  baseUrl: string
  assets: Asset[]
}

export class AssetError extends Error {
  readonly code: string
  constructor(code: string, message: string) {
    super(message)
    this.name = 'AssetError'
    this.code = code
  }
}
