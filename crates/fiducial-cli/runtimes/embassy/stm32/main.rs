//! Derived by fid build — do not edit. Unit @@UNIT@@: program `@@PROGRAM@@` on
//! `@@BOARD@@`, runtime `embassy`.
#![no_std]
#![no_main]

use embassy_executor::Spawner;
use {defmt_rtt as _, panic_probe as _};

mod board;
mod unit;

#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    let p = embassy_stm32::init(Default::default());
    @@START@@
    let board = board::StmBoard::new(p.FLASH, p.ADC1);
    let _ = @@PACKAGE@@::run(board).await;
    // A program that returns has nothing left to do; do not restart it in a loop.
    loop {
        embassy_time::Timer::after(embassy_time::Duration::from_secs(60)).await;
    }
}
