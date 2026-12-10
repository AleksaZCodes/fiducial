# Skill: deploy-compose

**Capability:** `deploy-compose` · **Platform:** Fiducial {{version}}

---

## What this capability adds

The second deploy target: one Linux host (a Raspberry Pi 4 or any x86-64 box)
running Docker Compose, with no vendor account and no required internet. Set
`[adapters] deploy = "compose"` and `fid derive` writes:

| File | Holds |
|---|---|
| `deploy/compose.yaml` | every service, with volumes, healthchecks, restart policy and the image platform |
| `deploy/Caddyfile` | TLS and the reverse proxy to one service |
| `deploy/mosquitto/mosquitto.conf`, `deploy/mosquitto/acl` | only when `topology.toml` declares an MQTT broker: the listener with TLS and the topic ACL |

All are derived: edit the declarations, never the files. `fid derive --check`
fails on a stale or hand-edited one. A product with a broker lists the two
Mosquitto files in `pipelines/deploy-compose.toml`; derive names them if they are
missing.

## It is a list of services, from four sources

Nothing here assumes one kind of product.

| Source | Services |
|---|---|
| **Apps** | each `apps` entry of each `host` node in `topology.toml` (an app named `server` with no topology) |
| **The broker** | `mosquitto`, when a `[[bus]]` has `broker = "<host>"` |
| **The model server** | `ollama`, when `[adapters] ai = "ollama"` |
| **Declared** | `[[deploy.services]]`: a database, a cache, a worker, anything with an image |

```toml
[adapters]
deploy = "compose"

[deploy]
host       = "shop.example.com"   # a LAN name or a public domain; default <product>.local
registry   = "ghcr.io/you"         # where the app images are pulled from
tls        = "acme"                # Caddy's own CA is "internal" (the default)
proxy      = "web"                 # which service Caddy proxies; default the first app
proxy_port = 3000                  # default 8080

[[deploy.services]]
name        = "db"
image       = "postgres:17"
volumes     = ["db-data:/var/lib/postgresql/data"]   # a name before the colon is a named volume
secrets     = ["POSTGRES_PASSWORD"]                  # written as ${POSTGRES_PASSWORD}, set in deploy/.env
healthcheck = "pg_isready -U postgres"
```

A machine that already holds 80 and 443 runs the stack beside them on ports it
declares:

```toml
[deploy]
https_port  = 8443    # Caddy, default 443
http_port   = 8080    # Caddy's plain port, default 80
broker_port = 8883    # the broker, default 8883
```

Two equal ports are refused. Off 443, Caddy's own redirect would send people to
443, so the Caddyfile carries one that names `https_port`; `tls = "acme"` is
refused off 443 and 80, because a public certificate is proven over them.

`tls = "acme"` with a `.local` host is refused: nothing can issue a public
certificate for it. A service declared twice, a `proxy` that names no service and
a `depends_on` that names none are each refused by name.

## Hosts and mounts on a self-hosted machine

With `[hosts]` and `[[mounts]]` declared (the address space of the `deploy`
capability), Compose derives **one Caddy site per host**, its mounts in the
resolver's order: Caddy tries the most specific mount first, and the first
whose path expression matches answers, which is the mount
`address::Space::owner` picks (a test runs both over a corpus). A request path
with a `.`, `..` or empty segment gets 400 rather than being normalised.

```toml
[adapters]
deploy = "compose"
tunnel = "cloudflare"          # none (default) | cloudflare

[hosts.lan]
name  = "shop.local"
reach = "lan"                  # `tls internal`, on the local network
[hosts.public]
name  = "shop.example.com"
reach = "public"               # reached through the tunnel

[apps.web]
framework = "astro"
[apps.web.deploy]
static_dir = "apps/web/dist"   # files, mounted into Caddy at /srv/web
[apps.server]                  # a service: an app of a host node in topology.toml
framework = "hono"
trust     = "isolated"         # reads SESSION_SECRET_SERVER, not SESSION_SECRET

[[mounts]]
host = "lan"
path = "/"
app  = "web"
[[mounts]]
host = "lan"
path = "/api"
app  = "server"
```

A unit with `[apps.<name>.deploy] static_dir` is served as files; any other
mounted unit must be a service and is reverse-proxied to `<name>:<port>`
(`[apps.<name>.deploy] proxy_port`, default 8080). `APP_TRUST` tells a service
whether it is `shared` or `isolated`.

