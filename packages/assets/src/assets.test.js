import { describe, it } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { JSDOM } from 'jsdom'
import { generateThemeCss } from '@fiducial/tokens'
import {
  createRegistry,
  checkReferences,
  findReferences,
  renderContent,
  toHtml,
  validateAsset,
} from '../dist/index.js'
import { Asset as ReactAsset } from '../dist/react.js'

const require = createRequire(import.meta.url)
const axeSource = readFileSync(require.resolve('axe-core/axe.min.js'), 'utf8')

const image = {
  id: 'hero',
  kind: 'image',
  status: 'published',
  visibility: 'public',
  description: 'A fiducial marker on a circuit board',
  language: 'en',
  variants: [
    { file: 'hero-400.avif', format: 'avif', width: 400, height: 300 },
    { file: 'hero-800.avif', format: 'avif', width: 800, height: 600 },
    { file: 'hero-400.webp', format: 'webp', width: 400, height: 300 },
    { file: 'hero-800.webp', format: 'webp', width: 800, height: 600 },
    { file: 'hero-400.jpg', format: 'jpeg', width: 400, height: 300 },
    { file: 'hero-800.jpg', format: 'jpeg', width: 800, height: 600 },
  ],
}

const video = {
  id: 'tour',
  kind: 'video',
  status: 'published',
  visibility: 'public',
  title: 'Board tour',
  description: 'A tour of the board',
  language: 'en',
  duration: 42,
  variants: [
    { file: 'tour.mp4', format: 'mp4', codec: 'avc1', width: 1280, height: 720 },
    { file: 'tour.m3u8', format: 'hls' },
  ],
  poster: { file: 'tour-poster.jpg', format: 'jpeg', width: 1280, height: 720 },
  captions: [{ file: 'tour.en.vtt', language: 'en', label: 'English', default: true }],
  transcript: { text: 'First paragraph.\n\nSecond <paragraph>.' },
}

const documentAsset = {
  id: 'terms',
  kind: 'document',
  status: 'published',
  visibility: 'public',
  title: 'Terms of service',
  description: 'The terms that apply to every customer',
  language: 'en',
  tags: ['legal'],
  variants: [{ file: 'terms.pdf', format: 'pdf', bytes: 1258291, pages: 12 }],
  thumbnail: { file: 'terms-thumb.png', format: 'png', width: 160, height: 226 },
}

const preview = {
  id: 'contract',
  kind: 'preview',
  status: 'published',
  visibility: 'public',
  title: 'Supply contract',
  description: 'An illustrated preview of a supply contract with its public clauses',
  language: 'en',
  variants: [
    { file: 'contract-600.webp', format: 'webp', width: 600, height: 800 },
    { file: 'contract-600.png', format: 'png', width: 600, height: 800 },
  ],
  request: { href: '/request/contract', label: 'Request the original' },
}

const all = [image, video, documentAsset, preview]
const registry = createRegistry(all, { baseUrl: '/a' })

async function axe(html) {
  const dom = new JSDOM(
    `<!doctype html><html lang="en"><head><title>Test</title></head><body><main>${html}</main></body></html>`,
    { runScripts: 'outside-only' },
  )
  dom.window.eval(axeSource)
  const results = await dom.window.axe.run(dom.window.document, {
    rules: {
      'color-contrast': { enabled: false },
      'landmark-one-main': { enabled: false },
      'page-has-heading-one': { enabled: false },
      region: { enabled: false },
    },
  })
  return Array.from(
    [...results.violations, ...results.incomplete],
    (v) => `${v.id}: ${v.help}`,
  )
}

