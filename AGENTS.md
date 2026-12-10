# Fiducial — Agent context

> The thesis every change here is measured against is declared in `thesis.toml`
> (`fid thesis`). How it is met — one declaration, many derivations — is `MISSION.md`.

This is the agent context for every runtime (Claude Code, Codex, Copilot, Cursor);
`CLAUDE.md` adds only what is specific to Claude Code. The authoritative design is
in `docs/specs/2026-09-06-fiducial-design.md`.

## Where the work is recorded

Two files, and the names say which is which:

| File | Holds | Read it for |
|---|---|---|
| [`ROADMAP.md`](ROADMAP.md) | what is **intended**, ordered, with ⬜ 🟡 ✅ markers | what to do next |
| [`SHIPPED.md`](SHIPPED.md) | what was **built**, phase by phase | what already exists, and what "done" meant for it |

Read both before starting. **Neither file states "what is next" in prose** — the
roadmap's order plus its markers already do, and `fid dash` derives it:

```sh
fid dash --section roadmap    # progress, anything in flight, and the next item
```

A sentence naming the next item is a second declaration of those markers, and it
is the copy that goes stale. One lived in `SHIPPED.md` until 2026-09-15 and had
to be hand-edited on every merge.

Finish the item you are on before starting the next.

## Before you start: read the open pull requests

`ROADMAP.md` says what is *intended* and `SHIPPED.md` what is *built*. Neither
says what is **in flight in a branch right now**, and an agent that reads only
those two will cheerfully rebuild something already sitting in an open PR.

That happened on 2026-09-16. PR #43 fixed the release pipeline at 08:02. A
later session read the roadmap, saw the same problem described as unfixed,
and rebuilt it from scratch — merging a weaker fix over a better one. The two
diagnoses were not equivalent: #43 had found that `changesets/action@v1`
reports what it published by parsing stdout, so **one** failed parse broke both
the crates.io gate and tag pushing, while the rediscovery treated them as two
unrelated bugs and patched each symptom. The symptom patch left the tag step
gated on the same broken signal, so it would never have run.

So, before starting any item:

```sh
gh pr list --state open          # or the GitHub MCP `list_pull_requests`
```

Read anything whose title touches your item. If a PR already does the work,
**build on it or say so** — do not start again. A roadmap entry marked ⬜ means
nobody has *finished* it, not that nobody is *doing* it.

## Principles

**Read [`MISSION.md`](MISSION.md).** It is in this repository, it is where the
principles are authored, and there is no summary of it here on purpose — a
summary is a second declaration that drifts from the thing it summarises.

(A scaffolded *product* does get the text, because its own `MISSION.md` states
what the product is for rather than the platform's rules. It is generated into
the product's `AGENTS.md` from this file at scaffold time — see
`crates/fiducial-cli/build.rs`.)

## Repo layout

