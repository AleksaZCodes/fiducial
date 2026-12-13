# fiducial:topology — Topology Skill

This product has the `topology` capability: a system of several computers,
declared once in `topology.toml`. Read
`docs/specs/2026-11-01-topology-is-a-declaration.md` in the platform for the
reasoning. It is general: it does not assume a firmware stack, and it does not
assume the product monitors and controls anything (that is the optional
`monitoring` capability).

## The declaration

| Kind | Is | Keys |
|---|---|---|
| `[[system]]` | an isolation boundary | `id`, `nodes` |
| `[[node]]` | one computer | `id`, `kind` (`mcu` · `host`), `firmware` (MCU), `apps` (host), `hardware`, `variants`, `interfaces`; `target`, `runtime`, `language` as free text |
| `[[bus]]` | a medium and its protocol | `id`, `type` (any lowercase name: `i2c`, `rs485`, `can-fd`, …), `protocol`, `tls`, `broker`, `connect = ["<node>.<interface>"]` |
| `[[parameter]]` | a setting a person edits at runtime | `id`, `scope` (a `firmware` value), `unit`, `range`, `default`, `doc` |
| `[[topic]]` | a message channel between nodes and a server | `id`, `direction` (`up` · `down` · `will`), `retained`, `doc`. None declared: `state`, `command`, `ack`, `parameters`, `schedule`, `online` |
| `[[unit]]` | a unit the platform does not know | `symbol` |

Nodes that share a `firmware` value run one firmware. Per-instance identity
(device ID, credentials, Wi-Fi) is provisioned at first flash, never compiled
in, so a second node of the same firmware is one more `[[node]]` and no code.

## Any firmware

Fiducial does not need to support a firmware stack for the stack to stay
consistent. Tables are generated in the language the output's extension
names, so Embassy, ESP-IDF, Zephyr, Arduino, a vendor SDK or MicroPython all
read the same declaration:

| Extension | For | Shape |
|---|---|---|
| `.rs` | Rust | an enum per table with `id()`, `from_id()` and one `const fn` per field |
| `.h` | C, C++ | an enum and one `#define` per field: `PARAMETER_THRESHOLD_DEFAULT` |
| `.json` | anything else | `{ "entries": [...], "constants": {...} }` |

The shadow-copy scan in `--check` reads Rust, C, C++ and Python, so a pin, an
address or a default typed into hand-written firmware is caught whatever the
language.

## What `fid derive` writes

List each in `pipelines/topology.toml` under `outputs`; the path is the
firmware's own layout.

| Output | From |
|---|---|
| `firmware/<role>/…/params.{rs,h,json}` | the role's parameters: ids, units, defaults, bounds |
| `…/topics.{rs,h,json}` | the topics, their direction and retention, every node's system, target, runtime and language |
| `firmware/<role>/…/board.{rs,h,json}` | the controller pin each wired net lands on (nodes with module-built hardware) |
| `<hardware dir>/generated/wiring.csv`, `wiring.svg`, `bom.csv` | each hardware variant |
| `hardware/<node>/variants.md` | a node with several variants: cost, spare pins, buses |

A firmware role added to `topology.toml` fails derive until its outputs are
listed.

`pipelines/firmware-ci.toml` derives `.github/workflows/firmware.yml` when a node
runs a firmware program on a board: one job per toolchain group, each installing
what its runtimes need and running `fid build --setup <node>`. Do not edit it.

## Hardware built from modules

A node's `hardware` (and each of its `variants`) is a declaration with
`[board] kind = "modules"`:

```toml
[board]
kind = "modules"
mcu  = "mcu"                     # the module that is the controller

[[module]]
id   = "mcu"
part = "esp32-c6-devkitc-1"      # from the module library

[[wire]]
net    = "RELAY_PUMP"
ends   = ["mcu.GPIO18", "relays.IN1"]
use    = "output"                # analog-in | output | contact | switched-supply | single-wire
colour = "green"
```

`use` picks the pin rules a wire is checked against. Derive refuses:

- an `analog-in` wire on a pin with no ADC;
- an `output` (or a `single-wire` line) on a strapping or USB pin;
- a `contact` to GND on a pin the boot ROM drives;
- a pin that carries two nets;
- a physical bus (anything but `ip` and `usb`) that connects a node but has no
  module speaking its protocol wired to the controller by a signal wire;
- two modules at one I²C address on one net;
- a module whose supply is not the rail it is wired to;
- a variant's module cost above `[cost] ceiling_rsd`.

The module library is data: the platform's entries (`modules/*.toml`) and the
product's own in `hardware/modules/<id>.toml`, same shape, pin roles included.
An entry there with a platform id replaces it. A controller the platform has
never heard of is a file, not a release.

An entry's optional fields:

- `price = { rsd, vendor, url, checked }` — only with a vendor page and the
  date it was read. An entry without one is *unpriced*: the bill of materials
  prints `unpriced`, leaves it out of the total and names it under the total.
- `target` and `connection` on a `kind = "mcu"` board — the MCU part
  (`esp32s3`) and how it is flashed (`native-usb`, `uart-bridge`, `swd`).
- a pin's `blocked_by = "wifi"` — the pin (an ADC2 pin on the ESP32-S3) stops
  working while that radio is on. An `analog-in` wire on it is refused when the
  node has a bus ending at `<node>.wifi`.
- an analog output pin's `output_v = { min, max }` (at the module's declared
  supply), and on a board `adc_max_v`: an `analog-in` wire whose source can
  exceed it is refused unless a `kind = "divider"` module sits between them
  (`IN` → source, `OUT` → the pin; its `ratio` scales the source). A board or
  sensor that declares neither is unchecked.
- `use = "switched-supply"` on a wire from a GPIO to modules' power pins: the
  modules' `draw_ma` (summed) must fit the board's `gpio_max_ma`, and the pin
  is held to the same rules as an `output`. A board with no `gpio_max_ma`, or a
  module with no `draw_ma`, is refused rather than assumed.
- `[parameters]` and a pin `repeat` — a pin named `LEVEL{n}` with
  `repeat = "electrodes"` becomes `LEVEL1…LEVELN`, with N from the instance's
  `parameters = { electrodes = 5 }` or the default, and a value outside
  `min`/`max` is refused.

## Targets

A board's `target` names a row in `targets/*.toml` (platform) or
`firmware/targets/*.toml` (the product, which adds rows and replaces a platform
row of the same id). A row holds the chip's architecture, toolchain
(`triple`, `channel`, `installer`), RAM and facts: ADC bits and input maximum,
radios, GPIO current, native USB. Derive refuses a board with no or an unknown
target, a node `target` that is neither the board's target id nor its triple, a
`wifi`/`ble`/`ieee802154` interface on a chip without that radio, and a
`native-usb` board on a target without it. The ADC and pin-current checks read
the target's facts unless the board declares its own.

## What it does not do

It picks no parts and adds nothing to make a check pass. It does not model the
electrical cabinet (ladder logic, mains wiring).
