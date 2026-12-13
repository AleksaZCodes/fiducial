//! The `Board` for the ESP32 family under the `esp-idf` runtime, built from this
//! unit's net table (`unit.rs`). Derived with the runner; do not edit.
//!
//! Digital inputs and outputs, single-wire lines (open-drain, with a busy-wait
//! delay), the wall clock from SNTP, a delay, the clock, the watchdog, the reset reason,
//! the target's facts and the provisioned identity are real, and so is an analog
//! input on the first ADC, read calibrated in millivolts. A serial port and an I²C
//! bus are not built yet: asking for one is `NotDeclared`, which a program can
//! report, never a wrong answer. Storage is the chip's NVS partition, and the
//! network is Wi-Fi and MQTT through `esp-idf-svc` (`network.rs`).

use std::sync::Arc;

use esp_idf_svc::hal::adc::oneshot::config::{AdcChannelConfig, Calibration};
use esp_idf_svc::hal::adc::oneshot::{AdcChannelDriver, AdcDriver};
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::adc::{attenuation, ADC1};
use esp_idf_svc::hal::delay::Ets;
use esp_idf_svc::hal::gpio::{AnyIOPin, Input, InputOutput, Output, PinDriver, Pins, Pull};
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs, NvsDefault};
use esp_idf_svc::sys;
use esp_idf_svc::timer::{EspAsyncTimer, EspTaskTimerService};
use fiducial_board::config::{self, Config};
use fiducial_board::embedded_hal::i2c::{self, ErrorType as I2cErrorType};
use fiducial_board::{
    AnalogInput, Board, DeviceId, Facts, Identity, Kind, NotDeclared, ResetReason, Storage,
    StorageError, Wires,
};

use crate::network::{IdfNetwork, Parts};
use crate::unit::{self, Usage};

fn net(name: &str, kinds: &[Usage]) -> Option<AnyIOPin<'static>> {
    let n = unit::NETS.iter().find(|n| n.name == name)?;
    if !kinds.contains(&n.usage) {
        return None;
    }
    // SAFETY: each net names one pin of the board's table, and the table is
    // derived with every pin used once; nothing else in this runner owns a GPIO
    // that a net uses (an analog net's pin is taken from `Pins` by `build_adc`).
    Some(unsafe { AnyIOPin::steal(n.gpio?) })
}

/// What a kind of net the board does not build is: it cannot be made.
pub enum Unbuilt {}

/// A way to read one analog net, in millivolts.
type Reader = Box<dyn FnMut() -> u16 + Send>;

// The analog nets of this unit on the first ADC, from its net table.
// @@ADC@@

/// An analog input net: one pin of the shared ADC.
pub struct Analog(Reader);

