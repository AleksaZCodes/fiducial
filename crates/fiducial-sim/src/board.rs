//! A simulated [`fiducial_board::Board`].
//!
//! A firmware *program* is `run(board)`. On a chip the runner builds the board
//! from the pin table; here a test builds it from a [`World`] it keeps a handle
//! to, so it can set what the program reads (a switch, a sensor voltage, bytes
//! on a serial line) and read what the program did (an output, a write to the
//! bus, a stored value) while the program owns the board.
//!
//! Time is simulated: [`SimDelay`] advances the world's clock instead of
//! sleeping, and yields once so a never-ending `run` can be driven for a fixed
//! number of polls with [`poll_n`].
//!
//! This proves a program's logic, not its timing on a chip. `fid flash` and
//! `fid monitor` on a real node are the next gate.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use embedded_hal::digital::{ErrorKind, ErrorType, InputPin, OutputPin};
use embedded_hal_async::delay::DelayNs;
use embedded_hal_async::i2c::{I2c, Operation, SevenBitAddress};
use fiducial_board::{
    AnalogInput, Board, DeviceId, Facts, Identity, Kind, NotDeclared, Radios, ResetReason, Storage,
    StorageError,
};

/// What the program sees and does, shared between the board and the test.
#[derive(Default)]
pub struct WorldState {
    inputs: BTreeMap<String, bool>,
    outputs: BTreeMap<String, bool>,
    analog_mv: BTreeMap<String, u16>,
    serial_rx: BTreeMap<String, VecDeque<u8>>,
    serial_tx: BTreeMap<String, Vec<u8>>,
    i2c_reads: BTreeMap<u8, VecDeque<u8>>,
    i2c_writes: Vec<(u8, Vec<u8>)>,
    store: BTreeMap<String, Vec<u8>>,
    now_ms: u64,
    watchdog_feeds: u32,
    utc_s: Option<u32>,
    wires: BTreeMap<String, WireState>,
    busy_us: u64,
    net_up: bool,
    connects: Vec<ConnectRecord>,
    published: Vec<Published>,
    subscribed: Vec<String>,
    incoming: VecDeque<(String, Vec<u8>)>,
    /// Names the node declares, by kind. Asking for another is `NotDeclared`.
    declared: BTreeMap<String, Kind>,
}

/// A single-wire line: whether the program holds it low, the levels a device on
/// it will present while it is released, and every pull the program made.
#[derive(Default)]
struct WireState {
    held_low: bool,
    script: VecDeque<bool>,
    pulls: u32,
}

/// What a session was opened with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectRecord {
    /// The will's topic.
    pub will_topic: String,
    /// The will's payload.
    pub will_payload: Vec<u8>,
    /// Whether the will is retained.
    pub will_retain: bool,
}

/// A message the program published.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Published {
    /// Topic.
    pub topic: String,
    /// Payload.
    pub payload: Vec<u8>,
    /// Retained.
    pub retain: bool,
}

/// A handle to the simulated world.
#[derive(Clone, Default)]
pub struct World(Rc<RefCell<WorldState>>);

impl World {
    /// An empty world: nothing is declared.
    pub fn new() -> Self {
        Self::default()
    }

    /// Declare a name of a kind, as the node's topology would.
    pub fn declare(&self, name: &str, kind: Kind) -> &Self {
        self.0.borrow_mut().declared.insert(name.into(), kind);
        self
    }

    /// Set a digital input (declares it).
    pub fn set_input(&self, net: &str, high: bool) {
        self.declare(net, Kind::Input);
        self.0.borrow_mut().inputs.insert(net.into(), high);
    }

    /// The level a program last drove an output to; `None` until it did.
    pub fn output(&self, net: &str) -> Option<bool> {
        self.0.borrow().outputs.get(net).copied()
    }

    /// Set an analog input in millivolts (declares it).
    pub fn set_analog_mv(&self, net: &str, mv: u16) {
        self.declare(net, Kind::Analog);
        self.0.borrow_mut().analog_mv.insert(net.into(), mv);
    }

    /// Put bytes on a serial line for the program to read (declares it).
    pub fn feed_serial(&self, bus: &str, bytes: &[u8]) {
        self.declare(bus, Kind::Serial);
        self.0
            .borrow_mut()
            .serial_rx
            .entry(bus.into())
            .or_default()
            .extend(bytes.iter().copied());
    }

