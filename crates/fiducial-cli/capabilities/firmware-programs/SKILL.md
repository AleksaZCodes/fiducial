# Skill: firmware-programs

**Capability:** `firmware-programs` · **Platform:** Fiducial {{version}}

---

## What this capability adds

`firmware/programs/example/`: one **program**, the target-independent code a
node runs. A program is a `no_std` library with one entry point,

```rust
pub async fn run<B: fiducial_board::Board>(mut board: B) -> Result<(), NotDeclared>
```

It asks the `Board` for what the topology says the node has, by name: an
`input`, `output` or `analog` net, a `serial` or `i2c` bus, a `delay`,
`storage`, the provisioned `identity`, and `facts()` (ADC range, radios, pin
current). Every operation on those is an `embedded-hal` trait, so a driver
written for those traits works unchanged.

## `no-chip-in-program`

Under `firmware/programs/` the guard refuses:

- a dependency on, or a path through, a crate any target row lists under `[hal]`;
- `cfg(target_…)`, and `cfg(feature = "…")` naming a target or a family;
- a GPIO number (`GPIO4`).

The rule reads the target rows, so adding a chip refuses its crates too. It
runs when an agent writes into the directory and again in `fid test firmware`.

## Single-wire lines, the time and the simulated network

A wire with `use = "single-wire"` is one bidirectional open-drain line with the
pull-up in the hardware: a DHT22, a 1-Wire bus. A program that has such a net
takes `B: Board + Wires` and asks `board.wire("net")`, which is a pin that is
both `InputPin` and `OutputPin` (`set_low` pulls down, `set_high` releases,
`is_high` reads), and `board.busy_delay()`, a blocking microsecond delay. Use the
busy delay for protocol timing and `board.delay()` for everything else. A runtime
may be interrupted in the middle of an exchange, so check the checksum or CRC the
protocol carries and read again. Only the `esp-idf` runtime builds them yet; a
program that needs `Wires` does not compile on another.

`board.utc_s()` is the time in seconds since 1970, `None` until the node has
learned it from the network (SNTP, on `esp-idf`).

`fiducial-sim`'s `SimBoard` has all of these for the host: `World::script_wire`,
`set_utc_s`, and a network that `set_network_up` brings up, that records every
publish and subscribe, and that hands the program what `deliver` queues.

## Test on the host

```sh
fid test firmware              # every program
fid test firmware example      # one
```

It scans the programs, then runs each program's own tests on the host against
`fiducial-sim`'s `SimBoard`: a `World` the test sets (inputs, analog
millivolts, serial bytes, I²C answers) and reads (outputs, writes, storage),
with a simulated clock, so no test waits. This proves a program's logic, not its
timing on a chip: `fid flash` and `fid monitor` on a real node are the next gate.

## Layout

Each program is its own package with an empty `[workspace]`, so it tests on the
host and the derived runners depend on it by path. A program per role; two
nodes of one role share one program.

## Build for the chips

```sh
fid build --list         # the units and their toolchain groups
fid build node_a         # the unit a node runs (or a program name; none = all)
fid build --check        # type-check only
fid build node_a --features sim   # a Cargo feature of the program, through the runner
fid build --setup        # install the toolchains and targets the units need
fid build --matrix       # the groups as JSON, for a CI matrix
```

A unit is derived, never declared: each distinct (program, runtime, target,
board) over the nodes that name a `firmware` role and a `hardware` file. Nodes
are instances, so two on one board share a unit. Units are grouped by
toolchain, since Cargo cannot mix them: each group is a workspace under
`firmware/.build/<group>/` (a cache, gitignored, regenerated every time) with a
`rust-toolchain.toml` and a runner crate per unit. `fid doctor` names a missing
toolchain and the command that installs it.

## Flash, read the log, provision

```sh
fid flash node_a --port /dev/ttyACM0       # build, then write with the board's tool
fid monitor node_a --port /dev/ttyACM0     # the log, where the connection carries one
fid provision node_a --deployment d1 \
    --set wifi.ssid=… --set wifi.password=… # the node's identity, into its config region
```

A node knows up to four Wi-Fi networks, tried in order: `wifi.ssid` and
`wifi.password`, then `--set wifi.2.ssid=… --set wifi.2.password=…` (and `3`, `4`),
each given as a pair, for example the field network first and the machine's own
access point second.

