# One firmware program runs on many targets

**Date:** 2026-12-07
**Status:** accepted; shipping in parts (see "Shipping order")
**Builds on:** `2026-11-01-topology-is-a-declaration.md`, `2026-10-01-hardware-is-solved-by-engines-not-rules.md`, `2026-11-28-declaration-is-the-only-crossing.md`

---

## Context

A product with several computers often runs one program on different chips:
- the same room controller on an ESP32-S3 in one room and an ESP32-C6 in the next;
- one sensor node on an RP2040 and an STM32;
- a board revision that changes the MCU.

Rust already makes the program portable. `embedded-hal` 1.0, `embedded-hal-async`, `embedded-io-async`, `embassy-time` and `embassy-net` let code run unchanged on any chip that implements them.

What is missing is everything around the program, the part PlatformIO gives C and C++ projects:
- an environment per target;
- toolchains installed and pinned automatically;
- one command to build, upload and monitor;
- a build matrix in CI;
- board definitions that say which pin is which.

Today Fiducial has none of it as a concept:
- one capability per MCU family writes one fixed member;
- a node's `target` and `runtime` are free text;
- nothing builds, flashes or monitors;
- a program that should run on two chips has to be copied.

Each new chip added this way multiplies templates, and chip specifics leak into product code as `cfg` blocks.

## Decision

Firmware is described by five concepts. Four are declarations or platform data; only the program is code a product writes.

| Concept | Is | Lives in | PlatformIO's word |
|---|---|---|---|
| **Target** | one MCU part: architecture, toolchain, memory, HAL, flasher, and its facts | platform library `targets/<id>.toml`; a product may add or override one in `firmware/targets/` | platform + MCU |
| **Runtime** | how a program runs on a target: `embassy` (no_std, async), `esp-idf` (std) | a capability; declares which targets it supports and implements the build contract | framework |
| **Board** | a module of `kind = "mcu"`: pins and their roles, `target = "<id>"`, how it connects for flashing (native USB, UART bridge, SWD probe) | module library, as today | board |
| **Program** | a firmware role: target-independent code | product, `firmware/programs/<role>/` | `src/` |
| **Build unit** | one (program, runtime, target, board) a node needs | derived from `topology.toml`, never declared | environment |

### Target

A target row is data, the way a module is:

| Group | Keys |
|---|---|
| identity | `id` (`esp32s3`, `esp32c6`, `rp2040`, `stm32g431`, `nrf52840`), `family`, `arch` |
| toolchain | `triple`, `channel` (a pinned version), `installer` (`rustup` · `espup`), `build_std`, `components` |
| memory | `flash`, `ram`, linker scripts |
| HAL | per runtime: crate and feature |
| flash and monitor | flasher (`espflash` · `probe-rs` · `picotool`) with argument templates per board connection; log transport (`defmt` over serial or RTT) |
| facts | ADC units with resolution, input range per attenuation and `blocked_by` (an ADC2 unit is `blocked_by = "wifi"`); radios (`wifi`, `ble`, `ieee802154`); max GPIO current; FPU; native USB |
| config region | offset and size of the flash region `fid provision` writes |

Facts are what checks and programs read. Nothing in the platform's code names a chip.

### Runtime

A runtime capability supplies:
- **Target support:** the targets it supports, as a predicate over target facts (`family = "esp32"`, `arch = "riscv32"`), not as a list of chips.
- **Workspace shape:** no_std or std, and the toolchain constraints it adds (the `esp-idf` runtime needs a pinned nightly).
- **Bring-up:** for each target family, the code that starts clocks, the executor, the radio and the allocator, and builds the board API from the derived board table.
- **Build contract:** `build`, `flash`, `monitor`, `provision`.

`embassy` and `esp-idf` are the first two runtimes. `zephyr` is a candidate, refused as not yet: a real-time OS is one more runtime behind the same contract, with its own build tool (`west`) and bring-up, and programs keep the same API. Host nodes have runtimes too (`linux-compose`, and `linux-rt` through `fiducial-rt`), so the concept spans every computer in the topology. Non-Rust programs read the derived `.h` and `.json` tables.

### Program

A program is a `no_std` library crate with one entry point that the runner calls:

```rust
pub async fn run<B: fiducial_board::Board>(board: B) -> !
```