<!-- fid:begin layout -->
```
fiducial/
├── crates/               18 members
│   ├── fiducial                 Declare each fact once. Derive every artifact from it.
│   ├── fiducial-adapters        Cross-platform adapter contracts for Fiducial — database, s…
│   ├── fiducial-board           no_std Board trait: what a topology node has, by name, so a…
│   ├── fiducial-cli             fid — the Fiducial platform CLI
│   ├── fiducial-core            no_std spine: IDs, time primitives, validation, state machi…
│   ├── fiducial-declare         The one-way gate between a private document workbench and p…
│   ├── fiducial-eda             no_std EDA pipeline types — the BoardInterface schema for b…
│   ├── fiducial-geometry        no_std geometry for Fiducial: points, tolerance profiles, c…
│   ├── fiducial-identity        no_std identity spine: one Principal across users, devices…
│   ├── fiducial-mesh            no_std case generation from a board outline: gasket-sealed…
│   ├── fiducial-model           no_std Fact, Decision and Pipeline contract types.
│   ├── fiducial-ota             no_std over-the-air firmware update protocol: signed manife…
│   ├── fiducial-protocol        no_std transport-agnostic protocol: framing, checksums, seq…
│   ├── fiducial-quantity        no_std typed quantities with tolerance algebra and assertions.
│   ├── fiducial-rt              Real-time setup for a Linux control loop: SCHED_FIFO, mlock…
│   ├── fiducial-sim             Numerical simulation — ODE integration that runs native (wi…
│   ├── fiducial-tauri           Serial transport and device discovery for Fiducial Tauri apps.
│   └── fiducial-wasm            WASM bindings for fiducial-core — browser, edge, and Cloudf…
└── packages/             13 members
    ├── adapters                 Cross-platform adapter contracts for Fiducial — database, s…
    ├── advisor                  Advisory checks for Fiducial — typed judgments where determ…
    ├── assets                   One asset model for images, video, public documents and dec…
    ├── board-schema             TypeScript types for board.interface.json — mirrors the Rus…
    ├── cli                      fid — the Fiducial platform CLI
    ├── headless                 Framework-agnostic headless utilities for Fiducial — Result…
    ├── i18n                     Localized by construction — typed message keys, locale nego…
    ├── identity                 One identity model across users, devices and services — mir…
    ├── realtime                 Supabase Realtime typed wrappers — Broadcast, Presence, and…
    ├── tokens                   Design tokens for Fiducial — OKLCH theme vars, Tailwind v4…
    ├── transport-web            Web Serial, WebUSB, and BLE transports for Fiducial — same…
    ├── viewer3d-react           React component for rendering Fiducial board GLB files in a…
    └── wasm-bridge              Generated TypeScript types for the fiducial WASM boundary —…
```
<!-- fid:end layout -->

This tree is checked by `crates/fiducial-cli/tests/workspace_hygiene.rs`, which
fails the build when a crate or package is missing from it. It used to carry a
disclaimer telling you to run `ls` instead; checking is cheaper than
disclaiming.

## Tools — use these before writing library code

### Do not script what a tool already does

Editing a file by piping it through a Python or Node heredoc is slower and less
safe than the harness's own file tools, and the difference is not stylistic:

**A scripted replacement fails silently.** `s.replace(old, new)` against a
pattern that is not there returns the string unchanged and writes it back, and
the script reports success. The edit simply did not happen, and you find out two
build cycles later — or not at all. `Edit` validates the match, refuses an
ambiguous one, and errors loudly when the text is not found. That is the whole
reason to prefer it.

| Doing | Use | Not |
|---|---|---|
| changing a file's contents | `Edit` | `python3 - <<'PY'`, `node -e` |
| writing a new file | `Write` | `cat > f <<'EOF'` for anything structured |
| reading a file | `Read` | `cat`, `sed -n` |
| finding text across files | `Grep` | `grep -r` piped through three filters |
| finding files by name | `Glob` | `find` with `-name` and `-not -path` |

`Read` before `Edit` is required, and that is a feature: it is what makes the
match exact rather than hopeful.

Shell is still the right tool for what shell is for — running the build, the
tests, `git`, `fid`, `gh`, a one-off `wc -l`, a pipeline whose whole output you
want to read. Reach for a scripting language when the task is genuinely a
program: parsing JSON to answer a question, arithmetic over a data file,
generating a fixture. Not to perform an edit.

### context7 (live documentation)

Before writing code against any library with a versioned API, fetch current docs
via context7. **The rule, its reasons and its fallback live in one place:
[`skills/context7/SKILL.md`](skills/context7/SKILL.md)** — shipped by the
`fiducial` plugin, so every product's agents get it too. It used to live only
here, which meant agents working in a product never saw it.

### Claude Code skills

`/code-review`, `/commit`, `/commit-push-pr`, `/run`, `/security-review`,
`/update-config`, `/claude-api`. Invoke by name or via the Skill tool.

### GitHub MCP plugin

`mcp__plugin_github_github__*` — search code, read files, create PRs, manage issues.
Use `get_me` first to confirm current user context.

## Documentation

| Read | For |
|---|---|
| `docs/guides/for-agents.md` | **Working here as an agent — start with this** |
| `docs/guides/start-here.md` | The paradigm, and what it changes about how you work |
| `docs/guides/first-product.md` | Nothing → board → generated enclosure → CI gate |
| `docs/guides/harvesting.md` | Getting the good parts out of a codebase already built |
| `docs/notebook/workbench.md` | **Before touching a session, a declaration or `declared/`** — what the private workbench is, which commands you may run, what you must never read |

