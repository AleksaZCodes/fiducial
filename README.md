# Fiducial Core

*The open platform. Products and clients are built on it; a client such as an editor or a hosted workbench is a separate product with its own mission, thesis and roadmap.*

<!-- fid:describes thesis.toml -->
> **Take any idea to a robust, running product with AI agents, with nothing drifting.**

That is the platform's thesis ([`thesis.toml`](thesis.toml), `fid thesis`). How:
**declare each fact once, derive every artifact from it**, and gate the result.
<!-- fid:end-describes -->

Fiducial is a cross-domain build system for products that span **web, firmware,
electronics, mechanical, simulation and content** — built at the quality and pace
that normally needs a team, by one person working with agents.

Not by working harder at each domain. By deleting the work that exists only
because the domains don't talk to each other.

The platform's job is to make every declaration a typed file that any editor, client or agent can read and write; `fid studio` serves that as a local contract.

---

## The problem it removes

In a cross-domain product the same fact gets written down many times:

- a **pin assignment** — in the schematic, the firmware, the test rig, the docs
- a **protocol message** — in the firmware, and again in the web client
- a **board dimension** — in the PCB tool, the enclosure model, the marketing render

Every duplicate is a place where reality drifts from itself. Drift is discovered
late, in the field, expensively.

So: **one declaration, many derivations.** The declaration is typed,
machine-readable and lives in git. Everything downstream is generated, and
generated artifacts are never hand-edited.

## The shape of the system

Three ideas stacked, and each one exists to make the one above it cheap.

```
                        ┌───────────────────────────────┐
   DECLARE              │  board.interface.json         │   typed facts,
   a fact, once         │  fiducial.toml  ·  messages/  │   inert, in git
                        └───────────────┬───────────────┘
                                        │
                                  fid derive          ← gated by --check
                                        │
        ┌───────────────┬───────────────┼───────────────┬───────────────┐
        ▼               ▼               ▼               ▼               ▼
   DERIVE          enclosure       TypeScript      wrangler.toml    migrations
   every artifact  STL · GLB       types           (deploy cfg)     SQL schema
        │
        └── never hand-edited · hashed into fiducial.lock · stale ⇒ CI fails

        firmware · desktop · browser · edge · CLI     ← many runtimes
                          ╲   │   ╱
   RUN IT ANYWHERE  fiducial-protocol                  ← one waist
                          ╱   │   ╲
        USB serial · Web Serial · WebUSB · BLE · LoRa  ← many transports
```

Logic lives as far down as it can. The `no_std` Rust spine compiles for the host,
`wasm32`, and two embedded targets **on every commit** — so a behaviour written
once runs in a browser, on a desktop, at the edge, and on a microcontroller, and
outlives every framework above it.

## A worked example

```sh
cargo install fiducial-cli

fid new my-product && cd my-product
fid add capability hardware   # one declaration → case, board, schematic, BOM, interface
fid add capability firmware-rp2040
fid derive                    # run every pipeline, hash every output
fid dash                      # roadmap, decisions, CI, pipelines, freshness
fid studio                    # serve the editing contract for a client (a browser, a desktop tool)
```

Declare the product once, in `hardware/product.toml`: its outline, its parts,
and what each pin connects to (an excerpt):

```toml
[[part]]
id     = "mcu"
symbol = "MCU_RaspberryPi:RP2040"
pins   = { GPIO4 = "SENSOR_SDA", GPIO5 = "SENSOR_SCL", GND = "GND" }

[[part]]
id   = "r-sda"
pick = { category = "Resistors", package = "0603", value = "4k7", has = ["1%"] }  # resolved to a real LCSC part, locked
pins = { 1 = "SENSOR_SDA", 2 = "3V3" }

[firmware]
mcu = "mcu"
```

Then `fid derive` produces — with nobody modelling, drawing or copying anything —

- the **case** around the parts, with every socket's window cut, and the
  **board** inside it: placed by a constraint solver, every pad on its net;
- the **schematic**, and the **BOM**, each part's LCSC number taken from
  `hardware/parts.lock`;
- `interface.ts` — the nets as a **TypeScript type**, for the app that talks
  to the device;
- `board.rs` — the **firmware's pin map**: `board::sensor_sda!(p)` is
  `p.PIN_4`.

`hardware/build.sh` then routes the board, builds every solid, checks that
it all fits and goes together, and writes the files a board house needs to
make and assemble it.

Move `SENSOR_SDA` to `GPIO6` and the copper, the schematic and the firmware
move with it — the firmware with no edit. Rename it, and firmware or web code
still using the old name stops compiling. Until `fid derive` has run,
`fid derive --check` names every artifact that no longer matches the
declaration and exits non-zero. It runs in CI, so an artifact that did not
follow its declaration fails the build instead of shipping. That is the whole
contract.

