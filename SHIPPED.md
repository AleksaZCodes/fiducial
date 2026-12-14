# Fiducial — What Shipped

_The record of what was **built**, phase by phase. For what is **intended**, see
[`ROADMAP.md`](ROADMAP.md)._

_Formerly `PHASES.md`. Renamed 2026-09-14 — the name read as a plan, which is the
roadmap's job. See `docs/specs/2026-09-14-phases-renamed-to-shipped.md`. Phase
numbering is unchanged._

---

> **This file looks backwards only.** What is next is in
> [`ROADMAP.md`](ROADMAP.md), which holds the order of work and the ⬜ 🟡 ✅
> markers; `fid dash` derives the next item from them. A "current phase" line
> lived here until 2026-09-15 — reinstated by the very commit whose spec said it
> had been removed "precisely so it would hold only the record" — and it was
> wrong twice over: it duplicated the roadmap, and "between phases" was a state
> the numbering cannot express, because a phase does not exist until work ships.

**Phase 0 — complete ✅ (2026-09-06)**

| Deliverable | Status |
| --- | --- |
| Repo `AleksaZCodes/fiducial` (public, MIT) | ✅ https://github.com/AleksaZCodes/fiducial |
| `MISSION.md`, `STACK.md`, `LICENSE`, `IP-POLICY.md` | ✅ |
| `crates/fiducial` v0.1.0 → crates.io | ❌ **not on crates.io** — recorded as published, verified absent 2026-09-16. **Resolved 2026-09-16:** never published, not published-then-removed — all fifteen names return "does not exist" and a yanked crate still resolves. This row recorded an intention. See `docs/specs/2026-09-16-the-rust-crates-release-in-lockstep.md` |
| `@fiducial/fiducial` v0.1.0 → js registry (`@fiducial` org created) | ✅ published · placeholder, deprecated and removed from the repo 2026-12-07 |
| Design spec → `docs/specs/2026-09-06-fiducial-design.md` | ✅ |

**Phase 1 — complete ✅ (2026-09-06)**

> Monorepo skeleton: Turborepo, Changesets, host Cargo workspace, release CI.
> Done when a trivial package publishes and installs in a scratch project.

| Deliverable | Status |
| --- | --- |
| Turborepo (`turbo.json`) wiring `build`, `typecheck`, `lint`, `test`, `dev` | ✅ |
| `@changesets/cli` + `.changeset/config.json` | ✅ |
| `pnpm build` + `pnpm typecheck` green via turbo | ✅ |
| `cargo build` + `cargo test` green | ✅ |
| `.github/workflows/ci.yml` (Rust + JS, runs on PR + push to main) | ✅ |
| `.github/workflows/release.yml` (changesets/action → npm + crates.io) | ✅ |
| `CLAUDE.md` + `AGENTS.md` — portable project context for agents | ✅ |
| Secrets needed: `CARGO_REGISTRY_TOKEN` in repo settings; npm publishes via trusted publishing (OIDC, no token) | ⚠️ set manually |

**Phase 2 — complete ✅ (2026-09-06)**

> Vertical slice: `fiducial-core` (`no_std`) + `fiducial-wasm` + 4-target CI matrix.
> Done when one function runs in a browser, in Tauri, and blinks an LED on an RP2040.

| Deliverable | Status |
| --- | --- |
| `crates/fiducial-core/` — `#![no_std]`, `version()`, `DeviceId`, 6 tests | ✅ |
| `crates/fiducial-wasm/` — wasm-bindgen wrapper, `fiducialVersion()`, `DeviceId` JS class | ✅ |
| `firmware/` — separate Cargo workspace (Embassy 0.10, embassy-rp 0.10) | ✅ |
| `firmware/shared/` — target-agnostic helpers, blink timing constants | ✅ |
| `firmware/rp2040/` — Embassy blink importing fiducial-core via `fiducial-firmware-shared` | ✅ |
| 4-target `cargo check` (x86_64, wasm32, thumbv6m, thumbv7em) — all green locally | ✅ |
| CI: `spine` job matrix + `wasm-pack` job + `firmware` job added to `ci.yml` | ✅ |
| Flash to RP2040 + verify `defmt` log shows `fiducial-core` version | ⚠️ manual (no hw in CI) |

**Phase 3 — complete ✅ (2026-09-06)**

> `fid` CLI: `new`, `add`, `doctor`; `fiducial.lock`; guard configurable and shell-aware.
> Done when `fid new` yields a building repo, `fid doctor` is clean, and the §11 false-positive cannot recur.

| Deliverable | Status |
| --- | --- |
| `crates/fiducial-cli/` — `fid` binary, added to host workspace | ✅ |
| `fid new <name>` — scaffold: fiducial.toml, fiducial.lock, MISSION.md, AGENTS.md, .claude/settings.json, .gitignore, README.md, git init | ✅ |
| `fid add app\|module\|firmware <target>` — real capability install for next/tauri/worker/rp2040 | ✅ |
| `fid doctor` — checks config, lock, and template hash integrity | ✅ |
| `fid guard-check` — shell-aware PreToolUse hook; tokenizes before matching; §11 false-positive cannot recur | ✅ |
| `fiducial.lock` — SHA-256 per template file, records source version | ✅ |
| 11 guard unit tests covering false-positive cases, pipelines, sudo, env assignments | ✅ |
| `packages/cli/` — `@fiducial/cli` npm shim with 2 passing tests | ✅ |

**Phase 3b — complete ✅ (2026-09-06)**

> Capability mechanism: a capability installs, activates guard + skill.

| Deliverable | Status |
| --- | --- |
| `capability.rs` — `CapabilityDef` type, built-in registry, `install()`, `check_capability()` | ✅ |
| Built-in capabilities: `web-next`, `firmware-rp2040`, `tauri`, `worker-cloudflare` | ✅ |
| Each capability: template files + `SKILL.md` (mandatory per §3.3) + guard rules | ✅ |
| `fid capability list [--all]` — show installed + available | ✅ |
| `fid capability check [--capability <id>]` — conformance validation | ✅ |
| `fid capability new <name>` — scaffold a new first-party capability | ✅ |
| `fid add app next\|tauri\|worker` / `fid add firmware rp2040` — real installs | ✅ |
| `fid derive`, `fid upgrade`, `fid graph` — stubs with accurate help (Phase 4) | ✅ |
| Comprehensive `--help` on all commands with `long_about`, `after_long_help`, `long_help` | ✅ |
| `fid doctor` stays clean after capability install (lock re-baselines `fiducial.toml`) | ✅ |

**Phase 6 — complete ✅ (2026-09-07)**

> ROP characterization harness — golden-file tests for every pure function.
> Done when: Green on unmodified ROP; fails on injected change.
> Lives at: `/home/aleksa/dev/rop-harness/` (standalone repo — not in fiducial)

| Deliverable | Status |
| --- | --- |
| `rop/subject/game-logic.ts` — verbatim copy of ROP's pure game-logic (no I/O) | ✅ |
| `rop/subject/types.ts` — verbatim copy of ROP's shared types | ✅ |
| `rop/golden/game-logic.json` — 39 golden expected outputs across 10 exported functions | ✅ |
| `rop/game-logic.char.test.ts` — 36 characterization assertions; green on unmodified subject | ✅ |
| `rop/inject.char.test.ts` — 3 injection assertions; proves harness detects semantic divergence | ✅ |
| `vitest.config.ts` — isolated `forks` pool; each file gets its own worker | ✅ |

**Phase 5 — complete ✅ (2026-09-07)**

> Claude Code plugin: six-line activation block → guard active in any scratch repo.

| Deliverable | Status |
| --- | --- |
| `.claude-plugin/plugin.json` — plugin manifest (`name`, `version`, `commands`, `strict`) | ✅ |
| `hooks/hooks.json` — auto-discovered `PreToolUse` hook: `fid guard-check` on every Bash call | ✅ |
| `commands/platform.md` — `/fiducial:platform` skill: core commands, guard rules, propagation guide | ✅ |
| `templates/claude-settings.json.tmpl` — changed from direct hook config to the 6-line plugin activation block | ✅ |
| `templates/AGENTS.md.tmpl` — documents `/fiducial:platform` slash command, mentions plugin as guard source | ✅ |
| `fid doctor` — migration filter: only surfaces migrations for installed capabilities (no spurious warnings) | ✅ |
| End-to-end: `fid new scratch-test` → `.claude/settings.json` has 6-line block → `fid doctor: clean` | ✅ |

**Phase 9 — complete ✅ (2026-09-08)**

> `fiducial-quantity` + `fiducial-model` + `fid derive/graph` + types pipeline.
> Done when: A protocol edit regenerates TS types; stale artifact or violated assertion fails CI.

| Deliverable | Status |
| --- | --- |
| `crates/fiducial-quantity/` — `#![no_std]` `Quantity<D>`, `Tolerance`, `AssertionError`, 7 tests | ✅ |
| `crates/fiducial-model/` — `#![no_std]` `Fact<T>`, `Decision`, `PipelineMeta`, 4 tests | ✅ |
| `packages/wasm-bridge/` — `@fiducial/wasm-bridge` v0.1.0 — generated TS types entry point | ✅ |
| `packages/wasm-bridge/src/generated.ts` — generated by `cargo test --features ts -p fiducial-wasm` | ✅ |
| `crates/fiducial-wasm/` — `ts-rs` optional dep + `ts` feature; `ts_export` module exports boundary types | ✅ |
| `fid derive` — real impl: discovers `pipelines/*.toml` + built-in types pipeline; runs executors; records artifact hashes in `fiducial.lock [artifacts]` | ✅ |
| `fid derive --check` — re-hashes outputs vs lock, exits non-zero on stale artifacts | ✅ |
| `fid graph` — emits pipeline DAG in text / dot / json | ✅ |
| `fiducial.lock` — `[artifacts]` section with `ArtifactRecord` (pipeline, source_version, hash) | ✅ |
| CI: `types-pipeline` job — regenerates TS types, `git diff --exit-code` catches staleness | ✅ |
| CI: spine matrix extended to check `fiducial-quantity` and `fiducial-model` for all 4 targets | ✅ |

**Phase 11 — complete ✅ (2026-09-08)**

> `fiducial-protocol` (no_std framing) + `fiducial-tauri` (serial transport) + Tauri desktop capability.
> Done when the desktop app can open a USB serial port, frame a message, and decode a reply.

| Deliverable | Status |
| --- | --- |
| `crates/fiducial-protocol/` — `#![no_std]` frame encoder/decoder; `[MAGIC\|LEN_LO\|LEN_HI\|PAYLOAD\|CRC8]`; 9 tests | ✅ |
| `fiducial-protocol` — CRC-8 XOR fold; `FrameDecoder<N>` state machine; resync on bad magic; oversized frame rejection | ✅ |
| `crates/fiducial-tauri/` — `SerialTransport` (open, send, recv); `list_ports()`; `TransportError` | ✅ |
| `capabilities/tauri/` — 5-file template: `tauri.conf.json`, `Cargo.toml`, `build.rs`, `src/lib.rs`, `src/main.rs` | ✅ |
| Tauri commands: `cmd_list_ports`, `cmd_connect`, `cmd_disconnect`, `cmd_send`, `cmd_recv` | ✅ |
| `crates/fiducial-cli/src/capability.rs` — `tauri` capability expanded to 5 templates | ✅ |
| `crates/fiducial-cli/src/templates.rs` — 4 new `CAP_TAURI_*` constants + `raw()` entries | ✅ |
| CI: `fiducial-protocol` added to 4-target spine matrix; `apt-get install libudev-dev` for serialport | ✅ |
| `cargo clippy --all-features -D warnings` clean; `cargo fmt` applied; all 15 test suites green | ✅ |

**Phase 12 — complete ✅ (2026-09-08)**

> `firmware/rp2040` + `stm32`, probe-rs + defmt, LoRa via `lora-rs`.
> Done when `fid add firmware rp2040|stm32` yields a flashable project sharing L0 with the desktop app.

| Deliverable | Status |
| --- | --- |
| `firmware/stm32/` — STM32F401 Embassy firmware (Cortex-M4F, thumbv7em-none-eabihf); blinks PC13 via embassy-stm32 0.6 | ✅ |
| `firmware/Cargo.toml` — workspace extended to include `stm32` member + `embassy-stm32 0.6` dep | ✅ |
| `firmware/shared/` — `lora` feature added: `lora-modulation 0.1`, EU868 channel/DR constants | ✅ |
| Workspace-level `[profile.dev/release]` in `firmware/Cargo.toml`; per-crate tables removed | ✅ |
| `capabilities/firmware-rp2040/` — expanded from README-only to full flashable scaffold (10 templates) | ✅ |
| `capabilities/firmware-stm32/` — new capability: 9 templates + SKILL.md | ✅ |
| `fid add firmware stm32` — wired to `firmware-stm32` capability (was stub) | ✅ |
| CI: `firmware` job extended — `cargo check --target thumbv7em-none-eabihf` + `libudev-dev` install | ✅ |
| `cargo check --target thumbv6m-none-eabi` (rp2040) — green | ✅ |
| `cargo check --target thumbv7em-none-eabihf` (stm32) — green | ✅ |
| `cargo build --workspace` (host) — green | ✅ |

**Phase 14 — complete ✅ (2026-09-08)**

> EDA pipeline: atopile → KiCad → `board.interface.json` + fab outputs.
> Done when: A board change regenerates every output; `--check` catches staleness.
>
> **Correction, 2026-09-30:** what shipped is the schema, its validation and the
> freshness gate. No pipeline runs atopile or KiCad, and the fab-output pipeline
> is a comment in `eda.toml`. The title above is what was intended; see
> `docs/specs/2026-09-30-a-physical-product-is-parts-in-regions.md`.

| Deliverable | Status |
| --- | --- |
| `crates/fiducial-eda/` — `#![no_std]` `BoardInterface`, `Connector`, `Pin`, `PinDirection`, `NetClass`, `Board` types; `serde` derive | ✅ |
| `fiducial-eda` — `validate(json: &str) -> Result<BoardInterface, ValidationError>` under `std` feature; 10 tests | ✅ |
| `capabilities/eda/` — `fid add eda`: installs `board/main.ato`, `board/board.interface.json` (seed), `pipelines/eda.toml` | ✅ |
| `pipelines/eda.toml` — `fid-validate` executor; `board/board.interface.json` tracked as artifact | ✅ |
| `fid derive` — `fid-validate` executor validates JSON schema in-process; no atopile/KiCad required for CI | ✅ |
| `fid add eda` — `AddTarget::Eda` variant; installs `eda` capability | ✅ |
| `packages/board-schema/` — `@fiducial/board-schema` v0.1.0 — TypeScript types + `parseBoardInterface()` | ✅ |
| CI `eda-pipeline` job — `cargo test --features std -p fiducial-eda` validates seed schema on every commit | ✅ |
| CI spine matrix extended to check `fiducial-eda` for all 4 targets | ✅ |
| `pnpm build` + `pnpm test` — all 15 workspace tasks green | ✅ |

**Phase 15 — complete ✅ (2026-09-08)**

> `fiducial-geometry` + `fiducial-mesh` + `viewer3d-react` + tolerance profiles.
> Done when: Board outline → generated enclosure → printable STL and a GLB on a marketing page.

| Deliverable | Status |
| --- | --- |
| `crates/fiducial-geometry/` — `#![no_std]` `Point2/3`, `Vec2/3`, `BoundingBox`, `Polygon`; tolerance profiles FDM/Resin/CNC; 11 tests | ✅ |
| `crates/fiducial-mesh/` — `#![no_std]` + alloc; `extrude_board()` → watertight box mesh (12 triangles, 24 vertices); 11 tests | ✅ |
| `to_stl_binary()` — binary STL (80-byte header + 50 bytes/triangle); correct header tag and size verified | ✅ |
| `to_glb()` — minimal glTF 2.0 binary; POSITION + NORMAL VEC3, SCALAR UNSIGNED_INT indices; GLB magic/version/length verified | ✅ |
| `packages/viewer3d-react/` — `@fiducial/viewer3d-react` v0.1.0 — `BoardViewer` React FC; Three.js + GLTFLoader + OrbitControls; auto-framing via Box3 | ✅ |
| 6 viewer3d tests: exports present, BoardViewer is function, GLB magic bytes, header offsets, STL size formula | ✅ |
| CI: `fiducial-geometry` + `fiducial-mesh` added to 4-target spine matrix | ✅ |
| CI: `mesh-gen` job — `cargo test -p fiducial-geometry` + `cargo test --features std -p fiducial-mesh` | ✅ |
| `cargo clippy --all-features -D warnings` clean; `cargo fmt` applied; all test suites green | ✅ |
| `pnpm build` + `pnpm typecheck` + `pnpm test` — all 17 workspace tasks green | ✅ |

**Phase 15 — enclosure generation (completing the done-condition)**

| Deliverable | Status |
| --- | --- |
| `generate_enclosure()` / `enclosure_for()` — watertight open-top tray (28 triangles: outer shell, cavity, mitred rim) | ✅ |
| `EnclosureParams::from_outline()` — clearance = 2× process XY accuracy, wall/floor = process min wall thickness; builder overrides | ✅ |
| Tolerance profiles now drive geometry — identical board yields a tighter enclosure on resin/CNC than FDM (asserted in tests) | ✅ |
| `Polygon` consumed — `BoardOutline::to_polygon()`; enclosure sizes from its bounding box, so a non-rectangular outline is a one-method change | ✅ |
| `outline` block added to `BoardInterface` (optional; `width_mm`, `height_mm`, `thickness_mm`, `tolerance`) — the declaration meshes derive from | ✅ |
| `validate()` rejects non-positive dimensions and unknown tolerance names; `ValidationError` implements `std::error::Error` | ✅ |
| `fid-mesh` executor in `fid derive` — writes `.stl`/`.glb` by extension, in-process, no CAD tool in CI | ✅ |
| `pipelines/enclosure.toml` shipped by `fid add eda`; outputs tracked in `fiducial.lock` | ✅ |
| Watertightness test — every undirected edge shared by exactly 2 triangles (both board and enclosure meshes) | ✅ |
| `crates/fiducial-cli/tests/enclosure_pipeline.rs` — 5 end-to-end tests: `fid new` → `add eda` → `derive` → STL/GLB validity, geometry tracks declaration, tolerance changes output, `--check` catches tampering, missing outline errors | ✅ |
| Marketing page — `apps/web/src/app/board/page.tsx` renders the generated GLB via `BoardViewer`; shipped by `eda` for `web-next` (`eda/for/web-next/`) since 0.9.5 — it was in every Next app until then, importing a package none of them declared | ✅ |
| `@fiducial/board-schema` mirrors `Outline` + validation; 5 new tests | ✅ |
| CI: `mesh-gen` job runs the end-to-end enclosure pipeline test | ✅ |

**Phase 15b — sealed case ✅ (2026-09-10)**

> Gasket-sealed two-part case, replacing the open tray as the default output.

| Deliverable | Status |
| --- | --- |
| `MeshBuilder` primitives — `cap` / `ring` / `band` — winding correct by construction | ✅ |
| `generate_case_base()` — grooved rim, 60 triangles; `generate_case_lid()` — compression tongue in print orientation, 44 triangles | ✅ |
| `generate_gasket()` — seal ring, 32 triangles; **TPU** documented at every surface (SKILL.md, pipeline toml, rustdoc, page copy) | ✅ |
| `CaseParams` — groove/tongue/wall all derived; `wall = 2×lip + groove`, so the seal sets wall thickness | ✅ |
| `Mesh::translated` / `mirrored_z` / `merge`; `case_exploded()` renders base + gasket + lid separated | ✅ |
| Watertightness (edge parity) asserted on all three parts, and preserved across mirroring | ✅ |
| Fit tests: lid footprint matches base, gasket narrower than its groove, tongue shallower than groove, compression math | ✅ |
| `outline.enclosure` — declares only what the process cannot imply (headroom, lid thickness, gasket cross-section, compression) | ✅ |
| Validation rejects non-positive overrides and compression outside (0, 1), NaN included | ✅ |
| `fid-mesh` addresses parts by stem, format by extension; unknown stem fails and lists valid names | ✅ |
| Web GLB copy is one commented line in `pipelines/enclosure.toml` — opt in, hash-tracked, no copy step | ✅ |
| 35 mesh tests, 16 eda tests, 10 CLI end-to-end tests, 21 board-schema tests | ✅ |

**Phase 15c — connector cutouts + standoffs ✅ (2026-09-10)**

> Openings punched from the connector declarations, and posts under the board.
> Closes two of the three gaps `docs/specs/2026-09-08-…` recorded against the case.
> Spec: `docs/specs/2026-09-10-connector-cutouts-and-standoffs.md`.

| Deliverable | Status |
| --- | --- |
| `MeshBuilder::punched_face` — mitred frame fanned from the outer corners around an inset grid, so a hole subdivides only the inside of a face and neighbouring surfaces need no change | ✅ |
| No-hole short-circuit — an unfeatured case is byte-identical to one generated before cutouts existed (asserted on the STL bytes) | ✅ |
| `Cutout` + `Case` API — validation separate from generation; `CaseError` names the connector and the field to change | ✅ |
| `tunnel()` — the prismatic void through a wall, subdivided by neighbouring holes so both ends meet their panels vertex for vertex | ✅ |
| `post()` — standoffs punched out of the cavity floor and grown upward, so base + posts stay one closed manifold | ✅ |
| `z_rim` includes standoff height — lifting the board lifts the rim, rather than eating declared headroom | ✅ |
| `Side` enum + `CONNECTOR_OPENINGS` table in `fiducial-geometry` — 9 families; `type` implies the body envelope | ✅ |
| `connector.mount` in `BoardInterface` (`side`, `offset_mm`, optional size and `z_offset_mm`); board coordinates, so an offset means the same on every edge | ✅ |
| `outline.enclosure.standoff_height_mm` / `standoff_size_mm`; absent means the board rests on the floor | ✅ |
| Declared size is the connector **body** — one process tolerance per side is added, so resin cuts a tighter opening than FDM | ✅ |
| Validation rejects: seal breach, off-wall, below-cavity, sub-min-feature, overlapping openings, oversized standoffs, unknown side/family | ✅ |
| Watertightness strengthened to **directed**-edge uniqueness + positive signed volume — catches T-junctions and inverted solids, which parity does not | ✅ |
| Ray-cast solid-membership tests — the openings are genuinely through-holes at the declared positions and the wall beside them is solid | ✅ |
| `fid derive` wires mounts into `Case` and validates before writing anything | ✅ |
| Seed board mounts USB-C + Qwiic and deliberately leaves SWD unmounted (8.5 mm would breach the seal); declares 3 mm standoffs | ✅ |
| `@fiducial/board-schema` mirrors `Mount`, `Side`, `CONNECTOR_OPENINGS`, `mountEnvelope()` and every validation rule | ✅ |
| Docs: SKILL.md (mount + family + rejection tables), pipeline toml, rustdoc, board-schema README | ✅ |
| 63 mesh tests, 30 eda tests, 18 geometry tests, 20 CLI end-to-end tests, 35 board-schema tests | ✅ |
| 4-target spine (x86_64 / wasm32 / thumbv6m / thumbv7em) green; clippy + fmt clean; STLs verified closed and oriented from the shipped bytes | ✅ |