**Public ingress.** A `public` host needs a tunnel. `tunnel = "none"` (or none
set) fails derive naming the host. `tunnel = "cloudflare"` adds a `cloudflared`
service that publishes no port and reaches Caddy only; Caddy answers the public
host in plain HTTP (the tunnel ends TLS) and the LAN host with its own CA. Create
the tunnel in Cloudflare, point each public hostname at `http://caddy:80`, and put
its token in `deploy/.env` as `TUNNEL_TOKEN`. The service's
`fiducial.public-hosts` label records the hostnames this file expects, so adding
or removing a public host changes that service and that host's site, and nothing
else. **The broker is never tunnelled:** no Caddy site routes to it and
`cloudflared` has no path to it; it listens on the local network's port alone.

## Finding the broker without an address

A bus that declares a broker may declare how nodes find it, in order:

```toml
[[bus]]
id        = "lan"
type      = "ip"
protocol  = "mqtt"
tls       = true
broker    = "server"
discovery = ["mdns", "dns", "last-known"]
connect   = ["room_1.wifi", "server.eth0"]
```

```toml
[adapters]
dns = "cloudflare"        # none (default) | cloudflare — only for `dns`

[deploy]
deployment = "school-a"   # default: the product name; one value per installation
```

- **`mdns`** adds an `avahi` service on the host network with its own host name,
  so the machine's hostname is never touched and several machines called
  `raspberrypi` never collide. It advertises `_mqtt._tcp` with the product and
  deployment in the TXT record, and `<product>.local` (or
  `<deployment>-<product>.local` for a second deployment: an mDNS host name is
  one label). Outputs: `deploy/avahi/avahi-daemon.conf`, `deploy/avahi/mqtt.service`.
- **`dns`** adds a `dns` service that keeps each declared `reach = "lan"` host that
  is not a `.local` name pointing at the machine's current LAN address, through
  the `dns` contract (`cloudflare`; candidates `route53`, `rfc2136`). Secrets
  `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ZONE_ID` go in `deploy/.env`. Output:
  `deploy/dns/update.sh`. `dns` with `[adapters] dns` unset, or with no LAN host
  that has a domain, fails derive by name.
- **`address`** derives nothing: it is a declared `host:port` on the bus
  (`address = "10.42.0.1:8883"`), for a Pi that is its own Wi-Fi network or a
  routed LAN with no DNS. Validated as `host:port`, and only with the way listed.
- **`public`** names a `[hosts]` entry with `reach = "public"` on the bus
  (`public = "main"`); the node connects to `wss://<that host>/mqtt`, MQTT over
  WebSocket through the tunnel, validated against the public roots and the host
  name. A host that is missing, not public or a wildcard fails derive by name.
  Derive adds a `protocol websockets` listener on port 9001 to Mosquitto (never
  published on the host) and a `/mqtt` route to Caddy on that host, to
  `mosquitto:9001`. With one site the public host must be that site's host; with
  `[hosts]` it is that host's site. A bus whose ways are only `public` (and
  `last-known`) publishes no broker port at all.
- **`last-known`** derives nothing: the node remembers the address that worked.