The whole of it, on a real product: [`examples/sensor-stick/`](examples/sensor-stick)
is a USB-C temperature and humidity stick — case, routed board, orderable fab
files, firmware and a web page from one declaration, built end to end in CI —
and [how it was made](docs/guides/sensor-stick.md), step by step.

## A system of computers, from one file

A real product is rarely one board. A controller in every room, a Raspberry Pi
server and a web app each need the same facts, and writing them where each
needs them is the drift this platform exists to remove. `topology.toml` declares
them once: which computers exist, what runs on each, what connects them, and
which settings a person can change.

```toml
[[system]]
id    = "site"
nodes = ["controller", "server"]

[[node]]
id       = "controller"
kind     = "mcu"                      # any toolchain: target, runtime and language are free text
target   = "riscv32imac-unknown-none-elf"
language = "rust"
firmware = "controller"
interfaces = ["wifi", "i2c0"]

[[node]]
id       = "server"
kind     = "host"
runtime  = "linux-compose"
apps     = ["server"]
interfaces = ["eth0"]

[[bus]]
id      = "lan"
type    = "ip"
protocol = "mqtt"
tls     = true                        # MQTT without TLS is refused, not warned about
broker  = "server"
connect = ["controller.wifi", "server.eth0"]
```

`fid derive` turns it into the pin and parameter tables each firmware reads (in
Rust, C or JSON, whatever the node's language is), the topic table, the
broker's access rules, the server's `compose.yaml`, and wiring, sequence and
storage diagrams; `--check` holds all of them to the file. A second room is one
more `[[node]]`. It refuses what cannot be true: anything crossing a system
boundary, a default outside its range, an I²C address clash, a pin used for two
things, a bill of materials over its cost ceiling.

Buses carry their physics too: CAN and CAN-FD (with ISO-TP) and RS-485 (with
Modbus RTU) declare a bit rate or baud, and a Linux host declares its real-time
setup (`priority`, `cpu`, `lock_memory`), which `fiducial-rt` applies. Products
that measure and switch things add the optional `monitoring` capability for
points, rules, schedules and the cards a web app shows them with. A product that
is a game controller or a flight controller never installs it.

CI runs the derived broker rules against a real Mosquitto and the server's AI
adapter against a real Ollama model, not only against their schemas. Not built:
CAN controller drivers (SocketCAN, FDCAN). Not tested: flashing a board.

## One design system, in the open formats

`design-system.md` is the one declaration: four type roles, a corner strategy,
a palette that is **measured** (a pair that misses its WCAG minimum fails
`fid derive`), and the reasons beside each value. Every standard a design tool
or another product speaks is derived from it and gated, never written twice:

| Derived file | Is | Read by |
|---|---|---|
| `apps/web/src/app/tokens.css` | the stylesheet: shadcn-named variables and Tailwind v4's `@theme inline` | the product |
| `design/tokens.json` | [W3C Design Tokens](https://www.designtokens.org/) format | Figma, Style Dictionary, Tokens Studio |
| `registry.json` | a [shadcn registry](https://ui.shadcn.com/docs/registry): theme, stylesheets, every component, and a `registry:base` that installs all of it | any project, with `npx shadcn add`, and no `fid` |

The product's UI is shadcn: components come from its registries, through its
CLI, and `fid` only declares which registries a product uses
(`[design.registries]`, written into `components.json`). Another product, or a
fresh sandbox, adopts the whole system with `npx shadcn add @yours/base`, or
`npx shadcn add owner/repo/base` straight from a public repository.
`scripts/verify-design-registry.sh` runs the real `shadcn build`, a second
product's install and Style Dictionary on every change and every week.

## Agents get the right skill, per technology

A capability names the vendor's own skill for the technology it uses (shadcn's
for components, Cloudflare's for Workers). They are installed by the open
`skills` CLI into `.agents/skills/`, where Codex, Cursor, Copilot, Gemini CLI,
OpenCode and Claude Code read them, and only while a capability needs one. See
*The eight kinds* below.

## What you can add to it

Nothing above is special-cased into the CLI. Each of these is a **capability** —
a named, versioned extension that contributes declarations, pipelines, guard
rules and a skill for agents. `fid new` generates none of them; you add what the
product actually needs.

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

### A physical product, from one file

`hardware` is the capability that goes furthest. One `hardware/product.toml`
names an outline in any SVG (a logo works), the regions on it, and the parts —
each a real KiCad symbol, footprint and STEP model, with its LCSC number and
its datasheet. `fid derive` solves the case round them, sizes and sections the
board, places its parts with a constraint solver (OR-Tools CP-SAT — every rule
a constraint, and a contradiction named rather than guessed at), wires every
pin to its net, and writes a gated layout, BOM, KiCad board and schematic. `hardware/build.sh`
then routes and DRCs the board (Freerouting), builds the solid model and fails
on any interference, unsealed joint or part that cannot go in, and exports
Gerbers, STEP and a review pack of renders. Where the vocabulary stops, a
product adds its own geometry (`hardware/shapes.py`) or its own STEP model,
and the checks still run over it.

Everything a part needs travels with it, in KiCad's own library layout:
`hardware/lib/` holds the symbols, footprints, models and datasheets (with
text copies), hash-checked, and `hardware/lib/PARTS.md` puts every part on one
page — what it is, its files, every pin's net — as the context a person or an
agent starts from.

<!-- fid:describes crates/fiducial-cli/src/adapter.rs#pub static CONTRACTS -->

Vendors sit behind **adapter contracts**, chosen per product in `[adapters]`.
Every contract ships with `none` — a real, working implementation, not a
placeholder, which is what makes it cost nothing to wire in from the first
commit. A name under *Planned* cannot be selected and fails with a message
saying so: a selectable name with nothing behind it is a promise the platform
does not keep.

A vendor may be implemented on one side only. `d1` has no Rust class, because a
Workers binding exists only inside a Worker; `sqlite`, `native` and `ollama` have
no TypeScript class, because the self-hosted Rust server is what reads them. The
generated TypeScript factory throws a message saying so when one of those is
read, rather than quietly building `none`.

Three of those `none`s **fail rather than succeed silently**: `auth`, `ai` and
`systemOne`. The difference is whether the caller reads a result. A no-op send
or enqueue is indistinguishable from the real thing at the call site — the
caller wanted an effect elsewhere. A session, a completion and a decision *are*
the result, so returning a fabricated one turns "no vendor selected" into a
logged-in stranger, a blank answer in the UI, or a confidently wrong branch
taken in production — and all three get debugged as bugs somewhere else. They
still cost nothing to wire in: constructing them is free, and nothing fails
until something actually asks.

<!-- fid:end-describes -->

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

Both tables are generated from the registries that enforce them, by
`fid context`, and CI fails if they drift from the code.

## How you extend it

### A capability is a directory

There is no plugin API to learn and no CLI release to wait for. The **layout is
the manifest** — `fid` derives the capability from the directory, and a
third-party capability goes through the same derivation, the same conformance
checks and the same lock entry as a built-in.

```
my-capability/
├── SKILL.md              ← the only required file: how an agent uses this
├── capability.toml       ← optional: description, guard rules, [config] seed,
│                           declared directories, required adapter contracts
├── declarations/         ← typed facts, installed at the path below this dir
│   └── messages/en.json
├── pipelines/
│   └── i18n.toml         ← name, executor, args, outputs
└── anything-else         ← a plain template file, copied in, gated by nothing
```

Scaffold one, then install it from anywhere — a directory, or a git repository
pinned in `fiducial.lock` at the commit it resolved to:

```sh
fid capability new my-sensor                    # scaffold the directory above

fid add capability my-sensor --from ./capabilities/my-sensor
fid add capability stripe    --from git:https://github.com/acme/fid-stripe#v1.2.0
fid capability check                            # conformance, once installed
```

One file is a complete capability. The failure mode for an extension system is
ceremony, so `capability.toml` is optional and a capability without one takes
its description from the first line of prose in its own skill.

### The eight kinds, and why the difference is not cosmetic

<!-- fid:describes crates/fiducial-cli/src/capability/manifest.rs#pub fn derive -->

| Kind | Is | Example |
|---|---|---|
| **Declaration** | a typed fact, written once, inert — a file, a `fiducial.toml` block, or a directory the product fills | `hardware/product.toml`, the `[i18n]` block, `migrations/` |
| **Pipeline** | reads declarations, produces artifacts, **gated by `fid derive --check`** | `pipelines/hardware.toml` |
| **Adapter** | a swappable vendor behind a fixed contract | `storage = "r2"` |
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
product that has this capability but not the other one?* A React component in
a SvelteKit app is the case it exists for. Install order does not matter —
adding the target capability later back-fills what the others were holding.

Filing one as another is not a style mistake. A pipeline outside `pipelines/` is
installed and never runs; a `pipelines/` file listed as a template is installed
and never gated. `fid capability check` rejects both.

### A pipeline is four lines

```toml
name     = "enclosure"
executor = "fid-mesh"
args     = ["board/board.interface.json"]
outputs  = [
  "enclosure/case-base.stl",
  "enclosure/case-lid.stl",
  "enclosure/gasket.stl",
  "enclosure/case.glb",
]
```

`outputs` is what makes it gated: `fid derive` hashes each one into
`fiducial.lock`, and `fid derive --check` fails when a hash no longer matches
what the declaration implies.

`inputs` closes the other half. An output can match its hash while the file it
was derived *from* has moved — a logo redrawn, a schema another tool rewrote —
and nobody re-derived. Files listed in `inputs` (and those a built-in executor
knows it reads, such as the SVGs a `hardware/product.toml` addresses) are
hashed into the lock too, and `--check` names the one that moved.

<!-- fid:describes crates/fiducial-cli/src/commands/derive.rs#fn run_pipeline_command -->

Executors are `shell` and `cargo-test` — which need no platform change at all —
plus the in-process ones (`fid-validate`, `fid-mesh`, `fid-i18n`, `fid-brand`,
`fid-thesis`, `fid-address`, `fid-deploy`, `fid-security`, `fid-compose`, `fid-identity`, `fid-adapters`, `fid-schema`,
`fid-legal`, `fid-analytics`, `fid-consent`, `fid-design`, `fid-protocol`, `fid-topology`, `fid-monitoring`, `fid-hardware`). Reach for `shell` first; a new in-process executor
is warranted only when the work is genuinely a Rust library call rather than a
tool invocation.

A `shell` pipeline that runs `node` runs under Node's permission model: it may
read its script's directory, its own `pipelines/<name>.toml`, its declared
`inputs` and `node_modules`, and write only where its `outputs` go. A script
that reads a file it does not declare fails naming that file, instead of
producing an output whose input the lock never recorded.

`fid-design` is the clearest case of that line: it parses a declaration, runs
OKLCH-to-sRGB conversion and WCAG contrast arithmetic over the palette, and
fails the derive when a declared pair misses its minimum. Shelling out would
mean shipping a script and a language runtime to do arithmetic the binary
already can.

<!-- fid:end-describes -->

### Adding a vendor to a contract

Implement the contract in `crates/fiducial-adapters` (and its TypeScript mirror
in `packages/adapters`), then move the vendor from `candidates` to
`implementations` in `crates/fiducial-cli/src/adapter.rs`. The table above and
the error message a user sees both derive from that one move.

One place does need the new name: `REAL_VENDORS` in
`packages/adapters/src/generated-factory.test.js`, which is the list of vendor
selections CI actually compiles the generated factory for. A vendor missing
from it is generated and never typechecked, so the suite names itself in that
comment rather than leaving it to be discovered.

Deeper detail: [`docs/specs/2026-09-15-external-capabilities.md`](./docs/specs/2026-09-15-external-capabilities.md)
and [`docs/specs/2026-09-14-capability-taxonomy.md`](./docs/specs/2026-09-14-capability-taxonomy.md).

## Documentation

**New here?** [Start here](./docs/guides/start-here.md) explains what this is and
why it is shaped that way, then [Your first product](./docs/guides/first-product.md)
takes you from nothing to a generated enclosure and a CI gate in about twenty
minutes.

| Read | For |
|---|---|
| [**docs/guides/**](./docs/guides/) | Step-by-step guides for humans and agents |
| [`AGENTS.md`](./AGENTS.md) | Working here as an agent — layout, rules, build commands |
| [`MISSION.md`](./MISSION.md) | Why this exists. The tiebreaker for ambiguous decisions. |
| [`ARCHITECTURE.md`](./ARCHITECTURE.md) | How the layers fit together. |
| [`STACK.md`](./STACK.md) | Every technology choice, enumerated. |
| [`ROADMAP.md`](./ROADMAP.md) | What is intended, in order — and so what is next. |
| [`SHIPPED.md`](./SHIPPED.md) | What was built, phase by phase. |
| [`docs/protocol/`](./docs/protocol/) | The wire specification + conformance vectors. |
| [`docs/specs/`](./docs/specs/) | Design decisions, append-only. |

Each crate and package carries its own README — start with
[`fiducial-cli`](./crates/fiducial-cli) if you want to build something, or
[`fiducial-core`](./crates/fiducial-core) if you want to see the spine.

## Repository

`firmware/` is a separate Cargo workspace (Embassy; RP2040 + STM32), and `docs/`
holds the specs, the protocol and the compatibility matrix. The two workspaces
this repository builds:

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

## License

MIT — see [`LICENSE`](./LICENSE).

Product repos, domain logic, novel protocols and hardware designs are private;
see [`IP-POLICY.md`](./IP-POLICY.md).

Contributions are welcome and need a sign-off — see [`CLA.md`](./CLA.md). It
exists so the project keeps the option to relicense later: that option is
destroyed silently by the first contribution merged without one, and cannot be
recovered afterwards.
