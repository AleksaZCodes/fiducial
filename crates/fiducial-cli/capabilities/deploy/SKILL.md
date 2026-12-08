# Deploy capability

> Installed by `fid add deploy`. Generates a wrangler config from
> `[adapters]` + `[deploy]` in `fiducial.toml`.

## Why this exists

`wrangler.toml`'s bindings were a fact declared twice. `[adapters] database =
"d1"` already says the product wants D1, and `D1Database` already reads a
fixed `env.DB` — so a hand-written `[[d1_databases]]` block with `binding =
"DB"` restates what the platform already knows.

It was restated *wrongly*: the `worker-cloudflare` template shipped commented
examples binding `MY_DB` and `MY_BUCKET`, while every adapter reads `DB` and
`BUCKET`. A product following the template's own example got a Worker that
threw on its first query.

## The split

| Derived from `[adapters]` | Declared in `[deploy]` |
|---|---|
| which binding blocks exist | the D1 database id (`wrangler d1 create`) |
| each binding's **name** (`DB`, `BUCKET`, `QUEUE`) | the R2 bucket name |
| which secrets to name in a comment | the queue name, the route, `compatibility_date` |

`[deploy]` holds what only your Cloudflare account knows. Everything implied
by a vendor selection is generated around it.

## The loop

```toml
# fiducial.toml
[adapters]
deploy   = "cloudflare"
database = "d1"
storage  = "r2"