    /// Everything a program has written to a serial line.
    pub fn serial_written(&self, bus: &str) -> Vec<u8> {
        self.0
            .borrow()
            .serial_tx
            .get(bus)
            .cloned()
            .unwrap_or_default()
    }

    /// Queue bytes an I²C device at `address` answers with (declares nothing:
    /// declare the bus with [`World::declare`]).
    pub fn feed_i2c(&self, address: u8, bytes: &[u8]) {
        self.0
            .borrow_mut()
            .i2c_reads
            .entry(address)
            .or_default()
            .extend(bytes.iter().copied());
    }

    /// Every I²C write, in order, with its address.
    pub fn i2c_written(&self) -> Vec<(u8, Vec<u8>)> {
        self.0.borrow().i2c_writes.clone()
    }

    /// A stored value.
    pub fn stored(&self, key: &str) -> Option<Vec<u8>> {
        self.0.borrow().store.get(key).cloned()
    }

    /// Tell the program the time: seconds since 1970 UTC. Until this is called the
    /// board answers `None`, as a node that has not reached an NTP server does.
    pub fn set_utc_s(&self, utc_s: u32) {
        self.0.borrow_mut().utc_s = Some(utc_s);
    }

    /// Declare a single-wire line (as the topology would) and queue the levels a
    /// device on it presents while the program has released it, one per read.
    /// After the queue is empty the released line reads high, the pull-up.
    pub fn script_wire(&self, net: &str, levels: &[bool]) {
        self.declare(net, Kind::Wire);
        self.0
            .borrow_mut()
            .wires
            .entry(net.into())
            .or_default()
            .script
            .extend(levels.iter().copied());
    }

    /// How many times the program pulled a single-wire line low.
    pub fn wire_pulls(&self, net: &str) -> u32 {
        self.0.borrow().wires.get(net).map_or(0, |w| w.pulls)
    }

    /// Microseconds the program has spent in a busy-wait delay.
    pub fn busy_us(&self) -> u64 {
        self.0.borrow().busy_us
    }

    /// Bring the simulated network up: a connection is accepted. It starts down,
    /// so a program sees [`fiducial_board::net::NetError::Unavailable`] until a
    /// test says otherwise.
    pub fn set_network_up(&self, up: bool) {
        self.0.borrow_mut().net_up = up;
    }

    /// The sessions the program opened, in order.
    pub fn connects(&self) -> Vec<ConnectRecord> {
        self.0.borrow().connects.clone()
    }

    /// Everything the program published, in order.
    pub fn published(&self) -> Vec<Published> {
        self.0.borrow().published.clone()
    }

    /// The topic filters the program subscribed to, in order.
    pub fn subscriptions(&self) -> Vec<String> {
        self.0.borrow().subscribed.clone()
    }

    /// A message the broker delivers to the program.
    pub fn deliver(&self, topic: &str, payload: &[u8]) {
        self.0
            .borrow_mut()
            .incoming
            .push_back((topic.into(), payload.to_vec()));
    }

    /// Milliseconds on the simulated clock.
    pub fn now_ms(&self) -> u64 {
        self.0.borrow().now_ms
    }

    /// How many times the program fed the watchdog.
    pub fn watchdog_feeds(&self) -> u32 {
        self.0.borrow().watchdog_feeds
    }
}

/// A simulated board over a [`World`].
pub struct SimBoard {
    world: World,
    facts: Facts,
    reset: ResetReason,
    identity: Option<(DeviceId, String, String, String)>,
}

impl SimBoard {
    /// A board over `world` with the given target facts.
    pub fn new(world: &World, facts: Facts) -> Self {
        Self {
            world: world.clone(),
            facts,
            reset: ResetReason::PowerOn,
            identity: None,
        }
    }

    /// Facts of a typical 3.3 V, 12-bit chip with Wi-Fi, for tests that do not
    /// care which.
    pub fn default_facts() -> Facts {
        Facts {
            adc_bits: 12,
            adc_input_max_mv: 3300,
            radios: Radios {
                wifi: true,
                ble: false,
                ieee802154: false,
            },
            gpio_max_ma: Some(20),
            native_usb: false,
            ram_kib: 256,
        }
    }

    /// Say why the simulated chip last restarted.
    pub fn with_reset_reason(mut self, r: ResetReason) -> Self {
        self.reset = r;
        self
    }

