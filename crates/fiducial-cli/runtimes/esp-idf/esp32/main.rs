//! Derived by fid build — do not edit. Unit @@UNIT@@: program `@@PROGRAM@@` on
//! `@@BOARD@@`, runtime `esp-idf`.
use esp_idf_svc::hal::task::block_on;

mod board;
mod network;
mod unit;

fn main() {
    // Required by the ESP-IDF runtime: links the patches it needs into the binary.
    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();
    let board = board::IdfBoard::new();
    let _ = block_on(@@PACKAGE@@::run(board));
    // A program that returns has nothing left to do; do not restart it in a loop.
    loop {
        std::thread::sleep(std::time::Duration::from_secs(60));
    }
}