describe('validation', () => {
  it('requires alt text on pictures', () => {
    const problems = validateAsset({ ...image, description: '  ' })
    assert.ok(problems.some((p) => p.severity === 'error' && p.path === 'description' && /alt/.test(p.message)))
  })

  it('requires width and height so layout does not shift', () => {
    const bad = { ...image, variants: [{ file: 'a.jpg', format: 'jpeg', width: 0, height: 10 }] }
    assert.ok(validateAsset(bad).some((p) => p.severity === 'error'))
  })

  it('requires a fallback format for browsers without AVIF or WebP', () => {
    const bad = { ...image, variants: image.variants.filter((v) => v.format !== 'jpeg') }
    assert.ok(validateAsset(bad).some((p) => p.severity === 'error' && /fallback/.test(p.message)))
  })

  it('requires a poster and captions or a transcript for published video', () => {
    assert.ok(validateAsset({ ...video, poster: undefined }).some((p) => p.path === 'poster'))
    const silent = { ...video, captions: [], transcript: undefined }
    assert.ok(validateAsset(silent).some((p) => p.severity === 'error' && p.path === 'captions'))
    const noTracks = { ...video, captions: [] }
    assert.ok(validateAsset(noTracks).some((p) => p.severity === 'warning' && p.path === 'captions'))
  })

  it('reports a document with no title, tags or language', () => {
    const bare = { ...documentAsset, title: undefined, tags: undefined }
    const paths = validateAsset(bare).map((p) => p.path)
    assert.ok(paths.includes('title'))
    assert.ok(paths.includes('tags'))
    const noLang = validateAsset({ ...documentAsset, language: '' })
    assert.ok(noLang.some((p) => p.severity === 'error' && p.path === 'language'))
  })

  it('requires a request control on a preview', () => {
    assert.ok(validateAsset({ ...preview, request: undefined }).some((p) => p.path === 'request'))
  })

  it('refuses file names that are paths', () => {
    const bad = { ...image, variants: [{ file: '../x.jpg', format: 'jpeg', width: 1, height: 1 }] }
    assert.ok(validateAsset(bad).some((p) => p.severity === 'error'))
  })

  it('accepts every fixture', () => {
    for (const asset of all) {
      assert.deepEqual(validateAsset(asset).filter((p) => p.severity === 'error'), [], asset.id)
    }
  })
})