    /// Give the node a provisioned identity.
    pub fn provisioned(
        mut self,
        device: DeviceId,
        product: &str,
        deployment: &str,
        node: &str,
    ) -> Self {
        self.identity = Some((device, product.into(), deployment.into(), node.into()));
        self
    }

    fn declared(&self, name: &str, kind: Kind) -> Result<(), NotDeclared> {
        match self.world.0.borrow().declared.get(name) {
            Some(k) if *k == kind => Ok(()),
            _ => Err(NotDeclared(kind)),
        }
    }
}

/// A pin handle. Infallible.
pub struct SimPin {
    world: World,
    net: String,
}

impl ErrorType for SimPin {
    type Error = ErrorKind;
}

impl InputPin for SimPin {
    fn is_high(&mut self) -> Result<bool, Self::Error> {
        Ok(self
            .world
            .0
            .borrow()
            .inputs
            .get(&self.net)
            .copied()
            .unwrap_or(false))
    }
    fn is_low(&mut self) -> Result<bool, Self::Error> {
        self.is_high().map(|h| !h)
    }
}

impl OutputPin for SimPin {
    fn set_low(&mut self) -> Result<(), Self::Error> {
        self.world
            .0
            .borrow_mut()
            .outputs
            .insert(self.net.clone(), false);
        Ok(())
    }
    fn set_high(&mut self) -> Result<(), Self::Error> {
        self.world
            .0
            .borrow_mut()
            .outputs
            .insert(self.net.clone(), true);
        Ok(())
    }
}

/// An analog channel.
pub struct SimAnalog {
    world: World,
    net: String,
}

impl AnalogInput for SimAnalog {
    async fn read_mv(&mut self) -> u16 {
        self.world
            .0
            .borrow()
            .analog_mv
            .get(&self.net)
            .copied()
            .unwrap_or(0)
    }
}

/// A serial port.
pub struct SimSerial {
    world: World,
    bus: String,
}

impl embedded_io_async::ErrorType for SimSerial {
    type Error = embedded_io_async::ErrorKind;
}

impl embedded_io_async::Read for SimSerial {
    /// Reads what is queued; `Ok(0)` when nothing is.
    async fn read(&mut self, buf: &mut [u8]) -> Result<usize, Self::Error> {
        let mut w = self.world.0.borrow_mut();
        let q = w.serial_rx.entry(self.bus.clone()).or_default();
        let n = buf.len().min(q.len());
        for b in buf.iter_mut().take(n) {
            *b = q.pop_front().unwrap_or(0);
        }
        Ok(n)
    }
}

impl embedded_io_async::Write for SimSerial {
    async fn write(&mut self, buf: &[u8]) -> Result<usize, Self::Error> {
        self.world
            .0
            .borrow_mut()
            .serial_tx
            .entry(self.bus.clone())
            .or_default()
            .extend_from_slice(buf);
        Ok(buf.len())
    }
    async fn flush(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }
}

/// An I²C bus: writes are recorded, reads answer from the queue per address.
pub struct SimI2c {
    world: World,
}

impl embedded_hal::i2c::ErrorType for SimI2c {
    type Error = embedded_hal::i2c::ErrorKind;
}

impl I2c<SevenBitAddress> for SimI2c {
    async fn transaction(
        &mut self,
        address: SevenBitAddress,
        operations: &mut [Operation<'_>],
    ) -> Result<(), Self::Error> {
        let mut w = self.world.0.borrow_mut();
        for op in operations {
            match op {
                Operation::Write(bytes) => w.i2c_writes.push((address, bytes.to_vec())),
                Operation::Read(buf) => {
                    let q = w.i2c_reads.entry(address).or_default();
                    for b in buf.iter_mut() {
                        *b = q.pop_front().unwrap_or(0);
                    }
                }
            }
        }
        Ok(())
    }
}

/// A delay that advances the simulated clock and yields once.
pub struct SimDelay {
    world: World,
}

impl DelayNs for SimDelay {
    async fn delay_ns(&mut self, ns: u32) {
        let ms = (ns as u64).div_ceil(1_000_000);
        self.world.0.borrow_mut().now_ms += ms;
        YieldOnce(false).await;
    }
}

struct YieldOnce(bool);

impl Future for YieldOnce {
    type Output = ();
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.0 {
            Poll::Ready(())
        } else {
            self.0 = true;
            cx.waker().wake_by_ref();
            Poll::Pending
        }
    }
}

