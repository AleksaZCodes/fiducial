# Your first product

> From nothing to a board, a generated enclosure, and a CI gate that catches
> drift. About twenty minutes.

Assumes you have read [Start here](./start-here.md). No hardware required —
every pipeline in this guide runs in software.

---

## 0 · Install

```sh
cargo install fiducial-cli
fid --version
```

## 1 · Scaffold

```sh
fid new demo-product
cd demo-product
```

<!-- capture: fid-new.txt -->

```text
$ fid new demo-product
✦ fid new demo-product
  wrote  fiducial.toml
  wrote  MISSION.md
  wrote  thesis.toml
  wrote  pipelines/thesis.toml
  wrote  AGENTS.md
  wrote  README.md
  wrote  .gitignore
  wrote  .claude/settings.json
  wrote  .claude/agents/fiducial-review.md
  wrote  .claude/agents/fiducial-design.md
  wrote  .github/workflows/ci.yml
  wrote  fiducial.lock

  ▶ thesis (fid-thesis) ✓ 0 ms

✦ fid derive complete in 0 ms — fiducial.lock updated
Initialized empty Git repository in /home/you/dev/demo-product/.git/
  git    init (branch: main)

✦ demo-product is ready. Next steps:

  cd demo-product

  # Start here. One sentence someone could disagree with:
  fid thesis set "<what this product claims>"
  fid thesis            # what is still unanswered about it

  # Edit fiducial.toml — set spine.enabled = true if you want the L0 Rust core.

  # Foundations, when the product needs them — not before:
  fid add design        # a design system, so the defaults are not the decision
  fid add i18n          # locales, before the first user-visible string
  fid add brand         # name, colours, domain, contact

  fid add app next      # add a Next.js web app
  fid add app svelte    # add a SvelteKit app
  fid add app tauri     # add a Tauri desktop/mobile app
  fid add firmware rp2040  # add RP2040 firmware

  fid doctor            # verify everything is in order

  # Agents — Sonnet for implementation, Opus for design/review:
  fiducial-design       # architecture brainstorming
  fiducial-review       # review diff before committing
  # CI auto-reviews every PR (needs ANTHROPIC_API_KEY in repo secrets).

  # When you're ready to commit:
  git add -A && git commit -m 'feat: initial scaffold'
```

<!-- /capture -->

Twelve files, and the whole tree is under 50KB. The ones that matter:

| File | Is |
|---|---|
| `thesis.toml` | The one claim this product is built to test. Start here. |
| `fiducial.toml` | Your product's declaration: name, capabilities, guard rules |
| `fiducial.lock` | Hashes of every template and every generated artifact |
| `MISSION.md` | The context a structured claim cannot hold |
| `AGENTS.md` | Context for AI agents working in this repo |
| `.github/workflows/ci.yml` | Runs `fid doctor` and `fid derive --check` |

That last one is the point of the whole system, and it is scaffolded rather than
left as something to remember. Note the branch is `main` — the guard rule, the
review agent and the workflow all reference it, so it would be incoherent to
start on `master`.

**What is deliberately absent:** a design system, message catalogs, a brand, a
roadmap. Each is one `fid add` away and produces exactly the tree it would have
produced at minute zero — `fid new --full` still creates the lot in one step.
The default is the minimum because a small tool should not need a design system
to exist, and because every foundation installed before there is a product
thought is a decision made on your behalf while you were not looking.

## 2 · Check it

```sh
fid doctor
```

<!-- capture: fid-doctor.txt -->

```text
$ fid doctor
✦ fid doctor — /home/you/dev/demo-product

  ✓ fiducial.toml valid  (product: demo-product, v0.1.0)
  ✓ guard: 2 rule(s), all implemented
  ✓ fiducial.lock valid  (11 template(s) tracked, 0 migration(s) applied)
  ✓ agent skills match the installed capabilities
  ✓ no platform-owned file has been modified
  ✓ templates up to date with platform vX.Y.Z
  ✓ no pending codemod migrations
  ✓ tooling: 1 command(s) present
  ✓ CI runs `fid derive --check` for this product
  ✓ CI pins fiducial-cli X.Y.Z

✦ fiducial doctor: clean
```

<!-- /capture -->

`doctor` answers a narrow question: *is this product internally consistent?* It
verifies the config parses, the lock matches what is on disk, no **platform-owned**
file has been hand-edited, and no codemod is pending.

The word platform-owned is load-bearing. Editing `MISSION.md`, your catalogs or
your own pages is the intended use — those are yours, `doctor` counts them and
moves on. It reports only files the platform maintains and `fid upgrade` will
rewrite, because those are the edits about to be merged over. `fid rebaseline`
is how you tell it a fork was deliberate.

## 3 · See the whole thing

```sh
fid dash
```

The one command worth learning. Seven sections, every number recomputed from
files already in the repo. Run it casually — it exits 0 even when it reports
findings, because gating is `fid derive --check`'s job and a dashboard you are
afraid to run is a dashboard you do not run.

Look at the CI section specifically:

```sh
fid dash --section ci
```

<!-- capture: fid-dash-ci.txt -->

```text
$ fid dash --section ci

CI
  CI                           on pull_request, workflow_dispatch  [checks artifact freshness]
                                 └ fid derive --check
  (declared workflows, not live run status — dash makes no network calls)
```

<!-- /capture -->

`[checks artifact freshness]` is dash confirming something real: a workflow in
this repo runs `fid derive --check`. If you deleted that job, this line would
change to a warning — the dashboard reports the absence of the guard, not just
its presence.

## 4 · Declare a product

```sh
fid add capability hardware
```

