//! The `Board` for the ESP32 family under the Embassy runtime, built from this
//! unit's net table (`unit.rs`). Derived with the runner; do not edit.
//!
//! Digital inputs and outputs, a delay, the clock, the reset reason, the
//! target's facts and the provisioned identity are real, and so is an analog input
//! on the first ADC, read calibrated in millivolts. A serial port and an I²C bus
//! are not built yet, nor is an analog input on the second ADC: asking for one is
//! `NotDeclared`, which a program can report, never a wrong answer. Storage is the
//! target's `[storage]` sectors, kept as a key-value map that survives power loss.

use core::fmt::Write as _;

use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::mutex::Mutex;
#[allow(unused_imports)]
use esp_hal::analog::adc::{Adc, AdcCalCurve, AdcConfig, AdcPin, Attenuation};
#[allow(unused_imports)]
use esp_hal::peripherals::*;
use esp_hal::Async;
use esp_hal::gpio::{AnyPin, Input, InputConfig, Level, Output, OutputConfig, Pull};
use fiducial_board::config::{self, Config};
use fiducial_board::flash::{Blocking, FlashKv};
use fiducial_board::embedded_hal::i2c::{self, ErrorType as I2cErrorType};
use fiducial_board::{
    AnalogInput, Board, DeviceId, Facts, Identity, Kind, NotDeclared, ResetReason, Storage,
    StorageError,
};

use crate::unit::{self, Usage};

// @@NETWORK@@

fn net(name: &str, kinds: &[Usage]) -> Option<AnyPin<'static>> {
    let n = unit::NETS.iter().find(|n| n.name == name)?;
    if !kinds.contains(&n.usage) {
        return None;
    }
    // SAFETY: each net names one pin of the board's table, and the table is
    // derived with every pin used once; nothing else in this runner owns a GPIO.
    Some(unsafe { AnyPin::steal(n.gpio?) })
}

/// What a kind of net the board does not build is: it cannot be made.
pub enum Unbuilt {}

// The analog nets of this unit on the first ADC, from its net table.
// @@ADC@@

type AdcDriver = Adc<'static, ADC1<'static>, Async>;

/// The driver in async mode is `!Send` because its interrupt is bound to the core that
/// made it. The runtime's executor runs every program on that one core, and only
/// that code reaches the driver.
struct Shared(Option<AdcDriver>);

// SAFETY: see above: the driver is created and used on the executor's core only.
unsafe impl Send for Shared {}

/// The one ADC, shared by every analog input of the board.
static ADC: Mutex<CriticalSectionRawMutex, Shared> = Mutex::new(Shared(None));

/// An analog input net: one pin of the shared ADC.
pub struct Analog(Channel);

impl AnalogInput for Analog {
    async fn read_mv(&mut self) -> u16 {
        let mut guard = ADC.lock().await;
        match guard.0.as_mut() {
            Some(adc) => self.0.read(adc).await,
            None => 0,
        }
    }
}

/// An error no value of which exists.
#[derive(Debug)]
pub struct Never(core::convert::Infallible);

impl core::fmt::Display for Never {
    fn fmt(&self, _: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self.0 {}
    }
}
impl core::error::Error for Never {}