## Documentation that cannot go stale quietly

Three mechanisms, and between them they cover the whole surface:

| What | Gate | Fix when it fails |
|---|---|---|
| Derived blocks (`<!-- fid:begin … -->`) | `fid context --check` | `fid context` |
| Terminal output in the guides | `cargo test -p fiducial-cli --test captures` | `FIDUCIAL_WRITE_CAPTURES=1 cargo test …` |
| **Hand-written prose** | `fid docs --check` | read it, fix it, `fid docs --accept` |

The third is the one that is not automatic, because it cannot be. A paragraph
explaining *why* something is shaped a certain way cannot be generated from the
thing it explains — if it could, it would carry nothing the code does not.

So what is derived is **the obligation to revisit it.** A prose block names the
source it describes:

```markdown
<!-- fid:describes crates/fiducial-cli/src/adapter.rs#pub static CONTRACTS -->
Every contract ships with `none` — a real, working no-op…
<!-- fid:end-describes -->
```

`docs/prose.lock` records that source's hash as it stood when someone last read
the paragraph against it. When it moves and the paragraph does not, the gate
fails and names both.

**`fid docs --accept` means "I have read this against its source."** Running it
to make a red build green, without reading, is the one thing that makes the
mechanism worthless — it is a separate command from `--check` for that reason.
Narrow a block with `#Symbol`: a whole-file watch fires on every unrelated edit,
and a gate that cries wolf trains you to accept without reading.

Spec: `docs/specs/2026-09-15-prose-is-gated-not-generated.md`.

Terminal output in those guides is **generated from the real binary** and gated
in CI. Never hand-edit a block showing `fid` output — regenerate it with
`FIDUCIAL_WRITE_CAPTURES=1 cargo test -p fiducial-cli --test captures`.

## Reusing an existing codebase

```sh
fid harvest <path> --name <slug>   # survey + stage
```

`harvest/` is a **staging area and never the product**. Nothing is wired in and
nothing is overwritten. Do not paste donor files into the source tree —
generalize them deliberately, or you have imported somebody else's assumptions
along with their work. See `docs/guides/harvesting.md`.

## Build

A fresh clone builds with **no setup step**: cloned and run cold, every Rust
test, JS task and freshness gate passes.

```sh
pnpm install --frozen-lockfile
pnpm build && pnpm typecheck && pnpm test     # JS workspace (turbo)
cargo build --workspace
cargo test --workspace --all-features         # includes the freshness gates
```

Three suites run **real generated output**, so they need something built first
and are not part of the default run:

```sh
cargo build -p fiducial-cli --bin fid
pnpm --filter @fiducial/identity build            # the tests import ../dist
pnpm --filter @fiducial/identity test:schema      # the schema on real SQLite

PGHOST=localhost PGUSER=postgres PGPASSWORD=postgres scripts/verify-postgres.sh

pnpm --filter @fiducial/adapters build
pnpm --filter @fiducial/adapters test:generated   # the factory through real tsc
```

`test:schema` generates the grants table with the real `fid` binary and runs
it on `node:sqlite` — D1 *is* SQLite. `verify-postgres.sh` applies the same
derivation, RLS policies included, to a real PostgreSQL server.
`test:generated` derives `src/adapters.generated.ts` for every vendor selection
and compiles it with `tsc`. The `identity` and `adapters` CI jobs run them; the
generic JS/TS job builds no Rust and cannot.

All three exist for one reason: **generated code asserted as text is not
tested.** A `contains()` check passes on a migration no server will run and on
a factory no compiler will accept, and both of those shipped here before these
suites existed.

They are separate scripts rather than part of `pnpm test` because a suite that
cannot run is worse than one that is named: the first CI run of these failed
on a missing binary and a missing `dist/`, saying nothing about either.

Everything that decides *how* it builds is committed, so a cloud checkout — Claude
Code on the web, a Codespace, a new contributor — gets the same answers as a
laptop:

