//! **`fiducial-board`** — what a node has, by name, never by pin number.
//!
//! A firmware *program* is target-independent code: it takes a [`Board`] and
//! runs. The board is built by a derived runner from the topology and the
//! board's pin table, so the program asks for the net `valve_open` or the bus
//! `modbus` and the runner decides which GPIO or UART that is on this chip.
//! The same program compiles for an ESP32-S3, an ESP32-C6 and an RP2040, and
//! on the host against `fiducial-sim`.
//!
//! # What this crate is not
//!
//! It is not a second HAL. It names only what a declaration states a node has
//! (nets, buses, storage, identity, a clock and a watchdog); every operation on
//! those is an `embedded-hal`, `embedded-hal-async` or `embedded-io-async`
//! trait, so a driver written against those traits works unchanged.
//!
//! # The network
//!
//! [`Board::network`] is how a program reaches its broker: it asks for an MQTT
//! [`net::Mqtt`] session and never names a radio, a socket or an address. The
//! order the broker is looked for in, the rule for accepting it and the
//! reconnect delays are in [`net`], once, for every runtime; a runtime supplies
//! only the transport. A board with no radio has [`net::NoNetwork`].
//!
//! # A program
//!
//! ```
//! use fiducial_board::{Board, NotDeclared};
//! use embedded_hal::digital::OutputPin;
//!
//! pub async fn run<B: Board>(mut board: B) -> Result<(), NotDeclared> {
//!     let mut valve = board.output("valve_open")?;
//!     valve.set_high().ok();
//!     Ok(())
//! }
//! ```

#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod config;
#[cfg(feature = "flash-storage")]
pub mod flash;
pub mod mqtt;
pub mod net;
pub mod pem;

pub use embedded_hal;
pub use embedded_hal_async;
pub use embedded_io_async;
pub use fiducial_core::DeviceId;

use embedded_hal::digital::{InputPin, OutputPin};
use embedded_hal_async::delay::DelayNs;
use embedded_hal_async::i2c::I2c;

/// What kind of thing a name was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A digital input net.
    Input,
    /// A digital output net.
    Output,
    /// An analog input net.
    Analog,
    /// A serial bus.
    Serial,
    /// An I²C bus.
    I2c,
    /// A single bidirectional line.
    Wire,
}

/// The node's declaration has no such net or bus.
///
/// A program asking for a name its node does not declare is a mistake in the
/// declaration or the program, and is reported rather than guessed at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotDeclared(pub Kind);

/// An analog input net.
#[allow(async_fn_in_trait)]
pub trait AnalogInput {
    /// The voltage at the pin in millivolts, after the board's own
    /// calibration. [`Facts::adc_input_max_mv`] is the most it can report.
    async fn read_mv(&mut self) -> u16;
}

/// Key-value storage that survives power loss.
pub trait Storage {
    /// Write `value` under `key`, replacing any earlier value.
    fn write(&mut self, key: &str, value: &[u8]) -> Result<(), StorageError>;
    /// Read the value under `key` into `buf`; `None` when there is none.
    fn read(&mut self, key: &str, buf: &mut [u8]) -> Result<Option<usize>, StorageError>;
}

/// A storage failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageError {
    /// The value does not fit the buffer, or the store is full.
    NoRoom,
    /// The medium failed.
    Medium,
}

/// Why the chip last restarted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResetReason {
    /// Power was applied.
    PowerOn,
    /// The program asked for it.
    Software,
    /// The watchdog was not fed.
    Watchdog,
    /// The supply dipped.
    Brownout,
    /// The chip does not say.
    Unknown,
}

/// The identity `fid provision` wrote into the node's config region.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Identity<'a> {
    /// The device's id, the same one the protocol and OTA use.
    pub device: DeviceId,
    /// The product's slug.
    pub product: &'a str,
    /// The deployment this node belongs to.
    pub deployment: &'a str,
    /// The node's id in the topology (`krov`, `ucionica1`): the name in its topics.
    pub node: &'a str,
}

/// Radios the chip carries.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Radios {
    /// Wi-Fi.
    pub wifi: bool,
    /// Bluetooth LE.
    pub ble: bool,
    /// IEEE 802.15.4 (Thread, Zigbee).
    pub ieee802154: bool,
}

