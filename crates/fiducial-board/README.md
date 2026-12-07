# fiducial-board

**What a node has, by name, so a firmware program never names a chip — `no_std`.**

[![crates.io](https://img.shields.io/crates/v/fiducial-board.svg)](https://crates.io/crates/fiducial-board)

A firmware *program* is target-independent code with one entry point:

```rust
use fiducial_board::{Board, NotDeclared};
use fiducial_board::embedded_hal::digital::OutputPin;

pub async fn run<B: Board>(mut board: B) -> Result<(), NotDeclared> {
    let mut valve = board.output("valve_open")?;
    valve.set_high().ok();
    Ok(())
}
```

The `Board` is built by a derived runner from the topology and the board's pin
table, so the program asks for the net `valve_open` or the bus `modbus` and the
runner decides which GPIO or UART that is on this chip. The same program
compiles for an ESP32-S3, an ESP32-C6 and an RP2040, and on the host against the
simulated board in `fiducial-sim` (feature `board`).

It is not a second HAL: every operation is an `embedded-hal`,
`embedded-hal-async` or `embedded-io-async` trait, so a driver written for those
works unchanged. The crate names only what a declaration says a node has: nets,
buses, a delay, storage, the provisioned identity, a watchdog, the reset reason
and the target's facts (ADC range, radios, pin current).

See `docs/specs/2026-12-07-one-program-many-targets.md` in the repository.
