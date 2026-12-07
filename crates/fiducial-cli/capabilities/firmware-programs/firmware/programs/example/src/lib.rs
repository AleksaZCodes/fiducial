//! The example program: drive `valve` from the `level` probe, unless `stop` is
//! pressed.
//!
//! Nothing here names a chip. The net names are the ones in the topology; which
//! pin each is on comes from the board's table, in the derived runner.
//! `no-chip-in-program` refuses a chip crate, `cfg(target_…)` or a GPIO number
//! in this directory.

#![no_std]

use fiducial_board::embedded_hal::digital::{InputPin, OutputPin};
use fiducial_board::embedded_hal_async::delay::DelayNs;
use fiducial_board::{AnalogInput, Board, NotDeclared};

/// The probe reads below this many millivolts when the tank is low.
pub const LOW_MV: u16 = 1500;

/// The program. A runner calls it; on a chip it never returns.
pub async fn run<B: Board>(mut board: B) -> Result<(), NotDeclared> {
    let mut stop = board.input("stop")?;
    let mut valve = board.output("valve")?;
    let mut level = board.analog("level")?;
    let mut delay = board.delay();
    loop {
        let low = level.read_mv().await < LOW_MV;
        // A stop contact that cannot be read counts as pressed.
        let stopped = stop.is_high().unwrap_or(true);
        if low && !stopped {
            valve.set_high().ok();
        } else {
            valve.set_low().ok();
        }
        board.feed_watchdog();
        delay.delay_ms(100).await;
    }
}

#[cfg(test)]
extern crate std;

#[cfg(test)]
mod tests {
    use super::*;
    use fiducial_board::Kind;
    use fiducial_sim::board::{poll_n, SimBoard, World};

    fn world() -> World {
        let w = World::new();
        w.set_input("stop", false);
        w.declare("valve", Kind::Output);
        w.set_analog_mv("level", 800);
        w
    }

    fn board(w: &World) -> SimBoard {
        SimBoard::new(w, SimBoard::default_facts())
    }

    #[test]
    fn a_low_tank_opens_the_valve() {
        let w = world();
        assert!(poll_n(run(board(&w)), 4).is_none(), "run does not return");
        assert_eq!(w.output("valve"), Some(true));
        assert!(w.watchdog_feeds() > 0);
    }

    #[test]
    fn a_full_tank_or_the_stop_keeps_it_shut() {
        let w = world();
        w.set_analog_mv("level", 2800);
        let _ = poll_n(run(board(&w)), 4);
        assert_eq!(w.output("valve"), Some(false));

        let w = world();
        w.set_input("stop", true);
        let _ = poll_n(run(board(&w)), 4);
        assert_eq!(w.output("valve"), Some(false), "the stop wins over a low tank");
    }

    #[test]
    fn a_node_that_does_not_declare_the_net_is_reported() {
        let w = World::new();
        let r = poll_n(run(board(&w)), 2);
        assert_eq!(r, Some(Err(NotDeclared(Kind::Input))));
    }
}