The board's `connection` (`native-usb`, `uart-bridge`, `swd`) and its target's
`[flasher.<connection>]` row pick the tool and its arguments; nothing in the
command names a board. `--dry-run` prints the command. `fid provision` derives
what a node needs from its interfaces and buses and names anything missing with
the flag and the `FID_PROVISION_<KEY>` variable that supplies it. Credentials
are never read from the repository, never printed, and the region reaches the
tool through a private temporary file. The node reads the region with
`fiducial_board::config::Config::parse`.

## Runtimes and the board a program gets

A unit's runtime (`runtime = "embassy"` on the node; that is the default) says how
the program runs on the target. It is data (`runtimes/<id>.toml`): the target
families it supports. A node whose board is on a family its runtime does not
support is refused by name.

For a family with a bring-up, the runner is a **binary**. Its dependencies, link
flags and start-up line come from the target's row (`[hal.<runtime>]`), pinned
there because the crates for one chip move together, and its `Board` is built
from the unit's nets: every `[[wire]]` of the node's hardware file with a `use`
and an end on the controller is a net the program can ask for by name, on the pin
the module library gives it.

| `use` | The program asks for | Built as |
|---|---|---|
| `output`, `switched-supply` | `board.output(net)` | a push-pull output, low at start |
| `contact` | `board.input(net)` | an input pulled up, a closed contact reads low |
| `analog-in` | `board.analog(net)` | millivolts on the first ADC, calibrated; a pin on the second ADC: `NotDeclared(Analog)` |

`board.storage()` is a key-value map in the target's `[storage]` sectors that
survives power loss (a value up to 223 bytes under a name of up to 32; a larger
one is `NoRoom`). A target with no `[storage]` holds nothing and says so
(`Medium`). Serial and I²C are not built: a hardware file declares no bus, so
there is no name to ask for; a program that needs one fails visibly with
`NotDeclared`, never with a wrong value. The
delay, the clock, the reset reason, the target's facts and the identity
`fid provision` wrote are real. Two nodes share a unit only if they wire the same
nets; otherwise derive says which two disagree.

`fid build` also refuses an image larger than the target allows (the row's
`image_kib`, else up to where the config region begins). Today the ESP32, RP2 and
STM32 families have a bring-up under `embassy`, and the ESP32 family has one under
`esp-idf` (`runtime = "esp-idf"` on a node): a `std` binary on FreeRTOS with the
same `Board` (digital I/O, calibrated ADC, storage in NVS, identity, reset reason,
a delay on the task timer). It builds ESP-IDF itself, so `fid build` needs a
download of about a gigabyte on the first build, `ldproxy` on the path, and the
pinned toolchain the row names (`fid build --setup` installs it); set `IDF_PATH`
to use a release you already unpacked. The ESP32-S3 row needs `espup` and is built
only where it is installed.

An `esp-idf` node also has the network: Wi-Fi (up to four provisioned networks),
SNTP, and MQTT over TLS to the broker, found through the bus's `discovery` ways
(`address`, `mdns`, `dns`, `public`, `last-known`; `public` is MQTT over
WebSocket). The program never sees it: the platform connects, publishes and
subscribes. Building a unit that lists `mdns` fetches the `espressif/mdns`
component from Espressif's registry.

The `embassy` runtime has the same network for the ESP32 family when a unit's
buses declare `discovery`: Wi-Fi from `esp-radio`, an `embassy-net` stack, TLS 1.3
checked against the provisioned CA, and MQTT 3.1.1 from `fiducial_board::mqtt`. It
has no `public` way (a node reached from the internet runs on `esp-idf`), keeps
`last-known` only until the next reset, and does not check certificate dates (no
clock). The broker's certificate must be ECDSA P-256 and carry the name the node
reaches it by (its mDNS name, a DNS name, or the host of `address`).

`--features` names Cargo features of the program, and each program that declares
one receives it: a test build that swaps a sensor for a simulated one is a
feature, not a second program.

## Not here yet

The node's network (`Board::network` is `NoNetwork` on every runtime until parts
F3 and F5 of `docs/specs/2026-12-10-the-node-network.md`), a bus declaration for
serial and I²C, and an analog net on a chip's second ADC (not readable with Wi-Fi
on). `fid flash` on a
unit with no bring-up needs `--binary`.