<!-- fid:describes rust-toolchain.toml -->

| Pinned by | What |
|---|---|
| `rust-toolchain.toml` | channel, `rustfmt`/`clippy`, **and the three cross-compilation targets** the spine check needs |
| `packageManager` in `package.json` | the exact pnpm version |
| `.nvmrc` + `engines` | Node |
| `pnpm-lock.yaml` + `Cargo.lock` | every dependency |
| `.claude/settings.json` | the plugin, so the guard is active |

<!-- fid:end-describes -->

The targets line matters: without it, `cargo check --target wasm32-unknown-unknown`
fails on a fresh machine and looks like a code problem rather than a missing
`rustup target add`.

**What a cloud session does not get, by design:** `.claude/settings.local.json`
is gitignored because it holds personal tool permissions. Its absence means more
permission prompts, not a broken environment.

### Disk and memory: what a session leaves behind

A build here is not small, and nothing cleans up after it on its own:

| What | Size | Where |
|---|---|---|
| `target/` in the main checkout | ~20 GB after a few weeks | grows with every profile, toolchain and feature set built |
| `target/` in each git worktree | ~5 GB per worktree | a worktree gets its **own** `target/`, rebuilt from cold |
| a scaffolded product with `node_modules` | ~0.5–1 GB each | `scripts/verify-web-next.sh` makes one per icon library |
| a pnpm store | 1–3 GB | wherever `--store-dir` or the default puts it |

Two rules follow:

- **Put scratch builds on disk, not in `/tmp`.** On some machines (WSL among
  them) `/tmp` is a RAM-backed tmpfs a few GB in size. Scaffolds, pnpm stores and
  build output there are held in memory; filling it starves the processes
  running the session, and the symptom is a session that dies mid-build, not an
  out-of-space error. `verify-web-next.sh` uses `mktemp -d`, so point it at disk
  with `TMPDIR=$PWD/target/tmp scripts/verify-web-next.sh`.
- **A worktree is removed when its branch is pushed.** `git worktree remove
  <path>` deletes it, `target/` and all; `git worktree prune` clears records of
  ones already gone. Before ending a session that created worktrees or large
  scratch trees, remove them, and run `cargo clean` in a checkout whose
  `target/` has grown past what the next build needs. Everything in it is
  derived; the cost of deleting it is one cold build.

## The `fid` commands

Listed here rather than only in a Claude Code skill, because this file is the
context **every** agent reads — Codex, Copilot Workspace and Cursor included.
An agent that does not know `fid derive --check` exists cannot honour the one
rule that matters most.

<!-- fid:begin commands -->
| Command | Does |
|---|---|
| `fid new` | Scaffold a new product repository |
| `fid add` | Add an app, module, or firmware target to this product |
| `fid capability` | Manage capabilities installed in this product |
| `fid derive` | Run declared pipelines (`--check` fails CI on stale artifacts) |
| `fid dev` | Run every app of the declared address space together, behind the derived dispatcher |
| `fid upgrade` | Pull upstream template and package updates into this product |
| `fid graph` | Emit the facts → pipelines → artifacts dependency graph |
| `fid release` | Platform version management and version-skew enforcement |
| `fid thesis` | The thesis — the one claim this product is built to test |
| `fid rebaseline` | Accept a deliberate fork of a platform-owned file |
| `fid dash` | The workbench — one read-only view of roadmap, decisions, CI, graph, freshness |
| `fid studio` | The workbench's local source — edit declarations, preview the app |
| `fid harvest` | Survey an existing codebase for reusable logic, art, UI and principles |
| `fid context` | Regenerate the derivable parts of AGENTS.md / CLAUDE.md |
| `fid design` | Is the published design gallery the system this product declares? |
| `fid repo` | Make the remote enforce what `[guard]` already claims |
| `fid advise` | Advisory review of the rules code cannot check — asks, never gates |
| `fid docs` | Documentation freshness, including prose nothing can generate |
| `fid doctor` | Check for drift: outdated deps, stale templates, un-applied migrations |
| `fid build` | Build the firmware units the topology needs |
| `fid flash` | Build a node's firmware and write it to its board |
| `fid monitor` | Read a node's log over its board's connection |
| `fid provision` | Write a node's identity into its board's config region |
| `fid test` | Run something on the host: `fid test firmware` |
| `fid skills` | The AI skills this product's capabilities need the agent to load |
| `fid workbench` | The private document workbench's guard rails: setup, status, sweep |
| `fid declare` | Declare, sign and verify public assets: the one-way gate to production |
<!-- fid:end commands -->