**Phase 15d — fasteners + polygon triangulation ✅ (2026-09-11)**

> Four corner screws that actually retain the lid, and the primitive they needed.
> Closes the "lid is not retained" gap. Spec:
> `docs/specs/2026-09-11-fasteners-and-triangulation.md`.

| Deliverable | Status |
| --- | --- |
| `fiducial-geometry::triangulate` — ear clipping of a polygon with holes, with **exact** bridge visibility instead of earcut's ray-cast/tangent heuristic | ✅ |
| Bridges validated against **not-yet-merged** holes; a vertex already carrying a bridge cannot be a second target; an ear must have a valid **diagonal** — all three found by fuzzing, each silently dropped part of a surface | ✅ |
| Bridge duplicates get fresh indices for unambiguous topology, resolved back to input indices so callers only see the points they passed | ✅ |
| `circle()` + `circumradius_for_width()` — corrects for a polygon being inscribed, so a hole's *flats* reach the diameter named | ✅ |
| Verified by area conservation, per-triangle winding, and boundary-edge equality vs the input loops over 3000 fuzz cases + swept annulus rims and walls | ✅ |
| `MeshBuilder::flat_face` / `hole_wall` — a triangulated face with holes, and the bore through it | ✅ |
| Rim triangulated as one polygon when fastened: a corner screw sits exactly on the mitre of the four-trapezoid `ring()` and cannot be punched piecewise | ✅ |
| Clearance hole in the lid, 0.8× pilot in the base, both through the **outer lip** — outboard of the gasket, because a hole inside the gasket line opens the cavity | ✅ |
| `lip_outer_mm()` derived from the **tessellated bore's corner extent**, not the nominal diameter — sizing to nominal left 1.17 mm of wall against a 1.2 mm process minimum | ✅ |
| Wall cost stated, not hidden: a 3 mm screw on FDM widens the lip 1.2 → 5.87 mm and the wall 4.8 → 9.47 mm, so a 100×60 board's case goes 110×70 → 120×80. Opt-in for that reason | ✅ |
| `outline.enclosure.fastener_diameter_mm`; validation rejects a pilot below the process minimum feature | ✅ |
| An **unfastened** case is byte-identical to one generated before fasteners existed, asserted on the STL bytes | ✅ |
| Ray-probed on shipped STL bytes: 20 probes — every bore void through its full depth, lip beside it solid, in base and lid | ✅ |
| `@fiducial/board-schema` mirrors `fastener_diameter_mm` + validation; 37 tests | ✅ |
| 76 mesh, 34 geometry, 30 eda, 24 CLI end-to-end tests; 4-target spine, clippy, fmt clean | ✅ |

**Still open on the case** — fastener and standoff positions are derived rather
than declared, there is no countersink, openings are rectangular only, and the
case carries no IP rating. Round openings are further off than they look:
`flat_face` and `hole_wall` are both XY-plane-only, while a connector opening is
a vertical face with a horizontal bore, so it needs those primitives
parameterised the way `punched_face` already is. `Polygon::signed_area()` still awaits
offsetting a non-rectangular outline — the one genuinely absent primitive.

**Phase 16 — Workbench v0 ✅ (2026-09-11)**

> `fid dash` — one read-only view of roadmap, status, decisions, CI, graph, freshness.
> Spec: `docs/specs/2026-09-11-workbench-v0-fid-dash.md`.

| Deliverable | Status |
| --- | --- |
| `fid dash` — seven sections: product, git, roadmap, decisions, CI, graph, freshness | ✅ |
| **Owns no store.** Every number recomputed per run from files already in the repo; a test asserts dash writes nothing at all | ✅ |
| **No network.** CI read from declared workflow files, not a live API — a test renders it with every proxy pointed at a closed port | ✅ |
| Reports whether *any* workflow runs `fid derive --check`; a fresh scaffold has none, so a stale artifact would reach main — dash says so | ✅ |
| Absence is a finding: no roadmap / no decisions / no pipelines each render a "not declared" line and still exit 0 | ✅ |
| Exits 0 even on findings — gating is `fid derive --check` and `fid doctor`; a dashboard must be runnable casually | ✅ |
| Freshness re-hashes artifacts (fresh / stale / missing / **never derived**) and reports hand-edited templates as drift | ✅ |
| Roadmap counted from `✅ 🟡 ⬜` and task-list markers in `ROADMAP.md` or `SHIPPED.md`; unmarked prose counts as nothing | ✅ |
| Decisions read from `docs/specs` (or `docs/decisions`, `docs/adr`), newest first by date-prefixed filename, titled from the first heading | ✅ |
| Git handles the unborn HEAD a fresh `fid new` leaves — `is_repo` is tracked separately, because inferring it from a missing branch called every new product un-versioned | ✅ |
| `--json` — same facts for agents and workbench v1, so neither reimplements these reads | ✅ |
| `--section <name>`; an unknown name lists the valid ones | ✅ |
| **`pipeline::discover` — one reader for `pipelines/*.toml`.** `derive` and `graph` each parsed it and *disagreed*: derive failed with the filename, graph labelled it `"unknown"`. Dash would have been the third copy | ✅ |
| Scaffolded `AGENTS.md` + `README.md` templates now point agents at `fid dash` / `--json` | ✅ |
| `fid graph` help no longer claims "not yet implemented (Phase 4)" | ✅ |
| CI: `workbench` job — pipeline-discovery unit tests + 21 end-to-end dash tests | ✅ |
| 21 dash end-to-end, 7 pipeline unit, 24 enclosure, 34 CLI lib tests; clippy + fmt clean | ✅ |

**Phase 16 review (2026-09-11)** — a pass over what had just shipped, decided
against `MISSION.md`, found six defects:

| Found | Was | Mission line it failed |
| --- | --- | --- |
| Non-ASCII decision filename | **Panicked** — byte-sliced a filename at 10 | "indistinguishable in quality from a funded team's" |
| Em-dash in a long roadmap row | **Panicked** — `String::truncate` mid-character | same |
| Commented-out `derive --check` | Reported the repo as **guarded when it was not** — inverting dash's most useful finding | "legible to a machine… safe rather than hopeful" |
| A job named `push` | Reported as a **trigger** of a manual-only workflow | same |
| A roadmap legend line | Counted as **one completed item** | same |
| `pipeline::discover` called twice in one function | Two reads of one declaration | principle 1 |
| ANSI escapes in redirected output | Escape codes written into pipes and logs | quality bar |

Also swept the CLI's own help text, which had drifted the same way `CLAUDE.md`
had: `fid derive` — the central command of the system — advertised itself as
"Not yet implemented (Phase 4)" and told readers to run `cargo build` instead;
`svelte` and `stm32` were labelled "(Phase 3b)" long after they worked; `mobile`
and `module` promised a phase that had already shipped. **Help text now names no
phase at all** — a schedule is a fact `SHIPPED.md` owns, and a second copy of it
drifts. A `help_honesty` test enforces that, and CI runs it.

**Still open on the workbench** — single repo only (multi-repo is v1 per §10),
no live CI status (deliberate; would go behind a flag), decisions are listed but
not read so supersession is undetected, and `briefs` from §10's v0 row is not
built because no product has one yet.

**Phase 28 — Cloudflare adapter set: `d1` and `r2` 🟡 (2026-09-15)**

> Implements the roadmap item **Cloudflare adapter set**, first two of seven
> pieces: `d1` and `r2`, the ones that land on a contract *Cross-platform
> adapter architecture* already shipped. The other five — Workers as `deploy`,
> Access, Turnstile, Queues, Workers AI — have no contract to attach to and
> are scoped, not built. Spec:
> `docs/specs/2026-09-15-cloudflare-adapter-set.md`.

