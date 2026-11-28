# Declaration is the only crossing from the private workbench to production

**Date:** 2026-11-28
**Status:** accepted (phase 1 built; phases 2 to 4 are the plan)
**Supersedes:** nothing

---

## Context

A product needs two things that pull against each other. People hold documents
they must translate, annotate and sometimes publish in part: a contract, a
certificate, a notice. Those originals carry personal data. And the product's
public site needs images, video and documents that are ordinary, optimised,
accessible and referenced from content.

Nothing in the platform kept the first from leaking into the second. Everything
a product holds is in Git, in the CMS or on a server, and an AI agent reads all
of it. The existing `media/` staging directory (`pnpm media:push`) uploads
whatever is in it, with no record of who approved what.

## Decision

Two zones, one crossing.

| Zone | Runs on | Holds | In Git | Visible to AI |
|---|---|---|---|---|
| Private workbench | the owner's machine | originals and intermediates, for one session | tool code only | never |
| Production | CMS, sites, CDN | declared artifacts and public assets | yes | yes |

**Originals exist only inside a session.** A session is a private directory
outside the repository (`0700`, owned by the user), created when a document is
imported and wiped when it is declared, exported, cancelled, expires, or, after
a crash, at the next start. `fiducial-declare::session` owns this, and nothing
else may call `Session::begin` (a test fails if anything else does).

**Declaration is the only crossing.** `fiducial_declare::gate::declare` runs in
a fixed order: check (a private document cannot be declared), scan (protected
patterns in every file name, metadata field and text layer; any text from a
block that is not approved; embedded EXIF, XMP, IPTC and PNG text), confirm (the
owner types the title; the public disposition needs a second confirmation),
sign. The output is a directory `declared/<id>/` holding the artifacts, the
approved-block record and `manifest.json` with an Ed25519 signature over the
manifest's exact bytes. The manifest lists every file with its SHA-256. The
signing key lives in the OS keychain and the public key is committed at
`declarations/signing-key.pub.json`.

**Verification is the production half.** `fid declare verify` and `fid declare
check` (Rust), and `@fiducial/assets/verify` (Node, for the CMS ingest), refuse
a declaration with a bad signature, a changed or missing file, a file nobody
signed, a moved directory, a private disposition or a different key. A file in
`declared/` with no declaration fails the same way.

**One asset model for production.** `@fiducial/assets` defines an asset (id,
kind, status, variants, description, language, visibility) for four kinds:
image, video, document and declared preview. A reference `{{asset:id}}` works in
any content string and resolves per kind. The core emits an element tree that
serialises to semantic HTML (picture with AVIF and WebP sources and a fallback,
video with poster, tracks and a transcript, a document link card, a preview
with a request control) and a JSON manifest. Adapters are one function each:
React maps the tree to elements, and plain HTML serialises it, which Svelte
(`{@html}`) and Astro (`set:html`) use unchanged. The asset descriptor
(`asset.json`) is one of the signed files, so the model's own data is covered by
the signature.

## Why not the alternatives

- **Encrypt originals at rest in the repository.** The brief's first principle
  is that nothing stores them. Encrypted data in Git is still stored: it can be
  decrypted by whoever holds the key, copied by a clone, and indexed.
- **Blur or crop for the public version.** Subtractive redaction is the failure
  mode of every leaked "redacted" PDF. A public artifact is built from approved
  data; it is never derived from the original.
- **A shared `keyring` crate for the keychain.** `keyring` 4.2 needs Rust 1.88
  (the workspace pins 1.82) and brings an async D-Bus stack. The keychain
  adapter calls the OS's own tool instead (`secret-tool`, `security`) with the
  secret on standard input, behind a runner that tests can fake.
- **Sign a canonical form of the manifest.** Signing the exact bytes written to
  disk needs no canonicalisation, and removes the class of bug where signer and
  verifier disagree about key order or whitespace.
- **A component per framework.** Each would hold logic and drift. The renderer
  returns data; adapters only translate it.

## Consequences

- Public images, video and documents cannot reach a product without a
  declaration, including ones the owner never ran through a workbench:
  `fid declare add` runs the same gate for ordinary public files.
- The embedded-metadata check refuses JPEG, PNG and WebP with EXIF, XMP, IPTC or
  text chunks. The owner strips them first; a processing step that does it is a
  later phase.
- `declared/` is append-and-replace only. Editing a byte by hand fails CI, which
  is the point and also an annoyance.
- The pattern scanner is a text-layer scanner. Detecting a signature, seal,
  photo or barcode in pixels is phase 3, and until then the gate cannot see them
  in an image artifact. Phase 2's preview renderer builds from approved text and
  shapes, never from page pixels, which is why that gap does not leak.
- Only Claude Code enforces deny rules. Other agents get ignore files and
  `AGENTS.md` text, which are requests, not walls.

## What this deliberately does not do

- It does not run OCR, translation, inpainting or detection. Those are phase 3,
  in an optional worker package.
- It does not store requester data, take payments, authenticate anyone or call
  any external API.
- It does not produce certified or sworn translations.
- It does not protect against an owner who copies an original out of the session
  by hand. It protects against everything else doing so for them.
