# The Studio contract is open; the clients are not this repository's business

**Date:** 2026-11-28
**Status:** accepted
**Supersedes:** nothing (amends `2026-11-28-the-workbench-follows-the-platforms-shapes.md`: the private workbench's editor is served by `fid`, not by a Studio pane)

---

## Context

`fid studio` serves a token-guarded loopback API, and `packages/studio` is one
client of it. An audit on 2026-11-28 ran that client against a freshly
scaffolded `--shape site` product in a real browser:

| Found | Evidence |
|---|---|
| A product cannot run Studio | `@fiducial/studio` is `private`, so `fid studio` in a product prints "Studio's app is not built here" |
| Preview shows a blank frame for every Next product | the derived headers send `frame-ancestors 'none'` and `X-Frame-Options: DENY`; the browser refuses `http://localhost:3000/` inside Studio |
| Starting the content editor dirties the repository | Next rewrites `apps/cms/tsconfig.json` (`allowJs`, `.next/dev/types/**`) and writes `apps/web/AGENTS.md` and `apps/cms/AGENTS.md` on first `dev` |
| The editable file list offers platform-owned files | `.agents/skills/fiducial-*/SKILL.md` is listed although `fid upgrade` overwrites it |
| The page picker mixes apps | it offers `apps/cms/src/app/keystatic/…/page.tsx` beside the site's pages |
| Nothing says when a declaration has no editor | `thesis.toml`, `protocol.toml`, `monitoring.toml`, `design-system.md` and the pipelines have no schema; a new capability can add a declaration that no client can edit, silently |
| The content model is read twice | `derive-cms.mjs` turns `content.toml`, `press/`, `messages/` and `settings.json` into three editor configs; a client that wants the same model must reimplement that reading |

The owner's direction: Studio becomes a separately developed product with its
own licence, hosted, with projects, controlled through GitHub. Products still use
it, and it must stay in step with the platform. Any capability or product can
extend it, and it must notice when the platform has grown something it cannot
edit yet.

## Decision

**This repository owns the contract, and only the contract.** Everything a
client needs to edit a product is open, versioned and tested here. No
client's code, plans or hosting lives here.

1. **The contract is versioned.** `GET /api/contract` returns
   `{ version, fid_version, routes, schemas, extensions }`. A client refuses a
   major version it does not know and says which `fid` it needs. The route table
   in `commands/studio.rs` is the declaration and `docs/studio/contract.md` is
   derived from it (a `fid context` block), so the two cannot drift.
2. **A remote client may reach the loopback server**, only when the product
   allows it: `[studio] origins = ["https://…"]` in `fiducial.toml`. Those
   origins get CORS with credentials off, and `Access-Control-Allow-Private-Network: true`
   on preflight. The token rule, the loopback `Host` rule and path confinement
   are unchanged. An origin not listed gets no CORS headers at all.
3. **Every declaration has an editor, or a named gap.** A capability's
   `capability.toml` gains `[[studio.editors]]`, one per declaration:
   `{ declaration, primitive, schema? }`, where `primitive` is one of the
   generic editors any client must implement (`toml-form`, `json-catalog`,
   `markdown-collection`, `markdown-toml-blocks`, `diagram`, `file`) or
   `extension` with a module path. `GET /api/coverage` (and `fid studio coverage`)
   lists every installed declaration with its editor or `missing`. A test here
   fails when a built-in capability declares something with no editor entry.
   `fid doctor` prints the product's own gaps as a warning, not a failure.
4. **Extensions are files the product owns.** A product or an external
   capability adds `studio/extensions/<id>/extension.json` (id, title, which
   declarations or paths it edits, entry module, the contract routes it calls)
   plus its ES module. `GET /api/extensions` lists them. The contract fixes what
   an extension may do: read and write through the same routes as any client.
   How a client sandboxes it is the client's concern.
5. **Schemas for every declaration.** `fid studio schema <name>` covers
   `fiducial`, `topology`, `thesis`, `protocol`, `monitoring`, `content`,
   `design` (the TOML blocks of `design-system.md`) and `pipeline`, each
   generated from the Rust types the CLI parses with, each with a freshness
   test.
6. **The content model is data.** `GET /api/content-model` returns the
   normalised model (collections, singletons, fields with kinds, locales, the
   press, messages and settings collections) that `derive-cms.mjs` already
   builds. The script is refactored to produce it once and derive the three
   editor configs from it. A client builds any editor's config from this; none
   re-reads the files.
7. **Preview works for every framework, in development only.** When `fid studio`
   starts a dev server it sets `FIDUCIAL_FRAME_ANCESTORS` to the allowed
   origins (the loopback origin it serves plus `[studio] origins`). Each
   framework's derived headers read it in development only, replacing
   `frame-ancestors 'none'` with that list and dropping `X-Frame-Options`.
   A production build never reads it, and the existing header-equality tests
   prove the production set is unchanged.
8. **The private workbench's editor is served by `fid`, never by a client.**
   Original documents are handled by code the owner can audit, from
   `127.0.0.1`, with `connect-src 'self'`. Its built assets are embedded in
   the binary. A client may link to it; it cannot host it. This replaces "phase
   2 as a Studio pane".
9. **Files carry an owner.** `GET /api/files` returns `{ path, owner, kind }`
   where `owner` is `product` or `platform` (from `fiducial.lock`) and `kind` is
   `declaration`, `derived`, `content` or `source`. Writes to `platform` or
   `derived` files are refused with the command that changes them instead.

## Why not the alternatives

- **Keep the client in this repository.** It would be MIT like everything here,
  which the owner does not want for the product, and a public client invites
  products to fork it rather than extend it.
- **Embed a client in `fid`.** The binary is MIT; embedding makes the client MIT
  too.
- **Let each client re-read the content files.** That is the second
  declaration of the content model this platform exists to remove.
- **Proxy the dev server through `fid studio` to dodge the frame headers.**
  Hot reload rides a WebSocket and absolute URLs; a proxy breaks one or the
  other per framework. A development-only header from a declared variable is
  smaller and testable.

## Consequences

- `packages/studio` leaves this repository once its replacement exists. It was
  published here under MIT from 2026-11-16; those versions stay MIT, and removing
  the directory does not change that.
- A client can be closed while every product stays editable by anyone willing to
  write a client: the contract, schemas, coverage and extension format are open.
- A capability author now has one more thing to declare. The test makes it
  impossible to forget.

## What this deliberately does not do

It does not specify any client's interface, hosting, accounts or licence. It
does not add a server-side store: the contract still edits files.

## Work packages (open side)

Each ends with passing tests, `fid context --check`, `fid docs --check`, and a
`SHIPPED.md` row.

| # | Package | Acceptance |
|---|---|---|
| O1 | Audit fixes: development frame-ancestors (all five frameworks), `apps/cms/tsconfig.json` committed in the shape Next writes, Next's generated `AGENTS.md` turned off in the web and cms templates (option name checked against current Next docs first), the dev command's `No projects matched` filter message | `verify-web-*.sh` start a dev server with the variable set and assert the header; a scaffolded product's tree is clean after `pnpm dev` in both apps |
| O2 | Contract version route, `[studio] origins`, CORS and Private Network Access | tests: listed origin gets headers, unlisted gets none, a missing token is still 401, a foreign `Host` is still refused |
| O3 | File owner and kind; refused writes to platform-owned or derived files | tests over a scaffolded product |
| O4 | Schemas for every declaration, with freshness tests | `fid studio schema <each>` and a stale-copy test per schema |
| O5 | `[[studio.editors]]`, `/api/coverage`, `fid studio coverage`, the built-in coverage test, the doctor warning | removing one editor entry fails the test, naming the declaration |
| O6 | Extension manifest format and `/api/extensions` | a fixture extension is listed; a malformed one is reported, not dropped |
| O7 | `/api/content-model`, covering every editor and variation: `keystatic`, `tina`, `pages`; local and `github` storage; one or many locales; collections, singletons, press, messages and settings; every field kind. `derive-cms.mjs` reads it | the three derived editor configs are byte-identical before and after; a fixture per editor and storage variation parses to the same normalised model |
| O8 | The `assets` capability (phase 1b of the workbench plan); content field kind `media` resolves to a declared asset id | as in that plan |
| O9 | Per-pull-request previews in `deploy`: a CI step uploads a preview version and reports its URL as a GitHub deployment | a fixture workflow derives; the URL is read back through the GitHub API in a test against a mock |
| O10 | The private workbench editor embedded in `fid` and served on loopback (phase 2 of the workbench plan) | CSP asserted; zero outbound requests in a browser test with the network blocked |
| O11 | **Next, after the first end-to-end onboarding: `fid` runs without a laptop.** The derive path builds for `wasm32` (and a container image of the real binary is published), so a client can run `fid new`, `fid add`, `fid derive` and `fid derive --check` itself. This replaces the temporary starter template repository, which exists only because a browser cannot run `fid new`. A spike comes first and decides WebAssembly, a container, or both | `fid new --shape site` is byte-identical to the local binary's; `fid derive --check` agrees on a real product |
| O12 | **The platform publishes what can be made.** Shapes and capabilities become a declared catalogue (today the only shape is a hard-coded `match` in `new.rs`), served as data by `GET /api/catalogue` and `fid new --list-shapes --json`, with the platform's own titles and descriptions. `fid new --shape` reads the same catalogue. A client shows what it finds and never hard-codes a shape | adding a shape or capability to the catalogue appears in the route with no client change; a test fails if `fid new --shape` accepts a shape the catalogue omits |
| O13 | **The platform describes a project.** `GET /api/project` and `fid project --json` return the normalised model: the apps (`[apps.<name>]`: framework, path, dev command, editor, deploy shape), the areas (each installed capability with its declarations, derived outputs, editor from the coverage map, freshness and what is missing), and what `fid add` could add next with the platform's own incompatibility reasons (`fid doctor`'s). A client shows projects as apps and areas and never infers them from folders | a fixture with two apps and several capabilities parses to the expected apps and areas; adding a capability changes the model with no client change; the reasons equal `fid doctor`'s |