/// Persistent storage over the world.
pub struct SimStorage {
    world: World,
}

impl Storage for SimStorage {
    fn write(&mut self, key: &str, value: &[u8]) -> Result<(), StorageError> {
        self.world
            .0
            .borrow_mut()
            .store
            .insert(key.into(), value.to_vec());
        Ok(())
    }
    fn read(&mut self, key: &str, buf: &mut [u8]) -> Result<Option<usize>, StorageError> {
        match self.world.0.borrow().store.get(key) {
            None => Ok(None),
            Some(v) if v.len() > buf.len() => Err(StorageError::NoRoom),
            Some(v) => {
                buf[..v.len()].copy_from_slice(v);
                Ok(Some(v.len()))
            }
        }
    }
}

impl Board for SimBoard {
    type Input = SimPin;
    type Output = SimPin;
    type Analog = SimAnalog;
    type Serial = SimSerial;
    type I2c = SimI2c;
    type Delay = SimDelay;
    type Storage = SimStorage;
    type Network = SimNetwork;

    fn input(&mut self, net: &str) -> Result<SimPin, NotDeclared> {
        self.declared(net, Kind::Input)?;
        Ok(SimPin {
            world: self.world.clone(),
            net: net.into(),
        })
    }
    fn output(&mut self, net: &str) -> Result<SimPin, NotDeclared> {
        // An output is declared by naming it; the world has no level for it
        // until the program drives one.
        self.declared(net, Kind::Output)?;
        Ok(SimPin {
            world: self.world.clone(),
            net: net.into(),
        })
    }
    fn analog(&mut self, net: &str) -> Result<SimAnalog, NotDeclared> {
        self.declared(net, Kind::Analog)?;
        Ok(SimAnalog {
            world: self.world.clone(),
            net: net.into(),
        })
    }
    fn serial(&mut self, bus: &str) -> Result<SimSerial, NotDeclared> {
        self.declared(bus, Kind::Serial)?;
        Ok(SimSerial {
            world: self.world.clone(),
            bus: bus.into(),
        })
    }
    fn i2c(&mut self, bus: &str) -> Result<SimI2c, NotDeclared> {
        self.declared(bus, Kind::I2c)?;
        Ok(SimI2c {
            world: self.world.clone(),
        })
    }
    fn delay(&mut self) -> SimDelay {
        SimDelay {
            world: self.world.clone(),
        }
    }
    fn storage(&mut self) -> SimStorage {
        SimStorage {
            world: self.world.clone(),
        }
    }

    fn network(&mut self) -> Self::Network {
        SimNetwork {
            world: self.world.clone(),
        }
    }
    fn utc_s(&self) -> Option<u32> {
        self.world.0.borrow().utc_s
    }
    fn now_ms(&self) -> u64 {
        self.world.0.borrow().now_ms
    }
    fn feed_watchdog(&mut self) {
        self.world.0.borrow_mut().watchdog_feeds += 1;
    }
    fn reset_reason(&self) -> ResetReason {
        self.reset
    }
    fn identity(&self) -> Option<Identity<'_>> {
        self.identity.as_ref().map(|(d, p, dep, n)| Identity {
            device: *d,
            product: p,
            deployment: dep,
            node: n,
        })
    }
    fn facts(&self) -> Facts {
        self.facts
    }
}

/// A single-wire line over the world.
pub struct SimWire {
    world: World,
    net: String,
}

impl ErrorType for SimWire {
    type Error = ErrorKind;
}

impl InputPin for SimWire {
    /// Held low by the program, the line reads low; released, it reads what the
    /// scripted device presents, then high.
    fn is_high(&mut self) -> Result<bool, Self::Error> {
        let mut w = self.world.0.borrow_mut();
        let wire = w.wires.entry(self.net.clone()).or_default();
        if wire.held_low {
            return Ok(false);
        }
        Ok(wire.script.pop_front().unwrap_or(true))
    }
    fn is_low(&mut self) -> Result<bool, Self::Error> {
        self.is_high().map(|h| !h)
    }
}

impl OutputPin for SimWire {
    fn set_low(&mut self) -> Result<(), Self::Error> {
        let mut w = self.world.0.borrow_mut();
        let wire = w.wires.entry(self.net.clone()).or_default();
        if !wire.held_low {
            wire.pulls += 1;
        }
        wire.held_low = true;
        Ok(())
    }
    fn set_high(&mut self) -> Result<(), Self::Error> {
        self.world
            .0
            .borrow_mut()
            .wires
            .entry(self.net.clone())
            .or_default()
            .held_low = false;
        Ok(())
    }
}