[deploy]
compatibility_date = "2025-01-01"
d1_database_id     = "…"   # from `wrangler d1 create`
r2_bucket_name     = "…"   # from `wrangler r2 bucket create`
```

```sh
fid derive           # writes apps/worker/wrangler.toml
fid derive --check   # CI gate: fails if stale or hand-edited
wrangler deploy
```

Change `storage` to `none` and the `[[r2_buckets]]` block disappears on the
next derive. That is the point: one selection, one place.

## How the deploy runs — prefer Workers Builds

`wrangler deploy` from a laptop is the escape hatch, not the mechanism. It needs
a credential wherever it runs, and a deploy whose inputs are one machine's
environment is a deploy nobody can review or reproduce — principle 4.

**[Workers Builds](https://developers.cloudflare.com/workers/ci-cd/builds/) is
the default to reach for.** Cloudflare's own CI: connect the repository to the
Worker and a push to the production branch builds and deploys it. The reason it
wins is not convenience, it is that there is no credential to place anywhere —
from its configuration docs:

> By default, Cloudflare will automatically generate an API token for your
> account when using Workers Builds, and continue to use this API token for all
> subsequent builds.

So no `CLOUDFLARE_API_TOKEN` in a CI secret store, in a container, or on a
laptop. It also gives Preview URLs for non-production branches and build status
as pull-request comments. The free plan allows 3,000 build minutes a month and
one concurrent build; a web product of this shape builds in well under a minute.

Settings, for a product of this layout:

| Setting | Value |
|---|---|
| Root directory | `apps/web` (the shape's Worker; blank for `shape = "worker"`) |
| Build command | `pnpm install && pnpm run build` |
| Deploy command | `npx wrangler deploy` |

**The dashboard's Worker name must equal `name` in the wrangler config at that
root directory, or the build fails.** Since `name` is derived from the product
name, that is what to type.

### What this costs, honestly

Connecting the repository is **dashboard-only** — every documented path is
Settings → Builds → Connect, and there is no wrangler command, API call or
config field for it. So the connection itself is vendor-dashboard state, which
is exactly what principle 4 objects to, and this capability cannot derive it or
check it. What it can keep in the repository is everything the build *runs*: the
wrangler config, the scripts, the lockfile. That is the trade — one unreviewable
click, in exchange for no credential anywhere.

Reach for `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID` in the environment
when Workers Builds cannot be used: a self-hosted Git provider, a provider it
does not support, or a deploy that must run from a sandbox. Wrangler reads both
without a `wrangler login`. Such an environment also needs egress to
`api.cloudflare.com`, and `WRANGLER_SEND_METRICS=false` — a blocked
`sparrow.cloudflare.com` (telemetry only) reports as the same `fetch failed` as a
real failure and sends you after the wrong thing.

## What is being deployed — `shape`

Three things get deployed to Cloudflare and they are not the same artifact.

| `shape` | What it is | `main` | Config lives at |
|---|---|---|---|
| `worker` (default) | a standalone Worker at `apps/worker/` | `src/index.ts` — a source file this repo wrote | `apps/worker/wrangler.toml` |
| `sveltekit` | `apps/web` **is** the Worker, via `@sveltejs/adapter-cloudflare` | `.svelte-kit/cloudflare/_worker.js` — *build output* | the product root |
| `nextjs` | `apps/web` **is** the Worker, via `@opennextjs/cloudflare` | `.open-next/worker.js` — *build output* | `apps/web/wrangler.jsonc` |

### `nextjs`

Set `shape = "nextjs"` and point `pipelines/deploy.toml`'s `outputs` at
`apps/web/wrangler.jsonc`. Assets default to `.open-next/assets` bound as
`ASSETS`, and the name defaults to the product name, as for `sveltekit`.

The capability derives the wrangler config and nothing else. The product still
adds, in `apps/web`:

```sh
pnpm add @opennextjs/cloudflare
pnpm add -D wrangler
```

an `open-next.config.ts` containing `defineCloudflareConfig()` from
`@opennextjs/cloudflare`, and two scripts:

```json
"preview": "opennextjs-cloudflare build && opennextjs-cloudflare preview",
"deploy":  "opennextjs-cloudflare build && opennextjs-cloudflare deploy"
```

**Run that second one as `pnpm run deploy`, never `pnpm deploy`.** `deploy` is
one of pnpm's own subcommands, so pnpm handles it itself and the script is never
reached:

```sh
pnpm -C apps/web deploy              # ERR_PNPM_NOTHING_TO_DEPLOY — builds nothing
pnpm --filter @p/web deploy          # ERR_PNPM_INVALID_DEPLOY_TARGET
pnpm -C apps/web run deploy          # the script
```

Both wrong forms exit in under a second with a message that reads as a
configuration complaint rather than "your script did not run", which is how
`aleksa.works` carried a documented deploy command that had never deployed
anything. The script keeps the name `deploy` — that is what Workers Builds and
every other runner expects — so it is the *invocation* that needs `run`.
`preview` is not a pnpm subcommand and needs nothing.

`.open-next/` and `.wrangler/` are build output and are gitignored in a new
product; ignore them in `biome.json` too, or the linter walks the bundle.

No `route` is written unless `[deploy] route` is declared, so a first deploy goes
to `workers.dev` and attaching the domain is a deliberate edit.

### A zone route and a custom domain are different things

`route` alone renders wrangler's **`route`**, a *zone* route: it matches traffic
already arriving at Cloudflare and creates no DNS record. The hostname must
already have a proxied record, and `wrangler deploy` will not make one — against
a registrar's parked apex it fails with `code: 100117`.

`custom_domain = true` renders the form that makes Cloudflare create the record
and issue the certificate itself:

```toml
[deploy]
route         = "aleksa.works"
custom_domain = true
workers_dev   = true
```

```jsonc
"routes": [{ "pattern": "aleksa.works", "custom_domain": true }],
"workers_dev": true
```

For a product whose Worker **is** the site — `sveltekit` and `nextjs` — the
custom domain is nearly always what is meant. It was inexpressible until this
field existed, so `aleksa.works` hand-edited its derived `wrangler.jsonc` to get
one, which is the single thing this capability exists to prevent.

`workers_dev` is declarable because **declaring any route flips wrangler's
default for it to off**, silently, taking down the URL a deploy gets checked
against. Undeclared, it is omitted rather than written `false` — saying nothing
and saying no are different.

The apex must be empty before the first custom-domain deploy. A registrar's
parking CNAME is enough to fail it.

Before `shape` existed this capability could only describe the first one, so
installing it on a SvelteKit product wrote an `apps/worker/wrangler.toml`
describing nothing the product runs while the real config stayed untracked.
That is worse than not running it, and it is why one product declared
`[adapters] deploy = "cloudflare"` and deliberately did not install this
capability.

An unknown `shape` is an error naming the value, not a silent fall back to the
default — a typo would otherwise generate a perfectly valid config for the
wrong thing.

`main` is **not** seeded into `[deploy]`. It defaults to whatever the declared
shape implies, so changing `shape` moves the entrypoint with it. Declare it
only to override.

```toml
[deploy]
shape              = "sveltekit"
name               = "upoznaj-biznis"
compatibility_date = "2026-08-31"
compatibility_flags = ["nodejs_compat"]
observability      = true
vars               = { SPOTS_DEFAULT = "14" }

# Namespaces no `[adapters]` contract covers. The id is load-bearing: point a
# deploy at a different one and the data is silently gone rather than missing.
[[deploy.kv_namespaces]]
binding = "SPOTS"
id      = "a6a236c7ea344ddca04548dd4c90fb44"

