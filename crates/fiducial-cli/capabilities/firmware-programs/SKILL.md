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

The board's `connection` (`native-usb`, `uart-bridge`, `swd`) and its target's
`[flasher.<connection>]` row pick the tool and its arguments; nothing in the
command names a board. `--dry-run` prints the command. `fid provision` derives
what a node needs from its interfaces and buses and names anything missing with
the flag and the `FID_PROVISION_<KEY>` variable that supplies it. Credentials
are never read from the repository, never printed, and the region reaches the
tool through a private temporary file. The node reads the region with
`fiducial_board::config::Config::parse`.

## Not here yet

The network stack for a node with an IP interface comes with the runtimes, and
so does the runner's bring-up: for now a runner proves the program compiles for
the target, and `fid flash` needs `--binary` until a runtime links one
(`docs/specs/2026-12-07-one-program-many-targets.md`, part E).