/// A busy-wait delay: it only counts the microseconds.
pub struct SimBusy {
    world: World,
}

impl embedded_hal::delay::DelayNs for SimBusy {
    fn delay_ns(&mut self, ns: u32) {
        self.world.0.borrow_mut().busy_us += (ns as u64).div_ceil(1000);
    }
}

impl fiducial_board::Wires for SimBoard {
    type Wire = SimWire;
    type Busy = SimBusy;

    fn wire(&mut self, net: &str) -> Result<SimWire, NotDeclared> {
        self.declared(net, Kind::Wire)?;
        Ok(SimWire {
            world: self.world.clone(),
            net: net.into(),
        })
    }
    fn busy_delay(&mut self) -> SimBusy {
        SimBusy {
            world: self.world.clone(),
        }
    }
}

/// The link to a broker, scripted by the test: it connects when the world's
/// network is up, records what the program publishes and subscribes to, and
/// hands the program the messages the test delivers.
pub struct SimNetwork {
    world: World,
}

/// A session on the simulated broker.
pub struct SimSession {
    world: World,
}

impl fiducial_board::net::Network for SimNetwork {
    type Session = SimSession;
    async fn connect(
        &mut self,
        with: fiducial_board::net::Connect<'_>,
    ) -> Result<SimSession, fiducial_board::net::NetError> {
        let mut w = self.world.0.borrow_mut();
        if !w.net_up {
            return Err(fiducial_board::net::NetError::Unavailable);
        }
        w.connects.push(ConnectRecord {
            will_topic: with.will.topic.into(),
            will_payload: with.will.payload.to_vec(),
            will_retain: with.will.retain,
        });
        w.subscribed.clear();
        Ok(SimSession {
            world: self.world.clone(),
        })
    }
}

impl fiducial_board::net::Mqtt for SimSession {
    async fn publish(
        &mut self,
        topic: &str,
        payload: &[u8],
        retain: bool,
    ) -> Result<(), fiducial_board::net::NetError> {
        let mut w = self.world.0.borrow_mut();
        if !w.net_up {
            return Err(fiducial_board::net::NetError::Lost);
        }
        w.published.push(Published {
            topic: topic.into(),
            payload: payload.to_vec(),
            retain,
        });
        Ok(())
    }
    async fn subscribe(&mut self, filter: &str) -> Result<(), fiducial_board::net::NetError> {
        let mut w = self.world.0.borrow_mut();
        if !w.net_up {
            return Err(fiducial_board::net::NetError::Lost);
        }
        w.subscribed.push(filter.into());
        Ok(())
    }
    /// Waits, yielding, until the test delivers a message.
    async fn next(
        &mut self,
        topic: &mut [u8],
        payload: &mut [u8],
    ) -> Result<fiducial_board::net::Incoming, fiducial_board::net::NetError> {
        loop {
            {
                let mut w = self.world.0.borrow_mut();
                if !w.net_up {
                    return Err(fiducial_board::net::NetError::Lost);
                }
                if let Some((t, p)) = w.incoming.pop_front() {
                    if t.len() > topic.len() || p.len() > payload.len() {
                        return Err(fiducial_board::net::NetError::TooLarge);
                    }
                    topic[..t.len()].copy_from_slice(t.as_bytes());
                    payload[..p.len()].copy_from_slice(&p);
                    return Ok(fiducial_board::net::Incoming {
                        topic_len: t.len(),
                        payload_len: p.len(),
                    });
                }
            }
            YieldOnce(false).await;
        }
    }
}

struct Noop;

impl std::task::Wake for Noop {
    fn wake(self: std::sync::Arc<Self>) {}
}

fn noop_waker() -> Waker {
    Waker::from(std::sync::Arc::new(Noop))
}