It depends only on:
- `fiducial-board`, the platform's `no_std` trait crate;
- `embedded-hal` / `embedded-hal-async` / `embedded-io-async`;
- `embassy-time`, and `embassy-net` when the node has an IP interface;
- the tables derived for its role: points, parameters, schedules, topics;
- the protocol codec.

`fiducial-board` exposes what the topology declares, by name, never by pin number:
- digital inputs and outputs, and analog channels by net;
- serial ports and buses by bus id;
- the network stack when the node has an IP interface;
- key-value storage that survives power loss;
- the clock, the watchdog and the reset reason;
- the provisioned identity from the config region;
- `facts()`, the target's facts as values (ADC range, resolution, radios).

A program never names a chip crate, never uses `cfg(target…)`, and never reads a GPIO number. The guard rule `no-chip-in-program` refuses any of these under `firmware/programs/`.

The same crate compiles for the host with `std`, against the `fiducial-board` implementation in `fiducial-sim`. Programs are tested on the host with simulated points.

### Build unit and layout

`fid derive` reads every `mcu` node:
- the board gives the target;
- the node or its role gives the runtime;
- the role gives the program.

Each distinct (program, runtime, target, board) becomes a build unit with a derived runner crate:

```
firmware/
  programs/<role>/                     product code, target-independent
  targets/<id>.toml                    product-local target rows (optional)
  .build/<toolchain-group>/            derived: one Cargo workspace per toolchain group
    rust-toolchain.toml                from the targets in the group
    Cargo.toml                         members = one runner per build unit
    <program>-<target>-<board>/        derived runner: bring-up, board API from the board table, calls <program>::run
```

- **Toolchain groups:** Cargo cannot mix toolchains in one workspace, so units are grouped by toolchain: Xtensa on `esp`, riscv and arm on stable, `esp-idf` on its nightly.
- **Instances:** nodes are instances, not builds. Two classrooms on S3 boards share one unit; their identities are provisioned, never compiled in.
- **Runners** are derived, so they are recorded in `fiducial.lock` and checked by `fid derive --check` like every other output.

### Commands

| Command | Does |
|---|---|
| `fid build [<node> \| <program> \| --all]` | builds the unit(s); `--check` also refuses a binary larger than its target's flash |
| `fid flash <node> [--port]` | builds the node's unit and writes it with the target's flasher and the board's connection |
| `fid monitor <node>` | opens the log over the target's transport |
| `fid provision <node>` | writes the node's identity into the target's config region. What goes in is derived from the node's interfaces and buses (Wi-Fi credentials for a `wifi` interface; broker address, username, password and CA for an MQTT bus with TLS; keys for a future LoRa bus), so the layout is never written by hand |
| `fid test firmware` | runs every program on the host against `fiducial-sim` |
| `fid doctor` | installs and pins every toolchain the build units need (`no-unpinned-cli-fetch` applies) |

CI gets a derived workflow with one job per toolchain group that builds every unit, so adding a node on a new chip adds it to CI with no edit.

### Checks `fid derive` adds

All of these read data; none names a chip:
- a node's board names a target its runtime does not support;
- a program's role needs an interface its target lacks (a `wifi` interface on a target with no `wifi` radio);
- an analog input on an ADC unit whose `blocked_by` names an interface the node has;
- an output or `switched-supply` wire above the target's max GPIO current;
- two nodes of one role whose boards cannot both carry the role's points (a net with no pin of the needed role on one board).

## Limits, and how this stays general

| Risk | Rule that prevents it |
|---|---|
| Chip details creep into programs | `no-chip-in-program`; anything chip-specific is a target fact, read through `facts()` |
| `fiducial-board` grows into a second HAL | it may only name what a declaration states a node has (nets, buses, interfaces, storage, identity); everything else is an `embedded-hal` trait |
| Runtime bring-ups multiply | one bring-up per target *family* per runtime, selected by facts; a new chip in a known family is a row, not code |
| Toolchain groups multiply | a group is exactly (channel, installer, build_std); targets that agree share a workspace |
| Programs assumed portable across runtimes | portability is promised across targets within one runtime; a role names its runtime, and moving runtimes is a declared change, not a silent rebuild |
| Boards differ in how they flash (native USB, UART bridge, SWD) | the board's `connection` picks the flasher arguments from the target row; nothing in a command names a board |
| Size or memory fits on one target and not another | `fid build --check` compares every unit's release binary with its target's flash and RAM |
| Host tests pass and hardware fails | host tests prove logic, not timing; `fid flash` plus `fid monitor` on a real node is the next gate, and the spec does not claim more |
| An RTOS or another language | the build units, targets, boards and tables are the same; only the runtime's build contract differs (`zephyr`) |

