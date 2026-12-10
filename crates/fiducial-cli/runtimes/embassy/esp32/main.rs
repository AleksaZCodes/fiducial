//! Derived by fid build — do not edit. Unit @@UNIT@@: program `@@PROGRAM@@` on
//! `@@BOARD@@`, runtime `embassy`.
#![no_std]
#![no_main]

use embassy_executor::Spawner;
use esp_hal::timer::timg::TimerGroup;
use {esp_backtrace as _, esp_println as _};

// The ESP-IDF second-stage bootloader reads this descriptor.
esp_bootloader_esp_idf::esp_app_desc!();

mod board;
// @@NETMOD@@
mod unit;

#[esp_rtos::main]
async fn main(spawner: Spawner) {
    let p = esp_hal::init(esp_hal::Config::default());
    // @@HEAP@@
    let timg0 = TimerGroup::new(p.TIMG0);
    @@START@@
    let board = board::EspBoard::new(p.FLASH, p.ADC1, @@NETPARTS@@);
    let _ = @@PACKAGE@@::run(board).await;
    // A program that returns has nothing left to do; do not restart it in a loop.
    loop {
        embassy_time::Timer::after(embassy_time::Duration::from_secs(60)).await;
    }
}