/// Poll `fut` up to `polls` times. `Some` with its output if it finished, so a
/// program that returns can be run to completion, and `None` for one that never
/// does (`run(board) -> !`), after which the test inspects the [`World`].
pub fn poll_n<F: Future>(fut: F, polls: usize) -> Option<F::Output> {
    let mut fut = Box::pin(fut);
    let waker = noop_waker();
    let mut cx = Context::from_waker(&waker);
    for _ in 0..polls {
        if let Poll::Ready(v) = fut.as_mut().poll(&mut cx) {
            return Some(v);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use embedded_hal::digital::{InputPin, OutputPin};
    use embedded_hal_async::delay::DelayNs;
    use embedded_io_async::{Read, Write};

    /// A program as a product writes it: generic over the board, no chip.
    /// While `stop` is high it keeps `valve` closed; otherwise it opens the
    /// valve when the level probe reads under 1.5 V, and it reports each
    /// decision over serial.
    async fn irrigate<B: Board>(mut board: B) -> Result<(), NotDeclared> {
        let mut stop = board.input("stop")?;
        let mut valve = board.output("valve")?;
        let mut probe = board.analog("level")?;
        let mut line = board.serial("log")?;
        let mut delay = board.delay();
        loop {
            let low = probe.read_mv().await < 1500;
            let open = low && !stop.is_high().unwrap_or(true);
            if open {
                valve.set_high().ok();
            } else {
                valve.set_low().ok();
            }
            line.write(if open { b"open\n" } else { b"shut\n" })
                .await
                .ok();
            board.feed_watchdog();
            delay.delay_ms(100).await;
        }
    }

    fn world() -> World {
        let w = World::new();
        w.set_input("stop", false);
        w.declare("valve", Kind::Output);
        w.set_analog_mv("level", 800);
        w.declare("log", Kind::Serial);
        w
    }

    #[test]
    fn a_program_runs_against_the_simulated_board() {
        let w = world();
        let done = poll_n(irrigate(SimBoard::new(&w, SimBoard::default_facts())), 5);
        assert!(done.is_none(), "run never returns");
        assert_eq!(w.output("valve"), Some(true), "a dry probe opens the valve");
        assert!(w.serial_written("log").starts_with(b"open\n"));
        assert!(
            w.watchdog_feeds() >= 2,
            "the program fed the watchdog each loop"
        );
        assert!(
            w.now_ms() >= 200,
            "delays advance the simulated clock, not the wall clock"
        );
    }

    #[test]
    fn the_program_follows_the_world_and_the_stop_wins() {
        let w = world();
        let mut fut = Box::pin(irrigate(SimBoard::new(&w, SimBoard::default_facts())));
        let waker = noop_waker();
        let mut cx = Context::from_waker(&waker);
        for _ in 0..3 {
            let _ = fut.as_mut().poll(&mut cx);
        }
        assert_eq!(w.output("valve"), Some(true));
        w.set_analog_mv("level", 2800);
        for _ in 0..4 {
            let _ = fut.as_mut().poll(&mut cx);
        }
        assert_eq!(w.output("valve"), Some(false), "wet probe closes it");
        w.set_analog_mv("level", 500);
        w.set_input("stop", true);
        for _ in 0..4 {
            let _ = fut.as_mut().poll(&mut cx);
        }
        assert_eq!(
            w.output("valve"),
            Some(false),
            "the stop contact wins over a dry probe"
        );
    }

    #[test]
    fn a_name_the_node_does_not_declare_is_refused_not_guessed() {
        let w = World::new();
        let r = poll_n(irrigate(SimBoard::new(&w, SimBoard::default_facts())), 3);
        assert_eq!(r, Some(Err(NotDeclared(Kind::Input))));
        // A name of the wrong kind is not the right net either.
        w.declare("stop", Kind::Output);
        let mut b = SimBoard::new(&w, SimBoard::default_facts());
        assert!(b.input("stop").is_err());
    }

    #[test]
    fn storage_identity_reset_and_facts_are_the_boards() {
        let w = World::new();
        let mut b = SimBoard::new(&w, SimBoard::default_facts())
            .with_reset_reason(ResetReason::Watchdog)
            .provisioned(DeviceId::new([7; 8]), "p", "d", "n1");
        assert_eq!(b.reset_reason(), ResetReason::Watchdog);
        assert_eq!(b.identity().unwrap().deployment, "d");
        assert_eq!(b.identity().unwrap().node, "n1");
        assert_eq!(b.facts().adc_input_max_mv, 3300);
        let mut st = b.storage();
        st.write("k", b"abc").unwrap();
        let mut buf = [0u8; 2];
        assert_eq!(st.read("k", &mut buf), Err(StorageError::NoRoom));
        let mut buf = [0u8; 8];
        assert_eq!(st.read("k", &mut buf), Ok(Some(3)));
        assert_eq!(&buf[..3], b"abc");
        assert_eq!(st.read("missing", &mut buf), Ok(None));
        assert_eq!(w.stored("k"), Some(b"abc".to_vec()));
        assert!(SimBoard::new(&w, SimBoard::default_facts())
            .identity()
            .is_none());
    }

    #[test]
    fn i2c_and_serial_record_and_answer() {
        let w = World::new();
        w.declare("bus0", Kind::I2c).declare("uart", Kind::Serial);
        w.feed_i2c(0x62, &[0xAB, 0xCD]);
        w.feed_serial("uart", b"hi");
        let mut b = SimBoard::new(&w, SimBoard::default_facts());
        let mut i2c = b.i2c("bus0").unwrap();
        let mut ser = b.serial("uart").unwrap();
        let out = poll_n(
            async move {
                let mut got = [0u8; 2];
                i2c.write_read(0x62, &[0x10], &mut got).await.unwrap();
                let mut s = [0u8; 4];
                let n = ser.read(&mut s).await.unwrap();
                (got, s[..n].to_vec())
            },
            2,
        )
        .unwrap();
        assert_eq!(out.0, [0xAB, 0xCD]);
        assert_eq!(out.1, b"hi");
        assert_eq!(w.i2c_written(), vec![(0x62, vec![0x10])]);
    }

    #[test]
    fn a_single_wire_line_reads_what_the_device_presents_and_low_when_held() {
        use fiducial_board::Wires;
        let w = World::new();
        w.script_wire("dq", &[false, true, false]);
        let mut b = SimBoard::new(&w, SimBoard::default_facts());
        let mut dq = b.wire("dq").unwrap();
        let mut busy = b.busy_delay();
        dq.set_low().unwrap();
        embedded_hal::delay::DelayNs::delay_us(&mut busy, 480);
        assert!(dq.is_low().unwrap(), "held low by the program");
        dq.set_high().unwrap();
        assert!(
            dq.is_low().unwrap(),
            "released: the scripted device pulls it low"
        );
        assert!(dq.is_high().unwrap());
        assert!(dq.is_low().unwrap());
        assert!(
            dq.is_high().unwrap(),
            "after the script the pull-up holds it high"
        );
        assert_eq!(w.wire_pulls("dq"), 1);
        assert_eq!(w.busy_us(), 480);
        assert!(matches!(b.wire("other"), Err(NotDeclared(Kind::Wire))));
    }

    #[test]
    fn the_simulated_network_connects_when_up_records_and_delivers() {
        use fiducial_board::net::{Connect, Mqtt, NetError, Network, Will};
        let w = World::new();
        let mut b = SimBoard::new(&w, SimBoard::default_facts());
        assert_eq!(b.utc_s(), None);
        w.set_utc_s(1_800_000_000);
        assert_eq!(b.utc_s(), Some(1_800_000_000));
        let with = Connect {
            will: Will {
                topic: "p/n/online",
                payload: &[0],
                retain: true,
            },
            keep_alive_s: 30,
        };
        let mut net = b.network();
        assert!(matches!(
            poll_n(net.connect(with), 2),
            Some(Err(NetError::Unavailable))
        ));
        w.set_network_up(true);
        let mut session = poll_n(net.connect(with), 2).unwrap().unwrap();
        assert_eq!(w.connects()[0].will_topic, "p/n/online");
        assert!(poll_n(session.publish("p/n/stanje", &[1, 2], false), 2)
            .unwrap()
            .is_ok());
        assert_eq!(w.published()[0].payload, vec![1, 2]);
        assert!(poll_n(session.subscribe("p/n/nalog"), 2).unwrap().is_ok());
        assert_eq!(w.subscriptions(), vec!["p/n/nalog".to_string()]);
        let (mut t, mut p) = ([0u8; 32], [0u8; 32]);
        assert!(
            poll_n(session.next(&mut t, &mut p), 3).is_none(),
            "waits for a message"
        );
        w.deliver("p/n/nalog", &[9]);
        let got = poll_n(session.next(&mut t, &mut p), 3).unwrap().unwrap();
        assert_eq!(
            (&t[..got.topic_len], &p[..got.payload_len]),
            (&b"p/n/nalog"[..], &[9u8][..])
        );
    }
}