## Why not the alternatives

- **One capability per chip.** N chips × M runtimes templates, each drifting from the others, and a program copied per chip. Adding a chip should be one row of data.
- **One crate with a Cargo feature per chip.** The toolchains differ, so the workspaces split anyway, and the `cfg` blocks move into product code, which is exactly the coupling this spec removes.
- **Delegate to PlatformIO.** It is built around C and C++ and has no model of Rust, the topology or derived tables; its useful ideas (environments, pinned toolchains, one command to build, upload and monitor) are what this spec provides natively.
- **A Fiducial HAL.** The ecosystem already has one in `embedded-hal`. `fiducial-board` only names what the declaration says a node has; it wraps nothing that a HAL trait covers.

## Consequences

- A product adds a chip by naming a board whose target exists. A missing target is one TOML file in the product.
- `fid add firmware <runtime>` installs a runtime (`embassy`, `esp-idf`). `fid add firmware <target>` installs the runtime that supports that target, so `fid add firmware esp32c6` keeps its meaning.
- The firmware templates in the platform become runtime bring-ups per target family plus target rows. `scripts/verify-firmware.sh` builds one sample program for every target in the library.
- OTA, debugging (`fid debug` over `probe-rs`) and bootloaders are outside this spec and build on the same target rows.

## Review against the repository (2026-12-07)

Read before building, as the step required.

- **Product-specific content: none.** No part names a school, a room, a chip in
  code or a vendor. Chips appear only as data rows and examples.