impl AnalogInput for Analog {
    async fn read_mv(&mut self) -> u16 {
        (self.0)()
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

/// A delay on the ESP-IDF task timer service, which wakes the executor instead of
/// blocking the thread, so concurrent futures keep running while one waits.
pub struct Delay(EspAsyncTimer);

impl fiducial_board::embedded_hal_async::delay::DelayNs for Delay {
    async fn delay_ns(&mut self, ns: u32) {
        let _ = self.0.after(std::time::Duration::from_nanos(ns as u64)).await;
    }
}

/// The key a name is stored under: NVS keys are at most 15 bytes, so a name is
/// stored under a 56-bit hash of it, `k` and 14 hex digits. A collision between
/// two names of one program is a 2⁻⁵⁶ event, and a program has a handful.
fn nvs_key(name: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in name.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("k{:014x}", h & 0x00ff_ffff_ffff_ffff)
}

/// The board's storage: NVS, or nothing when the partition could not be opened,
/// which fails every write with `Medium` like any failed medium.
pub struct IdfStorage(Option<EspNvs<NvsDefault>>);

impl Storage for IdfStorage {
    fn write(&mut self, key: &str, value: &[u8]) -> Result<(), StorageError> {
        match &mut self.0 {
            Some(nvs) => nvs.set_blob(&nvs_key(key), value).map_err(|e| {
                if e.code() == sys::ESP_ERR_NVS_NOT_ENOUGH_SPACE
                    || e.code() == sys::ESP_ERR_NVS_VALUE_TOO_LONG
                {
                    StorageError::NoRoom
                } else {
                    StorageError::Medium
                }
            }),
            None => Err(StorageError::Medium),
        }
    }
    fn read(&mut self, key: &str, buf: &mut [u8]) -> Result<Option<usize>, StorageError> {
        match &mut self.0 {
            Some(nvs) => {
                let k = nvs_key(key);
                match nvs.blob_len(&k) {
                    Ok(None) => Ok(None),
                    Ok(Some(n)) if n > buf.len() => Err(StorageError::NoRoom),
                    Ok(Some(_)) => match nvs.get_blob(&k, buf) {
                        Ok(Some(v)) => Ok(Some(v.len())),
                        Ok(None) => Ok(None),
                        Err(_) => Err(StorageError::Medium),
                    },
                    Err(_) => Err(StorageError::Medium),
                }
            }
            None => Ok(None),
        }
    }
}

pub struct IdfBoard {
    region: [u8; unit::CONFIG_SIZE],
    reset: ResetReason,
    channels: Vec<(&'static str, Option<Reader>)>,
    timers: Option<EspTaskTimerService>,
    nvs: EspDefaultNvsPartition,
    network: Option<IdfNetwork>,
    watching: bool,
}

impl IdfBoard {
    pub fn new() -> Self {
        let Peripherals {
            adc1, pins, modem, ..
        } = Peripherals::take().expect("the peripherals are taken once, by the runner");
        let channels = build_adc(adc1, pins)
            .into_iter()
            .map(|(n, r)| (n, Some(r)))
            .collect();
        let mut region = [0xFFu8; unit::CONFIG_SIZE];
        // SAFETY: `esp_flash_read` reads `len` bytes of the default chip's flash at
        // `address` into the buffer, which is `len` bytes long. A failed read leaves
        // the region erased: the node is unprovisioned.
        let _ = unsafe {
            sys::esp_flash_read(
                core::ptr::null_mut(),
                region.as_mut_ptr().cast(),
                unit::CONFIG_OFFSET,
                unit::CONFIG_SIZE as u32,
            )
        };
        let timers = EspTaskTimerService::new().ok();
        // Taken once and shared: storage and the network both live in NVS.
        let nvs = EspDefaultNvsPartition::take().expect("the default NVS partition");
        let network = match (EspSystemEventLoop::take(), timers.clone()) {
            (Ok(sysloop), Some(timers)) => IdfNetwork::new(
                Parts {
                    modem,
                    sysloop,
                    nvs: nvs.clone(),
                    timers,
                },
                &region,
            ),
            _ => IdfNetwork::unavailable(),
        };
        Self {
            region,
            reset: reset_reason(),
            channels,
            timers,
            nvs,
            network: Some(network),
            watching: false,
        }
    }
}

impl Default for IdfBoard {
    fn default() -> Self {
        Self::new()
    }
}

fn reset_reason() -> ResetReason {
    // SAFETY: a plain read of the reason the bootloader recorded.
    match unsafe { sys::esp_reset_reason() } {
        sys::esp_reset_reason_t_ESP_RST_POWERON => ResetReason::PowerOn,
        sys::esp_reset_reason_t_ESP_RST_SW | sys::esp_reset_reason_t_ESP_RST_PANIC => {
            ResetReason::Software
        }
        sys::esp_reset_reason_t_ESP_RST_INT_WDT
        | sys::esp_reset_reason_t_ESP_RST_TASK_WDT
        | sys::esp_reset_reason_t_ESP_RST_WDT => ResetReason::Watchdog,
        sys::esp_reset_reason_t_ESP_RST_BROWNOUT => ResetReason::Brownout,
        _ => ResetReason::Unknown,
    }
}

impl Board for IdfBoard {
    type Input = PinDriver<'static, Input>;
    type Output = PinDriver<'static, Output>;
    type Analog = Analog;
    type Serial = Unbuilt;
    type I2c = Unbuilt;
    type Delay = Delay;
    type Storage = IdfStorage;
    type Network = IdfNetwork;

    fn input(&mut self, name: &str) -> Result<Self::Input, NotDeclared> {
        let pin = net(name, &[Usage::Contact]).ok_or(NotDeclared(Kind::Input))?;
        // A contact pulls the net to ground.
        PinDriver::input(pin, Pull::Up).map_err(|_| NotDeclared(Kind::Input))
    }
    fn output(&mut self, name: &str) -> Result<Self::Output, NotDeclared> {
        let pin =
            net(name, &[Usage::Output, Usage::SwitchedSupply]).ok_or(NotDeclared(Kind::Output))?;
        let mut d = PinDriver::output(pin).map_err(|_| NotDeclared(Kind::Output))?;
        // An output starts low, like the other runtimes' outputs.
        let _ = d.set_low();
        Ok(d)
    }
    fn analog(&mut self, name: &str) -> Result<Self::Analog, NotDeclared> {
        // A net is handed out once: the pin is the program's from then on.
        let slot = self
            .channels
            .iter_mut()
            .find(|(n, r)| *n == name && r.is_some())
            .ok_or(NotDeclared(Kind::Analog))?;
        Ok(Analog(slot.1.take().ok_or(NotDeclared(Kind::Analog))?))
    }
    fn serial(&mut self, _: &str) -> Result<Self::Serial, NotDeclared> {
        Err(NotDeclared(Kind::Serial))
    }
    fn i2c(&mut self, _: &str) -> Result<Self::I2c, NotDeclared> {
        Err(NotDeclared(Kind::I2c))
    }
    fn delay(&mut self) -> Self::Delay {
        let timers = self
            .timers
            .as_ref()
            .expect("the ESP-IDF task timer service is available");
        Delay(timers.timer_async().expect("a timer for a delay"))
    }
    fn storage(&mut self) -> Self::Storage {
        IdfStorage(EspNvs::new(self.nvs.clone(), "fiducial", true).ok())
    }
    fn network(&mut self) -> Self::Network {
        // The radio is handed over once: a second call gets a network that says so.
        self.network.take().unwrap_or_else(IdfNetwork::unavailable)
    }
    fn now_ms(&self) -> u64 {
        // SAFETY: a plain read of the microsecond timer.
        (unsafe { sys::esp_timer_get_time() } / 1000) as u64
    }
    fn feed_watchdog(&mut self) {
        // The task joins the watchdog the first time it is fed, so a program that
        // never feeds it is never reset by it; one that starts is held to it.
        // SAFETY: both calls act on the calling task.
        unsafe {
            if !self.watching {
                self.watching = sys::esp_task_wdt_add(core::ptr::null_mut()) == sys::ESP_OK;
            }
            if self.watching {
                sys::esp_task_wdt_reset();
            }
        }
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
    fn utc_s(&self) -> Option<u32> {
        // The system clock starts at 1970 and SNTP (started by the network once
        // it has a link) sets it; a date before 2024 means it has not been set.
        let s = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_secs();
        if s >= 1_704_067_200 {
            u32::try_from(s).ok()
        } else {
            None
        }
    }
}

impl Wires for IdfBoard {
    type Wire = PinDriver<'static, InputOutput>;
    type Busy = Ets;

    fn wire(&mut self, name: &str) -> Result<Self::Wire, NotDeclared> {
        let pin = net(name, &[Usage::SingleWire]).ok_or(NotDeclared(Kind::Wire))?;
        // Open-drain: low pulls the line down, high releases it to the pull-up in
        // the hardware, and the level can be read either way.
        let mut d = PinDriver::input_output_od(pin, Pull::Floating).map_err(|_| NotDeclared(Kind::Wire))?;
        let _ = d.set_high();
        Ok(d)
    }
    fn busy_delay(&mut self) -> Self::Busy {
        Ets
    }
}
