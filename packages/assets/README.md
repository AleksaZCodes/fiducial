# @fiducial/assets

One asset model for images, video, public documents and declared previews. It is
framework-independent, works with JavaScript off, and only accepts assets that
carry a valid signed declaration.

```ts
import { createRegistry, renderContent } from '@fiducial/assets'
import { loadDeclaredAssets, readPublicKey } from '@fiducial/assets/verify'

const key = readPublicKey('declarations/signing-key.pub.json')
const registry = createRegistry(loadDeclaredAssets('declared', key), { baseUrl: '/assets' })

registry.html('hero')
renderContent('Intro\n\n{{asset:hero}}', registry)
registry.manifest()
```

## An asset

`id`, `kind` (`image`, `video`, `document`, `preview`), `status` (`draft`,
`published`, `archived`), `visibility` (`public`, `unlisted`), `description`,
`language` and `variants`. Only published assets resolve. Unlisted assets render
when referenced and are left out of `registry.list()`.

`validateAsset` returns errors and warnings. Errors: no alt text, a picture
without width and height or without a fallback format, a published video
without a poster or without captions or a transcript, a preview without a
request control, a bad language tag or file name. Warnings: no AVIF or WebP, no
MP4, a document without a title, tags or thumbnail.

## Output

| Kind | Renders |
|---|---|
| image | `<picture>` with AVIF and WebP `<source srcset>`, a JPEG/PNG fallback `<img>` with `width`, `height`, `alt`, `loading="lazy"` |
| video | `<figure><video controls preload="metadata" poster>` with `<source>` for MP4, WebM and HLS, `<track kind="captions">`, a transcript in `<details>`, never `autoplay` |
| document | a link card: thumbnail, title as the link, `PDF · 1.2 MB · 12 pages` |
| preview | a card labelled Preview with its picture and a request link |

## Adapters

The renderer returns a small element tree. `toHtml` serialises it, which is the
plain-HTML adapter and what Svelte (`{@html registry.html(id)}`) and Astro
(`<Fragment set:html={registry.html(id)} />`) use. `@fiducial/assets/react`
maps the same tree to React elements and carries no logic of its own:

```tsx
import { Asset } from '@fiducial/assets/react'
<Asset registry={registry} id="hero" />
```

`@fiducial/assets/styles.css` styles every kind with Fiducial design tokens (each
with a fallback), keeps a visible focus ring and honours
`prefers-reduced-motion`.

## Verification

`@fiducial/assets/verify` runs in Node only. It checks a declaration's Ed25519
signature, every file's SHA-256, that nothing unsigned sits beside the listed
files, that the directory name is the manifest's id and that the disposition is
not private. It is the CMS ingest's refusal and agrees byte for byte with
`fid declare verify`.

```sh
pnpm test            # model, rendering, adapters, axe accessibility checks
pnpm test:declared   # signs real declarations with the Rust gate and verifies them here
```