| Deliverable | Status |
| --- | --- |
| `D1Database` — real `Database` implementation reached through a Workers binding (`env.DB`); `execute`/`query`/`queryOne` wrap D1's `prepare().bind().run()/all()/first()`, `batch` wraps `db.batch()` | ✅ |
| `R2Storage` — real `Storage` implementation reached through `env.BUCKET`; `list` follows R2's cursor across pages instead of silently truncating past 1000 keys | ✅ |
| **`signedUrl` throws, and says why** — a presigned R2 URL needs SigV4 signing against the S3-compatible API with an R2 API token, credentials the binding does not carry. Throwing beats `NoneStorage`'s silent `""`: an empty URL from a *selected* vendor would read as an R2 bug | ✅ |
| `d1` and `r2` moved from `candidates` to `implementations` in `adapter::CONTRACTS` — the exact seam Phase 27 left for this | ✅ |
| `vendor_ts_class_and_path` in `derive.rs` — two new match arms; every other (contract, vendor) pair still falls back to `none`, unchanged | ✅ |
| **Binding-name convention documented, not inferred**: `fid derive` cannot see a hand-edited `wrangler.toml`, so `D1Database`/`R2Storage` read fixed names (`DB`, `BUCKET`) — stated in both class doc comments and the capability `SKILL.md`, with the escape hatch (pass a differently-shaped `env`, or wrap the class) named alongside it | ✅ |
| **The Rust/TypeScript "kept in sync" claim narrowed to what is still true**: `d1`/`r2` exist only on the TypeScript side, because a Workers binding is not reachable from a Tauri desktop process — `fiducial-adapters::lib` and the crate README now say so, rather than leaving the old blanket claim standing | ✅ |
| 20 TypeScript unit tests against fake D1/R2 bindings (`packages/adapters/src/adapters.test.js`) — the package's first test file; its `test` script previously matched no files | ✅ |
| 4 new end-to-end tests through the real `fid` binary: selecting `d1` alone, `r2` alone, both together, and that an unimplemented candidate (e.g. `supabase`) still fails `fid doctor` with "nothing implements yet" | ✅ |
| `fid capability list --all` — `database`/`storage` now show `selectable: none, d1` / `none, r2` | ✅ |
| **Deliberately not done, and said so in `ROADMAP.md`, `SHIPPED.md` and the spec**: Workers-as-`deploy` (needs its own design — `deploy` is pipeline-shaped, not a runtime trait), Access, Turnstile, Queues, Workers AI (no contract exists for any of the four, and designing one against zero consumers is the mistake *capability taxonomy, made real* already corrected once), a Rust-side D1/R2 client (would need Cloudflare's HTTP/S3 API over an API token, not a binding — no Tauri product needs it), a working `signedUrl` | ✅ |
| Clippy (0 warnings), fmt, full Rust suite (all workspace crates) and the new JS test file all green | ✅ |

**Phase 37 — physical products: the `hardware` capability, and input tracking ✅ (2026-09-30)**

> Implements the roadmap item **physical products — outline, region, part, cost**,
> and closes four of the six gaps recorded in
> `docs/specs/2026-09-30-a-physical-product-is-parts-in-regions.md`.
> Spec: `docs/specs/2026-09-30-hardware-is-a-capability.md`.

| Deliverable | Status |
| --- | --- |
| `fiducial-geometry::fit` — exact rectangle-in-polygon fit with clearance on **non-convex** outlines, grid placement that only returns exact-fit positions, corner screw points, farthest-point spread; `no_std`, f64; 9 tests | ✅ |
| `fid-hardware` executor — `hardware/product.toml` → `layout.json` (with a `why` list), `bom.csv` (declared + implied parts), `assembly.md`, a KiCad 7 board frame | ✅ |
| Outline and regions from **any SVG**, by `data-layer`, path and subpath, through group transforms; curves refused by name | ✅ |
| Scale solved from the parts: a `window` part grows its region until it meets it; a `pocket` part floors it | ✅ |
| Board sized from its parts' footprints under a ceiling, not defaulted to it; sockets and board packed together with backtracking | ✅ |
| Seal and fasteners derived: screws in convex corners, bosses sized so the gasket groove runs between screw and cavity; counterbore keeps 1 mm of skin | ✅ |
| Cost asserted: a priced total over the ceiling fails derive; unpriced lines listed; `strict` fails on them | ✅ |
| **Input tracking** — `inputs` on any pipeline, plus executor-reported inputs; hashed into `fiducial.lock`; `--check` names the upstream file that moved. Omitted when empty, so existing locks are unchanged | ✅ |
| `layout.json → shapes_read` — vertex count, bounds and area of every SVG shape read, so a redraw is a reviewable diff | ✅ |
| `capabilities/hardware` — seed, pipeline, SKILL.md; `cad.py` (build123d/OCCT: base, lid, tongue, gasket, window gasket, locators, standoffs, bulkheads, screws; interference, insertion, lid-closing and screw-engagement checks), `render.mjs` + `viewer.html` (review pack: four renders and a self-contained 3D viewer) | ✅ |
| `tests/hardware_pipeline.rs` — end-to-end tests (26 at first, 55 by 0.9.1), including a moved SVG failing `--check` by name | ✅ |
| Agent rule *When you hit a wall* in `AGENTS.md` and the product template; the template's duplicated `## Product layout` heading fixed | ✅ |
| Second round, from the reference product's review: `surface` mount (adhesive foam ring, lead hole), `fit` rules separate from mounts (`width` exact, unrounded), `under-board` sockets that turn to fit and raise the standoffs, `[[wire]]` routes with cut lengths and a lid service loop, `closure = screws-top \| screws-back \| press-fit` | ✅ |
| Found by the checks on the way: sharp offset joins built a wall inside the solver's clearance at a reflex corner — offsets are now arc-joined, matching the solver's distance semantics; sinking a counterbore *adds* bite, so screws-back raises the base instead | ✅ |
| Third round — **real components**: board parts name a KiCad `footprint` and `symbol`; `hardware/parts.py sync` vendors them and their STEP models into `hardware/lib/` (hash-checked, tracked as inputs); the part's size is read from the courtyard; `board.kicad_pcb` places the real footprints; the render draws the manufacturer's model on its copper. Provenance on every other size: `dims_from`, `source_url`, and `unverified_dimensions` for `decided` parts without one | ✅ |
| Board sectioning: `board.zones` bands sized by their contents, `zone`, `faces`/`faces_pin` turning a part's RF side to its edge, `keepout_mm` as a KiCad keep-out zone *and* a film the interference check enforces, `away_from`; `pads` mount — wire pads carrying nets, the EDA end of a `[[wire]]` | ✅ |
| Placement by bounded best-cost search instead of first-fit: the reference product's supercaps went from stranded mid-case to the bottom once the board no longer had to be *centred* on the panel, only reach under its lead hole (`board.near` is a cover target). 1 mm default grid: 11.5 s → 0.7 s | ✅ |
| Seal verified, not drawn: the gasket stands `proud_mm` above its groove and `checks.json → seal` measures that the lid squeezes it by at least half, at most 110 %, of the declared compression — a flush, sunk or crushed gasket fails | ✅ |
| `fid upgrade` now delivers files a capability gained after install (`parts.py` reached no existing product before); a same-named file of the product's own is left alone. `cad.py` clears stale solids so a removed part cannot linger in the review | ✅ |
| Fourth round — **a connected board.** `pins` on board parts by symbol pin name → nets on every pad; `board.kicad_sch` derived and gated (KiCad's own netlist of it matches the declaration net for net); `route.py`: Freerouting (pinned, hashed), ground pours, KiCad DRC, fresh retries until nothing is open; real STEP colours, footprint-built bodies, routed copper in the renders | ✅ |
| Off-board parts wired pin to pad (`leads`, `part#n.pin`), a pigtail of fixed length (`kind = "coax"`, `fixed_mm`), lid `mark`s from a region's roof, `vent` and `adhesive` mounts, a hanging lug; `parts.py` searches a product's `hardware/vendor/` first | ✅ |
| Fifth round — **assembled without wires or screws.** `follows`/`drill_mm` pads put plated holes under a lying part's leads; `ports` lets a wire end on a connector with no pad (a module's own U.FL); `rotate_deg`; two-terminal parts placed radially beside the pin they serve; the board centred under what it reaches for; `board.mount = "snap"` (pegs and printed hooks); `flush` surface parts in a lid pocket; `case.hang` as two sealed holes through a solid tip; wires laid square | ✅ |
| Sixth round — **placed against the ratsnest, documented per part.** Quarter-turn and position search per part, scored by connection length and crossings; `board.edge_mm`, `board.pegs`, `board.track_mm`/`clearance_mm`; `ratsnest.py` in the review pack; `datasheet` per part (or LCSC's), fetched with a text copy; `hardware/lib/PARTS.md`; Freerouting's edge keep-out as four strips (a windowed keep-out crashed its maze search) and non-plated hole keep-outs no longer padded twice — the reference product routes complete on the first attempt in 20 s, from 3–44 open after 8 minutes | ✅ |
| Seventh round — **escape hatches and a wire engine.** `hardware/shapes.py` (product-owned geometry run before the checks), `model =` a part's own STEP in place of its envelope (checked against it), `through_wall` openings with an auto-raised base; wires routed by A* round every obstacle, cores parallel and landed each on its own pad, wire pads turned square to their wire, coax fed from the antenna's near end | ✅ |
| Eighth round — **placement by an engine, not rules** (spec `2026-10-01-hardware-is-solved-by-engines-not-rules.md`). Board parts are placed by OR-Tools CP-SAT through a gated contract (`placement-model.json` → `place.py` → `placement.json`, reused while the model's hash matches, so `--check` needs no Python); every rule is an instance of a generic kind (inside, no-overlap, fixed, flush, within, apart, near, net); a conflict fails naming a minimal set of declarations; deterministic one-worker large-neighbourhood search, warm-started from the previous answer. The reference product: connections 13 % shorter than the old search, then 10 % more. `seals_to` vents: a chimney printed with the lid on a squeezed ring round a board part, leaning ≤ 3 mm, its ring wholly on the board over a track-free copper land; `membrane = "outside"`. Snap-hook lip counted in side bands; renders load once (115 → 85 s); `build.rs` skips `__pycache__` | ✅ |
| Ninth round, 0.9.0 — **the thesis made true in public** (spec `2026-10-02-making-the-thesis-true.md`). Parts as packages: `pick` a part by requirement from LCSC's catalogue, `parts.py resolve` locks it in `hardware/parts.lock` and verifies pinned numbers against LCSC's record. One net, every discipline: `interface.json`, TypeScript types and the firmware's `board.rs` pin map derived from the declared pins, so a renamed net stops compiling in firmware and page. `eda` deprecated. `examples/sensor-stick`: a USB-C sensor stick built end to end in CI | ✅ |
| Tenth round, 0.9.1 — **the rest of the engines plan** (spec `2026-10-01-…`, P2–P7). The case floor placed by the same solver (P2), to a tenth of a millimetre in any outline; hand routing gated against the declaration (P4); resistive set points solved and checked on every derive (P5, the stick's USB-C CC windows); pinned parts priced from LCSC at the minimum order bought and checked against `cost.ceiling`; a board cut to its case (`board.cut_mm`); Freerouting with fan-out. Found by building the private reference product on it: a sealed vent in a small lid mark was held away from the board, and the floor could leave the board short of a sealed vent's chimney — both fixed and tested | ✅ |
| `fab.py`: `build/fab/` rewritten on every build (no stale Gerbers beside the current ones) — `gerbers.zip`, an assembly BOM (Comment, Designator, Footprint, LCSC Part #) and CPL from KiCad's position export, pad-only footprints left out, and a README naming every part without an `lcsc` number | ✅ |
| Research pipeline (`fid-research`) — still not built; its SKILL.md says so | ⬜ |

**Phase 36 — the release actually reaches the registries ✅ (2026-09-16)**

> Implements the roadmap item **Rust release versioning**, in the half that was
> never a versioning problem: there was no publish path at all. Spec:
> `docs/specs/2026-09-16-the-rust-crates-release-in-lockstep.md`.

| Deliverable | Status |
| --- | --- |
| **The precondition was met before any publish logic was written**, as the roadmap demanded: all fifteen names return `crate … does not exist`. Nobody holds them, and a yanked crate still resolves — so "never published", not "published then removed". The Phase 0 row above recorded an intention | ✅ |
| **Two failures found by `cargo publish --dry-run`, which had never been run** — neither visible in any workflow log, because neither got as far as a log | ✅ |
| **Not one crate in this workspace could be published.** The eleven internal `[workspace.dependencies]` entries declared `path` and no `version`, which `cargo publish` refuses: a published crate has no path to resolve. The one-crate loop and the dead `if:` gate were symptoms sitting on top of this | ✅ |
| **`fiducial-cli` could not be packaged** — `build.rs` read `MISSION.md` two directories up, and `cargo package` cannot reach outside a package directory. A symlink inside the crate fixes it without a second copy of the principles, verified present by `cargo package --list` | ✅ |
| **All fifteen now package, verify and order by dependency** under `cargo publish --dry-run`, for the first time | ✅ |
| **The gate was deleted, not repaired.** `if: steps.changesets.outputs.published == 'true'` reported skipped on two consecutive runs that did publish. The step asks crates.io what exists and publishes only what does not, so it needs no gate — and gating a registry check on a claim *about* the registry is the second declaration this platform exists to delete | ✅ |
| **The `for crate in fiducial` loop is gone**, and nothing replaced it with fifteen names. `cargo publish` has ordered multi-package publishing since Rust 1.90; `scripts/publish-crates.sh` names only the missing crates and lets cargo order them | ✅ |
| `scripts/verify-published.sh` — asks npm, crates.io and `git ls-remote --tags origin` whether what the repository declares is actually there. Run by `release.yml` with `if: always()`, because the step it checks has lied twice | ✅ |
| **Tags are pushed and verified against the remote**, never the runner's clone — the clone is the thing that reported "Created git tags" while the remote stayed empty | ✅ |
| **Lockstep decided and recorded**, per the roadmap's "decide this explicitly — expensive to reverse". They are one artifact with one story; fifteen independent changelogs would record the same commits fifteen times. Revisit when a crate first needs a version the others do not, which is a visible event | ✅ |
| **The one duplication cargo forces is gated.** `version = "0.1.0"` on each internal dependency cannot inherit from `[workspace.package]`, so `internal_dependencies_pin_the_workspace_version` names every line still carrying the old version after a bump — before a fifteen-crate publish discovers it partway through and cannot be undone | ✅ |
| `RELEASE_PAT` read with a fallback to `GITHUB_TOKEN`, so the file is correct before the secret exists and starts working the moment it does. Creating it is the one step only the account owner can take | 🟡 |
| **Deliberately not done, and said so**: a Rust version-bump mechanism (the roadmap's third question — answerable against something real now that a publish path exists), the Zenodo DOI (needs a tag, then a GitHub release, then the webhook; this supplies and verifies the first link), and `WIRE_VERSION`, which is deliberately not SemVer | ✅ |

**Phase 35 — the AI contract, targeting a gateway ✅ (2026-09-16)**

> Implements the roadmap item **AI**, and closes **Cloudflare adapter set**
> with it — that item had reduced to "Access and Workers AI", and both turned
> out to name contracts rather than Cloudflare adapters. Scoped 2026-09-15 as
> the highest-design-risk item of its round, shipped the next day once the
> founder's gateway correction dissolved the risk. Spec:
> `docs/specs/2026-09-16-the-ai-contract-targets-a-gateway.md`.

| Deliverable | Status |
| --- | --- |
| **New `ai` contract** — `chat` and `stream`, with messages, a top-level system prompt, tool definitions, tool calls, tool results, stop reasons and usage. Rust trait + `NoneAi` in `fiducial-adapters`, TS interface + `None*` in `@fiducial/adapters` | ✅ |
| **The contract targets a gateway, not model vendors** — and the spec carries the evidence: `system` top-level vs. a message role, content blocks vs. a parts array, substantially different streaming shapes, and three parameters that changed shape inside a year. Intersecting those by hand yields a contract too thin for agentic work; supersetting them picks a vendor without admitting it | ✅ |
| `OpenRouterAi` — the first implementation. Secret-reached (`env.OPENROUTER_API_KEY`), the boundary `turnstile` established, so it works from any runtime with `fetch` | ✅ |
| **`[ai] model` is a declaration, derived into the factory as a literal** — `ai: new OpenRouterAi(env, "anthropic/claude-opus-5")`. This is what makes the gateway decision pay: switching model vendor is a one-line change in a declaration and no adapter change at all | ✅ |
| **No default model, deliberately.** Any default is a vendor choice made for the product, and it would age into a retired model id *silently* — a gateway reports an unknown model at the first call, not at deploy. `ai = "openrouter"` with no `[ai] model` fails `fid derive`, naming the key | ✅ |
| **A per-call `request.model` still wins over the declaration** — an agent that classifies with a small model and answers with a large one is a normal agent, and forcing it to build a second adapter would make the declaration a lie rather than a default | ✅ |
| **`NoneAi` fails rather than succeeding silently**, joining `NoneAuth`. Two of them is enough to state the rule: *does the caller read a result?* A no-op send is indistinguishable from a real one at the call site; a session and a completion **are** the result, so fabricating one moves the failure away from the config that caused it | ✅ |
| **A found bug, in the gate rather than the feature:** `fid derive --check` hashed outputs against `fiducial.lock` and re-derived only `fid-schema`, so changing a declaration and forgetting to re-run derive left a byte-identical file and a **passing check**. `database = "none"` → `"d1"` shipped a Worker still constructing `NoneDatabase`. `fid-adapters` is now re-derived and compared — the generalization its own doc comment said to make "when a second one needs it" | ✅ |
| `render_adapters_factory` split out of `run_fid_adapters` so derive and check share one definition of what the factory should say, rather than two | ✅ |
| **A second found bug, in `fid dash`:** a blockquote carrying one marker counted as a roadmap item. ROADMAP.md opens with "Every ⬜ item below now carries a …", and the moment nothing was 🟡 to outrank it, `fid dash --section roadmap` answered "what is next" with a sentence about the file's format — in the command AGENTS.md sends every agent to for exactly that answer | ✅ |
| **Streamed tool calls are emitted whole, not as fragments** — gateways stream tool arguments as partial JSON, which a consumer can do nothing with but buffer. The adapter buffers once so every consumer does not | ✅ |
| **A hand-written SSE parser, and the two bugs it exists to not have**: an event straddling a chunk boundary and several events in one chunk. Both fail only under load; both have a direct test | ✅ |
| `futures-core` — the `Stream` trait alone, no executor and no combinators — so the Rust contract can name a stream without every consumer inheriting an async runtime from it. `NoneAi`'s one-item stream is six hand-written lines rather than a combinator dependency | ✅ |
| `ADAPTER_SLOTS` absorbed the eighth contract as one table row, plus the first `vendor_extra_args` arm — the only vendor that needs a constructor argument after `env` | ✅ |
| **Rust gets the contract, not the vendor**, and says which of the two reasons applies: not structural — an HTTPS POST is reachable from Rust — simply no consumer, since every AI call in the product shapes this platform scaffolds happens in a Worker or a server route | ✅ |
| 4 new Rust unit tests, 15 new TypeScript tests, 6 new end-to-end CLI tests, and `openrouter` added to the vendor matrix the generated factory is compiled under by real `tsc` | ✅ |
| Prose block re-read against `pub static CONTRACTS` before acceptance, and **amended rather than accepted**: "every contract ships with `none` — a real, working no-op" was no longer accurate for the two that fail. That is the gate working as designed | ✅ |
| Docs captures regenerated; `fid context --check`, `fid docs --check` green | ✅ |
| **Deliberately not done, and said so**: embeddings and a vector store (a real second use with its own shape, landing when it has a consumer), direct-vendor adapters (`anthropic`/`openai` stay `candidates`), a Rust `openrouter` client, an `ai` capability directory, and any agent loop, retry policy or prompt templating — the contract is the vendor boundary, and what to do with a `tool_calls` stop reason is the product's decision | ✅ |

**Phase 34 — the open-source bootstrap, for Fiducial itself ✅ (2026-09-16)**

> Implements the roadmap item **Open-source bootstrap**, in part — the files
> themselves, not yet the command that produces them for any repository.
> Clears the roadmap's **Out of band — risk, not priority** section down to
> its last item, ordered by what accrued while waiting rather than by value,
> per that section's own rule. The actions are the ones
> `docs/specs/2026-09-14-disclosure-authorship-and-citation.md` listed and
> numbered two days earlier.

| Deliverable | Status |
| --- | --- |
| `CITATION.cff` — machine-readable citation metadata; GitHub renders a "Cite this repository" button from it and Zenodo reads it when minting a DOI. Author identified by **ORCID**, which survives the loss of an email account, a domain or an institution — the spec's stated goal of authorship "unambiguous and permanent" | ✅ |
| **`CITATION.cff` deliberately omits `version` and `date-released`** — both are facts about a release, and no release exists. `version: 0.1.0` would be a second copy of `[product] version` in `fiducial.toml`, the exact duplication this repository gates everywhere else, and a `date-released` for a release never tagged is simply false. The DOI work should *derive* them | ✅ |
| `CONTRIBUTING.md` — points at `AGENTS.md`, `MISSION.md`, the PR template and the issue templates rather than restating any of them, and tabulates only the rules a test actually enforces, naming the test for each | ✅ |
| `SECURITY.md` — GitHub private vulnerability reporting as the primary channel with email as fallback, an honest one-maintainer response commitment (7 days to acknowledge, 30 to assess), and an explicit in-scope/out-of-scope table | ✅ |
| **`SECURITY.md` states that `botProtection = "none"` failing open is specified behaviour, not a vulnerability** — `docs/specs/2026-09-15-turnstile-and-queues.md` documented it loudly as a real security default, and a scope table that did not say so would generate reports against a decision already recorded | ✅ |
| `CODE_OF_CONDUCT.md` — Contributor Covenant 2.1, with the canonical URL named as governing if this copy ever drifts from it | ✅ |
| `AUTHORS` — the contributor record the citation spec named as the third leg of permanent authorship | ✅ |
| **`AUTHORS` is explicitly not `.github/cla-exempt.txt`, and says so** — they answer different questions (who holds copyright vs. who need not sign an agreement with themselves), and the automation identities that belong in the second must never appear in the first, because a bot holds no copyright | ✅ |
| `ROADMAP.md` corrected where it claimed Fiducial "currently lacks every file in that list" — true when written on 2026-09-14, false now | ✅ |
| **The *item* is not done and the roadmap now says which half shipped**: these are the files existing by hand. The command or skill that turns any repository into a properly published open-source project is still unbuilt, and Fiducial having the files is what it should be generalized *from* — the second-use rule, applied to the platform's own bootstrap | ✅ |
| `CITATION.cff` validated as parsing YAML with every CFF-required key present | ✅ |

**Phase 33 — Resend, and the newsletter contract ✅ (2026-09-16)**

> Implements the roadmap item **Newsletter and transactional email**,
> requested directly by the founder — "we also need a newsletter of some
> sorts before the first product" — with Resend named as the vendor. Spec:
> `docs/specs/2026-09-16-resend-and-the-newsletter-contract.md`.

| Deliverable | Status |
| --- | --- |
| `ResendEmail` — the `email` contract's first real vendor. `POST https://api.resend.com/emails` over plain HTTPS with `env.RESEND_API_KEY`, the secret-reached boundary `turnstile` established rather than the binding boundary `d1`/`r2` use | ✅ |
| **New `newsletter` contract** — `subscribe` / `unsubscribe` / `status`, Rust trait + `NoneNewsletter` in `fiducial-adapters`, TS interface + `None*` in `@fiducial/adapters` | ✅ |
| `ResendNewsletter` — real `Newsletter` over the audience-scoped Contacts API, with the audience ID read from `env` so Resend's in-progress Audiences→Segments migration is a config change rather than a code change | ✅ |
| **The list is a second contract, not a method on `email`, and the spec says why**: SES and Cloudflare Email Routing — two of the three vendors `email` is designed against — have no subscriber list at all, so `subscribe` would be unimplementable across most of the contract's intended range | ✅ |
| **Vendor shapes verified against current documentation via context7, not recalled**: Resend is mid-migration to a Global Contacts model, and training data alone would have modelled the adapter around `audience_id` and been wrong inside a year | ✅ |
| `subscribe` is idempotent — re-submitting an address is the normal case for a landing page, not an error; a 409/422 falls back to a status read and re-subscribes a previously unsubscribed contact | ✅ |
| **`unsubscribe` treats a contact the vendor does not have as success**, found in review after the first implementation threw on it. The caller asked for "this person is not subscribed" and that state already holds; throwing turns a correctly-handled unsubscribe link into an error page, on the one request a product is obliged to honour. Every other failure still throws, with its own test | ✅ |
| **`RESEND_API_KEY` is required by two contracts, so the derived secrets list is deduplicated** — selecting both `email = "resend"` and `newsletter = "resend"` emitted the `wrangler secret put` line twice before; a test now counts occurrences and asserts exactly one | ✅ |
| `ADAPTER_SLOTS` absorbed the seventh contract as one table row, which is the payoff the Phase 28b refactor was performed for and the first test of that claim | ✅ |
| **Rust gets the contract and `none`, not the vendor** — and states which of the two reasons applies: not structural (a bearer-token POST is reachable from Rust), simply no consumer, since every product shape here renders forms and sends mail from TypeScript. `cloudflare-queues` is blocked by construction; `resend` is merely unbuilt, and conflating those would make a future Rust consumer look impossible | ✅ |
| 5 new Rust unit tests, 22 new TypeScript tests, 6 new end-to-end CLI tests | ✅ |
| Docs terminal captures regenerated; `fid context --check`, `fid docs --check` and `fid release check` green; prose block re-read against `pub static CONTRACTS` before acceptance | ✅ |
| Full Rust suite, clippy (0 warnings), JS build/typecheck/test, and the generated-factory suite through real `tsc` all green | ✅ |
| **Deliberately not done, and said so**: broadcast send, template rendering, segment management, double opt-in and the consent record (all deferred to **Legal & compliance**), Rust-side Resend classes, a `newsletter` capability directory, and unsubscribe-link generation | ✅ |

**Phase 28b — Turnstile and Cloudflare Queues 🟡 (2026-09-15)**

> Implements the roadmap item **Cloudflare adapter set**, two more of seven
> pieces: `turnstile` (new `botProtection` contract) and `cloudflare-queues`
> (new `queue` contract). Requested directly by the founder, alongside
> **Auth** (Supabase-first) and **AI** (conversational/agentic) — both
> scoped in `ROADMAP.md` but deliberately not built this round, per the
> founder's own stated build order. Spec:
> `docs/specs/2026-09-15-turnstile-and-queues.md`.

| Deliverable | Status |
| --- | --- |
| **Two new contracts** — `BotProtection` (`verify(token, remoteIp?) -> VerifyOutcome`) and `Queue` (`send`/`sendBatch`, producer side only) — Rust traits + `None*` in `fiducial-adapters`, TS interfaces + `None*` in `@fiducial/adapters` | ✅ |
| `Turnstile` — real `BotProtection`, a plain HTTPS POST to Cloudflare's `siteverify` endpoint authenticated by `env.TURNSTILE_SECRET_KEY` — the first real vendor reached over HTTP rather than a Workers binding | ✅ |
| `CloudflareQueue` — real `Queue`, reached through `env.QUEUE`; sends with `contentType: "bytes"` so a consumer gets the same `Uint8Array` back instead of Cloudflare's default JSON round-trip | ✅ |
| **`NoneBotProtection` fails open, documented loudly as a real security default**: `botProtection = "none"` means no protection at all, not "pending" — stated in the doc comment so it cannot be mistaken for a placeholder | ✅ |
| **No `receive`/consume method on `Queue`, and said why**: Cloudflare Queues deliver by invoking a consumer's exported handler, not by polling — a pull API would misdescribe delivery and have nothing to bind against on the one real vendor this contract has | ✅ |
| **Both TypeScript-only, for two different reasons, both stated**: `cloudflare-queues` is binding-only (structural, same boundary as `d1`/`r2`); `turnstile` is a plain HTTPS call with no Rust-side consumer yet (not structural) — the crate doc, README and SKILL.md all distinguish the two rather than flattening them into one excuse | ✅ |
| `run_fid_adapters` refactored from four hand-duplicated import/class/field triples to a loop over `ADAPTER_SLOTS` — going to six contracts by copy-pasting a fifth and sixth block was the signal to generalize | ✅ |
| `botProtection` and `queue` added to `adapter::CONTRACTS`, straight to `implementations` alongside their one real vendor each | ✅ |
| **`ROADMAP.md` gains scoped, unbuilt Auth and AI entries** — full-flow Supabase auth with cookie + bearer sessions; conversational/agentic AI with Workers AI reframed as a candidate, not the contract's namesake — recorded so the founder's scoping decisions survive past this conversation, per the file's own stated purpose as the anti-amnesia artifact | ✅ |
| 6 new Rust unit tests, 11 new TypeScript tests, 2 new end-to-end CLI tests | ✅ |
| Docs terminal captures regenerated (`fid capability list --all` / `fid dash` now show 7 contracts) | ✅ |
| Clippy (0 warnings), fmt, full Rust suite (all workspace crates), JS build/typecheck/test/lint all green | ✅ |
| **Deliberately not done, and said so in `ROADMAP.md` and the spec**: Auth contract + Supabase implementation, AI contract, Rust-side `Turnstile`, a `receive`/consumer API for `Queue`, `recaptcha`/`hcaptcha`/`sqs` implementations | ✅ |

**Phase 29 — Auth: full flows, Supabase-first ✅ (2026-09-15)**

> Implements the roadmap item **Auth** — the founder's stated top priority,
> scoped in Phase 28b and built the same day. Closes out the Cloudflare
> adapter set's Access line by replacing it with a vendor-neutral contract
> whose priority vendor is Supabase. Spec:
> `docs/specs/2026-09-15-auth-contract.md`.

| Deliverable | Status |
| --- | --- |
| **Seventh adapter contract, `Auth`**: `signUp`, `signIn`, `signInWithOAuth`, `exchangeCodeForSession`, `signOut`, `getSession`, `resetPasswordForEmail`, `updatePassword` — Rust trait + `NoneAuth` in `fiducial-adapters`, TS interface + `NoneAuth` + real `SupabaseAuth` in `@fiducial/adapters` | ✅ |
| **`NoneAuth` fails loudly, not silently** — every write throws, unlike almost every other `None*` type in this system: `auth = "none"` means no auth is configured, and a product should find that out on the first sign-in attempt, not ship believing it has working authentication | ✅ |
| **`auth` is not a field on `AdapterSet`** — every other contract's vendor is env-scoped; a real `Auth` needs a request-scoped session store. `createAuth(env, store)` is a second, honestly-different factory `fid derive` emits in the same generated file, documented inline so it does not read as an oversight | ✅ |
| `AuthKeyValueStore` — mirrors `@supabase/supabase-js`'s own `SupportedStorage` extension point exactly, rather than depending on `@supabase/ssr`'s heavier chunked-cookie format built for a larger payload than this contract needs | ✅ |
| `CookieKeyValueStore` — real PKCE support across the OAuth redirect/callback round trip (web-next/web-svelte) | ✅ |
| `BearerKeyValueStore` — in-memory, request-lifetime (Tauri / future mobile). **Cannot** carry PKCE state across a redirect without a cookie, so `signInWithOAuth`/`exchangeCodeForSession` throw a clear `AuthError` under it instead of silently losing the verifier; a bearer client does OAuth directly against Supabase and hands this API the resulting session instead | ✅ |
| `SupabaseAuth` — wraps the plain `@supabase/supabase-js` client (not `@supabase/ssr`) with `storage`/`persistSession`/`flowType: "pkce"` wired to the injected store; errors mapped through `throwIfError` into named `AuthError`s (invalid credentials, rate limited) the same shape `DatabaseError`/`EmailError` already use | ✅ |
| **Real bug found and fixed, unrelated to Auth**: `NoneEmail`/`NoneDiagnostics` had no explicit constructor, so `new NoneEmail(env)` in the generated factory failed to typecheck under `strict` — invisible since Phase 27 because nothing had ever run real `tsc` against a generated `adapters.generated.ts`, only string `contains()` checks. Fixed; verified by hand against a scaffold with every real vendor selected (zero errors) | ✅ |
| `auth` added to `adapter::CONTRACTS`, straight to `implementations` with `supabase` | ✅ |
| 7 new Rust unit tests, 24 new TypeScript tests, 1 new end-to-end CLI test | ✅ |
| Docs terminal captures regenerated (`fid capability list --all` / `fid dash` now show 8 contracts) | ✅ |
| Clippy (0 warnings), fmt, full Rust suite (all workspace crates), JS build/typecheck/test/lint all green | ✅ |
| **Deliberately not done, and said so in `ROADMAP.md` and the spec**: an automated CI typecheck of the generated factory (the bug above was caught by hand, not by a new test — a real, recorded gap), Clerk/Auth.js implementations, a Rust-side `SupabaseAuth`, multi-factor auth, magic links, organizations | ✅ |

**Phase 32 — two SQL dialects, and RLS ✅ (2026-09-15)**

> Corrects the roadmap item **Identity at every level** where Phase 31 shipped
> it one dialect short: the grants migration was SQLite-only and said so
> nowhere, so a Postgres product got a migration that does not apply. Adds
> row-level security as defence in depth, which the previous spec had rejected
> outright on reasoning that only ruled out RLS *as the rule*.
> Spec: `docs/specs/2026-09-15-postgres-dialect-and-rls.md`.

| Deliverable | Status |
| --- | --- |
| **A shipped defect, confirmed against a live server before it was fixed**: `CHECK (principal_id GLOB '*[^0]*')` is SQLite syntax. On PostgreSQL 16 the generated migration fails outright — `ERROR: syntax error at or near "GLOB"` — so a product on Supabase or Neon could not apply its own derived schema | ✅ |
| **The dialect is derived from the vendor, not declared**: `[adapters] database` already names it (`d1` → SQLite; `supabase`/`neon`/`postgres` → Postgres). `[identity] dialect` is an *override* for what the platform cannot see (`none` in front of the product's own database) | ✅ |
| Dialect-correct DDL — `GLOB '*[^0]*'` vs `~ '[^0]'`, `TEXT` vs `TIMESTAMPTZ` — and the generated file names its dialect in a header comment, so an applied migration and its engine can be compared by eye | ✅ |
| **A second latent defect, one level along**: `SqlGrantStore` hard-coded `?` placeholders. A Postgres product would have got a migration that applies and then a syntax error on *every query*, at runtime. The store now takes `{ table, dialect }` and renumbers `?` → `$1, $2` — one copy of each query, because two hand-written variants of one query drift | ✅ |
| **`src/identity.generated.ts` — a second pipeline output**, carrying `grantsTable`, `sqlDialect` and `grantStore(db)` into TypeScript. Passing the dialect by hand would be the same trap again: a fact declared in `fiducial.toml` and retyped in TS. Fixes the table name's identical hand-copy at the same time. Typechecked against the real built package under `strict` | ✅ |
| Pipeline outputs are matched **by extension, not by position**, so declaring them in either order works | ✅ |
| **RLS (Postgres, `rls = true`)**: a principal reads its own grants; an administrator of a resource reads every grant over it; only an admin or owner may write one. Generated from the same model as `can()`, which is what makes a second enforcement point safe rather than a second source of truth | ✅ |
| **`can()` is still the rule** — the one both languages share, the one `docs/identity/vectors.json` checks, and the only one firmware can run. RLS is defence in depth: a missed check in a handler stops being a data breach | ✅ |
| **A third defect, found only by running it**: a policy on `grants` whose `EXISTS` reads `grants` re-enters itself — `ERROR: infinite recursion detected in policy for relation "grants"`. It parses, it applies cleanly, and then it refuses every query it guards. The lookup is now a `SECURITY DEFINER` function running as the owner, who is not subject to the policies | ✅ |
| `SET search_path = ''` with fully-qualified names — a `SECURITY DEFINER` function inheriting the caller's search path is a privilege-escalation shape, not a style question. And **no `FORCE ROW LEVEL SECURITY`**, deliberately: forcing policies onto the owner would put the helper back inside the recursion it exists to break | ✅ |
| `rls = true` on SQLite is **refused at derive time**, not ignored. A security control that silently does nothing is worse than one you know you do not have | ✅ |
| `current_user_sql` — defaults to Supabase's `auth.uid()`, normalized to this platform's 32-hex-char id form (`auth.uid()` returns a hyphenated UUID). A product using `current_setting('app.user_id', true)` instead is one declaration | ✅ |
| **`scripts/verify-postgres.sh` — 14 checks against a real PostgreSQL 16 server**: the migration applies, both `CHECK` constraints bite, all four policies behave from each side, and the store's own SQL runs in the shape Postgres numbers it. The `identity` CI job now starts a `postgres:16` service and runs it on every push | ✅ |
| **Verified adversarially**: restoring the inlined-`EXISTS` policy turns every read into the recursion error, and the `GLOB` migration fails to apply. Both defects reproduce on demand — neither is visible to a test that only reads the generated text, which is exactly how all three shipped | ✅ |
| 18 end-to-end CLI tests (was 8), 206 TypeScript tests (was 202), 14 live Postgres checks (was 0); clippy clean, fmt, full workspace suite green | ✅ |
| **Deliberately not done**: still not a migrations system (turning `rls` on regenerates `0001_grants.sql`, which is the *first* migration — applying it to a live database is the product's problem); no Postgres `database` adapter, so those vendors remain `candidates` and a product supplies its own `{ query, execute }`; policies cover the grants table only, though `grants_administers(kind, id)` is a plain function a product's own policies can call; no `device`/`service` principal in the policies, because `auth.uid()` is a user's id | ✅ |

**Phase 31 — grant storage ✅ (2026-09-15)**

> Implements the roadmap item **Identity at every level**'s open half: the
> permission rows `can()` reads. Identity shipped as a rule with no
> persistence, which made it unusable — `can()` took a list nothing produced.
> Spec: `docs/specs/2026-09-15-grant-storage.md`.

| Deliverable | Status |
| --- | --- |
| **`SqlGrantStore` is a consumer of the `database` contract, not a ninth contract beside it** — it calls only `query`/`execute`, so it works on D1 today and any future database vendor free. Permissions are not vendor-shaped: there is no "Supabase permissions" vs "D1 permissions", there are rows in whatever database you already picked | ✅ |
| Takes the database **structurally** (`{ query, execute }`, not an imported `Database`), so `@fiducial/identity` still depends on nothing — same move as `principalFromSession` taking an id rather than an `AuthSession` | ✅ |
| **The schema is derived from the identity model**: `fid derive` writes `migrations/0001_grants.sql` whose `CHECK` lists *are* the `Principal`/`Resource`/`Role` variants. Add a role and forget the migration → `fid derive --check` fails, instead of a table that silently rejects the new value in production | ✅ |
| **Two runtime rules enforced by the schema too**: `anonymous` is absent from `principal_kind`'s CHECK, and `principal_id GLOB '*[^0]*'` refuses an all-zero sentinel — so an unprovisioned device cannot hold a grant as "device zero", an identity every unprovisioned device shares. Deliberate double-enforcement, both derived from one model so they cannot disagree | ✅ |
| `grantsFor` / `grantsOn` / `grant` / `revoke`; one role per (principal, resource) via `ON CONFLICT … DO UPDATE`, with platform-scoped grants as separate rows so `effectiveRole` takes the stronger | ✅ |
| `MemoryGrantStore` — a real implementation for tests and seeded products, run against the **same suite** as the SQL one, because a difference between them is a bug in whichever one production is not using | ✅ |
| **Tested against real SQLite (`node:sqlite`) on the real generated schema** — D1 *is* SQLite, so it is the same engine and the same DDL a deployed product runs. The schema is not a checked-in copy: the suite shells out to the real `fid` binary and reads what `fid derive` produced | ✅ |
| **Verified adversarially:** renaming one column in the store (`principal_id` → `principal_uid`) fails 10 of 35 tests. Against a mocked database every query "works" — a typo'd column, a broken `ON CONFLICT`, a `CHECK` that rejects nothing — which is the failure mode this test design exists to avoid | ✅ |
| `[identity] table` — the one fact the model cannot imply. It reaches SQL by interpolation (a parameter cannot bind an identifier), so it is validated as an identifier in **both** the executor and `SqlGrantStore`; `table = "grants; DROP TABLE users"` is refused at derive time | ✅ |
| 35 TypeScript tests, 8 end-to-end CLI tests; the `identity` CI job now builds `fid` first because the schema tests use the real one | ✅ |
| **Deliberately not done, and the pipeline's own comment says so in capitals:** this is **not a migrations system** — it generates the first table; schema *change* needs ordering, idempotency and drift detection against a live database. Also no Rust counterpart (`no_std`, a device cannot run SQL — it receives grants rather than querying), no expiry, delegation, audit log or caching | ✅ |

**Phase 30 — deploy config is derived ✅ (2026-09-15)**

> Implements the roadmap item **Cloudflare adapter set**'s last Cloudflare
> piece: Workers, as the `deploy` contract. Spec:
> `docs/specs/2026-09-15-deploy-config-is-derived.md`.

| Deliverable | Status |
| --- | --- |
| **The platform's founding defect, found inside the platform.** The `worker-cloudflare` scaffold shipped commented examples binding `MY_DB` and `MY_BUCKET`, while `D1Database` reads `env.DB` and `R2Storage` reads `env.BUCKET`. A product following its own scaffold got a Worker that threw on its first query — one fact declared in two places, and the copy was wrong | ✅ |
| `apps/worker/wrangler.toml` is now a **derived artifact**: `fid-deploy` generates it from `[adapters]` + `[deploy]`, gated by `fid derive --check` like every other artifact | ✅ |
| **The split that is the design:** if selecting a vendor implies it, it is derived (which binding blocks exist, each binding's *name*, which secrets to name); if only the Cloudflare account knows it, it is declared in `[deploy]` (database id, bucket name, queue name, `compatibility_date`, route) | ✅ |
| **Deselecting a vendor removes its block on the next derive** — the property that makes this worth building rather than a nicer template: the file cannot drift from the selection, because it is not stored apart from it | ✅ |
| **Secrets are named, never written.** An adapter needing one (`turnstile`, `supabase` auth) contributes a comment naming it and the `wrangler secret put` line. A test asserts no secret name ever appears outside a comment — the generator *knowing* which secrets are needed is exactly what makes writing them tempting | ✅ |
| Validation names the field, and only when it applies: a `REPLACE_…` placeholder is an error **only for a vendor the product actually selected**, or the seeded declaration would be unusable on the first derive | ✅ |
| `compatibility_date` required with no default — a date that moves changes runtime behaviour under a product that did not ask it to, so "today" would be wrong rather than convenient | ✅ |
| A non-Cloudflare `deploy` vendor is refused **by name**, rather than emitting a Cloudflare file for a Vercel product | ✅ |
| `cloudflare` moved from `candidates` to `implementations` on the `deploy` contract; `fid add deploy` added | ✅ |
| The `worker-cloudflare` template's comment now says bindings are derived — **and says its old examples were wrong and why**. A scaffold that quietly stops mentioning its own bug teaches nobody | ✅ |
| 11 end-to-end tests covering both halves of the property: a selection creates a binding, an absent selection creates none | ✅ |
| Clippy, fmt, full Rust suite, JS workspace, captures and agent context all green | ✅ |
| **Deliberately not done:** no Vercel/Fly implementation (both stay `candidates`), no `fid deploy` command wrapping `wrangler` (the failure it would own is better prevented than wrapped), no environments (`[env.preview]`) until a product has a second one, no KV/Durable Object bindings (no contract selects either) | ✅ |

**Phase 29b — identity at every level, and auth hardened ✅ (2026-09-15)**

> Implements the roadmap item **Identity at every level**, and hardens the
> roadmap item **Auth** shipped hours earlier in Phase 29 — an audit of that
> same-day work found two real defects, one of them a security hole. Spec:
> `docs/specs/2026-09-15-identity-at-every-level.md`.

| Deliverable | Status |
| --- | --- |
| **Defect 1, security, fixed:** `SupabaseAuth.getSession()` verified *nothing* — it called the SDK's `getSession()`, which reads the session out of storage and checks only `expires_at`. On a server that storage is a **client-supplied cookie**, so a forged one was a valid session with any `user.id` the caller wrote in it. Every path now verifies the access token through `getClaims()` — local JWKS check when the signing key is asymmetric, network `getUser()` fallback otherwise | ✅ |
| Cookie delivery additionally refuses a session whose **stored user id disagrees with the verified token's subject** — trusting the user object without pinning it to the token it arrived with would re-open the same hole one level down | ✅ |
| **Defect 2, correctness, fixed:** bearer delivery never worked at all. `BearerKeyValueStore` wrote the raw JWT under `sb-access-token`; `@supabase/auth-js` reads its session from `storageKey` (default `supabase.auth.token`) and expects a **JSON session object**. Every bearer `getSession()` returned `null` — silently, with passing tests, because they asserted the adapter *called* the SDK rather than that the call produced a session | ✅ |
| `AuthSessionContext` replaces the bare store: `{ storage, bearerToken }`, with `CookieSessionContext` and `BearerSessionContext`. Bearer is now a field the adapter reads, not a value smuggled through a key the SDK never looks at | ✅ |
| `AuthUser.emailVerified`/`createdAt` and `AuthSession.refreshToken` became nullable — a session verified from a bearer JWT genuinely does not carry them, and `null` ("this delivery model cannot tell you") beats a fabricated `false`/`""` that claims something untrue | ✅ |
| **`crates/fiducial-identity` (`no_std`)** — one `Principal` spanning `User`, `Device`, `Service`, `Anonymous`, **reusing `fiducial_core::DeviceId`** rather than minting a second device identity. `no_std` so firmware runs the same rule as the edge | ✅ |
| `can(principal, action, resource, grants)` — the whole authorization rule, one function. Deny by default; `Grant` is the user↔device link that had nowhere to live before; `Role` ordered `Viewer < Member < Admin < Owner` | ✅ |
| **An unidentified principal is refused** — anonymous, or an all-zero sentinel id. Concretely: a device that has not read its UID out of OTP would otherwise authenticate as "device zero," an identity every unprovisioned device shares | ✅ |
| **A device may read itself with no grant, but not write itself.** Requiring a grant to read would mean every device needs provisioning before it can send the "I am here, I am unclaimed" message provisioning depends on; allowing the write would let a compromised device rewrite its own configuration and call it self-service | ✅ |
| `packages/identity` — `@fiducial/identity`, the same rule for the Worker and the app; ids as lowercase hex, `userIdFromUuid()` the single normalizing boundary so one user in two casings is one identity | ✅ |
| **`docs/identity/vectors.json` — the rule as a conformance artifact.** 2,130 lines, seven scenarios, every principal probed against every action and resource, generated from the Rust crate and replayed by both suites. An authorization divergence does not look like a bug, it looks like access | ✅ |
| **Both tables verified adversarially**, as the protocol vectors were: letting a device write itself in the TypeScript copy fails 10 of 167 tests; regressing `getSession()` to its unverified form fails 3 adapter tests. Neither table merely passes | ✅ |
| Bridge kept **structural** — `principalFromSession(session)` / `user_principal(&uuid)` take the id, not the session type, so `@fiducial/identity` depends on nothing and `fiducial-identity` stays `no_std`. An absent or unverified session is `ANONYMOUS`, which `can()` refuses: verification and authorization fail closed together | ✅ |
| `fiducial-identity` entered the 4-target `no_std` spine matrix **with no CI edit** — that matrix derives its crate list by grepping `#![no_std]`. The Phase 18 derivation paying off | ✅ |
| New CI job `identity` — the Rust rule, the vectors freshness gate, and the TypeScript conformance replay | ✅ |
| 19 Rust tests + 2 doctests, 167 TypeScript identity tests, 6 new adapter verification tests; clippy, fmt, full Rust suite and the JS workspace all green | ✅ |
| **Deliberately not done, and said so in `ROADMAP.md` and the spec**: grant storage (where grants live is a product's decision), device/service token issuance (how a device *proves* it is that device needs its own pass with real cryptographic choices), roles beyond the four, delegation or expiry on grants, and still no automated CI typecheck of the generated factory | ✅ |

**Phase 26 — brand ✅ (2026-09-15)**

> Implements the roadmap item **Brand**: one declaration derives a favicon,
> web manifest, `robots.txt`, `sitemap.xml` and a JSON-LD organization record.
> Spec: `ROADMAP.md` § Brand.

| Deliverable | Status |
| --- | --- |
| `[brand]` in `fiducial.toml` — legal name, trading name, domain, contact email, two hex colours. Empty exactly when a product has not added the capability, like `[i18n]` | ✅ |
| `brand` capability — seeds a placeholder `[brand]` block so the pipeline it also installs does not fail on the next `fid derive`, the same reason every seeded declaration seeds something | ✅ |
| `fid-brand` executor — five outputs addressed by **file name**, the same convention `fid-mesh` uses by stem: `robots.txt`, `sitemap.xml`, `site.webmanifest`, `favicon.svg`, `organization.jsonld` | ✅ |
| **The favicon is SVG, not raster.** Every current browser accepts an SVG favicon, and rendering one is text generation — a rounded square in `primary_color` with the trading name's initials in `background_color` — so the first real derivation needed no image-rendering dependency at all | ✅ |
| `Brand::validate` names every missing field at once, and names a malformed colour by which field it is — the same shape of error `[i18n] default` gives for a fallback outside the locale set | ✅ |
| **The gate:** a missing or stale output fails `fid derive --check` exactly like every other pipeline's outputs — no special case for this capability anywhere in `derive.rs` | ✅ |
| `fid add brand`, alongside the dedicated `fid add eda` / `fid add i18n` subcommands — a first-class roadmap capability gets a named command, not only `fid add capability brand` | ✅ |
| 11 unit tests (rendering in `brand.rs`, validation in `config.rs`), 7 end-to-end. Clippy (0 warnings), fmt, full Rust suite and `fid context` all green | ✅ |
| **Deliberately not done, and said so in `ROADMAP.md` and the capability's own `SKILL.md`:** raster favicons/ICO, OG and Twitter card images, a press kit, social templates, and email themes in the product's own colours. Each needs a rendering step — font shaping, rasterization — this pipeline does not carry, and none has a consumer yet; adding one is a new output name and a new match arm, not a redesign | ✅ |

**Phase 27 — cross-platform adapter architecture ✅ (2026-09-15)**

> Implements the roadmap item **Cross-platform adapter architecture**: Rust async
> trait contracts, TypeScript interface mirrors, `None*` no-op implementations,
> and the `fid-adapters` derive executor that generates `src/adapters.generated.ts`
> from `[adapters]` in `fiducial.toml`.
> Spec: `ROADMAP.md` § Cross-platform adapter architecture.

| Deliverable | Status |
| --- | --- |
| `crates/fiducial-adapters/` — `Database`, `Storage`, `Email`, `Diagnostics` async traits using `BoxFuture<'a, T>` for object-safe async without the `async-trait` crate | ✅ |
| `NoneDatabase`, `NoneStorage`, `NoneEmail`, `NoneDiagnostics` — no-op implementations suitable for tests, scaffolds, and default wiring | ✅ |
| `packages/adapters/` — `@fiducial/adapters` TypeScript package mirroring each Rust contract as an interface; sub-path exports (`./database`, `./storage`, `./email`, `./diagnostics`) for tree-shaking | ✅ |
| `createNoneAdapters()` — builds a full `AdapterSet` of no-ops in one call; the correct default for any test or scaffold | ✅ |
| `fid add adapters` — installs the `adapters` capability, writing `pipelines/adapters.toml` with executor `fid-adapters` | ✅ |
| `fid derive` (`fid-adapters` executor) — reads `[adapters]` from `fiducial.toml`, generates `src/adapters.generated.ts` with a typed `createAdapters(env)` factory | ✅ |
| `fid derive --check` — stale or hand-edited `adapters.generated.ts` fails the gate, same as every other derived artifact | ✅ |
| `capability/manifest.rs` — `ConfigDeclaration.seed` made optional, so a pipeline can declare it reads a pre-existing scaffold block (like `[adapters]`) without seeding it on install | ✅ |
| **Firmware boundary documented:** cloud adapter contracts do not apply to `no_std` targets — `embedded-hal` / Embassy / `fiducial-ota` for hardware; Tauri bridges both worlds | ✅ |
| 5 e2e tests in `adapters_pipeline.rs`: install, derive, import path, stale-file gate, `fid doctor` | ✅ |
| `cargo test` (all test suites) and `cargo fmt --check` clean | ✅ |

**Phase 22 — i18n: localized by construction ✅ (2026-09-14)**

> Implements the roadmap item **i18n — localized by construction**. Principle
> **1c** made mechanical; spec: `ROADMAP.md` § i18n.

| Deliverable | Status |
| --- | --- |
| `MISSION.md` **1c** — a user-visible string is a fact; every locale a derivation that must exist. Generated into every scaffolded product's `AGENTS.md` | ✅ |
| `@fiducial/i18n` — locale negotiation, strict lookup, money, dates, timezones, plurals, relative time. Native `Intl` only, so it runs on server, client and edge | ✅ |
| **Money is a fact that carries its unit** — integer minor units, currency independent of locale, cross-currency arithmetic refuses, `allocate()` loses nothing. `JPY` has 0 minor digits and `KWD` has 3 | ✅ |
| Timezone inverse solved by **offset probing**, not arithmetic — a zone's offset depends on the instant, which is circular across a DST boundary. Verified through both EU transitions | ✅ |
| `fid add i18n` — JSON catalogs, pipeline, and a `SKILL.md` at a **vendor-neutral path** | ✅ |
| `fid-i18n` executor — catalogs in, a typed `MessageKey` union out. A mistyped key is a compile error | ✅ |
| **The gate:** a missing translation fails `fid derive --check`, naming the file and the key | ✅ |
| **Reference is the union of all keys, not the default locale's.** Hand-testing found that using the default as reference let a key deleted *from the default* pass as another locale's "extra" — the ROP failure with the locales swapped | ✅ |
| Placeholder mismatch fatal; reordered placeholders accepted, because languages order words differently | ✅ |
| Untranslated-looking values reported, never fatal — failing there would block a legitimate `"Wi-Fi"` | ✅ |
| Installing a capability **seeds the declaration it needs**; a pipeline with an empty declaration fails on the next derive | ✅ |
| 43 runtime tests, 10 comparison unit tests, 10 end-to-end. 395 across the workspace | ✅ |

**Phase 25 — context sync ✅ (2026-09-15)**

> Implements the roadmap item **context sync**: the derivable parts of agent
> context are generated, so they cannot drift.
> Spec: `docs/specs/2026-09-15-context-sync.md`.

| Deliverable | Status |
| --- | --- |
| `fid context` / `fid context --check` — regenerate, or fail, every marked block | ✅ |
| Four generated blocks: the **layout tree** (from the workspace manifests), the **command list** (from the binary's own `clap` definition), the **capability list** (from the registry), and **where the skills live** | ✅ |
| A member's one-line summary is its own `description` — the field crates.io and npm already show. A second summary in `AGENTS.md` is how the tree went stale in the first place | ✅ |
| Markers are HTML comments, so a generated block renders as nothing and does not announce itself to a reader who wants the content | ✅ |
| **Opt-in per file and per block.** A file with no markers is left completely alone, so a product can adopt one block without surrendering its `AGENTS.md` | ✅ |
| A marker naming a block the generator does not know is an **error**, not a no-op — skipping it leaves a block that looks generated, is frozen, and drifts | ✅ |
| **Detection became prevention.** `agent_context_layout_tree_names_every_crate_and_package` is gone; the roadmap's objection to it was the reason for this item — *"a test that fails after the fact is detection, not sync"*. What remains checks the blocks are still *marked*, because a file that lost its markers goes back to hand-written and stale with nothing saying so | ✅ |
| A command rather than a `fid derive` pipeline: agent context exists in the platform repo too, which declares no pipelines on purpose | ✅ |
| CI gate next to the captures — a crate added without regenerating fails there rather than reaching main as a tree that omits it. Verified by adding a crate and watching it fail | ✅ |
| 8 unit tests incl. character-boundary truncation, since these descriptions are full of em-dashes and `truncate` panics on one | ✅ |
| **Deliberately not done:** `CLAUDE.md` stays hand-written (58 lines, all Claude-specific judgment, nothing derivable); no generated prose, because sentences written by nobody read worse than a slightly stale sentence written by someone; the product `AGENTS.md` template is not marked until a product asks | ✅ |

**Phase 24 — external capabilities ✅ (2026-09-15)**

> Implements the roadmap item **external capabilities** — the keystone, and the
> one whose cost of delay was measurable.
> Spec: `docs/specs/2026-09-15-external-capabilities.md`.

| Deliverable | Status |
| --- | --- |
| **`build.rs` derives the built-in registry from `capabilities/<id>/`.** Every capability was a literal listing its own files by hand — 56 `include_str!` calls next to a directory that already held exactly those files. Adding a file meant editing two places, and forgetting the second shipped a capability missing a file | ✅ |
| The build script emits **bytes, not a parsed manifest** — a parsed one would be a second implementation of the derivation, in a place no test can reach | ✅ |
| `a_builtin_derives_the_same_from_its_directory` — the embedded registry and the on-disk directory produce the same capability, so "built-in" is a statement about where the bytes live and nothing more | ✅ |
| The layout **is** the manifest: `declarations/…`, `pipelines/*.toml`, everything else a template. `pipelines/` needed no convention invented — it is already where `pipeline::discover` looks | ✅ |
| **One file is still a complete capability** (§3.3). `capability.toml` is optional; without one the description comes from the skill's own first line of prose | ✅ |
| `deny_unknown_fields`: a misspelled manifest key is an error, because one silently ignored is a capability that does not do what its author wrote | ✅ |
| **A config-block declaration stopped being `fn(&mut Config)`.** No capability outside the binary can supply a Rust function — the signature quietly made "resolvable from outside" false for every capability that declares a block. Now TOML data, merged at the `toml::Value` level so a third party can declare a block this binary knows nothing about | ✅ |
| That removed a duplicate: `fid new --locales` defaulted to a constant in `config.rs` while the capability seeded its own. `fid new` now asks the capability | ✅ |
| `fid add capability <id> --from <path>` and `--from git:<url>[#<rev>][::<subdir>]` | ✅ |
| **A git source pins the commit, never the reference.** `#main` installs what `main` was at that moment; a lock recording `main` would pin a question whose answer changes | ✅ |
| `git:` is a prefix rather than a sniff — a URL and a path are not reliably distinguishable, and a wrong guess reaches the network | ✅ |
| **npm and crates deferred, with the reason recorded**: a registry adds a packaging format nothing needs yet. §3.3 names git as the source model; git is the one with a consumer | ✅ |
| Trust, applied at the one place every source passes through: no absolute path, no `..`, nothing under `.git`; the directory name must be the id asked for; and **the same conformance checks a built-in passes**, before anything is written | ✅ |
| **`fiducial.lock` records each installed capability** — source, content hash, description, declarations, pipelines, required adapters. Every consumer used to look a capability up in the built-in registry, which stopped being the whole truth the moment one could come from a repository | ✅ |
| `fid dash` and `fid doctor` read the lock first, so an externally resolved capability declares and requires exactly like a built-in — offline, without re-resolving | ✅ |
| **Bug surfaced by the refactor:** `templates::raw` resolved `firmware/Cargo.toml`, `firmware/rust-toolchain.toml` and `firmware/shared/src/lib.rs` to the **RP2040** version always, though both firmware capabilities install them with different content. A product with `firmware-stm32` had `fid doctor` and `fid upgrade` comparing against the wrong board — reporting drift that was not drift, and offering to overwrite a correct file. `raw_for` resolves against what the product installed, and returns `None` rather than guessing when still ambiguous | ✅ |
| Four `firmware-stm32/…` lookup keys nothing ever queried — callers pass real installed paths — removed | ✅ |
| 86 `CAP_*` constants and a 40-line match deleted; capability templates are read from the registry | ✅ |
| 9 manifest unit tests, 4 source-parsing, 7 end-to-end (including a git install against a local repository). Clippy 0 warnings, fmt, 41 Rust test binaries and 17 JS tasks green | ✅ |
| **Deliberately not done:** no marketplace or index (discovery has no consumer yet); no transitive capability dependencies (easier to add than remove); binary files refused with the path named, because supporting them means deciding how `fid upgrade` merges them | ✅ |

**Phase 23 — capability taxonomy, made real ✅ (2026-09-15)**

> Implements the roadmap item **capability taxonomy, made real**: declarations,
> pipelines and adapters become first-class in the CLI.
> Spec: `docs/specs/2026-09-15-capability-taxonomy-made-real.md`, extending the
> accepted `2026-09-14-capability-taxonomy.md`.

| Deliverable | Status |
| --- | --- |
| `CapabilityDef` gains `declarations`, `pipelines`, `requires_adapters` — a capability can now **say what it contributes**, by kind | ✅ |
| **The `if cap.id == "i18n"` branch is gone.** `patch_config` had to know that the i18n capability introduces an `[i18n]` block, because the capability had no way to say so; the next one with a config block would have added a second branch | ✅ |
| `Declaration::ConfigBlock { name, seed }` carries a `fn(&mut Config)`, so the capability that owns a fact owns filling it in | ✅ |
| `eda` and `i18n` migrated: the board interface and the message catalogs are declarations, the four `pipelines/*.toml` are pipelines, `main.ato` stays a template. Generalized from two working cases, not designed | ✅ |
| Declarations install **before** pipelines — a pipeline whose declaration is not yet on disk fails on the next derive, and install order is the cheapest place to make that impossible | ✅ |
| `[adapters]` in `fiducial.toml` — one vendor per contract, as a map rather than a struct, because a struct would be a second copy of the contract list | ✅ |
| Five contracts: `database`, `storage`, `deploy`, `email`, `errors` | ✅ |
| **Every contract implements exactly `none` today, and nothing else.** A selectable vendor is a promise — and this repository had just spent a phase removing five guard-rule names that were declared, counted by `fid dash`, and enforced by nothing. An adapter registry offering `supabase` before anything speaks Supabase is that bug with a different noun | ✅ |
| `candidates` records where each contract is heading, kept out of `implementations` so nothing can select one and believe it works | ✅ |
| A planned vendor and a typo get **different messages** — `supabase` is a "not yet", `supabse` is a "no". One "unknown value" message answers both the same way | ✅ |
| `none` is a real no-op, not a placeholder: diagnostics wired in from the first commit, costing nothing until pointed somewhere | ✅ |
| A capability may **require** a contract without choosing the vendor; `fid doctor` fails when nobody filled it | ✅ |
| `check_capability` rejects a pipeline outside `pipelines/` (installed and never run), a `pipelines/` file filed as a template (installed and never gated), a capability with pipelines and no declarations, and an unknown required contract | ✅ |
| `every_builtin_capability_conforms` runs those against the registry itself — a first-party capability cannot ship violating a rule the CLI enforces on everyone else's. Verified by breaking a real capability | ✅ |
| `fid dash --section taxonomy` — every declaration with whether it is **present**, every contract with what satisfies it, including the ones nothing selected. An `[adapters]` key that is not a contract is appended rather than dropped | ✅ |
| `fid capability list` says what each capability declares, derives and requires; `--all` prints the contracts, because the set lives in the binary and nobody can select what they have not been told exists | ✅ |
| `fid capability new` teaches the four kinds and the test for a declaration | ✅ |
| 5 capability invariants, 6 adapter unit tests, 9 end-to-end. Clippy (0 warnings), fmt, full Rust suite and 17 JS tasks green | ✅ |
| **Deliberately not done:** no real adapter implementations (roadmap item 6 — designing contracts against no consumer is the failure the spec names); no adapter *capability*, because a contract is a slot a product fills, not something you `fid add` | ✅ |

**Phase 22b — i18n, closed out ✅ (2026-09-14)**

> Closes the roadmap item **i18n — localized by construction**: the two pieces
> Phase 22 left open. Nothing on i18n remains.

| Deliverable | Status |
| --- | --- |
| **Hardcoded-string detector** — user-visible literals that never reached a catalog, found in `.tsx` / `.jsx` / `.svelte` / `.vue` / `.astro` | ✅ |
| **Warns, never fails.** The detector cannot tell prose from a `data-testid` with certainty; making it fatal means every false positive blocks someone until the rule is loosened for everyone | ✅ |
| **Reported, not logged** — a count and a file:line list in `fid doctor`, a `Localization` section in `fid dash`, and the same facts under `--json` so an agent consumes them as data | ✅ |
| Kept out of `doctor`'s `warnings`, whose summary line calls them "upgrade hint(s)" — a hardcoded string is not something `fid upgrade` fixes | ✅ |
| Nine false-positive rules, each of which earned its place: `className`, `data-testid`, `role`, URLs, paths, MIME types, dotted keys, `{t("…")}` call sites, `{count} items` | ✅ |
| `>text</` required, not `>` … `<` — the first version read `if (a > b && c < d)` as a tag pair | ✅ |
| `aria-label` no longer also fires as `label`; attribute names must match whole | ✅ |
| **`i18n-ignore` now does something.** `SKILL.md` had documented the escape hatch since the capability shipped, and nothing honoured it | ✅ |
| A product declaring no locales is never nagged — noise is the one thing a warning cannot survive | ✅ |
| **`fid new --locales`** — default `sr,en`; `--locales none` opts out for a CLI or firmware image | ✅ |
| `--default-locale` is **declared, never taken from list order**; `--locales en,fr` without it fails and names the fix | ✅ |
| A declared locale with no shipped catalog is seeded from the default, so the gap is *reported as untranslated* rather than silently absent; a catalog for an undeclared locale is removed, because the executor reads the locale set from the directory listing | ✅ |
| `DEFAULT_LOCALES` / `DEFAULT_LOCALE` declared once and shared by `fid new` and the capability's seeding | ✅ |
| **`fid new` leaves the scaffold derived** — the CI it also scaffolds runs `fid derive --check`, so a product used to fail its own pipeline on the first commit, before anyone had changed anything | ✅ |
| `fid new` re-records `fiducial.toml` after patching it, or the product is born reporting its own config as hand-edited | ✅ |
| 10 detector unit tests, 8 end-to-end; 79 CLI lib tests. Clippy, fmt, full Rust suite and 17 JS tasks green | ✅ |

**Phase 21b — namespaced agents ✅ (2026-09-14)**

> A subagent's filename is its identity, and `design` / `review` are names other
> people use too.

| Deliverable | Status |
| --- | --- |
| Scaffolded agents renamed `design` → `fiducial-design`, `review` → `fiducial-review` (file name **and** frontmatter `name:`) — a colliding agent is silently unavailable, not an error | ✅ |
| `templates::RENAMED_TEMPLATES` — the declaration of what moved. A rename **cannot** be a codemod: `MigrationOp` is a literal search-and-replace within one file, and this is a file moving | ✅ |
| `fid upgrade` installs the new path and removes the old one — ordered **before** the "added" pass, which would otherwise install the new file and leave the colliding one behind | ✅ |
| A **locally modified** file at a renamed path is never deleted: both are kept, with a warning naming the fix. Discarding someone's edits to solve a naming problem is the worse outcome | ✅ |
| Propagated to the real the first product and verified clean | ✅ |
| 2 new end-to-end tests; captures regenerated so the guides show the new names | ✅ |

**Phase 21 — documentation that cannot lie ✅ (2026-09-14)**

> Guides for humans and agents, with terminal output generated from the real
> binary and gated in CI. Spec: `docs/specs/2026-09-14-phase-21-documentation.md`.

| Deliverable | Status |
| --- | --- |
| `docs/guides/start-here.md` — the paradigm, opening with a concrete failure (one connector written down six times, and the fab run that finds out) rather than the thesis | ✅ |
| `docs/guides/first-product.md` — nothing → board → generated enclosure → CI gate in ~20 min; has the reader **break** `fid derive --check` deliberately, because the guarantee is only believable once seen failing | ✅ |
| `docs/guides/for-agents.md` — orientation, the five that bite, the finish checklist | ✅ |
| `docs/guides/README.md` — index, and why the terminal output is generated | ✅ |
| **Captures generated from the real binary**, same freshness gate as `docs/protocol/vectors.json`; verified adversarially by tampering with one character | ✅ |
| Captures run **in walkthrough order against one product** — the first harness captured `fid graph` on a bare scaffold and embedded "no pipelines declared" into a section that comes *after* they are installed: real output, faithfully generated, completely misleading | ✅ |
| Captures **embedded** in the guides, not linked — GitHub renders no transclusion, and output behind a link nobody clicks shows nothing | ✅ |
| Both tests derive from `render()` rather than one reading files the other writes — the first version had an undeclared ordering dependency, and cargo runs tests in parallel | ✅ |
| Orphan detection: every declared capture is shown in some guide | ✅ |
| CI `docs` job; root README opens with a path in for new readers | ✅ |
| All internal markdown links verified to resolve | ✅ |
| **Deliberately not done:** no docs site (a second place for docs to drift), no Playwright screenshots (heavy dependency for a CLI-first platform) | ✅ |

**Phase 20 — Ring of Pursuit catalogued ✅ (2026-09-14)**

> `fid harvest` turned on its intended donor. Catalogue:
> `docs/harvest/ring-of-pursuit.md`.

| Deliverable | Status |
| --- | --- |
| Full catalogue of ROP's reusable assets — 8 entries, each with a target, a recipe and the warnings someone would otherwise rediscover | ✅ |
| An explicit **not worth lifting** list with reasons — as valuable as the first, and shorter to act on | ✅ |
| **Ratio: 1 extracted, 9 catalogued.** MISSION's two anti-goals pull against each other here; importing everything reusable would satisfy "do not rebuild" and violate "the platform must never become the project" | ✅ |
| **Extracted:** `OfflineQueue` durability — the one item that had already met the second-use bar, because `@fiducial/headless` had declared it needed this queue and shipped half of it | ✅ |
| `QueueStorage<T>` adapter (memory + durable), `DEFAULT_BACKOFF_SCHEDULE_MS`, `backoffFor()`, `pending()`; `maxRetries` now *derives* from the schedule instead of being a second declaration of it | ✅ |
| 7 new headless tests incl. surviving a reload, and one asserting the durable and in-memory paths run identical assertions so they cannot drift | ✅ |
| Changeset recording the `maxRetries` default change rather than letting it land silently | ✅ |
| **Defect in `fid harvest` found by dogfooding:** `.vitepress/cache`, `.wrangler/tmp`, `supabase/.temp` were walked, ranking a 13,206-line VitePress dependency chunk as the donor's most valuable business logic. 13 scratch directories added to the skip list; logic 61,560 → 16,887 real lines, contract 142,764 → 9,514 | ✅ |

**Phase 19 — harvest ✅ (2026-09-14)**

> Getting the good parts out of a codebase you already built, without dragging
> the rest along. Spec: `docs/specs/2026-09-14-phase-19-harvest.md`.

| Deliverable | Status |
| --- | --- |
| `fid harvest <path>` — walks a donor, classifies every file, detects its stack, stages readable copies | ✅ |
| **Eight kinds** — `logic`, `ui`, `theme`, `art`, `principle`, `ops`, `contract`, `test` — the four the request named plus the three that travel with them | ✅ |
| Every classification records the **evidence** for itself; the survey prints it, so a wrong guess is correctable rather than authoritative | ✅ |
| **The staging rule: `harvest/` is never the product.** Nothing wired in, nothing overwritten — asserted by fingerprinting every file outside `harvest/` before and after | ✅ |
| Survey ordered by **value per unit of risk**, not size: theme → principle → contract → logic → ui → ops → art | ✅ |
| `.env`, lockfiles and logs never inventoried **or** staged; a secret planted in a test donor is asserted absent from the whole staging tree | ✅ |
| `node_modules`, `dist`, `target`, `.git` + 18 more never walked | ✅ |
| Harvesting a tree into itself refused — the first implementation `canonicalize()`d a path that does not exist yet, so the guard was skipped exactly when needed | ✅ |
| Markup classified as UI — without it the command was useless for the commonest donor there is, a static site | ✅ |
| `/fiducial:harvest` skill — the judgment half; presents *what is not worth lifting and why* as prominently as what is, then waits for a decision | ✅ |
| `docs/guides/harvesting.md` — the guide, with a worked landing-page example | ✅ |
| 10 end-to-end tests + 9 classifier unit tests | ✅ |

**Phase 18 — platform audit + cleanup ✅ (2026-09-14)**

> A pass over the whole platform asking not "what is broken?" but "where does
> this repository violate the rule it exists to enforce?" — because everything
> was already green: all tests passing, clippy clean, no TODO in the tree.
> Spec: `docs/specs/2026-09-14-phase-18-platform-audit.md`.

| Found | Was | Resolved |
| --- | --- | --- |
| No `[workspace.dependencies]` | `serde` declared **5×**, `serde_json` 4×, `sha2` 3× — principle 1 violated in the repo that states principle 1 | One declaration, inherited with `{ workspace = true }`; feature sets stay per-crate, deliberately |
| TypeScript version | Declared in 10 `package.json` files as **three different answers** (`^7.0.2`, `^7.0.0`, `^5.0.0`) with one version installed — drift, already arrived | pnpm `catalog:`; every package references it |
| `fid new` scaffolded no CI | Every product **born carrying the defect `fid dash` reports** — and a test *asserted* the scaffold had no freshness guard, so the bug was the spec | Scaffolds `ci.yml` running `fid doctor` + `fid derive --check`; test asserts the fix, keeps the negative case |
| `git init` without `--initial-branch` | Products born on `master` while the guard rule (`no-direct-main-push`), the review agent (`git diff main...HEAD`) and CI all named `main` | Forces `main`, `symbolic-ref` fallback for git < 2.28 |
| `ui-svelte` typecheck | An **`echo`** — and its tsconfig excluded the only file it would have checked. Unchecked for two phases while `pnpm typecheck` reported green | Real `svelte-check`; first run found an a11y defect in `Dialog.svelte` whose handler was also dead code |
| CI spine matrix | **Nine copies of one list**; `fiducial-sim` was already missing a tenth block | List **derived** from `#![no_std]` — the attribute is the declaration, the grep is the derivation |
| `fiducial-sim` "in spine matrix" | SHIPPED.md claimed it; it never was, and **cannot be** (uses `Vec` + rayon, not `no_std`) | Record corrected rather than quietly satisfied; sim checked on host + `wasm32` |
| 13 crates, 0 READMEs | Every published crate had a bare crates.io page | 17 READMEs written; each crate's is **run as a doctest**, which immediately caught a wrong method name |
| `CLAUDE.md` / `AGENTS.md` trees | Both stale (missing ota, sim, realtime; AGENTS miscounted 11/10 vs 13/11) and both carrying a disclaimer to run `ls` instead | Corrected; a disclaimer is not a fix, so a test now fails the build on a missing entry |
| pnpm workspace globs | `apps/*`, `workbench`, `cli` — none had ever existed; a stale glob is silent | Removed; a test asserts every glob resolves |

| Deliverable | Status |
| --- | --- |
| `crates/fiducial-cli/tests/workspace_hygiene.rs` — **7 invariants**, each failing with the exact file and line to change | ✅ |
| `[workspace.dependencies]` — no crate manifest contains a version literal, asserted | ✅ |
| `catalog:` in `pnpm-workspace.yaml` — no shared JS dependency declared twice, asserted | ✅ |
| 13 crate READMEs + 4 package READMEs; every crate README compiled as a doctest | ✅ |
| `templates/ci.yml.tmpl` — scaffolded CI that gates on artifact freshness | ✅ |
| CI `spine` job derives its crate list from `#![no_std]` | ✅ |
| CI host job gains `--all-features` so README doctests are not silently skipped | ✅ |
| Root `README.md` rewritten from a 20-line stub into a real front page | ✅ |
| the first product scaffold brought in line with the corrected templates | ✅ |
| **No behaviour, API or generated output changed** — geometry, wire format, OTA and dash all byte-identical | ✅ |
| 4-target spine, clippy, fmt clean; full Rust suite + 30 JS tasks green | ✅ |

**Phase 17 — complete ✅ (2026-09-10)**

> `fiducial-sim`, `realtime`, workbench v1.
> Done when: simulation runs native and in WASM; realtime's three contracts covered by tests.

| Deliverable | Status |
| --- | --- |
| `crates/fiducial-sim/` — `std` + `parallel` (rayon) on host; `no-default-features` on `wasm32` | ✅ |
| `ode::OdeSystem<N>` — one trait declaration; all simulations implement it | ✅ |
| `rk4_step` + `Integrator<S, N>` — 4th-order Runge-Kutta, generic over system and state size | ✅ |
| `Integrator::run_batch` — parallel with rayon on host, sequential on WASM; API identical | ✅ |
| `ThermalModel` — single-node RC thermal sim; `steady_state()` and `simulate()` | ✅ |
| `ThermalSnapshot` — serde round-trips; 7 host tests + 1 doc-test | ✅ |
| `packages/realtime/` — `@fiducial/realtime` TS package | ✅ |
| Contract 1: **Broadcast** — typed event map; `send`, `on`, unsubscribe; 5 tests | ✅ |
| Contract 2: **Presence** — typed per-client state; `track`, `untrack`, `onJoin`, `onLeave`, snapshot; 5 tests | ✅ |
| Contract 3: **Postgres Changes** — `INSERT`, `UPDATE`, `DELETE`; `on`, `onInsert`, `onUpdate`, `onDelete`; 6 tests | ✅ |
| 16 realtime tests total — all three contracts, no live Supabase connection | ✅ |
| `fid dash --portfolio` — reads `fiducial.portfolio` manifest, aggregates `fid dash --json` from each repo | ✅ |
| Portfolio is a view: it writes nothing (verified by test) | ✅ |
| Portfolio reports errors per-product without failing the command — same posture as single-product dash | ✅ |
| `fiducial.portfolio` — `[[products]]` TOML format; name + path per entry | ✅ |
| 5 portfolio end-to-end tests in `tests/portfolio.rs` | ✅ |
| CI: `sim`, `realtime`, `portfolio` jobs | ✅ |
| ~~`fiducial-sim` in spine matrix~~ — **corrected in Phase 18**: it never was, and cannot be. `fiducial-sim` uses `Vec` and rayon and is not `no_std`. It is checked on host and `wasm32` instead | ⬜ |

**Phase 16c — complete ✅ (2026-09-10)**

> Firmware OTA: `fiducial-ota` — the first sub-protocol built on the waist.
> Done when: transfer resumes after a drop; an unsigned image cannot stage; a failed self-test rolls back.

| Deliverable | Status |
| --- | --- |
| `crates/fiducial-ota/` — `no_std`, no `alloc`; builds on all four targets with and without software crypto | ✅ |
| `ImageManifest` — signed metadata; commits to the image by SHA-256, so 43 bytes authenticate a 400 KB image and a bad offer costs zero flash writes | ✅ |
| `signing_bytes()` — fixed-width big-endian canonical form, deliberately **not** postcard: postcard is a serialization, not a canonicalization, and tying signatures to it would let an encoding change silently invalidate deployed keys | ✅ |
| `OtaMessage` — `Offer` / `Resume` / `Chunk` / `Ack` / `Status`, postcard-serialized, carried in a `fiducial-protocol` frame | ✅ |
| `Receiver<V, SLOT>` — pure state machine. Touches no flash, no radio, no clock; that is what makes every §12.3 failure mode a host test | ✅ |
| **Never brick** — `TrialState`: trial boot, boot budget, automatic rollback when unconfirmed | ✅ |
| **Booting ≠ healthy** — `mark_booted(self_test_passed)`; a booted-but-failing image still rolls back | ✅ |
| **Signed, always** — no code path reaches `Phase::Staged` without a verified signature; asserted, not commented | ✅ |
| Default verifier is `RejectAll` — an unconfigured device installs *nothing* rather than *anything* | ✅ |
| `SignatureVerifier` trait — software ed25519, STM32WLE5 hardware PKA, or a test stub. Three real implementations, not a speculative abstraction | ✅ |
| **Resumable** — `resume_offset()`; a 1 KB transfer dropped at 384 bytes continues from 384 | ✅ |
| **Idempotent** — a duplicate chunk is *acknowledged*, not rejected (§12.4); failing there live-locks a flaky link | ✅ |
| **Power-safe** — `PowerPolicy` is a declared fact; a product declaring 80% gets 80% enforced | ✅ |
| **Staged rollout** — `Cohort` is inside the signed bytes, so a canary image cannot be replayed at the fleet | ✅ |
| No downgrade or replay — offers at or below the running version refused | ✅ |
| 21 transfer tests + 5 real-ed25519 signing tests (genuine key signs; wrong key, flipped bit, and every tampered field all refused) | ✅ |
| CI: `ota` job — transfer, signing, and `no_std` on thumbv6m / thumbv7em / wasm32, each with and without `ed25519` | ✅ |

**Phase 16 — the protocol, documented and pinned ✅ (2026-09-10)**

> Closing out Phase 16 altogether: the wire is specified, and conformance is machine-checked.

| Deliverable | Status |
| --- | --- |
| `docs/protocol/README.md` — canonical wire specification: hourglass model, frame layout, decoder state machine, CRC-32 parameters, version negotiation, OTA sub-protocol, implementation checklist | ✅ |
| `docs/protocol/vectors.json` — **conformance vectors**, generated from Rust, committed, asserted by **both** the Rust and TypeScript suites | ✅ |
| Vector cases chosen for properties, not coverage: empty payload, `"ab"` vs `"ba"` (reordering — indistinguishable under the v1 XOR fold), payload containing `MAGIC`, all-zeros/all-ones, lengths straddling the `LEN` byte boundary | ✅ |
| Round-trip closed through the **decoder**, not the encoder — asserting the encoder against itself would be circular | ✅ |
| Freshness gate: CI runs the generator without `FIDUCIAL_WRITE_VECTORS`, so a wire change that skipped regeneration fails the build | ✅ |
| **Anchor verified adversarially** — flipping one bit of the TypeScript CRC polynomial fails 31 tests. The vectors catch drift; they do not merely pass | ✅ |
| Section 8 records what is deliberately *excluded* (encryption, COSE, CBOR, per-frame version byte, fragmentation, retransmission) with the reason, so each stops being re-proposed | ✅ |
| TypeScript suite: 24 → **61** tests | ✅ |

**Phase 16b — complete ✅ (2026-09-10)**

> `fid release` + version-skew assertions.
> Done when: A protocol bump fails any artifact still on the old version; compatibility matrix committed.

| Deliverable | Status |
| --- | --- |
| `WIRE_VERSION: u8 = 1` in `fiducial-protocol` — single declaration of the wire protocol version, embedded in every compiled artifact | ✅ |
| `assert_compatible(local, remote, min_compatible)` — rejects a remote below the declared minimum; returns `VersionSkewError` with all three fields | ✅ |
| `is_current_compatible(remote)` — convenience form using `WIRE_VERSION` as both local and min | ✅ |
| `core::error::Error` impl for `VersionSkewError` — usable in `?` chains on any Rust target (MSRV 1.82) | ✅ |
| `docs/compat/matrix.toml` — committed compatibility policy: `wire.current`, `wire.min_compatible`, dated history | ✅ |
| `fid release status` — print platform CLI version, WIRE_VERSION, and matrix | ✅ |
| `fid release check` — fail when `matrix.wire.current ≠ WIRE_VERSION`; the CI enforcement point | ✅ |
| `fid release protocol --bump breaking` — increment wire version, raise min_compatible, print ACTION REQUIRED reminder | ✅ |
| `fid release protocol --bump compatible` — increment wire version, keep min_compatible, print reminder | ✅ |
| 5 unit tests in `commands::release` + 14 version-skew tests in `fiducial-protocol` | ✅ |
| 6 end-to-end tests in `tests/release.rs` — covers happy-path check, stale-matrix rejection, breaking bump, compatible bump, old-artifact rejection | ✅ |
| `release` CI job — protocol tests + integration tests + `fid release check` on the committed matrix | ✅ |
| `docs/specs/2026-09-10-release-and-version-skew.md` — decision record | ✅ |
| "Done when" criterion: `assert_compatible(2, 1, 2).is_err()` proves an artifact on v1 is rejected after a breaking bump to v2 | ✅ |

**Phase 13 — complete ✅ (2026-09-08)**

> Web Serial, WebUSB, and BLE transports — same Fiducial frame codec as the firmware.
> Done when: Same device reachable from browser and phone with the same codec.

| Deliverable | Status |
| --- | --- |
| `packages/transport-web/` — `@fiducial/transport-web` v0.1.0 — browser transport package | ✅ |
| `src/codec.ts` — TypeScript port of `fiducial-protocol`: `crc8`, `encode`, `encodedLen`, `FrameDecoder` | ✅ |
| `src/transport.ts` — `Transport` interface (`AsyncIterable<Uint8Array>` + `send` + `close`) + `AsyncQueue<T>` | ✅ |
| `src/serial.ts` — `WebSerialTransport` (Web Serial API: Chrome/Edge 89+) | ✅ |
| `src/usb.ts` — `WebUsbTransport` (WebUSB API: Chrome/Edge 61+) | ✅ |
| `src/ble.ts` — `BleTransport` (Web Bluetooth API; Fiducial service/TX/RX UUIDs defined) | ✅ |
| `src/globals.d.ts` — minimal type stubs for experimental browser APIs not in TypeScript DOM lib | ✅ |
| 24 tests: codec roundtrip, CRC failure, noise resync, oversized rejection, AsyncQueue — all green | ✅ |
| `pnpm build` + `pnpm typecheck` — all 10 workspace packages green | ✅ |
| Codec is byte-exact with `fiducial-protocol` Rust crate — same MAGIC, same CRC-8 XOR fold, same frame layout | ✅ |

**Phase 10 — complete ✅ (2026-09-08)**

> Next.js + SvelteKit templates + thin L3 bindings.
> Done when: Both render the same tokens and the same headless logic.

| Deliverable | Status |
| --- | --- |
| `capabilities/web-next/` — updated templates: `@fiducial/tokens` + `@fiducial/headless` deps, `globals.css` with token CSS vars, `layout.tsx` imports globals, `page.tsx` uses `Result<T,E>` | ✅ |
| `capabilities/web-svelte/` — new capability: SvelteKit templates with `app.css` (same token vars), `+layout.svelte`, `+page.svelte` using `Result<T,E>` from headless | ✅ |
| `fid add app svelte` — wired to `web-svelte` capability (was stub) | ✅ |
| `packages/ui-react/` — `@fiducial/ui-react` v0.1.0 — `Button` + `StatusBadge<T,E>` built on token CSS vars + `@fiducial/headless` | ✅ |
| `packages/ui-svelte/` — `@fiducial/ui-svelte` v0.1.0 — `Button.svelte` + `StatusBadge.svelte` (same token vars, same headless types) | ✅ |
| `pnpm typecheck` — all 9 workspace packages green including ui-react and ui-svelte | ✅ |

**Phase 7 — complete ✅ (2026-09-07)**

> L1 tokens + L2 packages: each publishes and typechecks in isolation.

| Deliverable | Status |
| --- | --- |
| `packages/tokens/` — `@fiducial/tokens` v0.1.0 — typed color, spacing, typography, radii tokens | ✅ |
| `packages/tokens/src/tailwind.ts` — `fiducialPreset` for Tailwind CSS (no tailwindcss dep) | ✅ |
| `packages/headless/` — `@fiducial/headless` v0.1.0 — `Result<T,E>` + `OfflineQueue<T>` | ✅ |
| `pnpm build` + `pnpm typecheck` green across all 4 workspace packages | ✅ |
| Changeset: both packages at `minor` (0.1.0 initial release) | ✅ |

**Phase 4 — complete ✅ (2026-09-06)**

> Propagation: codemods + 3-way template merge.
> Done when an upstream template change and a renamed API both land in a scaffolded product, conflict surfaced correctly.

| Deliverable | Status |
| --- | --- |
| `lock.rs` — `base_content` field on `TemplateRecord`; `applied_migrations` list | ✅ |
| `templates.rs` — central registry of current in-binary template content by path | ✅ |
| `migration.rs` — codemod migration structs, built-in registry, `apply_pending`, `pending` | ✅ |
| Built-in migrations: `web-next/0.2.0/font-inter-to-geist`, `worker-cloudflare/0.2.0/wrangler-compatibility-date` | ✅ |
| `fid upgrade` — 3-way template merge (base from lock, ours from disk, theirs from binary) using `diffy` | ✅ |
| `fid upgrade` — codemod application in version order, recorded in `fiducial.lock` | ✅ |
| `fid upgrade` — skill file refresh (platform-owned, always overwrites) | ✅ |
| `fid upgrade --dry-run` — reports changes without writing | ✅ |
| `fid doctor` — reports templates with upstream changes available | ✅ |
| `fid doctor` — reports pending codemod migrations | ✅ |
| 10 new tests: `lock::tests` (base_content, 3-way merge), `migration::tests` (apply, dry-run, idempotence) | ✅ |

---

## Repo layout (current)

```
fiducial/
├── MISSION.md
├── STACK.md
├── CLAUDE.md           agent context (Claude Code)
├── AGENTS.md           agent context (Codex, Copilot Workspace, etc.)
├── LICENSE             MIT
├── IP-POLICY.md
├── README.md
├── SHIPPED.md           ← this file
├── turbo.json          Turborepo pipeline
├── Cargo.toml          host workspace
├── package.json        pnpm workspace root (private)
├── pnpm-workspace.yaml
├── .changeset/         Changesets config + pending changesets
├── .gitignore
├── .github/
│   └── workflows/
│       ├── ci.yml      Rust + JS CI (PR + main)
│       └── release.yml Changesets release automation
├── crates/
│   ├── fiducial/            crates.io placeholder
│   ├── fiducial-core/       no_std spine — version(), DeviceId
│   ├── fiducial-quantity/   no_std Quantity<D>, Tolerance, AssertionError
│   ├── fiducial-model/      no_std Fact<T>, Decision, PipelineMeta
│   ├── fiducial-protocol/   no_std frame codec — MAGIC/LEN/PAYLOAD/CRC8
│   ├── fiducial-eda/        no_std BoardInterface schema + validate()
│   ├── fiducial-geometry/   no_std 2D/3D primitives + tolerance profiles
│   ├── fiducial-mesh/       no_std extrusion, enclosure, STL + GLB export
│   ├── fiducial-tauri/      SerialTransport for the desktop app
│   ├── fiducial-wasm/       wasm-bindgen bindings → fiducial-core
│   └── fiducial-cli/        `fid` binary — new, add, derive, doctor, guard-check
├── firmware/                SEPARATE Cargo workspace (excluded from root)
│   ├── Cargo.toml           workspace root
│   ├── rust-toolchain.toml  stable + embedded targets
│   ├── shared/              target-agnostic helpers (blink constants, LoRa)
│   ├── rp2040/              Embassy blink — thumbv6m-none-eabi
│   └── stm32/               Embassy blink — thumbv7em-none-eabihf
├── packages/
│   ├── cli/                 @fiducial/cli npm shim for `fid`
│   ├── tokens/              @fiducial/tokens — L1 design tokens + theme CSS
│   ├── headless/            @fiducial/headless — L2 Result<T,E> + OfflineQueue<T>
│   ├── ui-react/            @fiducial/ui-react — shadcn/Base UI registry
│   ├── ui-svelte/           @fiducial/ui-svelte — same tokens, Svelte
│   ├── wasm-bridge/         @fiducial/wasm-bridge — generated TS types
│   ├── transport-web/       @fiducial/transport-web — Web Serial/USB/BLE
│   ├── board-schema/        @fiducial/board-schema — board.interface.json types
│   └── viewer3d-react/      @fiducial/viewer3d-react — GLB viewer (Three.js)
└── docs/
    └── specs/
        ├── 2026-09-06-fiducial-design.md
        └── 2026-09-08-phases-13-15-transports-eda-geometry.md
```

---

## Source material (local, not in this repo)

- `/home/aleksa/dev/rop-reference/` — ROP snapshot at b16b226; characterization baseline for Phase 6. Never modify, never push (contains real secrets).
- `/home/aleksa/dev/rop-harness/` — standalone characterization harness (Phase 6). Its own git repo; not part of the fiducial workspace.
- `/home/aleksa/dev/platform/` — retired planning folder. Superseded by this repo.

---

## Phase build order (spec §16)

| Phase | Deliverable | Done when | Status |
| --- | --- | --- | --- |
| **0** | Claim names; repo; MISSION, LICENSE, IP-POLICY | Both publish --dry-run pass | ✅ |
| **1** | Monorepo skeleton: Turborepo, Changesets, CI | Trivial package publishes and installs in scratch project | ✅ |
| **2** | Vertical slice: `fiducial-core` no_std + WASM + 4-target CI | One fn runs in browser, Tauri, and blinks LED on RP2040 | ✅ |
| **3** | `fid` CLI: `new`, `add`, `doctor`; shell-aware guard | `fid new` builds; `fid doctor` clean; false-positive cannot recur | ✅ |
| **3b** | Capability mechanism | A capability installs, activates guard + skill | ✅ |
| **4** | Propagation: codemods + 3-way template merge | Upstream change lands in product, conflict surfaced correctly | ✅ |
| **5** | Claude Code plugin | Six-line block → guard active in scratch repo | ✅ |
| **6** | ROP characterization harness | Green on unmodified ROP; fails on injected change | ✅ |
| **7** | L1 tokens + L2 packages | Each publishes and typechecks in isolation | ✅ |
| **8** | ROP migration wave 1 (optional, on your schedule) | Every PR green on all tiers + characterization | ⬜ |
| **9** | `fiducial-quantity` + `fiducial-model` + `fid derive/graph` + types pipeline | A protocol edit regenerates TS types; stale artifact or violated assertion fails CI | ✅ |
| **10** | Next.js + SvelteKit templates + thin L3 bindings | Both render the same tokens and the same headless logic | ✅ |
| **11** | Tauri desktop + `fiducial-tauri` + `fiducial-protocol` | Desktop app talks to a device over USB serial | ✅ |
| **12** | `firmware/rp2040` + `stm32`, probe-rs + defmt, LoRa via `lora-rs` | `fid add firmware` yields a flashable project sharing L0 with the desktop app | ✅ |
| **13** | Web Serial/WebUSB + BLE transports | Same device reachable from browser and phone with the same codec | ✅ |
| **14** | EDA pipeline: atopile → KiCad → `board.interface.json` + fab outputs | A board change regenerates every output; `--check` catches staleness | ✅ |
| **15** | `fiducial-geometry` + `fiducial-mesh` + `viewer3d-*` + tolerance profiles | Board outline → generated enclosure → printable STL and a GLB on a marketing page | ✅ |
| **16** | Workbench v0: `fid dash` read-only view | Roadmap, status, decisions, CI, graph, freshness in one place | ✅ |
| **16b** | `fid release` + version-skew assertions | A protocol bump fails any artifact still on the old version; compatibility matrix committed | ✅ |
| **16c** | Firmware OTA: `fiducial-ota` — signed manifests, resumable transfer, trial boot, staged rollout | Transfer resumes after a drop; unsigned image cannot stage; failed self-test rolls back ([rescoped from BLE](docs/specs/2026-09-10-phase-16c-ota-transport-rescope.md)) | ✅ |
| **17** | `fiducial-sim`, `realtime`, workbench v1 | Simulation runs native and in WASM; realtime's three contracts covered by tests | ✅ |
| **18** | Platform audit + cleanup | Every drift found is encoded as an invariant that fails the build | ✅ |
| **19** | The harvest feature — `fid harvest` + skill + docs | A repo or folder yields reusable assets a new product can adopt without being overridden | ✅ |
| **20** | Catalogue ROP's reusable assets | Every reusable asset inventoried with an extraction recipe | ✅ |
| **21** | The documentation layer | Step-by-step guides for humans and agents; terminal captures checked by CI | ✅ |
| **21b** | Namespaced agents — `fiducial-design` / `-review` / `-implement` | A subagent's filename is its identity; a colliding name is silently unavailable | ✅ |
| **22** | i18n — localized by construction | A missing translation fails `fid derive --check` | ✅ |
| **23** | Components start at shadcn/ui | `design` ships `components.json` and adapted `button` / `card` / `dropdown-menu`; the corner and surface change, the accessibility does not | ✅ |
| **23b** | Texture and depth under `chamfer` | Two-sided bevel (weighted edge + inset highlight) and a fixed SVG grain layer, both removable, grain off under `prefers-reduced-motion` | ✅ |
| **23c** | `[brand]` derives a TypeScript module | `src/generated/brand.ts` — the domain stops being retyped into app code for `metadataBase`, canonicals and OG tags | ✅ |
| **23d** | Locales declare themselves | Each catalog carries its own endonym and flag region; the language picker maps over the locale list and survives a third locale | ✅ |
| **24** | Workbench authoring — the `cms` capability | A local content editor over the repository's own files; Keystatic (default) and Tina configs derived from `content.toml`, `press/`, `messages/`, `settings.json` and the declared locales, so the editor cannot drift from the model. No store, no login, nothing deployed. (Decap, the original editor, was removed in 0.15.0) | ✅ |
| **25** | Routes as a declaration — the `seo` capability | Sitemap, per-page metadata and hreflang derived from the content model and the locales; a social image per route, rendered before each build and never committed | ✅ |
| **37** | Physical products — the `hardware` capability | Any SVG outline, regions, parts and mounts solve into a gated layout, BOM, KiCad frame and assembly order; a solid kernel builds and checks the model; a moved upstream file fails `--check` by name | ✅ |
| **38** | Mistakes are fixed by class | One value-based shadow-copy scan; `--check` and `doctor` fail when CI no longer runs the gate; `fiducial.toml` blocks reject unknown keys; legal and electrical rules as data profiles; `node` pipelines sandboxed to their declared inputs. On 0.10.1 the paper's first three sets 20/20 and a fourth blind set 19/20 (14/20 on first run), controls 5/5 ([spec](docs/specs/2026-11-01-mistakes-are-fixed-by-class.md)) | ✅ |
| **39** | Distributed products, phases 0–3 | Decisions and STACK rows; the `topology` capability: systems, nodes, buses, settings, topics and units declared once in `topology.toml`, deriving parameter, topic and pin tables in Rust, C or JSON so any firmware stack reads them, and, for hardware built from modules (platform library, extended per product), pin-role and bus-contract checks, wiring CSV and SVG, a BOM and a variant cost comparison; the optional `monitoring` capability for points, rules, schedules, web cards and the readings schema ([spec](docs/specs/2026-11-01-topology-is-a-declaration.md)) | ✅ |
| **40** | One product, many shapes (0.12–0.15) | The `shape` a product deploys as (Next, Astro-site, Svelte, Workers) is declared, not forked; Durable Object bindings are declarable in `[deploy]`; Keystatic is the default CMS with Tina as the alternative (Decap removed); products built from the scaffold are built and driven in CI; the Outreach and aleksa-works products are ported onto the platform ([spec](docs/specs/2026-11-13-one-product-many-shapes.md)) | ✅ |
| **41** | The thesis widened: one place for every code project | `thesis.toml` entry 3 and `MISSION.md` aim at one place where every code project lives, prototype first, with living models over MBSE/SysML v2/C4; the `docs/notebook` records ideas, progress and open questions in the repository, away from any one product's private detail | ✅ |
| **42** | Derived documentation (distributed-products phase 7) | `fid-topology` derives `topology.md` (nodes by system, buses, and the topics as a sequence); `fid-monitoring` derives `rules.md` (what each rule reads and drives, and the storage tables); Mermaid, optional, gated by `fid derive --check` | ✅ |
| **43** | `firmware-esp32c6` and firmware templates that compile (0.17.0) | `fid add firmware esp32c6`: esp-hal 1.x with `esp-rtos` and Embassy, defmt over `esp-println`, `espflash`. `scripts/verify-firmware.sh` scaffolds a product per target and builds and links it, which found three faults in the existing templates: both re-exported `Frame` and `FrameEncoder` from `fiducial-protocol`, which never exported them; `build.rs` told the linker to look for `memory.x` in `.`, and cargo links from the workspace root; and the STM32 one had no critical-section implementation | ✅ |
| **44** | Self-hosted deploy: `deploy = "compose"` (0.18.0) | The `deploy-compose` capability derives `deploy/compose.yaml` and the `Caddyfile` for any product, from a list of services with four sources: the apps of the topology's host nodes (or one `server` with no topology), a Mosquitto broker when the topology declares one, Ollama when selected, and `[[deploy.services]]` for anything else (a database, a cache). The building and broker case is the use case that exercises all of it: its broker config and per-device topic ACL derive from the topology. `tls = "acme"` on a `.local` name, a duplicate service and a dangling `proxy` are refused by name. Gated by `fid derive --check`. ([spec](docs/specs/2026-11-01-a-self-hosted-target.md)) | ✅ |
| **45** | `firmware-esp32c6-idf`: the ESP-IDF alternative (0.18.0) | `fid add firmware esp32c6-idf`: std Rust on the ESP-IDF SDK (FreeRTOS, Wi-Fi, MQTT, OTA through `esp-idf-svc`), in its own workspace because it needs a pinned nightly with `build-std` where the Embassy target is stable `no_std`. The two can live in one product. **Checked:** `std` and every crate through `esp-idf-sys` compile, and the SDK clones; the newest nightly's `std` did not compile, hence the pin. **Not checked:** a full build and link (the SDK's tool installer needs `dl.espressif.com`, blocked where this was written) and flashing | 🟡 |
| **46** | The self-hosted vendors, in Rust (0.19.0) | `fiducial-adapters` gains `SqliteDatabase` (`sqlx`, WAL, rolled-back batches), `NativeAuth` (argon2id accounts from configuration, HMAC-signed session tokens, a decoy hash so an unknown email costs the same as a wrong password) and `OllamaAi` (OpenAI-compatible chat and server-sent-event streaming with tool-call fragments assembled whole), each behind a cargo feature of its name. `sqlite`, `native` and `ollama` are selectable in `[adapters]`; they have no TypeScript class, and the generated factory throws a message saying so. `[ai] base_url` is declarable; Compose passes `DATABASE_PATH`, `AI_BASE_URL` and `AI_MODEL`. Tested in-process, with a loopback HTTP server standing in for Ollama: no model was run | ✅ |
| **47** | The web app as a static export (0.20.0) | `[deploy] static_dir` makes Caddy serve the web app's build as files and proxy only `api_prefix` (default `/api`) to the server. The Next.js template builds one with `pnpm build:static` (`STATIC_EXPORT=1`: `output: "export"`, `trailingSlash`, unoptimised images); the headers a static export cannot set move into the derived Caddyfile, HSTS only over a public certificate and never `preload`, and a test fails if that list drifts from `next.config.ts`. `verify-web-next.sh` runs the real static build on a fresh product. **Not done:** SvelteKit has no static build wired; a static export serves no `redirects`; nothing was served from Caddy under Docker | ✅ |
| **48** | `[apps.<name>]` and `web-astro` (0.21.0) | Each app declares what it is built with, `framework`, `editor`, `shell`, `api` and `orm`, and `fid doctor` holds it to what can be built: a choice nothing builds yet (React Router, Hono, Drizzle…) says so and lists what is selectable, and a combination that does not fit (an editor on a backend, an ORM over no database, a framework that disagrees with `[deploy] shape`) fails with the reason. `fid add app astro` installs a static Astro 7 site on the design tokens, deployed as Workers static assets (`shape = "astro"`: no Worker entry, no binding), with its security headers in `public/_headers`, which doctor checks and a test holds equal to the Next.js and Caddy sets. `scripts/verify-web-astro.sh` runs the real install, typecheck, lint, build and `wrangler --dry-run` on a fresh product, in CI. **Not done:** islands, the Keystatic integration, and Astro's i18n, SEO and content forms | 🟡 |
| **49** | `api-hono` and `orm-drizzle` (0.22.0) | `fid add app api` installs a Hono API at `apps/api/`: the routes in `src/app.ts` with the route table exported as `AppType` for a typed client, a Cloudflare Worker entry, a Node entry for the self-hosted target, and tests that call `app.request` with no server. `fid add capability orm-drizzle` makes the TypeScript schema the declaration: `pnpm db:generate` writes `migrations/NNNN_slug.sql`, which `fid derive` embeds for the existing `Migrator`, so there is no second hand-written copy of the tables. Capabilities can now name the `package.json` their dependencies go into (`npm_package`) and add dev dependencies, which only the web app's manifest allowed before. `scripts/verify-api-hono.sh` runs the real install, typecheck, lint, tests, a Worker dry run, and a schema change through to a derived migration, in CI. **Not done:** Postgres for Drizzle, a Node-side database driver, and Drizzle Studio. The change-detection group now includes `web-astro`, which the Astro check had missed | ✅ |
| **50** | `web-router`: React Router 8 on Workers (0.23.0) | `fid add app router` installs a server-rendered React Router 8 app at `apps/web/`, built by `@cloudflare/vite-plugin` so `dev` and `build` run in workerd, with the Worker entry setting every required security header from `app/security.ts`. `[deploy] shape = "reactrouter"` derives a `wrangler.jsonc` naming the source entry and no assets (the plugin adds them). The setup was read from Cloudflare's own React Router v8 scaffold, which differs from older guides (no `v8_viteEnvironmentApi`). `scripts/verify-web-router.sh` runs the real install, typecheck, lint, build and dry run, then serves the built app in workerd and checks that a real response carries all seven headers and the loader's data, in CI. Doctor now also checks this app's headers, and a test holds its list equal to the Next.js, Astro and Caddy sets. **Not done:** content editor, i18n routing, SEO and `content` accessors for React Router; TanStack Start | 🟡 |
| **51** | `web-start`: TanStack Start on Workers (0.24.0) | `fid add app start` installs a server-rendered TanStack Start app at `apps/web/`: file routes with a generated route tree, server functions called from a loader, the Cloudflare Vite plugin on the `ssr` environment, and a custom `src/server.ts` that wraps Start's handler to set every required security header. `[deploy] shape = "tanstackstart"` derives a `wrangler.jsonc` with Start's server entry as `main` and keeps `nodejs_compat`. Read from Cloudflare's own scaffold; the template leaves its devtools out. `scripts/verify-web-start.sh` runs the real install, typecheck, lint, build, dry run, and serves the built app in workerd, checking all seven headers and the server function's data, in CI. A test holds this header list equal to the other four. **Not done:** content editor, i18n routing, SEO and `content` accessors for Start | ✅ |
| **52** | `web-router` is a full-stack app (0.25.0) | The React Router starter now shows the whole loop: a loader, an action that validates and answers `400` on bad input, a `<Form>` that works with JavaScript off, a server-only `.server` module, and a JSON resource route (`/healthz`, the self-hosted healthcheck). React is pinned to the 19.2.8 line, since React Router v8 needs 19.2.7 or later. `verify-web-router.sh` now proves it on the built app in workerd: a real form POST returns the greeting, an empty one returns 400 with its message, the resource route answers, and the server-only text is absent from the browser bundle. **Remix:** React Router v8 (June 2026) is where Remix v2 went, and Remix 3 is a separate non-React project, so Remix is not a template | ✅ |
| **53** | The security headers are derived from one declaration (0.26.0) | The header names *and values* are one table in the platform (`security.rs`), and `fid-security` derives them into each framework's own form: Cloudflare's `_headers` file (Astro), a pairs module a Worker entry applies (React Router, TanStack Start) and Next's `headers()` array, while the self-hosted Caddyfile reads the same table. The five hand-written copies, and the tests that held them equal, are gone: they cannot disagree by construction. The one real choice, HSTS `preload`, is now a declared `[security] hsts_preload` (off) in every product, where it had been on in the Next template and off in the rest. `fid doctor` says when a headers file is not derived yet. SvelteKit's `hooks.server.ts` still sets its headers by hand, because only SvelteKit can hash its own inline script into the CSP | ✅ |
| **54** | CAN-FD, ISO-TP, Modbus RTU and RS-485 (0.27.0) | `fiducial-protocol` gains three `no_std`, allocation-free modules. `can`: CAN and CAN-FD frames with the sixteen FD lengths and identifier ranges checked at construction. `segment`: ISO 15765-2, with single, first, consecutive and flow-control frames, the 32-bit length escape, the CAN-FD single-frame escape, padding, block size, separation time, wait and overflow, and N_Bs and N_Cr timeouts. `modbus`: CRC-16/MODBUS, requests and responses for read and write registers, exception codes, 1.5 and 3.5 character-time framing, the device side, and a driver-enable sequence that always releases the bus. **Verified:** ISO-TP over an in-memory bus, more than 10,000 transfers across modes, padding, block sizes and separation times with exact frame, flow-control and gap counts, 18 tests that three deliberate bugs each broke; Modbus between a master and a simulated device over a real pseudo-terminal pair, stable under saturated CPUs; builds for thumbv6m, thumbv7em and wasm32. **Not verified:** a real CAN bus (this kernel has none) or an RS-485 transceiver; and there is no controller driver yet | 🟡 |
| **55** | Bus rates, Linux real-time declaration and `fiducial-rt` (0.28.0) | A `can` or `can-fd` bus declares `bitrate` (10 kbit/s to 1 Mbit/s) and, for FD, a `data_bitrate` at least as fast and at most 8 Mbit/s; an `rs485` bus declares `baud`; a rate on a bus that has no such field is refused, not ignored. A host node may declare `[node.rt]` (priority 1 to 99, CPU, memory locking, stack prefault), refused on a microcontroller. Both are derived into `BUS_<ID>_*` and `NODE_<ID>_RT_*` constants. New crate `fiducial-rt` applies the declaration on Linux: it locks memory and touches the stack **before** the thread turns real-time, pins, sets `SCHED_FIFO` last so an earlier failure leaves the thread unchanged, and reports what the kernel reads back. **Verified:** 10 tests against the real kernel as root — `SCHED_FIFO` took effect and read back, pinning read back as exactly one CPU, a nonexistent CPU is `EINVAL` and leaves the thread at normal priority, over-large stack prefault is refused instead of overflowing, `VmLck` read from `/proc`; the privileged paths also accept a structured `EPERM`/`ENOMEM` so an unprivileged runner is told, not skipped. **Not verified:** latency on a `PREEMPT_RT` kernel (none here); SocketCAN and FDCAN controller drivers do not exist yet | ✅ |
| **56** | Pages CMS, the third editor (0.29.0) | `[cms] editor = "pages"` is selectable. `.pages.yml` is derived from the same model as Keystatic's and Tina's and edits the same `.md` and `.json` files, one collection per locale, grouped like the others. It is held to Pages CMS's own strict schema by `scripts/verify-cms-configs.sh` (the schema pinned at a commit, run through its own zod), because the application ignores a malformed config without a word; that check found a real bug in the emitter (a `Settings` group and `settings.json` both named `settings`). What Pages CMS cannot store, the emitter does not pretend to: a picture is a picker only when the product stores URL paths and names `media_input`, otherwise text; a relation is text, because its reference field stores the file name with its extension. **Not verified:** a real Pages CMS instance reading the file and committing an edit (needs a GitHub app and a browser session); Keystatic's GitHub mode and Tina Cloud, which still need media off the local staging directory | 🟡 |
| **57** | Keystatic GitHub storage (0.30.0) | `[cms] storage = "github"` with `repo = "owner/name"` derives Keystatic's hosted mode: same collections and paths, committed through the GitHub API. It needs a repository, is refused for any other editor (Tina Cloud is configured in Tina's dashboard), and a bad value fails the derive. The derived config, locally and in GitHub mode, is type-checked against the real `@keystatic/core` 0.6.9 inside `scripts/verify-cms-configs.sh`, which now covers both editors and was renamed from `verify-pages-cms.sh`. **Not verified, not built:** deploying `apps/cms` for people with no checkout, the GitHub App and its four environment values, and a real commit through it; Tina Cloud | 🟡 |
| **58** | Real runs of the self-hosted stack | Two things that had only been checked as text now run, in CI. `scripts/verify-compose.sh` derives the building use case, validates it with `docker compose config`, starts the derived Mosquitto with TLS and a password file, and asserts the ACL the topology implies: a device's own state is delivered, another device's subtree cannot be written, a device cannot forge its own command, the server's command arrives, a wrong password and plaintext on the TLS port are refused. `crates/fiducial-adapters/tests/ollama_real.rs` runs the Ollama adapter against a real Ollama and `qwen2.5:0.5b`: an answer with token counts, a stream of several chunks ending in `Done`, and a missing model reported as `ModelUnavailable`. **Not run:** the product's own server image and Caddy in front of it; tool calls against a real model (a 0.5B model is not a fair test of them) | ✅ |
| **59** | `esp32c6-idf` builds end to end (0.31.0) | The ESP-IDF template was pinned to a nightly whose std built but whose rustc crashed (an internal compiler error on `esp-idf-svc` 0.53.0) one crate past where it had been checked, so the claim that it builds was false. Trying nightlies found `nightly-2026-10-01`, and the pin moved there with both failures written next to it. **Verified:** a scaffolded product builds std, the SDK, `esp-idf-svc` and links a 1 MB RISC-V ELF for `riscv32imac-esp-espidf` (3 min 49 s warm, about 15 cold). **Not verified:** flashing it to a board, Wi-Fi or MQTT on hardware, and any nightly newer than the pin | ✅ |
| **60** | Agent skills per capability, on the open Agent Skills tooling (0.32.0) | A capability names the vendor's skill for the technology it uses (`[[agent_skills]]`: a `skills` CLI source, the skill names, the files they cover). Shipped: Cloudflare's `wrangler` and `workers-best-practices` for everything that deploys to Workers, `frameworks-on-cloudflare` for the frameworks, `nextjs-on-cloudflare` for Next, and shadcn's skill for the UI capabilities. They are installed by the open `skills` CLI (`fid skills sync --install` runs it, pinned) into `.agents/skills/` — the directory Codex, Cursor, Copilot, Gemini CLI, OpenCode and others read directly — with a link for each other agent in `[skills] agents` (default Claude Code and Codex), and recorded in a committed `skills-lock.json`; a skill no installed capability needs is removed by the same CLI. Every agent that reads `AGENTS.md` is told which skill to load before editing which files, by a block derived into it. `fid doctor` and `fid skills check` fail on a missing, surplus, stale or locally edited skill (`npx skills check` compares with upstream). Claude Code, whose documented hooks allow it, is also stopped by a `PreToolUse` hook until it has loaded a named skill, through the Skill tool or by reading the skill's file; it decides from those two documented tool inputs, not the transcript. The platform's own capability skills moved to the same layout: they were written to a flat `.claude/skills/<id>.md`, which Claude Code does not discover as a skill, so they now live once at `.agents/skills/fiducial-<id>/SKILL.md` with proper frontmatter and links; `fid upgrade` migrates and cleans up the old files. **Verified:** a real install of Cloudflare's and shadcn's skills through the CLI into a scaffolded product, linked for Claude Code, locked, and `skills check` clean; `scripts/verify-agent-skills.sh` failing when a declaration names a skill that is not there; the hook protocol through the real binary; the upgrade of the checked-in example product. **Not verified:** a live Claude Code session being stopped by the hook, or any agent other than Claude Code reading the installed skills. **Not covered by design:** an edit made through a shell command; hard enforcement in agents without documented hooks (they get the `AGENTS.md` block and the CI check). Cloudflare's MCP server, which its Claude plugin bundled, is not installed | 🟡 |
| **61** | The design system as one declaration, projected into the standards (0.33.0) | `design-system.md` stays the single source and now derives two more files beside `tokens.css`: `design/tokens.json` in the W3C Design Tokens format (2025.10, colours as `oklch` objects with a hex, dimensions as `{value, unit}`) and `design/registry.json`, a shadcn registry holding the palette, type roles and radius as one `registry:theme` item. `[design.registries]` in `fiducial.toml` is written into `components.json`, which is where shadcn resolves `@namespace/item`. Verified against the real consumers, not a recalled schema: `shadcn build` (which found that a root registry must have a `homepage`), `shadcn add` of the built item, and Style Dictionary 5.8 reading the tokens (`scripts/verify-design-registry.sh`, weekly and on change) |
| **62** | The registry publishes the components (0.34.0) | `design/registry.json` gains one `registry:ui` item per component in `apps/web/src/components/ui` and a `system` item for `tokens.css` and `marks.css`, and a `registry:base` item (shadcn's complete-design-system kind: style name, icon library, the registries) that pulls in all of it. The registry moved to the product root as `registry.json`, where shadcn reads a GitHub repository as a registry; `[design] github = "owner/repo"` makes the items name each other that way. Dependencies are read from each file's imports (`@/lib/utils` is shadcn's `utils`, a sibling is `@<product>/<name>`, a package is an npm dependency), so nothing is declared twice; a component importing something the registry lacks is skipped with the reason printed. The registry's inputs are tracked, so editing a component makes `fid derive --check` stale. Built with the real `shadcn build`; `scripts/verify-design-registry.sh` also has a second product with none of it run `shadcn add @demo/base` through a served namespace, and checks the four components and both stylesheets arrive and the button is byte-identical. Not tested: the `owner/repo/item` GitHub form (needs a pushed public repository), and the chamfer as a `registry:style` |
| **66** | Platform papercuts found upgrading three products (0.38.0) | The shadow-copy scan no longer reads directories that start with `_` (a design system pulled in whole as `_ds-remote/` is reference material, and flagged every brand colour in it), and the Biome templates for every web capability ignore generated and vendored files (`registry.json`, `design/`, `.fiducial/`, `.agents/`, `.claude/`), which the 0.33 design registry and 0.31 vendored skills had started to put in front of the linter | ✅ |
| **67** | The platform's UI components for Astro (0.39.0) | `LocalePicker.astro` (i18n), `EntryCards.astro` (content), `PressKit.astro` and `MediaFigure.astro` (press) and `MobileMenu.astro` (web-astro), the Astro twins of the React and Svelte components, installed when both capabilities are present in either order. No library: the picker is a native `<details>`, the menu a native modal `<dialog>`. Added the missing `country-flag-icons` dependency and a `dist/` Biome ignore to the Astro template. `verify-web-astro.sh` (CI) now adds the capabilities, puts every component on a page and proves it type-checks and builds; also driven in a real browser (picker, Escape, outside click, modal menu, focus return) | ✅ |
| **68** | A hosted Pages CMS no longer drags in the Keystatic workspace (0.40.0) | `[cms] editor = "pages"` is hosted and reads `.pages.yml`, yet derive still wrote `apps/cms/keystatic.config.ts`, `tina/config.ts` and `package.json`, and `fid add` had installed a Next.js workspace nothing ran. With Pages, derive writes only `.pages.yml` (and makes no empty `apps/cms/` tree), `derive --check` and `doctor` stop expecting the workspace, and `upgrade` neither restores nor adds it, so deleting `apps/cms/` is the whole opt-out; switching the editor back restores it. Also fixes a gap this exposed: `fid doctor` says `fid upgrade` rewrites a missing platform-owned file, but upgrade restored it only when the template had also changed upstream | ✅ |
| **69** | A static site can run one Worker path (0.41.0) | `[deploy] run_worker_first = ["/api/*"]` with `main` on the `astro` shape derives `assets.run_worker_first` (JSONC and TOML): the site stays static files and only the named paths run the Worker, so a page view wakes no code. Refused without a `main`, since a path with nothing to run is a typo. This is what lets a product with a KV-backed counter derive its `wrangler.jsonc` instead of hand-writing it | ✅ |
| **70** | The private workbench, phase 1: zones and gate (0.42.0) | New crate `fiducial-declare` and two commands. `fid workbench setup` writes agent rules into `AGENTS.md`, permission deny rules into `.claude/settings.json`, ignore rules into `.gitignore` and the assistants' ignore files, and a pre-commit hook; `status` and `sweep` show and clear sessions by id, never by content. A session is a `0700` directory outside the repository, wiped on finish, on drop (a panic too), at expiry and at the next start after a crash, and refused inside a build, CI job or package script. `fid declare keygen`, `add`, `verify`, `check` implement the gate: a private document, a protected pattern (JMBG, machine-readable zone, date of birth, street address), text from a non-approved block, embedded picture metadata or a wrong confirmation each refuse; the output is signed with Ed25519 and verified byte for byte in Rust and in `@fiducial/assets/verify`. New package `@fiducial/assets`: one model for image, video, public document and declared preview, `{{asset:id}}` in content, semantic HTML with AVIF/WebP pictures, a captioned player and a document card, a React adapter, token-based CSS. **Verified:** 86 tests (42 in the crate, 8 through the binary, 36 for the package) including a lifecycle test that scans the repository, declaration directory and temp directory for planted canaries while a session runs and after it ends; the Rust gate signing real declarations that Node verifies and refuses once tampered; axe on every kind (and axe catching a missing alt and missing captions); React and plain HTML rendering the same markup; no network crates or calls in the crate; no build, CI or script file able to start a session. **Not verified:** the keychain adapter against a real `secret-tool` or `security`; Windows (no store); OCR-based scanning, signature/seal/barcode detection and every later phase | 🟡 |
| **71** | A dev server can be framed by a workbench, in development only (0.43.0) | `fid-security` now also derives `framedBy(origins)`, generated once from the platform's header table: it swaps `frame-ancestors 'none'` for a plain list of origins and drops `X-Frame-Options`, and returns the production headers untouched for anything that is not a plain origin list (a `;`, a `,` or a newline cannot inject a directive or header). `fid studio` starts a dev server with `FIDUCIAL_FRAME_ANCESTORS` (its own loopback origins); Next, React Router and TanStack Start read it only under their dev flag, so a production build never does. Next's own `AGENTS.md` is turned off and the CMS tsconfig carries what Next would rewrite, so starting the editor no longer dirties the tree. **Verified:** the generated TypeScript run in real Node (every injection attempt rejected); a fresh scaffolded product's real `next dev` sends the allowed origins with the variable and `frame-ancestors \'none\'` plus `X-Frame-Options: DENY` without it, and the tree stays clean. **Not verified:** React Router and Start dev servers (their CI scripts exercise the build, not this path), and SvelteKit, whose headers are hand-written and not yet relaxed | 🟡 |
| **72** | The private workbench and the editing server fail closed (0.43.1) | A session wipe no longer zeroes a file hard-linked into the workspace, so an original linked in from elsewhere survives. The picture-metadata scan refuses a JPEG, PNG or WebP that is malformed or carries bytes after its end, instead of passing it. Every artifact that decodes as UTF-8, and every listed text format even with a bad byte, is scanned for protected and unapproved text. `fid declare verify` refuses a declared file that is a symlink. `fid studio` draws its token from the operating system on every platform, compares it in constant time and caps request headers. Tests for each | ✅ |
| **73** | Several apps of one kind (0.44.0) | `fid add app <kind> --name <dir>` writes another web app (Next, SvelteKit, Astro, React Router, TanStack Start) to `apps/<dir>/` beside `apps/web/`, with its package named for the app, its files recorded in the lock, and `[apps.<dir>] framework` declared; a name that is invalid, taken by another kind, or already a directory is refused before anything is written. `fid derive` writes the product's facts into every named app: generated modules always, public files into the app's own public directory, framework-specific files only into an app of the same framework, and the deploy config never; `fid derive --check` holds the copies like the originals. Per-app deploy and editor are not built yet (`docs/specs/2026-11-30-several-apps-of-one-kind.md`) | ✅ |
| **74** | Portable `fid` binaries and a timed derive (0.44.1) | Each release now attaches `fid-<version>-<target>.tar.gz` and its `.sha256` for `x86_64` and `aarch64` Linux and `x86_64` and `aarch64` macOS, each built natively by its own `binaries` job in `release.yml` after the release is created, so the release still exists only once publishing is verified and a re-run attaches only what is missing. `scripts/install-fid.sh` picks the asset from `uname`, verifies its `sha256` (`shasum` on macOS), and names the `cargo install` fallback for any other host. `fid derive` prints each pipeline's duration (`✓ 12 ms`, seconds from one second up) and the total (`complete in 0.3 s`); the capture harness replaces the numbers with `0` and keeps the unit | ✅ |
| **75** | Address space and deployable units (0.45.0) | `[hosts]`, `[[mounts]]` and `trust`/`calls`/`provisions_hosts` on `[apps.<name>]` declare which app answers which URL; with none declared one host and one root mount are derived and every executor takes its old path (`tests/golden/address-default.txt` pins 501 files). `fid derive --check` enforces one owner per address, mounts and calls naming declared hosts and apps, at most one provisioner, routes not shadowed by another unit's mount, and a cookie `Domain` that covers no isolated, wildcard or provisioned host; `fid derive --ownership` prints the table and `--resolve host/path` names the owner. Each unit gets a router module, security headers and a Cloudflare Worker config with service bindings, and a generated dispatch Worker serves mid-path `*`; `fid dev` runs every unit on `<host>.localhost` through the same dispatcher (`examples/split-site`). Wildcard hosts become a proxied wildcard DNS note and a route; `provisions_hosts` becomes a generated `provisionable` validator (refusing every declared domain, its subdomains and parents, IPs and malformed names, and required to be called by the unit or `--check` fails), a `runtimeOriginAllowed` origin check, a `*/*` route in the SaaS zone, and a required `CLOUDFLARE_API_TOKEN` secret with its exact scopes that Fiducial never creates or stores. The deploy `SKILL.md` and `ARCHITECTURE.md` carry the four questions that decide whether a section gets its own unit (`docs/specs/2026-12-07-address-space.md`) | ✅ |
| **76** | Fixed-length arrays in `protocol.toml` (0.46.0) | A field takes `count = N`: `N` values of its scalar `type`, one after another. Rust gets `[T; N]` (encoded and decoded by index, no allocation), TypeScript a `number[]` whose `encode` throws on any other length, and `<message>Values` maps every element of a scaled array. Derive refuses `count = 0`, a message longer than a frame's payload and a `[[band]]` on an array. The tests compile the generated Rust with `rustc` and run the generated TypeScript under Node on the same `count = 40` vector, and fail if either side's stride moves (`docs/specs/2026-12-07-fixed-length-arrays-in-protocol.md`) | ✅ |
| **77** | A database-backed CMS, analytics and consent (0.47.0) | New capability `payload`: Payload 3 inside `apps/web` on Workers, D1 and R2, staff-only auth whose roles call `can()` from `@fiducial/identity`, page blocks from one list (`pageBlocks`), per-page revalidation, a Cloudflare Images loader and a nightly D1 export to R2. Its CLI runs on native Node through a resolve hook, so the generated types and import map are gated pipeline outputs; the Node floor is 22.18. New capability `analytics`: one TypeScript contract, a provider registry in Rust, a cookieless first-party provider and UTM capture in `sessionStorage`; each provider's secrets, `ANALYTICS_CRON_SECRET` and the retention cron are derived into the deploy config, not restated in `[deploy]`. `[deploy] crons` is declarable, and under an address space stays with the unit that declares it. The cookie banner moved out of `legal` into a separate opt-in `consent` capability; a provider that needs consent without it fails `fid derive` and `fid doctor`. Legal pages derive their analytics wording and RS distance selling, and remain marked not legal advice. The lock now records what a capability supersedes, so a template an external capability replaces is neither reported outdated by `fid doctor` nor merged back by `fid upgrade`. Spec: `docs/specs/2026-12-07-payload-analytics-and-consent.md`. |
| **78** | npm trusted publishing and package hygiene (0.48.0) | npm publishes only through trusted publishing: `release.yml` exchanges the job's GitHub OIDC token for a per-package publish token with provenance, and has no `NPM_TOKEN`. Every package in the `@fiducial` npm org trusts only `release.yml` and requires 2FA with token publishing disallowed. `scripts/npm-trust.sh` applies that, and `docs/specs/2026-12-07-npm-trusted-publishing-only.md` records why. `@fiducial/fiducial` (the Phase 0 placeholder) and `@fiducial/wasm-bridge` are deprecated on npm; wasm-bridge stays in the workspace as the `types` pipeline's private output. An audit against the release tags found two packages whose source had moved on unreleased: `@fiducial/transport-web` still spoke wire v1 and is released for wire v2 (0.3.0), and `@fiducial/cli` gains the prebuilt-`fid` download from Phase 74's era (0.4.0). Every capability's `pnpm-workspace.yaml` exempts `@fiducial/*` from pnpm 11's `minimumReleaseAge`, which on release day rewrote that platform-owned file, and `scripts/verify-payload.sh` now builds `analytics` alongside `payload`. |
| **79** | Derived points, rule reasons and schedule time zones (0.49.0) | `kind = "derived"` points declare `unit`, `range`, `from` and `parameters`; the formula stays in code, derive checks the inputs exist on the node, refuses bindings, actuators and cycles, counts a parameter or sensor a derived point uses as read, and shows the point in tables, cards, `points.ts` and `rules.md` like a measured one. `[[rule]] reasons` become a firmware `Reason` table (`reasons.{rs,h,json}`) and a web union with `reasonKey` (`reasons.ts`), and derive fails naming the file and key when a locale lacks `reason.<rule>.<code>`. `[[schedule]] timezone` is checked against the embedded IANA database and becomes `timezones.{rs,h,json}`, the UTC offset at every change from 2024 to 2060, found to the second. Firmware tables now take `i32` and `i64` columns when a value needs them. Tests assert the Belgrade 2024 transitions to the second, derive a product end to end through the real binary, and compile the generated zone table (`docs/specs/2026-12-07-derived-points-reasons-and-zones.md`) | ✅ |
| **80** | Public read access (0.50.0) | `[access] public_read = ["status_board", "catalog:read"]` declares what anyone may read without signing in. `fiducial-identity` gains `AccessPolicy` and `authorize()` beside `can()`, which still refuses anonymous callers: an anonymous write is denied first (`anonymous_write`), an anonymous read is allowed only for a listed name (`public_read`), and an identified principal is decided by `explain()` with a listed name rescuing only a denied read. `@fiducial/identity` mirrors it, and both suites replay `docs/identity/access-vectors.json`. Derive emits `publicRead` / `accessPolicy` into `identity.generated.ts` (a Rust const when the pipeline declares an `.rs` output) and nothing for a product that declares none; `:write`, `:admin`, bad names and duplicates fail naming the entry. |
| **81** | Module library: ESP32-S3 and five sensors (0.51.0) | New entries `esp32-s3-devkitc-1` (ADC1 GPIO1–10, ADC2 GPIO11–20 `blocked_by = "wifi"`, strapping 0/3/45/46, USB 19/20, UART0 43/44, no GPIO22–37, `target = "esp32s3"`, `connection = "native-usb"`), `mq135-module`, `dht22-module`, `photoresistor-module`, `soil-probe-resistive` and `level-probe-conductive` (one switched common electrode and N level electrodes, N a `parameters` value 1–8, each with `needs-pull-down`). The library schema gains an optional `price` (an entry with no cited vendor page and date has none, and the BOM lists it as `unpriced` outside the total), `target`, `connection`, pin `blocked_by`, and `[parameters]` with pin `repeat`. An analog input on a `blocked_by` pin is refused when the node has a bus on that radio. |
| **82** | Wiring rules as data: output voltage and switched supply (0.52.0) | A module pin declares `output_v`, a board `adc_max_v` and `gpio_max_ma`, a module `draw_ma`, and a `kind = "divider"` part a `ratio` (new entry `divider-half`). An `analog-in` wire whose source can exceed the ADC is refused unless it passes through a divider, which scales it. `use = "switched-supply"` lets a GPIO power modules: their summed `draw_ma` must fit `gpio_max_ma`, the pin follows the `output` rules, and missing current data is refused, not assumed. The S3 entry, MQ-135, the capacitive and resistive soil probes, the photoresistor and the level probe carry the values. |
| **83** | Targets as data (0.53.0) | Part A of one-program-many-targets. `targets/*.toml` rows for `esp32s3`, `esp32c6`, `rp2040` and `stm32f401` (architecture, toolchain with installer, RAM, ADC and radio and pin-current and native-USB facts), a product adding or replacing a row in `firmware/targets/`. Boards name `target` and `connection`, and derive refuses an unknown target, a node `target` that disagrees with its board, a radio interface the chip lacks and `native-usb` on a chip without it. The ADC and GPIO-current checks read the target. Parts B to E (the `fiducial-board` crate, derived build units, flash and monitor, runtimes) follow. |
| **84** | Firmware programs against a Board (0.54.0) | Part B of one-program-many-targets. New `no_std` crate `fiducial-board`: the `Board` trait gives a program its nets (`input`, `output`, `analog`), buses (`serial`, `i2c`), `delay`, `storage`, `now_ms`, watchdog, reset reason, provisioned `identity` and the target's `facts()`, by name and through `embedded-hal` traits. `fiducial-sim` (feature `board`) implements it as a `World` a test scripts and reads, with a simulated clock. Capability `firmware-programs` installs a sample program under `firmware/programs/example/`. Guard rule `no-chip-in-program` refuses, in a program, a dependency on or path through any crate a target row lists under `[hal]`, `cfg(target_…)`, a `cfg(feature)` naming a target or family, and a GPIO number: on an agent's write into the directory and in `fid test firmware`, which then runs each program's tests on the host. The rule reads the rows, so a new chip forbids its own crates. |
| **85** | Build units and `fid build` (0.55.0) | Part C of one-program-many-targets. New `firmware.rs`: every node with a `firmware` role and `hardware` resolves board → target row → toolchain, and each distinct (program, runtime, target, board) is one build unit; nodes are instances, so two on one board share it. Units group by (installer, channel, build_std) into toolchain groups (Xtensa on `espup` `esp`, riscv and arm on `stable`), each a derived Cargo workspace under `firmware/.build/<group>/` with a `rust-toolchain.toml` and one runner crate per unit that depends on its program by path. `fid build [<node>\|<program>] [--list] [--matrix] [--check] [--setup]` writes and builds them with the group's toolchain; `--matrix` prints the groups as JSON for a CI matrix; `fid doctor` reports each group's missing toolchain or target with the command that installs it. New module `raspberry-pi-pico`. A runtime a target lists no `[hal.<runtime>]` for is refused. | ✅ |
| **86** | `fid flash`, `fid monitor`, `fid provision` (0.56.0) | Part D of one-program-many-targets. A target row gains `[flasher.<connection>]` (tool `espflash` · `probe-rs` · `picotool`, with `flash`, `monitor` and `provision` argument templates; placeholders `{port}` `{binary}` `{file}` `{offset}` `{address}` `{chip}`) and `[config]` (the flash region provisioning writes), validated with the row. `fid flash <node> [--port] [--binary]` and `fid monitor <node>` pick the tool from the board's `connection`; a connection the target lists no flasher for, or a log it does not carry, is refused by name. `fid provision <node> --deployment <d>` derives what the node needs from its interfaces and buses (Wi-Fi name and password for `wifi`; broker name, user, password and, with TLS, CA for each MQTT bus it joins), takes values from `--set`, `--file` or `FID_PROVISION_<KEY>`, refuses a key the node does not take, derives the device id from deployment and node, and writes the region through the tool from a private temporary file; `--out` writes it to a file instead. The region's layout is `fiducial_board::config` (magic, version, length-prefixed entries, CRC-32), `no_std`, so a node reads what the CLI wrote. `--dry-run` prints a command. `fid build --all` is accepted. | ✅ |
| **87** | `reach` on hosts, published ports for compose (0.57.0) | First piece of item 7 (address space on a self-hosted target). `[hosts]` entries are a string or a table `{ name, reach = "lan"\|"public" }` and both mean `public` when `reach` is omitted; `address::HostName` carries it. `[deploy] https_port`, `http_port`, `broker_port` choose what the derived Compose file publishes for Caddy and the broker (the broker keeps 8883 inside), refuse two equal ports and `tls = "acme"` off 443/80, and replace Caddy's redirect with one naming the published port. `scripts/verify-compose.sh` now runs beside a container holding 80 and 443 on 8080/8443/8883. Fixed: `Deploy::is_empty` ignored the self-hosted fields, so a `[deploy]` with only `host`/`tls` was dropped on write-back. **Not run here:** the verify script needs Docker (CI runs it). | ✅ |
| **88** | Compose implements the address space; `tunnel` contract (0.58.0) | Second piece of item 7. With `[hosts]`/`[[mounts]]` declared, `fid-compose` derives one Caddy site per host with mounts in the shared resolver's order (`path_regexp` matchers in a `route`; a corpus test runs Caddy's first-match order against `Space::owner`), static units from `[apps.<n>.deploy] static_dir` mounted into Caddy, service units reverse-proxied, `.`/`..`/`//` paths answered 400. New contract `tunnel` (`none`, `cloudflare`): a `public` host without a tunnel fails derive by name; `cloudflare` adds a portless `cloudflared` service labelled with the public hosts and never reaches the broker. `trust` maps to `APP_TRUST` and per-unit secret names. Fixed: shared units on unrelated hosts were refused for lack of a common cookie domain even when every host held the same units. **Not run here:** Docker runs of Caddy and `cloudflared`. | ✅ |
| **89** | Discovery on a bus; `dns` contract (0.59.0) | Third piece of item 7. `[[bus]] discovery = ["mdns","dns","last-known"]` (known, no repeats, needs a broker), `[deploy] deployment` (a DNS label, default the product) and the contract `dns` (`none`, `cloudflare`). `mdns` derives an Avahi service on the host network with its own host name and an `_mqtt._tcp` record carrying product and deployment, so the machine's hostname is never touched; `dns` derives an updater keeping the declared non-`.local` LAN hosts at the machine's LAN address and is refused by name without the adapter or a domain name; `last-known` derives nothing. The pipeline must list the files a bus owes. `fid provision` writes the way list and names, never an address, and `--deployment` defaults to `[deploy] deployment`. mDNS host names are one label, so a second deployment is `<deployment>-<slug>.local`. **Not run here:** Avahi and the Cloudflare calls; the node-side resolver is part E. | ✅ |
| **90** | `axum` app framework (0.60.0) | Fourth piece of item 7. New capability `api-axum` and `fid add app axum [--name <app>]`: a standalone Rust package (binary `app`) with `/healthz`, a test that drives the router with no socket, `Adapters::from_env` building `fiducial-adapters` (`sqlite` from `DATABASE_PATH`, `ollama` from `AI_BASE_URL`/`AI_MODEL`, the variables the compose target already derives from `[adapters]` and `[ai]`) and a Dockerfile (builds on the platform it runs on, runs as `nobody`, data volume owned by it). `--name` needs no web app beside it; `[apps.<name>] framework = "axum"` is declared. `axum` is a backend (no editor, shell or api), and it is refused by name on `deploy = "cloudflare"` in `fid doctor` and in the Worker derivation. The template was compiled and tested here against the workspace's `fiducial-adapters`. **Not run here:** the Docker build; the template's `fiducial-adapters` version is the platform version and resolves once that release is published. | ✅ |
| **91** | Runtimes as data; the `embassy` bring-up for ESP32, linked binaries (0.61.0) | Part E1 of item 1. `runtimes/<id>.toml` (families a runtime supports), a bring-up per (runtime, family), and `[hal.<runtime>]` rows carrying pinned `deps`, link `rustflags` and the `start` line. For the ESP32 family the derived runner is a binary: its `Board` is built from the unit's nets (the node's hardware `[[wire]]`s with a `use`, on the library's GPIO numbers): digital outputs and contact inputs, a delay, the clock, the reset reason, the target's facts and the provisioned identity read from the config region. Analog, serial, I²C and storage are not built and say so. `fid build` links and refuses an image larger than the target allows; `--features` forwards a program feature through the runner (`fid build`, `fid flash`); `fid flash` now has an image to flash. A node on a family its runtime does not support, or two nodes of one board that wire different nets, are refused by name. The C6 unit is linked in a test; the S3 is built by a non-gating Xtensa CI job. **Not run:** any board; the S3 locally. | ✅ |
| **92** | Analog inputs on the ESP32 board (0.62.0) | Part E2 of item 1. An analog net on the chip's first ADC (`adc1` in the target row) is a typed pin, enabled once with the chip's calibration curve and read in millivolts through one shared async ADC; the runner's `board.rs` is generated from the unit's nets. An analog net on the second ADC, which cannot be read with Wi-Fi on, is not built and asking for it is `NotDeclared`. The C6 unit links with an analog net; the S3 is built by the non-gating Xtensa CI job. |
| **93** | Flash-backed `Storage` for the ESP32 board (0.63.0) | Part E3 of item 1. `fiducial_board::flash::FlashKv` (feature `flash-storage`) is a key-value `Storage` over `sequential-storage`'s map: appended items, an erase only on wrap, the older value readable after an interrupted write, a hash collision refused. A target row's `[storage]` names two or more whole sectors past the image and clear of the config region (validated); the unit gets `STORAGE_OFFSET/SIZE`. Tested host-side against a RAM flash, linked for the C6. Serial and I²C stay `NotDeclared`: a hardware file declares no bus to name. |
| **94** | The `embassy` bring-up for the RP2 family (0.64.0) | Part E4 of item 1. A Pico node builds a linked Cortex-M0+ binary: GPIO, ADC (scaled to 3.3 V), flash-backed storage, identity from the mapped config region, the reset reason. A bring-up can now write `extras` (here `build.rs` and a `memory.x` from the row's image limit and RAM). The row gains `deps`, `rustflags`, `adc1` and `[storage]`. Linked and size-checked here; nothing run on a board. |
| **95** | The `embassy` bring-up for the STM32 family, and a `nucleo-f401re` module (0.65.0) | Part E5 of item 1. A Nucleo node builds a linked Cortex-M4F binary: GPIO, ADC1 channels degraded from pin peripherals, flash-backed storage in two sectors, identity read in place from the memory-mapped config sector, reset reason from RCC's flags. The RP2 board now reads its config region in place too. Linked here; nothing run on a board. |
| **96** | `fid add firmware <runtime\|target>` (0.66.0) | Part E6 of item 1. A runtime id (`embassy`, `esp-idf`) or a target id (`esp32s3`, `stm32f401`, …) installs the `firmware-programs` capability and prints what the runtime and its targets are; the legacy names (`rp2040`, `stm32`, `esp32c6`, `esp32c6-idf`) still install the old `firmware-*` capabilities. An unknown name lists the runtimes and targets it could have been. |
| **97** | The node's way of finding its broker: `address` and `public` ways, and `fiducial_board::net` (0.67.0) | Part F1 of item 1 (`2026-12-10-the-node-network.md`). A bus may list `address` (a declared `host:port`) and `public` (a public host; the node connects to `wss://<host>/mqtt`) beside `mdns`, `dns` and `last-known`, and `fid provision` writes both. `fiducial-board` gets `net`: the ways and what each leads to, the order a node tries them, the accept rule, the reconnect backoff, the `Mqtt` and `Network` traits, and `Board::network` (`NoNetwork` on every board for now). Host-tested; no transport yet, and the server half of `public` is part F4. |
| **98** | The `esp-idf` runtime for the ESP32 family (0.68.0) | Part F2 of item 1. A node with `runtime = "esp-idf"` builds a `std` binary on ESP-IDF: GPIO, calibrated ADC, NVS storage, identity, reset reason, watchdog and a delay on the task timer, through `esp-idf-svc`. A `[hal.<runtime>]` row now carries its own toolchain, linker, env and build dependencies; the toolchain check understands dated and pinned channels. Linked here for the C6; the S3 and a clean-machine build are in a non-gating CI job; nothing run on a board. |
| **99** | The node's network on `esp-idf-svc` (0.69.0) | Part F3 of item 1. A `runtime = "esp-idf"` node joins Wi-Fi (up to four provisioned networks), sets its clock by SNTP, resolves its broker through the bus's `discovery` ways (`address`, `mdns`, `dns`, `public`, `last-known`; `mdns` is built in only when a bus lists it) and speaks MQTT over TLS pinned to the provisioned CA, or over WebSocket TLS against the public roots for `public`; the last good endpoint is kept in NVS. `fid device` provisions `mqtt.<bus>.port`. The derived `esp-idf` workspace builds for size (the image outgrew the 1 MiB partition otherwise). Linked here for the C6; nothing run against a broker or on a board. |
| **100** | The server's half of the node network (0.70.0) | Part F4 of item 1. A bus that lists `public` gets a WebSocket listener on Mosquitto (not published on the host) and a `/mqtt` route on the public host's Caddy site; a broker no direct way reaches publishes no port. `[deploy] access_point` derives a NetworkManager hotspot install script (passphrase read from the environment, never written). `fid provision` takes up to four Wi-Fi networks. Derived text and `sh -n` only; nothing run against Caddy, Mosquitto or NetworkManager. |
| **101** | The node's network on `embassy` (0.71.0) | Part F5 of item 1. An `embassy` ESP32 node whose buses declare `discovery` joins Wi-Fi (up to four networks) through `esp-radio`, gets an address, resolves its broker through `address`, `mdns`, `dns` and `last-known`, secures the connection with `embedded-tls` against the provisioned CA, and speaks MQTT 3.1.1 through a client in `fiducial-board` (`mqtt`, `pem`, host-tested). A unit with no link carries none of it. The embassy ESP stack moved to `esp-hal` 1.3; the derived Mosquitto accepts TLS 1.3. No `public` way on this runtime. Linked here for the C6; nothing run against a broker or on a board. |
| **102** | The derived firmware workflow (0.72.0) | Part F6 of item 1. `.github/workflows/firmware.yml` is derived by the `topology` capability's `firmware-ci` pipeline from the groups `fid build --matrix` reports: one job per toolchain group, each installing `fid` at the product's pinned version, the host tools its runtimes need (ESP-IDF's CMake and Ninja and the `esp-idf` linker; `espup` for Xtensa) and running `fid build --setup <node>` for each unit. `fid derive --check` fails when a node changes target or runtime. A product with no firmware on a board derives nothing. The workflow's own run on GitHub is not seen here. |
| **103** | A topology bus reaches the controller's pins (0.73.0) | Part F7 of item 1. A serial (`rs485`, `rs232`, `uart`) or `i2c` bus of the topology that a node joins is resolved, through the module that speaks it, to the controller pins it is wired to; the unit carries it (`fid build --list`, `--matrix`), and nodes of one unit must reach the same buses. The host sim already served `board.serial("<bus id>")` and `board.i2c("<bus id>")`. No chip runtime drives either bus yet, and `fid build` says so for a unit that declares one. Host tests only. |
| **104** | Capabilities no longer collide on a migration number (0.74.0) | `monitoring` ships `migrations/0003_monitoring.sql` (it was `0001`, which `identity` also ships), so a product with both derives; a test fails when two built-in capabilities ship one number. A product that already derived the old file keeps it: its pipeline file is its own. |
| **105** | A product that is not public stays out of search (0.75.0) | `[brand] noindex = true`: `robots.txt` disallows everything and names no sitemap, the sitemap is not derived, the derived Caddy sites send `X-Robots-Tag: noindex, nofollow`, `brand.ts` exports `indexable`. Derived text only; no crawler asked. |
| **106** | Single-wire lines, the wall clock and a simulated network for programs (0.76.0) | A wire may say `use = "single-wire"`: one open-drain line (DHT22, 1-Wire), held to the pin rules of an output. `fiducial_board::Wires` (a separate trait, so a runtime without it still builds every other program) gives a program that line as an `InputPin` + `OutputPin` and a microsecond busy-wait delay; `esp-idf` builds it. `Board::utc_s()` is the time once learned (SNTP on `esp-idf`), `None` before. `fiducial-sim`'s `SimBoard` scripts a wire, sets the time and has a network that records publishes and subscribes and delivers what a test queues. `Identity` also carries the node's id (`fid provision` writes it), the name a node's topics carry. A point's `calibration` keys become columns of the firmware points table. Found building the school product's firmware, whose DHT22 and DS18B20 sensors and MQTT loop had nothing to stand on. |
| **107** | The derived firmware workflow parses (0.76.1) | Rust's `\` line continuation had eaten the indentation of the first line of the `Install fid` step, so `.github/workflows/firmware.yml` put `- name:` at column 0 and GitHub refused the whole file (a failed run with no jobs on every push). The step's first space is escaped, and a test fails on any list item at column 0. Found when the school product's firmware workflow first had a unit to build. |
| **108** | The ESP32 image may use the flash (0.77.0) | The `esp32s3` and `esp32c6` rows no longer cap the image at the chip default's 1 MiB. A target row may state `image_offset`; `fid build` then writes `partitions.csv` next to each unit (NVS, PHY, and one application partition from `image_offset` for `image_kib`, 3968 KiB, clear of the storage and config regions), the `esp-idf` runtime selects it in `sdkconfig.defaults` with a 4 MiB flash size, and `fid flash` writes the same table to a temporary file and passes it to `espflash --partition-table` (new flasher placeholder `{partitions}`). `fid provision` is unchanged: the config region did not move. Found when the school product's `esp-idf` image, 1.2 MB with Wi-Fi, TLS and MQTT, was refused against the old 1 MiB. |
| **109** | Each `esp-idf` unit builds in its own target directory (0.77.1) | Two `esp-idf` units of one toolchain group shared one Cargo target directory, and the second failed to link (`ldproxy`: "No such file or directory") against the ESP-IDF build the first had left; built alone it linked. `fid build` now gives an `esp-idf` unit `target/<unit>` (`firmware::target_dir`), and `fid flash` looks for the image there. Other runtimes still share one. Found by the school product's two nodes; the cost is one ESP-IDF build per unit. |

**What comes next is not recorded here.** This file is the record of what was
*built*; [`ROADMAP.md`](ROADMAP.md) holds what is *intended* and in what order.
Naming the next items in both places was one fact declared twice — briefly gated
by a test, now simply removed, because a gated duplicate is still a duplicate.

*(ROP migration wave 2 — eligible rules to L0 Rust — remains optional and
unscheduled, as wave 1 does.)*