impl fiducial_board::embedded_io_async::Error for Never {
    fn kind(&self) -> fiducial_board::embedded_io_async::ErrorKind {
        match self.0 {}
    }
}
impl i2c::Error for Never {
    fn kind(&self) -> i2c::ErrorKind {
        match self.0 {}
    }
}
impl fiducial_board::embedded_io_async::ErrorType for Unbuilt {
    type Error = Never;
}
impl fiducial_board::embedded_io_async::Read for Unbuilt {
    async fn read(&mut self, _: &mut [u8]) -> Result<usize, Never> {
        match *self {}
    }
}
impl fiducial_board::embedded_io_async::Write for Unbuilt {
    async fn write(&mut self, _: &[u8]) -> Result<usize, Never> {
        match *self {}
    }
    async fn flush(&mut self) -> Result<(), Never> {
        match *self {}
    }
}
impl I2cErrorType for Unbuilt {
    type Error = Never;
}
impl fiducial_board::embedded_hal_async::i2c::I2c for Unbuilt {
    async fn transaction(
        &mut self,
        _: u8,
        _: &mut [i2c::Operation<'_>],
    ) -> Result<(), Never> {
        match *self {}
    }
}

type Flash = Blocking<esp_storage::FlashStorage<'static>>;

/// The board's storage: the target's sectors as a map, or nothing when the target
/// reserves none, which fails every write with `Medium` like any failed medium and
/// finds nothing on a read.
pub struct EspStorage(Option<FlashKv<Flash>>);

impl Storage for EspStorage {
    fn write(&mut self, key: &str, value: &[u8]) -> Result<(), StorageError> {
        match &mut self.0 {
            Some(kv) => kv.write(key, value),
            None => Err(StorageError::Medium),
        }
    }
    fn read(&mut self, key: &str, buf: &mut [u8]) -> Result<Option<usize>, StorageError> {
        match &mut self.0 {
            Some(kv) => kv.read(key, buf),
            None => Ok(None),
        }
    }
}

pub struct EspBoard {
    region: [u8; unit::CONFIG_SIZE],
    reset: ResetReason,
    channels: [Option<(&'static str, Channel)>; CHANNELS],
    /// The flash, until the program asks for its storage.
    flash: Option<esp_storage::FlashStorage<'static>>,
    /// What the network is built from, until the program asks for it.
    net: Option<NetParts>,
}

impl EspBoard {
    pub fn new(flash: FLASH<'static>, adc1: ADC1<'static>, net: Option<NetParts>) -> Self {
        let (adc, channels) = build_adc(adc1);
        if let Ok(mut slot) = ADC.try_lock() {
            slot.0 = adc;
        }
        let mut region = [0xFFu8; unit::CONFIG_SIZE];
        let mut storage = esp_storage::FlashStorage::new(flash);
        // A failed read leaves the region erased: the node is unprovisioned.
        let _ = storage.read(unit::CONFIG_OFFSET, &mut region);
        Self {
            region,
            reset: reset_reason(),
            channels,
            flash: Some(storage),
            net,
        }
    }
}

/// The chip's own name for why it restarted, sorted by what the name says: the
/// variants differ between chips, their words do not.
fn reset_reason() -> ResetReason {
    let Some(r) = esp_hal::system::reset_reason() else {
        return ResetReason::Unknown;
    };
    let mut text = Text::new();
    let _ = write!(text, "{r:?}");
    let t = text.as_str();
    if t.contains("BrownOut") {
        ResetReason::Brownout
    } else if t.contains("Wdt") {
        ResetReason::Watchdog
    } else if t.contains("PowerOn") {
        ResetReason::PowerOn
    } else if t.contains("Sw") {
        ResetReason::Software
    } else {
        ResetReason::Unknown
    }
}

struct Text {
    buf: [u8; 48],
    len: usize,
}

impl Text {
    fn new() -> Self {
        Self {
            buf: [0; 48],
            len: 0,
        }
    }

    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }
}

impl core::fmt::Write for Text {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let b = s.as_bytes();
        let n = b.len().min(self.buf.len() - self.len);
        self.buf[self.len..self.len + n].copy_from_slice(&b[..n]);
        self.len += n;
        Ok(())
    }
}

impl Board for EspBoard {
    type Input = Input<'static>;
    type Output = Output<'static>;
    type Analog = Analog;
    type Serial = Unbuilt;
    type I2c = Unbuilt;
    type Delay = embassy_time::Delay;
    type Storage = EspStorage;
    type Network = NetworkImpl;

    fn input(&mut self, name: &str) -> Result<Self::Input, NotDeclared> {
        let pin = net(name, &[Usage::Contact]).ok_or(NotDeclared(Kind::Input))?;
        // A contact pulls the net to ground.
        Ok(Input::new(pin, InputConfig::default().with_pull(Pull::Up)))
    }
    fn output(&mut self, name: &str) -> Result<Self::Output, NotDeclared> {
        let pin =
            net(name, &[Usage::Output, Usage::SwitchedSupply]).ok_or(NotDeclared(Kind::Output))?;
        Ok(Output::new(pin, Level::Low, OutputConfig::default()))
    }
    fn analog(&mut self, name: &str) -> Result<Self::Analog, NotDeclared> {
        // A net is handed out once: the pin is the program's from then on.
        let slot = self
            .channels
            .iter_mut()
            .find(|c| c.as_ref().is_some_and(|(n, _)| *n == name))
            .ok_or(NotDeclared(Kind::Analog))?;
        let (_, channel) = slot.take().ok_or(NotDeclared(Kind::Analog))?;
        Ok(Analog(channel))
    }
    fn serial(&mut self, _: &str) -> Result<Self::Serial, NotDeclared> {
        Err(NotDeclared(Kind::Serial))
    }
    fn i2c(&mut self, _: &str) -> Result<Self::I2c, NotDeclared> {
        Err(NotDeclared(Kind::I2c))
    }
    fn delay(&mut self) -> Self::Delay {
        embassy_time::Delay
    }
    fn storage(&mut self) -> Self::Storage {
        // The flash is handed over once: a second call gets a store that holds nothing.
        let kv = (unit::STORAGE_SIZE != 0)
            .then(|| self.flash.take())
            .flatten()
            .and_then(|f| {
                FlashKv::new(
                    Blocking(f),
                    unit::STORAGE_OFFSET..unit::STORAGE_OFFSET + unit::STORAGE_SIZE,
                )
            });
        EspStorage(kv)
    }

    fn network(&mut self) -> Self::Network {
        // Handed out once: a second call gets a network that says it is unavailable.
        make_network(self.net.take(), &self.region)
    }
    fn now_ms(&self) -> u64 {
        embassy_time::Instant::now().as_millis()
    }
    fn feed_watchdog(&mut self) {
        // No watchdog is started by this runtime yet, so there is nothing to feed.
    }
    fn reset_reason(&self) -> ResetReason {
        self.reset
    }
    fn identity(&self) -> Option<Identity<'_>> {
        let c = Config::parse(&self.region).ok()?;
        let device: [u8; 8] = c.get(config::KEY_DEVICE)?.try_into().ok()?;
        Some(Identity {
            device: DeviceId::new(device),
            product: c.text(config::KEY_PRODUCT)?,
            deployment: c.text(config::KEY_DEPLOYMENT)?,
            node: c.text(config::KEY_NODE)?,
        })
    }
    fn facts(&self) -> Facts {
        unit::FACTS
    }
}
