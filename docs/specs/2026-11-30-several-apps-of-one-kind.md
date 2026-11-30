# Several apps of one kind: `fid add app <kind> --name <dir>`

**Date:** 2026-11-30
**Status:** accepted; phases 1 and 2 built in 0.44.0
**Builds on:** `2026-11-13-one-product-many-shapes.md` (`[apps.<name>]` declares each app's choices)

---

## Context

`[apps.<name>]` already lets a product declare several apps with different
frameworks, but every web capability writes its app to the one directory
`apps/web/`, and every pipeline derives into it. A product could not hold two
Next sites, or a Next site beside an Astro docs site: the second `fid add app`
answered "already installed", and nothing derived for an app outside
`apps/web/`.

## Decision

1. **`fid add app <kind> --name <dir>` writes the app to `apps/<dir>/`** and
   records `[apps.<dir>] framework = "<framework>"` in `fiducial.toml`. Without
   `--name` nothing changes: the first web app is `apps/web/`, the API
   `apps/api/`, and so on. `apps/web/` stays the primary app: the one the deploy
   shape, the design system and the editor are derived for.
2. **A named app gets the kind's app files and nothing else.** Its templates are
   the capability's `apps/web/` files (and the `for/<capability>/apps/web/`
   files of capabilities already installed), rewritten to `apps/<dir>/`, with
   the package named `@<product>/<dir>`. Each file is recorded in
   `fiducial.lock` under its new path, so `fid upgrade` and ownership treat it
   like any other platform file. The capability's pipelines, skill and config
   patch are not installed a second time.
3. **The name is checked before anything is written.** Lowercase letters,
   digits and dashes, starting with a letter; not a directory that exists; not
   a name another kind uses by default (`web`, `api`, `worker`, `desktop`,
   `mobile`, `cms`).
4. **Derive writes the product's facts into every app.** After the pipelines
   run, each output under `apps/web/` is also written into every named app that
   renders pages:
   - `src/generated/**` (messages, content, legal, SEO, brand, flags…) to the
     same path in the app;
   - the public directory (`public/`, or `static/` for SvelteKit) to the app's
     own public directory;
   - anything else (framework-specific files such as `tokens.css`) only into an
     app of the same framework as `apps/web/`.
   The copies are derived artifacts, recorded and checked by
   `fid derive --check` like the originals.

## Not yet (phase 3)

- Security headers for a named app of a different framework than `apps/web/`
  (an app of the same framework gets the same headers file).
- Deploying each named app as its own Worker (`[deploy]` is per product today;
  a named app is built but not deployed by the derived config).
- A content editor per app (`[apps.<dir>] editor`): the editor still serves
  `apps/web/`.
- Removing a named app (`fid remove app <dir>`).

## Why not the alternatives

- **Generalise every capability to take a directory.** Ninety-odd files name
  `apps/web/`; the facts they write are the product's, not the app's. Copying a
  derived fact into each app keeps one declaration and one derivation, and
  touches only install and derive.
- **One app per kind, forever.** Two sites of one product (a marketing site
  and a docs site, a store and an admin) is common, and the `[apps]` model
  already names them.