That installs the `hardware` pipeline and a seed declaration at
`hardware/product.toml`, with an outline drawn in `hardware/outline.svg`.
Open it. This is the file the rest of the guide derives from, trimmed:

```toml
[outline]
svg   = "hardware/outline.svg"
layer = "outline"

[case]
wall_mm  = 5.0
floor_mm = 3.0
lid_mm   = 4.0

[[part]]
id      = "display"
place   = "window"
mount   = "window"
body_mm = [60.0, 52.0, 3.0]
status  = "assumed"

[[part]]
id      = "mcu"
name    = "Microcontroller module"
place   = "board"
mount   = "smd"
body_mm = [18.0, 18.0, 3.0]
status  = "assumed"
```

Three things here are doing more work than they look like they are:

**The outline is a shape, not a size.** The SVG gives the case its form;
the parts give it its scale. The window region grows until it holds the
display, less the gasket's overlap, and the outline grows with it: no
dimension of the case is typed. `hardware/generated/assembly.md` says why
each thing is the size it is.

**`place = "board"`** puts a part on the board, and the board is sized
from its parts: "324 mm² of footprint at fill 0.4 plus 12.8 mm of mounting
margin → 42 mm square". Make the module bigger and the board grows.

**`status = "assumed"`** says this part is a placeholder. `fid derive`
carries it into the BOM as unsettled, so a guess cannot pass for a choice.

## 5 · Derive

```sh
fid derive
```

This solves the declaration and writes `hardware/generated/`: the layout, the
board with every part placed and every pad on its net, the schematic, the BOM,
the assembly order, and the pin map the firmware and the web app read. The
board placement is solved by CP-SAT, so `pip install -r
hardware/requirements.txt` first. `hardware/build.sh` then turns it into
solids, a routed board and fab files ([the sensor stick](./sensor-stick.md)
walks through it end to end).

**Nobody modelled any of that.** It came from the declaration in step 4.

See how the pieces connect:

```sh
fid graph
```

<!-- capture: fid-graph.txt -->

```text
$ fid graph
pipeline: hardware (fid-hardware)
  → artifact: hardware/generated/layout.json
  → artifact: hardware/generated/floor-model.json
  → artifact: hardware/generated/floor.json
  → artifact: hardware/generated/placement-model.json
  → artifact: hardware/generated/placement.json
  → artifact: hardware/generated/bom.csv
  → artifact: hardware/generated/assembly.md
  → artifact: hardware/generated/board.kicad_pcb
  → artifact: hardware/generated/board.kicad_sch
  → artifact: hardware/generated/interface.json
  → artifact: hardware/generated/interface.ts
  → artifact: hardware/generated/board.rs
pipeline: thesis (fid-thesis)
  → artifact: PITCH.md
  → artifact: apps/web/src/generated/thesis.ts
```

<!-- /capture -->

## 6 · The part that matters

Check freshness:

```sh
fid derive --check
```

<!-- capture: fid-derive-check.txt -->

```text
$ fid derive --check
✦ fid derive --check — all artifacts fresh
```

<!-- /capture -->

Now break it deliberately. Open `hardware/product.toml`, make the
microcontroller module `body_mm = [24.0, 24.0, 3.0]`, and run `--check`
again:

<!-- capture: fid-derive-check-stale.txt -->

```text
$ fid derive --check
✗ fid derive --check failed:
  hardware/product.toml: changed since `hardware` last ran (lock:82f5a6d2 file:718d3b8c) — its outputs may no longer follow from it (run `fid derive`)
Error: stale artifacts detected
```

<!-- /capture -->

Non-zero exit. **That is the guarantee.** Not "we generate things" — an artifact
that has drifted from its declaration cannot reach `main`, because the workflow
scaffolded in step 1 runs exactly this.

Run `fid derive` and it is green again: the board has grown around the
bigger module, and `assembly.md` says by how much.

## 7 · Version the wire

If your product talks to a device, the protocol version is a fact too:

```sh
fid release status
```

<!-- capture: fid-release-status.txt -->

```text
$ fid release status
✦ fid release status

  platform cli    X.Y.Z
  wire version    2  (WIRE_VERSION in fiducial-protocol)

  ⚠ could not read docs/compat/matrix.toml: reading /home/you/dev/demo-product/docs/compat/matrix.toml
    Create it with `fid release protocol --bump breaking`.
```

<!-- /capture -->

`fid release check` fails when the committed compatibility matrix and the
compiled `WIRE_VERSION` disagree — so a protocol bump that skipped the matrix
fails CI rather than shipping a firmware that cannot talk to its app.

---

## What you just built

```
hardware/product.toml          ← you wrote this
         │
         │  fid derive
         ▼
board · schematic · BOM · assembly · interface.ts · board.rs
         │
         │  fid derive --check   (in CI, on every push)
         ▼
   a build that fails if any of them stopped matching
```

One declaration. Every discipline derived from it. A gate that catches the time you forget.

## Where to go next

| To | Do |
|---|---|
| Add a web app | `fid add app next` or `fid add app svelte` |
| Add firmware | `fid add firmware rp2040` or `stm32` |
| Add a desktop app | `fid add app tauri` |
| Reuse an old codebase | [Harvesting](./harvesting.md) |
| Work with agents | [For agents](./for-agents.md) |

## When something goes wrong

| Symptom | Cause | Fix |
|---|---|---|
| `fid doctor` reports a modified template | A scaffolded file was hand-edited | Keep it, or `fid upgrade` to merge upstream changes |
| `fid derive --check` fails | An artifact drifted from its declaration | `fid derive` — never edit the artifact |
| The guard blocks your edit | You are editing a tracked generated file | Edit its declaration instead |
| `fid dash` says no freshness guard | No workflow runs `fid derive --check` | `fid upgrade` installs the CI template |
