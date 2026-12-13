//! The `Board` for the RP2 family under the Embassy runtime, built from this
//! unit's net table (`unit.rs`). Derived with the runner; do not edit.
//!
//! Digital inputs and outputs, a delay, the clock, the reset reason, the target's
//! facts, the provisioned identity, analog inputs on the chip's ADC pins (raw
//! counts scaled to a 3.3 V reference: no calibration is stored on this chip) and
//! storage in the target's `[storage]` sectors are real. A serial port and an I²C
//! bus are not built: asking for one is `NotDeclared`, which a program can report,
//! never a wrong answer.

use core::fmt::Debug;

use embassy_rp::adc::{Adc, Channel as AdcPin, Config as AdcConfig, InterruptHandler};
use embassy_rp::bind_interrupts;
use embassy_rp::flash::{Blocking as FlashBlocking, Flash};
use embassy_rp::gpio::{AnyPin, Input, Level, Output, Pull};
use embassy_rp::peripherals::{ADC, FLASH, WATCHDOG};
use embassy_rp::watchdog::{ResetReason as WatchdogReason, Watchdog};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::mutex::Mutex;
use fiducial_board::config::{self, Config};
use fiducial_board::embedded_hal::i2c::{self, ErrorType as I2cErrorType};
use fiducial_board::flash::{Blocking, FlashKv};
use fiducial_board::{
    AnalogInput, Board, DeviceId, Facts, Identity, Kind, NotDeclared, ResetReason, Storage,
    StorageError,
};

use crate::unit::{self, Usage};

bind_interrupts!(struct Irqs {
    ADC_IRQ_FIFO => InterruptHandler;
});

fn net(name: &str, kinds: &[Usage]) -> Option<embassy_rp::Peri<'static, AnyPin>> {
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

// The analog nets of this unit, from its net table.
// @@ADC@@

/// The one ADC, shared by every analog input of the board.
static ADC_DRIVER: Mutex<CriticalSectionRawMutex, Option<Adc<'static, embassy_rp::adc::Async>>> =
    Mutex::new(None);

/// An analog input net: one pin of the shared ADC.
pub struct Analog(AdcPin<'static>);

impl AnalogInput for Analog {
    async fn read_mv(&mut self) -> u16 {
        let mut guard = ADC_DRIVER.lock().await;
        let Some(adc) = guard.as_mut() else { return 0 };
        match adc.read(&mut self.0).await {
            // 12 bits against the 3.3 V the chip's ADC reference is wired to.
            Ok(raw) => ((u32::from(raw) * 3300) / 4095) as u16,
            Err(_) => 0,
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
    async fn transaction(&mut self, _: u8, _: &mut [i2c::Operation<'_>]) -> Result<(), Never> {
        match *self {}
    }
}

type Rom = Flash<'static, FLASH, FlashBlocking, { unit::FLASH_BYTES }>;

/// The board's storage: the target's sectors as a map, or nothing when the target
/// reserves none, which fails every write with `Medium` like any failed medium and
/// finds nothing on a read.
pub struct RpStorage(Option<FlashKv<Blocking<Rom>>>);

impl Storage for RpStorage {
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

pub struct RpBoard {
    region: &'static [u8],
    reset: ResetReason,
    channels: [Option<(&'static str, AdcPin<'static>)>; CHANNELS],
    flash: Option<Rom>,
}

impl RpBoard {
    pub fn new(flash: embassy_rp::Peri<'static, FLASH>, adc: embassy_rp::Peri<'static, ADC>, wd: embassy_rp::Peri<'static, WATCHDOG>) -> Self {
        let channels = build_channels();
        if CHANNELS > 0 {
            if let Ok(mut slot) = ADC_DRIVER.try_lock() {
                *slot = Some(Adc::new(adc, Irqs, AdcConfig::default()));
            }
        }
        // The flash is mapped into the address space, so the config region is read
        // where it is: it can be a whole erase sector, more than the RAM can hold.
        let region: &'static [u8] = if unit::CONFIG_SIZE != 0 {
            let at = (unit::FLASH_BASE + unit::CONFIG_OFFSET) as *const u8;
            // SAFETY: the region lies inside the part's flash, which is always mapped
            // and is not written while the program runs (storage is another region).
            unsafe { core::slice::from_raw_parts(at, unit::CONFIG_SIZE) }
        } else {
            &[]
        };
        let reset = reset_reason(&Watchdog::new(wd));
        Self {
            region,
            reset,
            channels,
            flash: Some(Flash::new_blocking(flash)),
        }
    }
}

/// Why the chip last restarted, as far as it records: the watchdog's own reason,
/// else a power-on reset.
fn reset_reason(wd: &Watchdog) -> ResetReason {
    match wd.reset_reason() {
        Some(WatchdogReason::TimedOut) => ResetReason::Watchdog,
        Some(WatchdogReason::Forced) => ResetReason::Software,
        None => {
            // CHIP_RESET of VREG_AND_CHIP_RESET (RP2040 datasheet, 2.10.5): bit 8 is
            // HAD_POR, set when the last reset was a power-on one.
            const CHIP_RESET: *const u32 = 0x4006_4008 as *const u32;
            // SAFETY: a read of a memory-mapped status register of the chip.
            if unsafe { core::ptr::read_volatile(CHIP_RESET) } & (1 << 8) != 0 {
                ResetReason::PowerOn
            } else {
                ResetReason::Unknown
            }
        }
    }
}

impl Board for RpBoard {
    type Input = Input<'static>;
    type Output = Output<'static>;
    type Analog = Analog;
    type Serial = Unbuilt;
    type I2c = Unbuilt;
    type Delay = embassy_time::Delay;
    type Storage = RpStorage;
    type Network = fiducial_board::net::NoNetwork;

    fn input(&mut self, name: &str) -> Result<Self::Input, NotDeclared> {
        let pin = net(name, &[Usage::Contact]).ok_or(NotDeclared(Kind::Input))?;
        // A contact pulls the net to ground.
        Ok(Input::new(pin, Pull::Up))
    }
    fn output(&mut self, name: &str) -> Result<Self::Output, NotDeclared> {
        let pin =
            net(name, &[Usage::Output, Usage::SwitchedSupply]).ok_or(NotDeclared(Kind::Output))?;
        Ok(Output::new(pin, Level::Low))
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
        RpStorage(kv)
    }

    fn network(&mut self) -> Self::Network {
        fiducial_board::net::NoNetwork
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
        let c = Config::parse(self.region).ok()?;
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
