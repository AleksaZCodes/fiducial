# `fid studio` is a frozen editing contract; this repository ships no client

**Date:** 2026-11-28
**Status:** accepted
**Supersedes:** nothing (amends `2026-11-28-the-workbench-follows-the-platforms-shapes.md`: the private workbench's editor is served by `fid`, not by a client)

---

## Context

`fid studio` serves a token-guarded loopback API: the dashboard, files, a JSON
Schema per declaration, derive, and the product's dev server. A client of it
(a browser app, a desktop tool) is built outside this repository. An audit
against a freshly scaffolded `--shape site` product found three defects that
belong to the platform and not to any client:

| Found | Evidence |
|---|---|
| A previewed product is blank in a frame | the derived headers send `frame-ancestors 'none'` and `X-Frame-Options: DENY`; the browser refuses `http://localhost:3000/` inside any workbench |
| Starting the content editor dirties the repository | Next rewrites `apps/cms/tsconfig.json` (`allowJs`, `.next/dev/types/**`) and writes `apps/web/AGENTS.md` and `apps/cms/AGENTS.md` on first `dev` |
| `fid studio` found no client to serve | it looked for one inside this repository, which no longer ships one |

## Decision

1. **A dev server can be framed, in development only.** `fid-security` derives
   `framedBy(origins)` from the one header table. `fid studio` starts a dev
   server with `FIDUCIAL_FRAME_ANCESTORS` set to its own loopback origins, and
   Next, React Router and TanStack Start read it only under their dev flag. A
   production build never reads it. Anything that is not a plain list of origins
   (a `;`, a `,`, a newline) leaves the production headers untouched.
2. **Starting the editor leaves the tree clean.** Next's own `AGENTS.md` is
   turned off, and the CMS tsconfig carries what Next would otherwise rewrite.
3. **`fid studio` serves a client only when given one** (`--app` or
   `FID_STUDIO_APP`). This repository ships none.
4. **The contract is frozen here.** No further `fid studio` routes, schemas,
   catalogues or extension formats are planned in this repository. A client that
   needs more builds it on its own side.
5. **The private document workbench's editor is served by `fid`, never by a
   client.** Original documents are handled by code the owner can audit, from
   `127.0.0.1`, with `connect-src 'self'`.

## Why not the alternatives

- **Ship a client in this repository.** A bundled client would be the one clients
  are measured against, and the contract would bend to it.
- **Proxy the dev server through `fid studio` to dodge the frame headers.** Hot
  reload rides a WebSocket and absolute URLs; a proxy breaks one or the other per
  framework. A development-only header from a declared variable is smaller and
  testable.

## Consequences

- Any client can be written against the routes as they are; none is privileged.
- SvelteKit's headers are hand-written and are not relaxed for development.

## What this deliberately does not do

It does not specify any client's interface, hosting or accounts. It does not add
a server-side store: the contract edits files.