**The machine as the network.** `[deploy] access_point = "<ssid>"` (optionally
`access_point_address = "10.42.0.1/24"`, `access_point_interface = "wlan0"`) owes
`deploy/access-point/install.sh`: a NetworkManager hotspot in `shared` mode (the
machine's address, DHCP for the nodes, NAT out of its other connection). Run it
once on the machine as root with `ACCESS_POINT_PASSPHRASE` set; the passphrase is
never in the file. Give the bus `discovery = ["address", ...]` with the same
address (`address = "10.42.0.1:8883"`) and provision the nodes with the SSID.

The broker offers TLS 1.2 and 1.3. A node on the `embassy` runtime speaks only
TLS 1.3 and verifies an ECDSA P-256 chain, so the certificate in `deploy/certs`
is P-256 and carries the names the bus's ways give the broker.

List the outputs a bus owes in the pipeline, as for the broker; derive names any
that are missing. `fid provision` writes the way list and the names into a node's
config (`mqtt.<bus>.discovery`, `.mdns`, `.dns`, `.address`, `.public`; an address
only where the declaration states one), and no longer
asks for the broker's name when the bus declares `discovery`. A node accepts an
endpoint only if its TXT product and deployment match what it was provisioned
with and its certificate chains to the provisioned CA. The node-side order, accept
rule and backoff are `fiducial_board::net`; the transport belongs to the firmware
runtime and is not part of this capability.

## Serving the web app as a static export

With `[deploy] static_dir = "apps/web/out"`, the web app is plain files and Caddy
serves them: there is no Next.js server at runtime.

```toml
[deploy]
static_dir = "apps/web/out"   # relative to the product root; mounted read-only at /srv/web
api_prefix = "/api"           # what Caddy still proxies to the server; the default
```

Build the files with `pnpm build:static` (`STATIC_EXPORT=1 next build`). The Next.js
template's `next.config.ts` then writes `output: "export"` with `trailingSlash`,
so each page is `<path>/index.html` and Caddy finds it without a rewrite.

What a static export cannot do, so you should know before choosing it:

- **No `headers`, `redirects` or `rewrites`.** Next applies them in its server.
  The security headers move to the Caddyfile (derived; a test fails if the two
  lists drift), and HSTS is sent only over a public certificate, without
  `preload`. The redirects in `src/routing` are not served.
- **No route handlers, middleware or server actions**, and no image optimiser
  (`images.unoptimized`). Everything dynamic goes through `api_prefix` to the
  Rust server.
- **SvelteKit is not wired yet.** `web-svelte` builds for Workers only.

Without `static_dir`, Caddy proxies every path to the `proxy` service as before.

## The use case that exercises all of it: a building

Controllers in each room, a Raspberry Pi in the cabinet, one web app. The
topology declares the controllers (`mcu`), the Pi (`host`, `target =
"aarch64-unknown-linux-gnu"`, `apps = ["server"]`) and a `lan` bus with
`broker = "server"`. From that alone:

- `server` (`platform: linux/arm64`), `mosquitto` and `caddy`, plus `ollama` if
  chosen, in `compose.yaml`;
- the broker's ACL: a device's MQTT username is its node id, and it may touch only
  `<product>/<device>/<topic>`, writing the topics the topology marks `up` or
  `will` and reading the ones marked `down`. The `server` user reads every device's
  `up` topics and writes every device's `down` topics. That is the rule `can()`
  states for a device acting on itself. Grants a product stores beyond it are
  runtime data and are not enumerated into the ACL.

The integration test `tests/compose_pipeline.rs` is this product.

## The Rust vendors that go with it

Three `[adapters]` selections are implemented on the Rust side only, for the
product's own server (`fiducial-adapters`, each behind the cargo feature of the
same name):

| Selection | What it is |
|---|---|
| `database = "sqlite"` | one SQLite file in WAL mode, through `sqlx`; the same dialect as `d1`, so a migration runs on both. Sets `DATABASE_PATH` for the server |
| `auth = "native"` | accounts declared in server configuration with argon2id hashes, sessions as HMAC-signed tokens; no sign-up and no reset email. The key is the secret `SESSION_SECRET`, at least 32 bytes |
| `ai = "ollama"` | the OpenAI-compatible endpoint of the `ollama` service; `[ai] model` is required and `[ai] base_url` defaults to `http://ollama:11434/v1`. Sets `AI_BASE_URL` and `AI_MODEL`. Plain http only |

They have **no TypeScript class**: the generated `adapters.generated.ts` throws a
message saying so if it is read, rather than falling back to `none`. In the server:

```toml
# Cargo.toml
fiducial-adapters = { version = "…", features = ["sqlite", "native", "ollama"] }
```

## What it does not derive

- **Passwords and certificates.** Per-device credentials are provisioned at first
  flash into `deploy/mosquitto/passwd`, and the broker's certificates go in
  `deploy/certs/`. Neither is committed.
- **Secrets.** Their names appear in `compose.yaml` as `${NAME}`; the values go in
  `deploy/.env`.
- **The app images.** `/healthz` on the proxy port is the contract the healthcheck
  reads; building the images is the product's.
- **Backups.** A disk filling and a certificate expiring are this target's failure
  modes; back up the named volumes nightly.

## Guard rules activated

None.
