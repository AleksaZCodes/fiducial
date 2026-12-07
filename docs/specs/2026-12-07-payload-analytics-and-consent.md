# A database-backed CMS, analytics and consent

**Date:** 2026-12-07
**Status:** accepted; built (0.47.0)
**Builds on:** `2026-11-13-one-product-many-shapes.md` (the file-based editors), `2026-11-05-next-on-cloudflare-is-a-deploy-shape.md` (`shape = "nextjs"`)

---

## Context

Keystatic, Tina and Pages CMS edit files, which is why they are the default and
why `fid derive --check` can hold them. A site that takes form submissions or
orders needs content that is a database: rows written by strangers, at any
hour, that no commit can carry. `STACK.md` held Payload as a Candidate for that
row. Traffic analytics had no contract at all, and the `legal` capability
shipped a cookie banner whether or not anything on the page needed one.

The decisions were made in November for a client site and are recorded here
without the client. The domain capabilities built on top of `payload` (a
catalog, orders) are not part of this repository; they are external
capabilities (`docs/specs/2026-09-15-external-capabilities.md`), and nothing
here names them.

`2026-11-13-one-product-many-shapes.md` says not to adopt "a hosted CMS with its
own database", because `fid derive --check` cannot check a database. That stays
right about content that could be files. It does not cover transactions: the
derive gate still holds every fact the site is *built* from (brand, locales,
legal, routes), and the rows are data, not declarations.

## Decisions

The numbers are the ones the code and the capability skills cite. They keep
the November numbering; the gaps are decisions about the domain capabilities,
which are recorded with them. D27 is new: it replaces a `Pages` collection
that named every block in the November branch.

**D1 · Payload 3 is the CMS where content is a database.** It runs on Workers
with D1 (`@payloadcms/db-d1-sqlite`, reading the `DB` binding the deploy
capability already derives) and R2 (`@payloadcms/storage-r2`, the `BUCKET`
binding), modelled on Payload's official `with-cloudflare-d1` template and
deployed through the existing `shape = "nextjs"` path. It needs the paid Workers
plan for CPU time.

**D3 · Next.js with Payload for a site whose content is a database; files stay
the default.** An Astro front end reading Payload's API is possible later and
changes no data model, because the model lives in Payload collections and not
in the Next app.

**D5 · Auth is Payload's built-in auth, staff only.** No public sign-up and no
customer collection. Better Auth is deferred until a product has customers who
log in.

**D6 · Payload access control calls `can()` from `@fiducial/identity`.** Three
Payload roles map onto the existing model with no change to it:

| Payload role | Principal | Resource | Role |
|---|---|---|---|
| owner | `{ kind: "user", id }` | `{ kind: "platform" }` | `owner` |
| staff | `{ kind: "user", id }` | `{ kind: "platform" }` | `member` |
| read-only API key | `{ kind: "service", id }` | `{ kind: "platform" }` | `viewer` |

Grants are built in memory from the Payload user document, whose `role` field is
the single declaration, so no grants table is created in D1.

**D10 · Performance is part of the capability.** Server components by default.
Pages are statically rendered where their inputs allow and otherwise served from
OpenNext's incremental cache in R2, revalidated per page from Payload
`afterChange` hooks, never by a blanket TTL. Images live in R2 and are resized
by Cloudflare Images with explicit `sizes`. Target: Lighthouse mobile ≥ 90,
measured against a Workers preview.

**D13 · Scheduled work and secret names are declarable.** `[deploy] crons`
(emitted as `triggers.crons`) and `[deploy] secrets` (names only, listed beside
the `wrangler secret put` lines, never values). The nightly D1 export to R2 and
analytics retention both need the first. With an address space declared
(`2026-12-07-address-space.md`), crons belong to the unit that declares them and
are not copied into the others.

**D15 · The default site sets nothing that needs consent, so it ships no
banner.** No non-essential cookies and no third-party scripts. Strictly
necessary storage is enumerated: the staff auth cookie, and whatever a domain
capability declares (a cart in local storage, say). Embedded maps and videos are
click-to-load.

**D16 · `analytics` is a capability whose contract takes many providers at
once.**

```toml
[analytics]
providers = ["first-party", "cloudflare-web-analytics"]
retention_days = 396
```