Every command takes `--help`, and the help names no phase numbers on purpose —
a schedule is a fact `SHIPPED.md` owns, and a second copy of it drifts.

## What a capability is made of

Seven kinds, and the difference is not cosmetic — see
`docs/specs/2026-09-14-capability-taxonomy.md`.

<!-- fid:describes crates/fiducial-cli/src/capability/manifest.rs#pub fn derive -->

| Kind | Is | Example |
|---|---|---|
| **Declaration** | a typed fact, written once, inert — a file, a `fiducial.toml` block, or a directory the product fills | `hardware/product.toml`, the `[i18n]` block, `migrations/` |
| **Pipeline** | reads declarations, produces artifacts, **gated by `fid derive --check`** | `pipelines/hardware.toml` |
| **Adapter** | a swappable vendor behind a fixed contract, selected in `[adapters]` | `storage = "none"` |
| **Tool** | an external command the capability's work needs on PATH — declared, never installed | `requires_tools = ["wrangler"]` |
| **Prerequisite** | another capability this one cannot work without — checked at install, not at first failure | `requires_capabilities = ["i18n"]` |
| **Agent skill** | the vendor's skill for the technology this capability uses, installed by the open `skills` CLI, which the agent must load before editing the files it covers; installed only while a capability needs it | `[[agent_skills]]` naming `cloudflare/skills` → `wrangler` |
| **Template** | a plain file copied in, belonging to no pipeline | `apps/worker/wrangler.toml` |
| **Scoped template** | a template under `for/<capability>/`, installed only alongside that capability | `for/web-svelte/…/LocalePicker.svelte` |