describe('rendering', () => {
  it('renders a responsive picture with AVIF and WebP and a fallback', () => {
    const html = registry.html('hero')
    assert.match(html, /<picture/)
    assert.match(html, /<source type="image\/avif" srcset="\/a\/hero\/hero-400.avif 400w, \/a\/hero\/hero-800.avif 800w" sizes="100vw">/)
    assert.match(html, /<source type="image\/webp"/)
    assert.match(html, /<img src="\/a\/hero\/hero-800.jpg" srcset="[^"]*hero-400.jpg 400w[^"]*" sizes="100vw" width="800" height="600" alt="A fiducial marker on a circuit board" loading="lazy" decoding="async">/)
  })

  it('renders a player with poster, captions and a transcript, and never autoplays', () => {
    const html = registry.html('tour')
    assert.match(html, /<video controls preload="metadata" playsinline poster="\/a\/tour\/tour-poster.jpg"/)
    assert.match(html, /<track kind="captions" src="\/a\/tour\/tour.en.vtt" srclang="en" label="English" default>/)
    assert.match(html, /type="video\/mp4"/)
    assert.match(html, /type="application\/vnd.apple.mpegurl"/)
    assert.match(html, /<details class="fid-transcript"><summary>Transcript<\/summary><p>First paragraph.<\/p><p>Second &lt;paragraph&gt;.<\/p>/)
    assert.doesNotMatch(html, /autoplay|loop|muted/)
  })

  it('renders a document link card with size and page count', () => {
    const html = registry.html('terms')
    assert.match(html, /href="\/a\/terms\/terms.pdf"/)
    assert.match(html, /PDF · 1.2 MB · 12 pages/)
    assert.match(html, /alt=""/)
  })

  it('renders a preview labelled as a preview with its request control', () => {
    const html = registry.html('contract')
    assert.match(html, /class="fid-preview-label">Preview</)
    assert.match(html, /<a class="fid-request" href="\/request\/contract">Request the original<\/a>/)
  })

  it('escapes everything it prints', () => {
    const hostile = createRegistry([{ ...image, id: 'x', description: '"><script>alert(1)</script>' }])
    const html = hostile.html('x')
    assert.doesNotMatch(html, /<script>/)
    assert.match(html, /alt="&quot;&gt;&lt;script&gt;/)
  })
})

describe('references in content', () => {
  it('replaces every reference in a content field', () => {
    const out = renderContent('Intro\n\n{{asset:hero}}\n\nand {{ asset:terms }}.', registry)
    assert.match(out, /<picture/)
    assert.match(out, /fid-document/)
    assert.doesNotMatch(out, /\{\{/)
  })

  it('fails on an unknown or unpublished reference rather than printing nothing', () => {
    assert.throws(() => renderContent('{{asset:nope}}', registry), /no asset with id nope/)
    const drafts = createRegistry([{ ...image, status: 'draft' }])
    assert.throws(() => drafts.html('hero'), /not published/)
    assert.deepEqual(checkReferences('{{asset:hero}} {{asset:nope}}', registry), ['nope'])
    assert.deepEqual(findReferences('{{asset:a}}{{asset:b-1}}'), ['a', 'b-1'])
  })

  it('refuses an invalid asset when the registry is built', () => {
    assert.throws(() => createRegistry([{ ...image, description: '' }]), /alt text/)
    assert.throws(() => createRegistry([image, image]), /twice/)
  })

  it('lists only published public assets and puts every published one in the manifest', () => {
    const mixed = createRegistry([
      image,
      { ...documentAsset, visibility: 'unlisted' },
      { ...video, status: 'draft' },
    ])
    assert.deepEqual(mixed.list().map((a) => a.id), ['hero'])
    assert.deepEqual(mixed.manifest().assets.map((a) => a.id), ['hero', 'terms'])
    assert.equal(mixed.manifest().version, 1)
  })
})

const normalize = (html) => {
  const dom = new JSDOM(`<body>${html}</body>`)
  return dom.window.document.body.innerHTML
}

describe('adapters render the same reference as plain HTML', () => {
  for (const asset of all) {
    it(`${asset.kind}`, () => {
      const plain = registry.html(asset.id)
      const react = renderToStaticMarkup(createElement(ReactAsset, { registry, id: asset.id }))
      assert.equal(normalize(react), normalize(plain))
    })
  }
})

describe('accessibility', () => {
  for (const asset of all) {
    it(`${asset.kind} passes axe`, async () => {
      assert.deepEqual(await axe(registry.html(asset.id)), [])
    })
  }

  it('axe does catch a picture without alt', async () => {
    const html = registry.html('hero').replace(/ alt="[^"]*"/, '')
    assert.ok((await axe(html)).some((v) => v.startsWith('image-alt')))
  })

  it('axe does catch a video without captions', async () => {
    const html = registry.html('tour').replace(/<track[^>]*>/, '')
    assert.ok((await axe(html)).some((v) => v.startsWith('video-caption')))
  })
})

describe('styles', () => {
  const css = readFileSync(new URL('./styles.css', import.meta.url), 'utf8')
  const theme = generateThemeCss()

  it('uses only design system tokens, each with a fallback', () => {
    const uses = [...css.matchAll(/var\((--[a-z0-9-]+)(,[^)]*)?\)/g)]
    assert.ok(uses.length > 10)
    for (const [, name, fallback] of uses) {
      if (name.startsWith('--fid-')) continue
      assert.ok(theme.includes(`${name}:`), `${name} is not a Fiducial token`)
      assert.ok(fallback, `${name} needs a fallback so the asset works without the design system`)
    }
  })

  it('honours reduced motion and keeps a visible focus ring', () => {
    assert.match(css, /prefers-reduced-motion: reduce/)
    assert.match(css, /:focus-visible/)
  })
})
