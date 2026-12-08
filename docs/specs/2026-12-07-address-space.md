# The address space: hosts, mounts and deployable units

**Date:** 2026-12-07
**Status:** accepted; built (all five phases)
**Builds on:** `2026-11-13-one-product-many-shapes.md` (`[apps.<name>]`), `2026-11-30-several-apps-of-one-kind.md` (apps beside `apps/web/`), `2026-11-05-the-deploy-is-cloudflares-ci-and-a-custom-domain-is-declarable.md` (`[deploy] route`)

---

## Context

A product's `[deploy]` names one `route`, so the product is one Worker on one
domain. `[apps.<name>]` already declares several apps and writes the product's
facts into each (0.44.0), but "deploying each named app as its own Worker" was
left unbuilt, and nothing says which app answers which URL. Security headers,
the deploy config and local development each assume the one app. Splitting a
section of a site into its own deployment (a gift engine under `/to`, a
user-spaces app under `*.example.com`) means editing a route glob, a
service binding, a CSP and a dev script by hand, and they drift.

## What already exists, and the mapping

| Concept in the brief | Already in Fiducial | Decision |
|---|---|---|
| Unit ("an independently deployable piece built by a capability") | `[apps.<name>]`: a named app in `apps/<name>/`, built with a `framework` that one capability installs | **Extend `[apps.<name>]`.** `capability = "web-astro"` in the brief is `framework = "astro"` here. A unit's id is its app name. New fields: `trust`, `calls`, `provisions_hosts`. |
| Host | `[deploy] route`, `[deploy] host` (compose), `[brand]` site URL | **New `[hosts]`**: id → name, vendor-neutral. With none declared the default host is the domain of `[deploy] route`, so nothing existing moves. |
| Mount | none (`run_worker_first` is Cloudflare-only path syntax) | **New `[[mounts]]`**: `host`, `path`, `app`. |
| Per-unit deploy | none; `[deploy]` is per product | `fid-deploy` writes one Worker config per unit when an address space is declared. `[apps.<name>.deploy]` holds what only that unit owns. |
| Security headers | `fid-security` renders one header table per framework file | Same table; the CSP `connect-src`/`frame-ancestors`, CORS origins and cookie scope are derived per unit from hosts and trust. |
| Executors | `fid-deploy`, `fid-security` in `commands/derive.rs`; `security.rs` | There are no `fid-deploy` or `fid-security` crates; they are executors of `fiducial-cli`. The resolver lives in `address.rs` beside them. |
| `fid dev` | none (`fid studio` previews through a loopback contract) | New `fid dev`. |

The brief's `[[host]]`/`[[unit]]` shape is spelled in this repository's
conventions: a keyed table for named things (`[adapters]`, `[apps.<name>]`), an
array of tables where the thing has no natural key (`[[mounts]]`).

```toml
[hosts]
main   = "aleksa.works"
gifts  = "from.aleksa.works"
spaces = "*.aleksa.works"

[apps.web]
framework = "astro"

[apps.gift-engine]
framework = "astro"
trust     = "isolated"

[apps.spaces]
framework        = "astro"
trust            = "isolated"
provisions_hosts = true

[[mounts]]
host = "gifts"
path = "/to"
app  = "gift-engine"
```

## Decisions

1. **One resolver.** `address::Space::owner` is the only implementation of
   precedence in Rust. The generated TypeScript (per-unit router module and the
   dispatch Worker) is one source string rendered from the same table, and a
   test runs it under Node against the Rust resolver over a corpus of requests.
2. **Normalization is part of the rule.** Query and fragment dropped, repeated
   slashes collapsed, `.` and `..` resolved (`%2e` is a dot), trailing slash not
   significant, case-sensitive. A request cannot reach `/admin` as
   `/to/%2e%2e/admin`.
3. **Precedence** is host first (literal before wildcard, and a literal host
   that matches owns every path of its own, mounted or not), then the pattern
   order of the brief: at the first differing segment a literal beats `*`; a
   prefix loses to the longer pattern. Two mounts never tie; identical ones are
   an error.
4. **The default space is not declared.** No `[hosts]` and no `[[mounts]]`
   means one host, one root mount, one unit, and every executor takes the path
   it took before. A snapshot of 501 files across five product shapes and
   `examples/sensor-stick` (`tests/golden/address-default.txt`) pins that.
5. **Invariant 2** compares a unit's enumerated routes with the other units'
   mounts. A route falls inside a mount when that mount covers every request the
   route matches and wins against the unit's own covering mounts. Astro,
   Next.js (app router) and SvelteKit enumerate their routes from files; React
   Router, TanStack Start and Hono do not, so they get the runtime reserved
   patterns only, and the doctor says which check was skipped.
6. **Cookie scope** is host-only unless shared units on more than one host need
   the session cookie. Then the `Domain` is the longest common parent of those
   hosts, and the check fails, naming both sides, if that domain would also
   cover a host served by an isolated unit, any wildcard host, or the
   provisioning unit's hosts.
7. **`calls`** is service-binding wiring and CORS/CSP wiring; trust decides what
   is shared, not who may talk. An isolated unit gets no shared resource
   binding, no shared secret and no shared session cookie.

## Vendor facts checked against current Cloudflare documentation (2026-12-07)

