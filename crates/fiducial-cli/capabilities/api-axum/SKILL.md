# Skill: api-axum

**Capability:** `api-axum` · **Platform:** Fiducial {{version}}

---

## What this capability adds

A Rust service built on axum: the twin of `api-hono` for the self-hosted target.
Choose it when the backend should be Rust (it shares crates with the firmware
side, or runs beside a broker on a small machine). It is a **service unit**: a
container, deployed with `deploy = "compose"`. It has no Worker form, so
`framework = "axum"` with `[adapters] deploy = "cloudflare"` fails derive by name.

| File | What it is |
|---|---|
| `Cargo.toml` | a standalone package (its own `[workspace]`), binary `app` |
| `src/main.rs` | `app()` holds the routes, `/healthz` answers `ok`; a test drives it with no socket |
| `src/adapters.rs` | the adapters, built once from the environment |
| `Dockerfile` | builds on the platform it runs on and runs as `nobody` |

## Add it

```sh
fid add app axum --name server      # apps/server/, and [apps.server] framework = "axum"
fid add app axum                    # apps/api/, with no declaration
```

`--name` may be any lower-case name that is not another kind's directory. It
needs no web app beside it.

Declare where it answers, in the address space:

```toml
[adapters]
deploy   = "compose"
database = "sqlite"

[apps.server]
framework = "axum"

[[mounts]]
host = "lan"
path = "/api"
app  = "server"
```

Compose runs it as a service named after the app and reverse-proxies the mount to
`<name>:8080` (`[apps.<name>.deploy] proxy_port` if it listens elsewhere). Its
health check is `/healthz`.

## The adapters come from `[adapters]`

The deploy target writes the environment; `Adapters::from_env` reads it. Nothing
names a vendor by hand:

| `[adapters]` | Variable the service gets | Built as |
|---|---|---|
| `database = "sqlite"` | `DATABASE_PATH` (`/data/<app>.db`, on the app's volume) | `SqliteDatabase::open` |
| `ai = "ollama"` | `AI_BASE_URL`, `AI_MODEL` (from `[ai]`) | `OllamaAi::new` |

A contract left `none` sets no variable, and its field is `None`. Secrets
(`SESSION_SECRET`) arrive from `deploy/.env`, never from the repository. Both
adapters are compiled in by default; a build with a feature off while its contract
is selected fails at start and says which.

## Run it

```sh
cd apps/server
cargo test
DATABASE_PATH=/tmp/app.db cargo run
docker buildx build --platform linux/arm64 -t <product>-server:latest .
```

The image tag is the one the derived Compose file expects:
`<product>-<app>:latest`, or `[deploy] registry` in front of it.

## Add routes

Chain them onto the `Router` in `app()`. Every handler gets `State<Arc<Adapters>>`.