`capability.toml` can also say what an install does to files the product
already has: `supersedes` (another capability's templates this one replaces,
as `site` replaces the plain app's root layout), `npm_dependencies`,
`npm_dev_dependencies` and `npm_scripts` (added where missing, to
`apps/web/package.json` or to the `package.json` `npm_package` names, as
`orm-drizzle` names `apps/api/package.json`), and `seed_messages` (message namespaces inserted into each locale's catalog where
missing). Each only adds what is absent: the product's own edits win.

`[[agent_skills]]` names a skill the capability does not own (shadcn's for
components, Cloudflare's for Workers) rather than copying its guidance, which
would go stale the day the vendor changes the technology. Skills are installed
the way the open Agent Skills ecosystem installs them: by the `skills` CLI
(`fid skills sync --install` runs it, pinned), into `.agents/skills/`, the
directory Codex, Cursor, Copilot, Gemini CLI, OpenCode and others read directly,
with a link for each other agent in `[skills] agents` (Claude Code reads
`.claude/skills/`), and recorded in a committed `skills-lock.json`. Every agent
that reads `AGENTS.md` is told which skill to load before editing which files, by
a block `fid skills sync` derives into it. `fid doctor` and `fid skills check`
fail on a missing, surplus, stale or locally edited skill, and CI runs them. Claude
Code, whose documented hooks allow it, is also stopped by a `PreToolUse` hook
(`fid skill-gate`) on an `Edit` or `Write` to a covered file until it has loaded
one of the named skills, through the Skill tool or by reading the skill's file.
Nothing stops an edit made through a shell command, and an agent without such
hooks relies on the `AGENTS.md` block and the CI check. `scripts/verify-agent-skills.sh`
runs weekly: it installs every named skill the way a product does, so a vendor
that renames one fails a check here first.

<!-- fid:end-describes -->

The test for a declaration: *could two different pipelines read this and both be
correct?* If yes it is a declaration; if it is one tool's config file it is a
template.

The test for a **scoped** template: *would this file be dead weight in a
product that has the capability but not the other one?* A React component in a
SvelteKit app is the case the kind exists for — `design` shipped four of them
into every product, `fiducial.lock` recorded them as platform-owned, and `fid
doctor` then required the presence of code nothing could import. Install order
does not matter: adding the target capability later back-fills what the others
were holding for it.

Filing one as another is not a style mistake. A pipeline outside `pipelines/` is
installed and never runs; a `pipelines/` file listed as a template is installed
and never gated. `fid capability check` rejects both.

**A capability is a directory, and its manifest is derived from it.** `SKILL.md`
is the only required file; `declarations/` and `pipelines/` say what each file
is; `capability.toml` is optional and carries only what a layout cannot. A
capability need not be compiled into `fid` — `--from <path>` or
`--from git:<url>#<rev>` installs one through the same derivation, the same
conformance checks and the same lock entry as a built-in.

The capabilities this platform ships:

<!-- fid:begin capabilities -->
| Capability | Contributes | Install |
|---|---|---|
| `adapters` | declares `adapters`; 1 pipeline(s); seeds a `fiducial.toml` block | `fid add capability adapters` |
| `analytics` | declares `analytics`; 1 pipeline(s); seeds a `fiducial.toml` block | `fid add capability analytics` |
| `api-axum` | 6 template file(s) | `fid add capability api-axum` |
| `api-hono` | 9 template file(s); guard rules | `fid add capability api-hono` |
| `brand` | declares `brand`; 2 pipeline(s); 2 template file(s); seeds a `fiducial.toml` block | `fid add capability brand` |
| `cms` | declares `cms`; 1 pipeline(s); 14 template file(s); seeds a `fiducial.toml` block | `fid add capability cms` |
| `consent` | declares `legal`; 1 pipeline(s); seeds a `fiducial.toml` block | `fid add capability consent` |
| `content` | declares `content.toml`, `content/posts/en/hello.md`; 1 pipeline(s); 2 template file(s) | `fid add capability content` |
| `deploy` | declares `deploy`; 1 pipeline(s); seeds a `fiducial.toml` block | `fid add capability deploy` |
| `deploy-compose` | declares `deploy`; 1 pipeline(s); seeds a `fiducial.toml` block | `fid add capability deploy-compose` |
| `design` | declares `design-system.md`; 1 pipeline(s); 4 template file(s) | `fid add capability design` |
| `eda` | declares `board/board.interface.json`; 2 pipeline(s); 1 template file(s) | `fid add capability eda` |
| `firmware-esp32c6` | 9 template file(s); guard rules | `fid add capability firmware-esp32c6` |
| `firmware-esp32c6-idf` | 8 template file(s); guard rules | `fid add capability firmware-esp32c6-idf` |
| `firmware-programs` | 2 template file(s); guard rules | `fid add capability firmware-programs` |
| `firmware-rp2040` | 11 template file(s); guard rules | `fid add capability firmware-rp2040` |
| `firmware-stm32` | 10 template file(s); guard rules | `fid add capability firmware-stm32` |
| `hardware` | declares `hardware/outline.svg`, `hardware/product.toml`; 1 pipeline(s); 12 template file(s) | `fid add capability hardware` |
| `i18n` | declares `i18n`, `messages/en.json`, `messages/sr.json`; 2 pipeline(s); 3 template file(s); seeds a `fiducial.toml` block | `fid add capability i18n` |
| `identity` | declares `identity`; 1 pipeline(s); seeds a `fiducial.toml` block | `fid add capability identity` |
| `legal` | declares `legal`; 1 pipeline(s); seeds a `fiducial.toml` block | `fid add capability legal` |
| `migrations` | declares `migrations`; 1 pipeline(s) | `fid add capability migrations` |
| `monitoring` | declares `monitoring.toml`; 1 pipeline(s) | `fid add capability monitoring` |
| `orm-drizzle` | 3 template file(s); guard rules | `fid add capability orm-drizzle` |
| `payload` | declares `i18n`, `brand`; 2 pipeline(s); 25 template file(s); seeds a `fiducial.toml` block; guard rules | `fid add capability payload` |
| `press` | declares `press`, `press/docs/en/boilerplate.md`, `press/docs/en/facts.md`, `press/stories/en/0001-why-this-exists.md`; 1 pipeline(s); 2 template file(s); seeds a `fiducial.toml` block | `fid add capability press` |
| `protocol` | declares `protocol.toml`; 1 pipeline(s) | `fid add capability protocol` |
| `realtime` | a skill | `fid add capability realtime` |
| `research` | declares `paper`; seeds a `fiducial.toml` block | `fid add capability research` |
| `seo` | declares `seo`; 1 pipeline(s); 2 template file(s); seeds a `fiducial.toml` block | `fid add capability seo` |
| `site` | declares `site`; 1 pipeline(s); 15 template file(s); seeds a `fiducial.toml` block | `fid add capability site` |
| `tauri` | 5 template file(s); guard rules | `fid add capability tauri` |
| `topology` | declares `topology.toml`; 2 pipeline(s) | `fid add capability topology` |
| `web-astro` | declares `security`; 1 pipeline(s); 10 template file(s); seeds a `fiducial.toml` block; guard rules | `fid add capability web-astro` |
| `web-next` | declares `security`; 1 pipeline(s); 14 template file(s); seeds a `fiducial.toml` block; guard rules | `fid add capability web-next` |
| `web-router` | declares `security`; 1 pipeline(s); 16 template file(s); seeds a `fiducial.toml` block; guard rules | `fid add capability web-router` |
| `web-start` | declares `security`; 1 pipeline(s); 12 template file(s); seeds a `fiducial.toml` block; guard rules | `fid add capability web-start` |
| `web-svelte` | 12 template file(s); guard rules | `fid add capability web-svelte` |
| `worker-cloudflare` | 1 template file(s); guard rules | `fid add capability worker-cloudflare` |
<!-- fid:end capabilities -->

**Adapters name contracts, not vendors.** A product picks a vendor per contract
in `[adapters]`, and every contract ships with `none` — a real, working
implementation, not a placeholder, which is what makes it cost nothing to wire
in on day one.

`auth` and `ai` are the two whose `none` **fails rather than succeeding
silently**, and the rule behind that is whether the caller reads a result: a
no-op send is indistinguishable from a real one at the call site, but a
fabricated session or completion surfaces far away from the config that caused
it. See `NoneAi`'s doc comment in `crates/fiducial-adapters/src/ai.rs`.

A name under **Planned** cannot be selected and fails with a message saying so,
because a selectable name with nothing behind it is a promise the platform does
not keep. This table is generated from the registry that enforces that rule:

<!-- fid:begin adapters -->
| Contract | For | Selectable today | Planned |
|---|---|---|---|
| `database` | Relational storage: queries, migrations, transactions | `none`, `d1`, `supabase`, `sqlite` | `neon`, `postgres` |
| `storage` | Object storage: put, get, signed URLs | `none`, `r2`, `supabase-storage` | `s3` |
| `deploy` | Where the product ships and how a release is promoted | `none`, `cloudflare`, `compose` | `vercel`, `fly` |
| `tunnel` | How a self-hosted machine is reached from the internet, outbound only | `none`, `cloudflare` | `tailscale-funnel`, `frp` |
| `dns` | A name kept pointing at a self-hosted machine's current LAN address | `none`, `cloudflare` | `route53`, `rfc2136` |
| `email` | Transactional email: send, template, verify a domain | `none`, `resend` | `ses`, `cloudflare-email` |
| `newsletter` | Subscriber list management: subscribe, unsubscribe, status | `none`, `resend` | — |
| `errors` | Error tracking and diagnostics | `none` | `sentry`, `workers-analytics` |
| `botProtection` | Bot / abuse challenge verification | `none`, `turnstile` | `recaptcha`, `hcaptcha` |
| `queue` | Asynchronous job/message queue (producer side) | `none`, `cloudflare-queues` | `sqs` |
| `ai` | Language-model calls: chat, streaming, tool use | `none`, `openrouter`, `ollama` | `workers-ai`, `anthropic`, `openai` |
| `auth` | Users and authentication: sign-up, sign-in, sessions | `none`, `supabase`, `native` | `clerk`, `auth.js` |
| `systemOne` | Typed probabilistic decisions: yes/no, one-of-N, ordered levels | `none`, `openrouter`, `typesafe` | — |
<!-- fid:end adapters -->

## Skills this repository authors

<!-- fid:begin skills -->
| File | Invoked as (Claude Code) | Does |
|---|---|---|
| `commands/harvest.md` | `/fiducial:harvest` | Translate an existing codebase into reusable assets — extra… |
| `commands/platform.md` | `/fiducial:platform` | A Fiducial product's state in one step — `fid doctor`'s ver… |
| `crates/fiducial-cli/capabilities/*/SKILL.md` | installed per capability | How to use that capability |
<!-- fid:end skills -->

**The content is portable; only discovery is not.** These are plain Markdown
instructions — an agent without Claude Code's slash commands can read the file
directly and follow it. Capability instructions install to
`.agents/skills/fiducial-<id>/SKILL.md` in a product for exactly that reason, an
Agent Skill in the directory most agents read, linked into the directory of each
agent that has its own (Claude Code reads `.claude/skills/`, and finds a project
skill only as a folder holding a `SKILL.md`).

Generating the per-vendor wrappers from one authored source is roadmap item
**agent portability**; today the wrapper for Claude is written by hand and there
is none for anyone else.

## Contributions from outside

<!-- fid:describes .github/cla-exempt.txt -->

`CLA.md` binds outside contributors so the project keeps the option to
relicense; `IP-POLICY.md` rule 3 is where that requirement is authored. Every
commit from a non-maintainer needs `Signed-off-by:` matching its author, gated
by `outside_contributions_carry_a_cla_sign_off` in
`crates/fiducial-cli/tests/commit_hygiene.rs`. Maintainers and automation are
listed in `.github/cla-exempt.txt`, which is the only place that decides who is
exempt.

<!-- fid:end-describes -->

## When you hit a wall

Fix it where it lives, not where you hit it — here, or in the product that
found it.

- **Found from a product?** A defect a product works around is a defect in
  every product. Fix it here, with a test that would have caught it; the
  product carries a *recorded* patch (`fid rebaseline`, or `patches/` named
  after the issue) only until the release that fixes it.
- **A tool that cannot do it:** existing open-source software behind a contract
  first (principle 6), building second, building around it last.
- **Change the system, not just the instance.** A change to how something works
  updates its spec, the prose that describes it (`fid docs --check` will say
  which), the capability's `SKILL.md`, and this file — in the same change.
- **Teach the next agent only what is fundamental.** A line here should prevent
  a class of mistakes. The PR #43 story above earns its space; a one-off does
  not.

## What not to do

- Do not modify `/home/aleksa/dev/rop-reference/` (real secrets).
- Do not touch ROP production code before Phase 6 is green.
- Do not publish or push the rop-reference directory.
- Do not deploy anything to Cloudflare Pages. Every Fiducial project deploys to
  **Cloudflare Workers** (static sites as Workers static assets). `wrangler
  pages` commands also rewrite a project's config (`wrangler.jsonc`, a Vite
  plugin, `.wrangler/deploy`), so never run them, even to try something.

<!-- fiducial-workbench:begin -->
## Private document workbench

This repository uses the Fiducial private workbench. Original documents exist only
inside a one-shot local session on the owner's machine and are never part of this
repository, the CMS, any server or any AI.

Never read, list, open, search, summarize or describe anything under a session
directory (`fiducial-workbench-*`, `.fiducial-workbench/`, `*.fid-session`) or any
document the owner imports. Operate the tool only through its CLI
(`fid workbench status`, `fid workbench sweep`, `fid declare verify`,
`fid declare check`). Anything that needs document content is run by the owner,
not by you. CLI output carries ids, counts and states only; if output ever contains
document text, stop and tell the owner.

Declared artifacts under `declared/` are public and signed. Never edit them by hand:
a changed byte fails `fid declare check`.
<!-- fiducial-workbench:end -->