- A route wildcard is `*` only, at the start of the host or the **end of the
  path**; `example.com/to/*` is not documented to match `example.com/to`, and
  `example.com/to*` matches `/tomato`. The adapter therefore writes `H/to` and
  `H/to/*` for a subtree, never `H/to*`.
- When several routes match, "the most specific route pattern wins".
- A Route takes precedence over a Custom Domain on the same hostname. A Custom
  Domain cannot be a wildcard and takes every path of its hostname.
- `services = [{ binding, service }]` is a service binding; `wrangler dev -c a
  -c b` runs several Workers, the first config being primary and the rest
  reachable only through bindings (marked experimental by Cloudflare).
- Customer-owned hostnames: Cloudflare for SaaS custom hostnames,
  `POST /zones/{zone_id}/custom_hostnames` with `hostname` and `ssl`, a proxied
  fallback origin record, and one `*/*` Worker route in the SaaS zone. The
  token needs zone-level SSL and Certificates write (the dashboard says
  "Edit"), plus Workers Routes edit if routes are also deployed with it.

## Build plan

1. Core model, defaults, validation, invariants 1, 3, 5, 7, ownership table,
   the resolver, and the golden snapshot.
2. Router reserved-pattern modules, invariant 2, security derivations and
   invariant 4.
3. Cloudflare multi-unit adapter, dispatch Worker, `fid dev`, and an example
   that splits one site into several units with mid-path wildcards.
4. Wildcard hosts (DNS record and route), then the provisioning grant:
   validator (invariant 6), runtime origin check, custom hostnames, and the
   required-secret entry.
5. Documentation, including the four typed questions for "does this section
   get its own unit".

## Not built

Named path parameters, proxying a unit through another beyond the generated
dispatcher, per-mount cache policy, edge placement, runtime tuning.

## Extended for self-hosted targets (0.57.0 onward)

Shipped in pieces, each its own release:

- **0.57.0** — `reach` on a host (`[hosts.<id>] name = "…"`, `reach = "lan" |
  "public"`; a plain string stays a string and means `public`), and the compose
  adapter's published ports `[deploy] https_port`, `http_port`, `broker_port`
  (defaults 443, 80, 8883; two equal are refused; `tls = "acme"` is refused off
  443 and 80). Off 443 the derived Caddyfile carries its own redirect naming the
  published port, because Caddy's would name 443. `scripts/verify-compose.sh`
  runs the stack on 8080/8443/8883 beside a container holding 80 and 443.
  `Deploy::is_empty` now counts the self-hosted fields too: a product whose
  `[deploy]` held only `host` or `tls` lost the whole block when `fid` wrote
  `fiducial.toml` back.
- **0.58.0** — the compose adapter implements the model: one Caddy site per
  host, mounts as `path_regexp` matchers in `Pattern::specificity` order inside
  a `route` (which Caddy never reorders), static units mounted into Caddy,
  service units reverse-proxied, dot segments and `//` answered 400. New adapter
  contract `tunnel` (`none`, `cloudflare`; candidates `tailscale-funnel`, `frp`);
  a `reach = "public"` host with no tunnel fails derive by name; the tunnel is a
  `cloudflared` service with no port and no route to the broker. `trust` maps to
  `APP_TRUST` and, for an isolated unit, its own secret names. A rule fix found
  on the way: shared units on hosts with no common parent domain were refused
  even when every host held the same shared units; then no session crosses from
  one host to another and host-only cookies suffice, so it is allowed.
  **Not run:** Caddy and `cloudflared` in Docker (the sites are checked as text
  and the ordering as a regex corpus against the resolver); the tunnel needs a
  Cloudflare account.
- **0.59.0** — discovery on a bus: `[[bus]] discovery = ["mdns", "dns",
  "last-known"]` (validated: known, no repeats, only on a bus with a broker),
  `[deploy] deployment` (a DNS label; default the product), and the adapter
  contract `dns` (`none`, `cloudflare`; candidates `route53`, `rfc2136`).
  `mdns` derives an Avahi service on the host network with its own host name and
  an `_mqtt._tcp` record carrying product and deployment; `dns` derives a small
  updater that keeps the declared non-`.local` LAN hosts at the machine's LAN
  address; `last-known` derives nothing. `fid provision` writes the way list and
  names into a node, never an address. **Departure from the text above:** an
  mDNS host name is one label, so a second deployment is
  `<deployment>-<slug>.local`, not `<deployment>.<slug>.local`. **Not run:** the
  Avahi image (`ydkn/avahi`) and the Cloudflare calls were not run (no Docker, no
  account); the node-side resolver is firmware runtime work (part E).
- **0.60.0** — the `axum` app framework, the Rust twin of `hono`: capability
  `api-axum`, `fid add app axum [--name <app>]`. A service unit on compose
  (`/healthz`, adapters built from the environment the deploy target derives from
  `[adapters]`, a Dockerfile); refused by name on Cloudflare. The adapters are
  wired through that environment rather than a generated Rust factory, so the
  one source stays `fiducial.toml` and no second generator exists; the `sqlite`
  and `ollama` implementations are compiled in by default and a build with one
  off while its contract is selected fails at start naming it. `auth = "native"`
  is not wired: it needs accounts from the database, which is application code.
