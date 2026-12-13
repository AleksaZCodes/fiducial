//! The `Board` for the STM32 family under the Embassy runtime, built from this
//! unit's net table (`unit.rs`). Derived with the runner; do not edit.
//!
//! Digital inputs and outputs, a delay, the clock, the reset reason, the target's
//! facts, the provisioned identity, analog inputs on the chip's first ADC (raw
//! counts scaled to a 3.3 V reference) and storage in the target's `[storage]`
//! sectors are real. A serial port and an I²C bus are not built: asking for one is
//! `NotDeclared`, which a program can report, never a wrong answer.

use core::fmt::Debug;

use embassy_stm32::Peri;
use embassy_stm32::adc::{Adc, AnyAdcChannel, SampleTime};
use embassy_stm32::flash::{Blocking as FlashBlocking, Flash};
use embassy_stm32::gpio::{AnyPin, Input, Level, Output, Pull, Speed};
use embassy_stm32::peripherals::{ADC1, FLASH};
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

fn net(name: &str, kinds: &[Usage]) -> Option<Peri<'static, AnyPin>> {
    let n = unit::NETS.iter().find(|n| n.name == name)?;
    if !kinds.contains(&n.usage) {
        return None;
    }
    // SAFETY: each net names one pin of the board's table, and the table is
    // derived with every pin used once; nothing else in this runner owns a GPIO.
    // The number is the port (A = 0) times 16 plus the pin.
    Some(unsafe { AnyPin::steal(n.gpio?) })
}

/// What a kind of net the board does not build is: it cannot be made.
pub enum Unbuilt {}

// The analog nets of this unit, from its net table.
// @@ADC@@

/// The one ADC, shared by every analog input of the board.
static ADC_DRIVER: Mutex<CriticalSectionRawMutex, Option<Adc<'static, ADC1>>> = Mutex::new(None);

/// An analog input net: one pin of the shared ADC.
pub struct Analog(AnyAdcChannel<'static, ADC1>);

impl AnalogInput for Analog {
    async fn read_mv(&mut self) -> u16 {
        let mut guard = ADC_DRIVER.lock().await;
        let Some(adc) = guard.as_mut() else { return 0 };
        let raw = adc.blocking_read(&mut self.0, SampleTime::CYCLES144);
        // 12 bits against the 3.3 V the chip's ADC reference is wired to.
        ((u32::from(raw) * 3300) / 4095) as u16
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

type Rom = Flash<'static, FlashBlocking>;

/// The board's storage: the target's sectors as a map, or nothing when the target
/// reserves none, which fails every write with `Medium` like any failed medium and
/// finds nothing on a read.
pub struct StmStorage(Option<FlashKv<Blocking<Rom>>>);

impl Storage for StmStorage {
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

pub struct StmBoard {
    region: &'static [u8],
    reset: ResetReason,
    channels: [Option<(&'static str, AnyAdcChannel<'static, ADC1>)>; CHANNELS],
    flash: Option<Rom>,
}

impl StmBoard {
    pub fn new(flash: Peri<'static, FLASH>, adc: Peri<'static, ADC1>) -> Self {
        let channels = build_channels();
        if CHANNELS > 0 {
            if let Ok(mut slot) = ADC_DRIVER.try_lock() {
                *slot = Some(Adc::new(adc));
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
        Self {
            region,
            reset: reset_reason(),
            channels,
            flash: Some(Flash::new_blocking(flash)),
        }
    }
}

/// Why the chip last restarted, from the reset flags of RCC_CSR (STM32F4 reference
/// manual, RCC clock control and status register). The flags stay set across resets
/// until they are cleared, so they are cleared once read: the next restart then
/// reports its own cause.
fn reset_reason() -> ResetReason {
    const CSR: *mut u32 = 0x4002_3874 as *mut u32;
    // SAFETY: RCC_CSR is a memory-mapped register of the chip; its reset flags are
    // read, then cleared through RMVF (bit 24), which has no other effect.
    let csr = unsafe {
        let v = core::ptr::read_volatile(CSR);
        core::ptr::write_volatile(CSR, v | (1 << 24));
        v
    };
    const IWDG: u32 = 1 << 29;
    const WWDG: u32 = 1 << 30;
    const SOFT: u32 = 1 << 28;
    const POR: u32 = 1 << 27;
    const BOR: u32 = 1 << 25;
    if csr & (IWDG | WWDG) != 0 {
        ResetReason::Watchdog
    } else if csr & SOFT != 0 {
        ResetReason::Software
    } else if csr & POR != 0 {
        ResetReason::PowerOn
    } else if csr & BOR != 0 {
        ResetReason::Brownout
    } else {
        ResetReason::Unknown
    }
}

impl Board for StmBoard {
    type Input = Input<'static>;
    type Output = Output<'static>;
    type Analog = Analog;
    type Serial = Unbuilt;
    type I2c = Unbuilt;
    type Delay = embassy_time::Delay;
    type Storage = StmStorage;
    type Network = fiducial_board::net::NoNetwork;

    fn input(&mut self, name: &str) -> Result<Self::Input, NotDeclared> {
        let pin = net(name, &[Usage::Contact]).ok_or(NotDeclared(Kind::Input))?;
        // A contact pulls the net to ground.
        Ok(Input::new(pin, Pull::Up))
    }
    fn output(&mut self, name: &str) -> Result<Self::Output, NotDeclared> {
        let pin =
            net(name, &[Usage::Output, Usage::SwitchedSupply]).ok_or(NotDeclared(Kind::Output))?;
        Ok(Output::new(pin, Level::Low, Speed::Low))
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
        StmStorage(kv)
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