Site code calls `track(event)` and `pageview(ctx)` and nothing else. Providers
are a list, not an `[adapters]` vendor string, because several run together: the
generated factory fans out and isolates each failure. Each provider's secrets, the retention trigger and `ANALYTICS_CRON_SECRET` are derived into the deploy config from the registry, so `[deploy]` never restates them.

**D17 · The contract lives in TypeScript; the provider registry lives in Rust.**
`packages/adapters/src/analytics.ts` holds the interface, the event union and the
provider classes. `crates/fiducial-cli/src/analytics.rs` holds `PROVIDERS`: id,
`requires_consent`, default, the secrets each reads and what it stores. The CLI,
`fid doctor` and the generated legal wording read `requires_consent` without
`node_modules`, so it is declared once, in Rust, and a test holds the two lists
equal.

**D18 · The event schema is a declaration.** `page_view`, `cta_click`,
`add_to_cart`, `checkout_start`, `quote_request` and `order_submitted` are
seeded; a product adds its own names in the same block.

**D19 · The first-party provider writes nothing to the visitor's device.** A
`POST` to `/api/e` writes one row. `visitor_hash = HMAC-SHA-256(secret,
UTC date + ip + user agent)`, truncated to 128 bits; the raw IP is never stored
or logged, and yesterday's hashes become unlinkable by arithmetic, with no salt
to rotate.

**D20 · UTM capture is strictly necessary session storage.** Landing path, UTM
parameters and referrer host go into `sessionStorage` at landing and ride along
with every event.

**D21 · `consent` is a separate, opt-in capability that requires `legal`.** The
banner, the footer preferences link and `generated/consent.ts` move out of
`legal`, which keeps the words. Cookieless providers are never gated behind it.

**D22 · Enabling a `requires_consent` provider without `consent` is a
configuration error.** The analytics pipeline fails and `fid doctor` reports
it. `meta-pixel-capi` is the first provider it applies to.

**D24 · Retention is declared once and enforced by a cron.** `[analytics]
retention_days` derives the scheduled delete and the retention sentence in the
privacy notice together.

**D25 · The legal wording is derived from `[analytics]` and the registry, and
is not legal advice.** The privacy and cookie pages say, in every declared
locale, that no cookies are used for analytics, how visits are counted, which
providers are enabled and how long data is kept. RS gains a distance-selling
page citing *Zakon o zaštiti potrošača*. Every generated page carries the
review marker: generated, not lawyered, to be checked by a lawyer before it is
published.

**D26 · The Payload CLI runs on native Node.** `generate:types` and
`generate:importmap` run through a 20-line resolve hook with
`--disable-transpile` instead of Payload's bundled tsx, so both outputs are
gated pipeline artifacts. The Node floor is 22.18 and product `tsconfig.json`
sets `erasableSyntaxOnly`.

**D27 · Page blocks come from one list.** `Pages` takes its blocks from
`src/payload/blocks/index.ts` (`pageBlocks`, `[Hero, Faq]` by default), and
`BlockRenderer.tsx` renders them. A capability that adds blocks supersedes those
two files, not the `Pages` collection.

## Not adopted

- `@payloadcms/plugin-ecommerce`: Beta, a required `customers` collection, and
  the D1 adapter's no-op transactions with an open data-loss report on array
  updates (payload#15219, #14766). Re-evaluate when it leaves Beta and D1 batch
  support lands.
- Card payments stay a Gap in `STACK.md`.

## Open

- Payload's admin has no Serbian (`@payloadcms/translations` ships `hr`, not
  `sr`); the fix is upstream.
- Lighthouse numbers and a live D1 backup need a Workers preview with real
  bindings.
- `payload` installs into `apps/web`; a named app (`[apps.<name>]`) is not
  supported yet.
- ~~CI builds a Payload product without `analytics`.~~ Done 2026-12-07 (0.48.0):
  `@fiducial/adapters` 0.5.0 is on npm and `scripts/verify-payload.sh` adds
  `analytics`. That run also found pnpm 11 rewriting the product's
  `pnpm-workspace.yaml` for a same-day `@fiducial/*` release. The scaffold now
  exempts that scope.
- The Payload D1 adapter reads `process.env.DB`. OpenNext puts only string
  variables there, so the binding is expected to come from
  `getCloudflareContext()`, as the backup and analytics routes now do. This
  needs a Workers preview with real bindings to settle.