/// The target's facts as values, from its row in the target library.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Facts {
    /// ADC resolution in bits.
    pub adc_bits: u8,
    /// The highest voltage an analog pin takes, in millivolts.
    pub adc_input_max_mv: u16,
    /// Radios.
    pub radios: Radios,
    /// The most one GPIO may source, in milliamps, when the target states it.
    pub gpio_max_ma: Option<u16>,
    /// Whether the chip has native USB.
    pub native_usb: bool,
    /// RAM in KiB.
    pub ram_kib: u32,
}

/// What a node has.
///
/// Every method takes the name from the topology (a net or a bus id).
#[allow(async_fn_in_trait)]
pub trait Board {
    /// A digital input.
    type Input: InputPin;
    /// A digital output.
    type Output: OutputPin;
    /// An analog input.
    type Analog: AnalogInput;
    /// A serial port.
    type Serial: embedded_io_async::Read + embedded_io_async::Write;
    /// An I²C bus.
    type I2c: I2c;
    /// A delay, which is how a program waits: on a chip it is the runtime's
    /// timer, on the host it is the simulated clock.
    type Delay: DelayNs;
    /// Persistent storage.
    type Storage: Storage;
    /// The link to the broker; [`net::NoNetwork`] on a board with none.
    type Network: net::Network;

    /// The digital input net `net`.
    fn input(&mut self, net: &str) -> Result<Self::Input, NotDeclared>;
    /// The digital output net `net`.
    fn output(&mut self, net: &str) -> Result<Self::Output, NotDeclared>;
    /// The analog input net `net`.
    fn analog(&mut self, net: &str) -> Result<Self::Analog, NotDeclared>;
    /// The serial bus `bus`.
    fn serial(&mut self, bus: &str) -> Result<Self::Serial, NotDeclared>;
    /// The I²C bus `bus`.
    fn i2c(&mut self, bus: &str) -> Result<Self::I2c, NotDeclared>;
    /// A delay.
    fn delay(&mut self) -> Self::Delay;
    /// The node's storage.
    fn storage(&mut self) -> Self::Storage;
    /// The node's link to its broker.
    fn network(&mut self) -> Self::Network;
    /// Milliseconds since power-up.
    fn now_ms(&self) -> u64;
    /// Tell the watchdog the program is alive.
    fn feed_watchdog(&mut self);
    /// Why the chip last restarted.
    fn reset_reason(&self) -> ResetReason;
    /// The provisioned identity, `None` before `fid provision` has run.
    fn identity(&self) -> Option<Identity<'_>>;
    /// The target's facts.
    fn facts(&self) -> Facts;
    /// Seconds since 1970-01-01 UTC, `None` until the node has learned the time
    /// from the network. A board with no clock source keeps this answer. The
    /// time is kept running offline once learned, so it is `Some` again after a
    /// reboot only when the runtime has a battery-backed clock.
    fn utc_s(&self) -> Option<u32> {
        None
    }
}

/// A board that also has single-wire lines: one pin that is driven low and
/// released (open-drain, with the pull-up in the hardware) and read back, timed
/// in microseconds.
///
/// DHT-class sensors and the 1-Wire bus are this: the protocol is nothing but
/// how long the line is held low and how long it stays low or high. That timing
/// is finer than any task timer, so a program uses [`Wires::busy_delay`] for it,
/// never [`Board::delay`], and keeps each exchange short. A runtime may be
/// interrupted in the middle of one; a program checks the checksum or CRC the
/// protocol carries and tries again.
///
/// This is a trait of its own so a runtime that cannot offer it still builds
/// every program that does not ask for it.
pub trait Wires: Board {
    /// A single-wire line: `set_low` pulls it down, `set_high` releases it, and
    /// `is_high` reads the level, so the two traits together are the line.
    type Wire: InputPin + OutputPin;
    /// A delay that waits by counting microseconds instead of yielding.
    type Busy: embedded_hal::delay::DelayNs;

    /// The single-wire line `net`, released.
    fn wire(&mut self, net: &str) -> Result<Self::Wire, NotDeclared>;
    /// A busy-wait delay.
    fn busy_delay(&mut self) -> Self::Busy;
}
