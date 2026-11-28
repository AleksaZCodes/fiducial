# The private document workbench

*For agents. Read this before touching anything that mentions a session, a
declaration or `declared/`.*

## What it is

A local-only tool for documents that must never leave the owner's machine:
translations, exports, and the rare declaration of a public version. The
original, the page images, the OCR text and every translation exist only inside
a **session**, a private temporary directory outside the repository. The session
is wiped when it ends. The only way anything reaches production is
**declaration**, which builds public artifacts from approved data and signs them.

You operate the tool. You never read what it holds.

## Never

- Never read, list, open, search, summarize or describe anything under a session
  directory: a path containing `fiducial-workbench-`, a `.fiducial-workbench/`
  directory, or a `*.fid-session` file.
- Never read, open or summarize a document the owner imports, wherever it came
  from. If the owner pastes document text into the chat, do not store it, quote
  it into any file, or send it to a tool.
- Never edit anything under `declared/`. A changed byte fails verification.
- Never put a signing key, a session path or document text in a commit, a log,
  an issue or a pull request.
- Never start a session from a build, a CI job, a hook, a dev server or a script.
  A test fails if one does.

`fid workbench setup` writes these rules into `AGENTS.md`, permission deny rules
into `.claude/settings.json`, and ignore files for other tools. Claude Code
enforces its deny rules; the other files are requests.

## Commands you may run

All of them print ids, counts and states, never document text.

| Command | Does |
|---|---|
| `fid workbench setup` | writes the agent rules, deny rules, ignore rules and the pre-commit guard; safe to repeat |
| `fid workbench status` | how many sessions exist on this machine, each as an id and `live`, `expired` or `dead` |
| `fid workbench sweep` | wipes every session that is dead or past its deadline |
| `fid declare verify` | verifies every declared asset against the committed public key |
| `fid declare check` | the CI guard: session paths in the tree, unsigned or tampered assets |
| `fid declare check --staged` | the same for the staged paths; the pre-commit hook runs it |

Commands the **owner** runs, not you: `fid declare keygen` (creates the signing
key in their keychain) and `fid declare add` (declares files; it takes the
title typed again as `--confirm`). Anything that imports, edits, translates or
exports a document is the owner's.

If any output contains something that looks like document text, stop and tell the
owner. That is a bug in the tool.

## The two zones

| Zone | Holds | In Git | You can see it |
|---|---|---|---|
| Private workbench | originals and intermediates, one session | tool code only | never |
| Production | `declared/`, `declarations/signing-key.pub.json`, public assets | yes | yes |

Every document has exactly one disposition: **private** (never declared),
**preview** (an illustrated preview of approved public data, plus a control to
request the original) or **public** (a standardized, optimized document).
The default is private. Every block and every detected sensitive region starts
private and not approved.

## What a declaration is

`declared/<id>/` holds the artifacts, `blocks.json` (public text and geometry of
approved blocks only), `manifest.json` (every file's SHA-256, the disposition,
the tool version, the key id) and `manifest.sig` (Ed25519 over the manifest's
exact bytes). Production verifies with the committed public key. `fid declare
verify` does it from the CLI; `@fiducial/assets/verify` does it from Node for the
CMS ingest.

Declaration fails for: a private document; a protected pattern (a Serbian JMBG, a
machine-readable zone, a date of birth next to a keyword, a street address) in
any file name, metadata field or text layer; text from a block that is not
approved appearing in any output; embedded EXIF, XMP, IPTC or PNG text in a
picture; a wrong typed title; a public disposition without its second
confirmation.

## Public assets

`@fiducial/assets` is the one model for images, video, public documents and
declared previews. In content, write `{{asset:the-id}}`. It renders as semantic
HTML with no JavaScript needed: a picture with AVIF and WebP and a fallback, a
video with a poster, captions, a transcript and no autoplay, a document link
card with size and page count, or a preview with its request control.
`validateAsset` requires alt text, and requires captions or a transcript for a
published video.

```ts
import { createRegistry, renderContent } from '@fiducial/assets'
import { loadDeclaredAssets, readPublicKey } from '@fiducial/assets/verify'

const key = readPublicKey('declarations/signing-key.pub.json')
const registry = createRegistry(loadDeclaredAssets('declared', key), { baseUrl: '/assets' })
const html = renderContent(markdownField, registry)
```

`loadDeclaredAssets` throws on anything unsigned or altered. That is the CMS
ingest's refusal.

## Phases

1. **Zones and gate** (built): session workspace and wipe, agent rules, guards,
   signed declaration and its verification, the public asset model, adapters.
2. Workbench core without machine learning: import, block editor, language
   variants, personal exports, template previews, the request flow.
3. Engines worker: layout, OCR, translation, inpainting, detection, validated on
   a Serbian test set.
4. Illustration briefs and editor refinements.

The decision and its reasons: `docs/specs/2026-11-28-declaration-is-the-only-crossing.md`.