# Classes this Worker exports and binds (SQLite-backed, as the free plan
# requires). `RealtimeDO` is `@fiducial/realtime`'s broadcast/presence room;
# re-export it from `main` (`export { RealtimeDO } from "@fiducial/realtime/durable-object"`).
[[deploy.durable_objects]]
binding = "REALTIME"
class   = "RealtimeDO"
```

```toml
# pipelines/deploy.toml
outputs = ["wrangler.jsonc"]
```

`assets_directory` (default `.svelte-kit/cloudflare`) and `assets_binding`
(default `ASSETS`) are there for a product that moved them; a product that has
not declares neither.

### A static site with one dynamic route

The `astro` shape serves `dist/` as files and runs no code. A site with one
dynamic path (a counter, a form handler) names a Worker and the path it runs:

```toml
[deploy]
shape            = "astro"
main             = "worker/index.ts"   # the Worker's entry
run_worker_first = ["/api/*"]          # only these paths run it

[[deploy.kv_namespaces]]
binding = "SPOTS"
id      = "…"
```

Every other request is a file, served without waking the Worker, so a page view
costs nothing. `run_worker_first` without a `main` is refused: a path with
nothing to run is a typo, not a setting.

## Several units on one domain — `[hosts]` and `[[mounts]]`

A product that declares `[hosts]` and `[[mounts]]` stops being one Worker. Each
`[apps.<name>]` becomes a **unit** with its own Worker config
(`apps/<name>/wrangler.jsonc`), and the mounts say which unit answers which
address. Nothing declared means one host, one root mount and the one unit it
always was, and every file derives byte for byte as before.

```toml
[deploy]
zones = ["aleksa.works"]

[hosts]
main   = "aleksa.works"
gifts  = "from.aleksa.works"
spaces = "*.aleksa.works"

# A host is a string, or a table that also says how far it is reached.
# `reach = "lan"` is served on the deploy target's own network, addressed by
# name, never by a fixed IP; `"public"` (the default, and what a string means)
# needs public ingress on a self-hosted target. On Cloudflare every host is
# public natively.
[hosts.school]
name  = "school.local"
reach = "lan"

[apps.gift]
framework = "astro"
trust     = "isolated"

[apps.spaces]
framework        = "astro"
trust            = "isolated"
provisions_hosts = true