- **Duplicates of what exists.** `[hosts]`/`[[mounts]]` and the topology's node
  `target`/`runtime` are unrelated to targets as data, but a node's free-text
  `target` already exists: an `mcu` node's `target` is now checked against its
  board's target (by id or by triple) rather than replaced. `fid add firmware
  <chip>` and the three firmware capabilities exist and are kept; they become
  runtime bring-ups later. ADC range and pin current were put on boards by the
  module-library work (0.51–0.52); here they move to target rows, and a board
  keeps an override. `blocked_by` stays on a board's pins, because which pin is
  on which ADC unit is the board's pinout.
- **Size.** The spec is several features. It ships in parts, each one release
  and one pull request, each leaving `main` working:

## Shipping order

| Part | Content | Release |
|---|---|---|
| A | Target rows as data (`targets/*.toml`, product override in `firmware/targets/`), boards naming target and connection, the checks that read them | 0.53.0 |
| B | `fiducial-board` trait crate, its `fiducial-sim` implementation, the program layout, `no-chip-in-program`, `fid test firmware` | 0.54.0 |
| C | Derived build units and runners by toolchain group, the CI matrix, `fid build`, `fid doctor` | 0.55.0 |
| D | `fid flash`, `fid monitor`, `fid provision` with the target's flasher and the board's connection | 0.56.0 |
| E1 | Runtimes as data; the `embassy` bring-up for the ESP32 family (digital I/O, delay, clock, reset reason, facts, identity), linked binaries, `--features`, the size check, the Xtensa CI job | 0.61.0 |
| E2 | Analog inputs on the ESP32 family: `adc1` in the target row, a generated typed channel per analog net, calibrated millivolts | 0.62.0 |
| E3 | Flash-backed `Storage` on the ESP32 family: `[storage]` in the target row, `FlashKv`, host-tested against a RAM flash | 0.63.0 |
| E4 | The `embassy` bring-up for the RP2 family: GPIO, ADC, storage, identity, reset reason; the runner writes its linker script and build script | 0.64.0 |
| E5 | The `embassy` bring-up for the STM32 family, and the `nucleo-f401re` module | 0.65.0 |
| E6 | `fid add firmware <runtime or target>` | 0.66.0 |
| F | The `esp-idf` runtime, the node's network on both runtimes, the derived CI workflow, a bus declaration | see `2026-12-10-the-node-network.md` |

## Shipped in part A

`targets.rs` and four rows: `esp32s3`, `esp32c6`, `rp2040`, `stm32f401` (the
existing STM32 template is an F401). A row carries identity, `[toolchain]`
(`triple`, `channel`, `installer` = `rustup` | `espup`, `build_std`,
`components`), `[memory]` (`ram_kib`) and `[facts]` (`adc_bits`,
`adc_input_max_v`, `radios`, `gpio_max_ma`, `native_usb`). The rest of the
spec's row (HAL per runtime, flasher and argument templates, config region)
arrives with the part that reads it, so no field exists unread.

`fid derive` refuses: a board that names no target or one that is not a row; a
node whose `target` is neither the board's target id nor its triple; an
interface that is a radio some target carries (`wifi`, `ble`, `ieee802154`) on
a node whose target has none; a board connected by `native-usb` whose target has
no native USB. ADC input limit and GPIO current come from the target row unless
the board declares its own.

## Shipped in part B

`fiducial-board` (`no_std`), the `Board` trait in `fiducial-sim`'s `SimBoard`,
capability `firmware-programs`, `no-chip-in-program` and `fid test firmware`.

Two departures from the text above, decided while building:

- **Time comes from the board.** A program waits with `board.delay()`
  (`embedded_hal_async::delay::DelayNs`) instead of depending on
  `embassy-time`. On a chip the runner's delay is the runtime's timer; on the
  host it advances a simulated clock, so a test never sleeps and `run` can be
  driven for a fixed number of polls. The program depends on one fewer crate.
- **The network stack is not in the trait yet.** `embassy-net` and std sockets
  are runtime-specific; the trait gains it with the runtimes (part E), and until
  then a node that needs a socket uses the runtime's own types.

`no-chip-in-program` has no list of chips. The crates it refuses are the ones
every target row lists under `[hal.<runtime>]`, and the features it refuses are
the target ids and families, so adding a row extends the rule.

Host tests prove a program's logic, not its timing; `fid flash` and `fid
monitor` on a real node (part D) are the next gate.

## Shipped in part C

`firmware.rs` derives units from the topology and groups them by toolchain;
`fid build` writes the group workspaces and runs Cargo in each. The sample
program compiles for `thumbv6m-none-eabi` in a test; the Xtensa and RISC-V
groups are derived and tested as data, but not compiled here (no `esp`
toolchain or `riscv32imac` target on the build machine).

Departures from the text above, decided while building:

- **`.build/` is a cache, not a lock entry.** It is regenerated from the
  declarations by every `fid build`, holds its own `.gitignore`, and is not
  recorded in `fiducial.lock`. A derived output must be listed in a pipeline's
  `outputs`; a runner set that changes with the topology cannot be, and nothing
  reviewable is lost, because the runner holds no logic.
- **The runner proves compilation, not boot.** Its `lib.rs` re-exports the
  program's `run`. Bring-up (clocks, executor, the `Board` built from the board
  table) is the runtime's, so it arrives with the runtimes (part E). Until then
  `fid build` shows a program compiles for each target, and `--check` is
  `cargo check`. The size-against-flash check needs a linked binary and moves
  to part E with it.
- **Toolchains install on request.** `fid build` stops naming the commands
  when a toolchain or target is missing and `--setup` runs them; `fid doctor`
  reports the same. The `esp` channel is installed by `espup`, which is not
  pinned yet: the row's channel is the installer's own.
- **The CI workflow is the matrix.** `fid build --matrix` prints one JSON entry
  per toolchain group; a derived workflow file that consumes it is part E's,
  with the `esp-idf` group.

## Shipped in part D

Target rows carry `[flasher.<connection>]` and `[config]`; `fid flash`,
`fid monitor` and `fid provision` expand the row's templates for the board's
connection. The config region's layout is `fiducial_board::config`, which the
CLI writes and a node reads (`no_std`, versioned, CRC-checked, erased flash is
`Blank`).

Departures and limits:

- **Tool flags are written from each tool's documentation, not run against a
  tool.** The harness test puts fake `espflash`, `picotool` and `probe-rs` on
  `PATH` and proves the right tool gets the right arguments and the right bytes.
  Whether those arguments are accepted by the installed tool is the hardware
  check (BOOTSTRAP step 5L); a wrong flag is a one-line edit to a target row,
  never to code.
- **One flasher per connection, not per target.** An RP2040 on USB is flashed by
  `picotool` and carries no log; on an SWD probe `probe-rs` does all three. A
  `monitor` template is optional for that reason.
- **Config regions are the last sector of the smallest flash the part ships
  with** (ESP32: 4 MiB; Pico: 2 MiB; F401RE: sector 7). A runtime must keep its
  image and partition table out of them; that is part E's linker and partition
  contract.
- **`fid flash` without `--binary` stops** until a runtime links an entry point
  (part E): a runner is a library today, and the command says so.
- **Secrets never touch the repository.** Values come from flags, files or
  `FID_PROVISION_<KEY>`; the region reaches the tool through a `0600` temporary
  file removed afterwards, and no command prints a value. A `--out` file holds
  credentials and is the user's to keep out of version control.

## Shipped in part E1

Runtimes are data (`runtimes/embassy.toml`, `runtimes/esp-idf.toml`: id, `std`,
the target families they support); a node whose board is on another family is
refused by name. A bring-up is a pair of templates per (runtime, family) in
`runtimes/<runtime>/<family>/`, written into the runner with the unit's own
`unit.rs` (its nets, the target's facts, the config region). Everything that
differs between chips of one family is in the target row: `[hal.<runtime>]`
gains `deps` (the runner's dependency lines, pinned), `rustflags` (link flags,
written once per triple into the group's `.cargo/config.toml`) and `start` (the
statement that starts the executor, which differs between RISC-V and Xtensa).

Departures and limits:

- **Nets come from the hardware file.** The topology declares no nets. A net is a
  `[[wire]]` with a `use` and an end on the controller; its pin is the module
  library's label, resolved to the part's own GPIO number. Two nodes of one
  program on one board must wire the same nets to share a unit.
- **Digital I/O and, from E2, analog are real.** Serial, I²C and storage return
  `NotDeclared` or fail with `Medium`; they are the next piece of E, not a hidden gap.
- **The size check uses loadable segments.** The ELF's `PT_LOAD` bytes are a
  lower bound of the flashed image; the limit is the row's `image_kib`, else the
  start of the config region.
- **Verified here:** the C6 unit derives, links and its ELF is checked
  (`tests/firmware_build.rs`); the template was also compiled outside the CLI.
  **Not verified here:** the S3 row (Xtensa cannot be installed in this
  environment): its `start` line and link flags are the documented ones, and the
  `firmware (ESP32-S3, Xtensa)` CI job builds it without gating a merge until a
  run is seen green. No board has run any of it.
- **`--features`** forwards a Cargo feature of the program through the runner
  (`fid build` and `fid flash`).
- The `esp-idf` runtime is declared and builds the program as a library; its
  bring-up needs ESP-IDF and a pinned nightly that nothing here has run.

## Shipped in part E2

An analog net on the first ADC is real on the ESP32 family. The HAL types a pin
by its number, so the runner's `board.rs` is generated from the unit's nets: an
enum with one typed `AdcPin` per analog net, enabled once with the chip's
calibration curve (`AdcCalCurve`, 11 dB) on one async `Adc` that every analog
input shares through a mutex. `adc1` in the target row lists the GPIOs of the
first ADC (C6: 0–6, S3: 1–10); the second ADC cannot be read with Wi-Fi on, so an
analog net there is not built and asking for it is `NotDeclared`. A net is
handed out once. The async driver is `!Send` because its interrupt is bound to
the core that made it; the runtime's executor runs programs on that core only,
which the `Shared` wrapper states.

- **Verified here:** the C6 unit with an analog net derives and links
  (`tests/firmware_build.rs`). **Not verified:** the readings (no board), the S3
  (Xtensa CI job), and that 11 dB suits every sensor: a program that needs a
  different attenuation needs a declaration for it, which does not exist yet.

## Shipped in part E3

`Storage` is real on the ESP32 family. `fiducial_board::flash::FlashKv` (feature
`flash-storage`, on in every embassy runner) keeps a key-value map in the sectors
a target row's `[storage]` names, over `sequential-storage` 8. That crate is
async and `Storage` is not (a program decides what to store between two awaits,
and a flash write is no place to yield), so the chip's blocking flash is wrapped
(`Blocking`) and each call completes at its first poll. A key is hashed to a fixed
name and the item carries the key itself: a collision is refused with `NoRoom`,
never read as another key. The row's `[storage]` is validated: whole 4 KiB
sectors, at least two, past the image limit, clear of the config region.

- **Verified here:** the map against a RAM flash on the host (read-back,
  replacement across many wraps, independence of keys, a value that does not fit,
  a restart), and the C6 unit links with it. **Not verified:** real flash
  behaviour: on the S3 (two cores) `esp-storage`'s own locking is relied on, and
  no board has run any of it.
- **Serial and I²C are not built, deliberately.** A hardware file's `use` names a
  single-pin net; it declares no bus, so a program has no bus name to ask for and
  the board no pins to give it. Building them first would invent that
  declaration. It is its own piece (a `bus` wire shape in the hardware file, the
  module library's I²C and UART pin roles, and the board's driver), and no step of
  the product uses either bus. (The topology's bus now reaches the controller's pins,
  as of the node-network spec's part F7; the drivers are still not built.)
- **A chip crate newer than the toolchain.** CI found that `esp-metadata-generated`
  0.7 needs rustc 1.100 while the Xtensa toolchain `espup` installs is a 1.97
  nightly, so a fresh resolution failed. The derived group workspace now uses
  resolver 3, which picks the newest release each crate has that the installed
  compiler can build. This is the answer to "pin the esp channel": no pin to
  maintain, and a family whose toolchain lags resolves to older crates, not to an
  error.

## Shipped in part E4

The RP2 family has an `embassy` bring-up (`runtimes/embassy/rp2/`), so a node on
a Pico builds a linked binary and `fid flash` gives `picotool` that image. What a
bring-up writes beyond `main.rs`, `board.rs` and `unit.rs` is now data on the
bring-up: `extras` are further files of the runner (here `build.rs`, which puts
`memory.x` where the linker looks, and `memory.x`, whose flash and RAM sizes are
the row's: the image limit less the 256-byte second-stage boot loader, and
`ram_kib`). The row gains `deps`, `rustflags` (`link.x`, `link-rp.x`, `defmt.x`),
`adc1` (GPIO26–29) and `[storage]` (two sectors below the config region, which
moves the image limit to 2036 KiB).

- **Analog:** an RP2 ADC channel is not typed by pin, so each analog net is one
  `Channel` made from the pin's peripheral. Counts are scaled to 3.3 V
  (`raw * 3300 / 4095`): the chip stores no calibration, so a board whose ADC
  reference is not 3.3 V reads wrongly by that ratio.
- **Identity** is read through the flash's memory mapping (`flash_base` of the
  row), **storage** is `FlashKv` over the HAL's blocking flash, the **reset
  reason** is the watchdog's own, else the chip-reset register's power-on bit
  (read directly: the HAL's register access is unstable API).
- **Verified here:** the Pico unit derives, links as a Cortex-M0+ binary with the
  size check passing, and `fid flash a` hands `picotool` that image. **Not
  verified:** anything running (no board), the second-stage boot loader choice
  (`embassy-rp`'s default for the Pico's flash chip), the ADC readings and the
  watchdog reset reasons.

## Shipped in part E5

The STM32 family has an `embassy` bring-up (`runtimes/embassy/stm32/`), with a
board to run it on: the `nucleo-f401re` module (UM1724's Arduino connector, a
subset of its pins, flashed by the board's own ST-LINK over SWD). A pin's gpio
number is its port (A = 0) times 16 plus the pin, so `PB0` is 16, and an analog
net is the pin's peripheral degraded to a channel of ADC1 (`adc1` in the row
lists PA0–PA7, PB0–PB1, PC0–PC5). The row's image limit is the first 128 KiB (the
sectors that are not the larger ones), the two 128 KiB sectors after it are the
storage and the last is the config region. Reset reasons are read from RCC's
reset flags and cleared once read, since the flags otherwise persist across later
resets.

- **The config region is read in place, not copied.** It is a whole 128 KiB
  sector here, more than the 96 KiB of RAM; the first link of this bring-up
  failed on exactly that. The RP2 board now borrows its region the same way.
- **Verified here:** the unit derives and links for Cortex-M4F with the image
  limit applied. **Not verified:** anything running; the ADC sample time
  (144 cycles) and the 3.3 V scaling; the timer the HAL's time driver picks; the
  pin table beyond what UM1724 states for the Arduino connector.
- With this, every family of the `embassy` runtime has a bring-up. The `esp-idf`
  runtime is the one left, and a unit on it is still a library.

## Shipped in part E6

`fid add firmware <name>` resolves its name against data, not a list in the
command. A runtime id (`embassy`, `esp-idf`) or a target id (`esp32s3`,
`stm32f401`, ...) installs the `firmware-programs` capability and prints a
summary of the runtime and the targets it covers. The four names that predate
the model (`rp2040`, `stm32`, `esp32c6`, `esp32c6-idf`) keep installing the old
`firmware-*` capabilities until those are retired. An unknown name lists the
runtimes and targets it could have been.
