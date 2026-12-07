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

## Not here yet

The network stack for a node with an IP interface comes with the runtimes. The
derived runners, `fid build` and `fid flash` come with later parts of
`docs/specs/2026-12-07-one-program-many-targets.md`.