[[mounts]]
host = "gifts"
path = "/to"
app  = "gift"
```

A host is a literal name or `*.` and one label. A mount is a host, a path
pattern of literals and `*` (exactly one segment), and the unit that answers it
and everything under it. A unit receives the full path, never a stripped one.
The most specific mount wins: host first, literal before wildcard, then at the
first differing segment a literal beats `*`, and a longer pattern beats its
prefix. A path no mount covers on a declared host is a 404.

`fid derive --ownership` prints the table, with what each mount shadows, and
`fid derive --resolve from.aleksa.works/to/alex/card` names the unit that
answers a URL. `fid dev` runs every unit locally on `<host>.localhost` through
the same dispatcher the deploy uses.

### What is derived

| From | To |
|---|---|
| mounts and `calls` | a router module per unit (`address.generated.ts`) holding the patterns the unit must reserve, so a route inside another unit's mount is a `--check` failure rather than a silent shadow |
| hosts, `trust` and `calls` | `connect-src` from the units a unit calls, `frame-ancestors` and CORS from the units that call it (credentialed only between shared units), and a cookie `Domain` only when shared units on different hosts need it |
| mounts | per-unit routes and custom domains; `H/p` and `H/p/*`, never `H/p*`, because Cloudflare allows `*` only at the start of a host or the end of a path |
| `calls` | service bindings (`SVC_<UNIT>`) |
| a `*` inside a path | one generated dispatch Worker (`deploy/dispatch/`), because no route can express it |
| a `*.` host | a wildcard route, and a note that the proxied wildcard DNS record must exist |
| `provisions_hosts` | see below |

An `isolated` unit gets none of the product's shared resources, secrets or
session cookie. `trust` decides what is shared, not who may talk: `calls` is
wiring.

`[deploy] zones` lists the Cloudflare zones in the account. A route needs its
zone's name, and a hostname's zone cannot be guessed from the name alone.

### What `fid derive --check` refuses

1. Two mounts on one address, a declared host with no mount.
2. A route of a unit that falls inside a more specific mount of another unit.
3. A mount or `calls` naming an undeclared host or unit.
4. A cookie `Domain` that would also cover an isolated, wildcard or provisioned
   host; the message names both sides.
5. More than one unit with `provisions_hosts`.
6. A provisioning unit that never calls `provisionable(`.
7. Any derived file that no longer matches its sources.

Next.js, SvelteKit and Astro units have their routes enumerated from files. A
React Router, TanStack Start or Hono unit gets the runtime reserved patterns
only, and `fid doctor` says which check was skipped.

### Hosts the product does not declare

`provisions_hosts = true` on one unit says its customers bring their own
hostnames. It is a grant, so three things come with it:

- `provisionable(hostname)` in the unit's address module returns false for a
  declared domain, any name under or above one, an IP address and anything that
  is not a hostname. The unit **must** call it before it registers a name, and
  `--check` fails when nothing in the unit does.
- `runtimeOriginAllowed(origin, registered)` accepts an origin only if it is
  `https`, passes `provisionable` and the unit's own registry knows it. Units
  that call or are called by the provisioner get it too, because their CORS and
  CSP lists cannot name hosts that do not exist yet.
- Cloudflare for SaaS custom hostnames in the zone, a `*/*` route to the unit,
  and a **required secret**: `CLOUDFLARE_API_TOKEN`, created by you, scoped to
  that zone, with *Zone > SSL and Certificates > Edit* (and *Zone > Workers
  Routes > Edit* only if the same token deploys routes). The generated config
  names it and the `wrangler secret put` line. Fiducial never creates, stores
  or reads it. The proxied fallback origin record and the zone's fallback
  origin setting are dashboard state wrangler cannot create; a note says so.

Cloudflare's `*.example.com` matches hosts of any depth, so a unit on a
wildcard host must refuse hosts its address module does not own.

### Does this section get its own unit?

Default to **no**: a section stays in the unit it is in. Ask four questions of
the section, and answer each yes or no.

1. **Release cadence.** Does it need to ship on a different schedule, or by a
   different person, than the rest?
2. **Heavy dependencies.** Does it pull in dependencies, or a bundle size, that
   the rest should not pay for?
3. **Untrusted code or secret isolation.** Does it run code you do not control,
   or hold a secret nothing else may read? A yes here is `trust = "isolated"`.
4. **Incompatible stack.** Does it need a framework or runtime the rest cannot
   use?

All four no: it stays in its unit, and a path in that unit's own routes is the
whole change. Any yes: give it a unit and a mount, and write down which
question it answered. Only a yes to the third question needs `isolated`; the
other three can stay `shared`.

## TOML or JSONC — the output path decides

A path ending `.json` or `.jsonc` is written as JSONC, anything else as TOML.
Both are formats wrangler reads, and which one a product wants is not derivable
from anything else — a SvelteKit app scaffolded by `create-cloudflare` already
has a `wrangler.jsonc`, and two configs in two formats disagreeing is exactly
the failure this capability exists to end.

## Cron triggers

`[deploy] crons` declares the scheduled triggers this Worker runs on:

```toml
[deploy]
crons = ["0 2 * * *", "*/30 * * * *"]
```

The expressions follow Cloudflare's cron syntax (UTC). Each one becomes a
`scheduled` event the Worker handles. They are emitted as `triggers.crons` in
the generated config — a declaration in one file, not a hand-added section in
another.

## `vars` are plain text, and only plain text

`[deploy] vars` is for non-secret configuration — a default count, a feature
name, an environment label. It lands in the generated config in the clear,
which is why it is the wrong home for anything you would not paste into a pull
request. Those are secrets; see below.

`FIDUCIAL_PRODUCT` is always emitted, naming the product a running Worker
belongs to.

## Secrets are named, never written

An adapter that needs a secret (`turnstile` → `TURNSTILE_SECRET_KEY`,
`supabase` auth → `SUPABASE_URL`, `SUPABASE_ANON_KEY`) gets a comment naming
it and the `wrangler secret put` line to run. Values never enter the
generated file — a file in the repository is the one place a secret must not
be.

Secrets the product's own code reads that no adapter implies are declared by
name in `[deploy] secrets`:

```toml
[deploy]
secrets = ["PAYLOAD_SECRET", "BACKUP_TOKEN"]
```

Each name appears in the same comment block as the adapter-implied secrets.
Never put a value here — only the name.

## Validation

`fid derive` fails, naming the field, when:

- `compatibility_date` is missing — pin one; a date that moves changes
  runtime behaviour under a product that did not ask it to
- a `REPLACE_…` placeholder survived for a vendor the product **actually
  selected** (an id is only demanded when its vendor is in `[adapters]`)

## Note on the generated config

`fid add deploy` takes ownership of the path in `pipelines/deploy.toml`
`outputs`: it becomes a derived artifact, tracked in `fiducial.lock` and regenerated on every
`fid derive`. Any hand edits there are lost. Put what you were editing into
`[deploy]` instead — if it does not fit, that is a gap in the declaration
worth reporting rather than working around.

## Workers, never Pages

Every Fiducial project deploys to Cloudflare Workers; a static site is a Worker
with static assets. Do not create a Cloudflare Pages project or run any
`wrangler pages` command: it is not a supported target, and it rewrites the
project's wrangler config behind `fid derive`'s back.
