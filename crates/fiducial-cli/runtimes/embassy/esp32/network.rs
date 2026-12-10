//! The node's link to its broker under the `embassy` runtime: Wi-Fi from
//! `esp-radio`, an `embassy-net` stack, TLS from `embedded-tls` pinned to the
//! provisioned CA, and the MQTT 3.1.1 client in `fiducial_board::mqtt`. Derived
//! with the runner; do not edit.
//!
//! The order the ways are tried in and the delays between reconnects are
//! `fiducial_board::net`, which every runtime shares; this file is the transport.
//!
//! What this runtime does not do, by design of its parts: the `public` way (MQTT
//! over WebSocket, validated against the public roots) is not built, so a node that
//! must be reached from the internet runs on `esp-idf`; the `last-known` endpoint
//! is remembered until the next reset, not across one; the clock is not set, so
//! the certificate's dates are not checked (the chain, signature and the CA are).

extern crate alloc;

use alloc::boxed::Box;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::mem::ManuallyDrop;

use embassy_executor::Spawner;
use embassy_futures::select::{select, Either};
use embassy_net::dns::DnsQueryType;
use embassy_net::tcp::TcpSocket;
use embassy_net::{Config as NetConfig, IpAddress, IpEndpoint, Runner, Stack, StackResources};
use embassy_time::{Duration, Timer};
use embedded_tls::pki::CertVerifier;
use embedded_tls::{
    Aes128GcmSha256, Certificate, CryptoProvider, NoClock, TlsConfig, TlsConnection, TlsContext,
    TlsVerifier,
};
use esp_hal::peripherals::WIFI;
use esp_hal::rng::Rng;
use esp_radio::wifi::sta::StationConfig;
use esp_radio::wifi::{
    AuthenticationMethodConfig, Config as WifiConfig, Interface, Password, Ssid, WifiController,
};
use fiducial_board::config::{self, Config};
use fiducial_board::mqtt::{Client, Credentials};
use fiducial_board::net::{
    dns_names, Connect, Incoming, Mqtt, NetError, Network, Provisioned, Target,
};
use fiducial_board::pem;
use static_cell::StaticCell;

/// How long joining the network, and each way, may take.
const LINK_WAIT: Duration = Duration::from_secs(25);
const WAY_WAIT: Duration = Duration::from_secs(12);
/// The most Wi-Fi networks a node knows: `wifi.ssid`, then `wifi.2.ssid` and so on.
const NETWORKS: usize = 4;
/// The largest CA certificate (DER) a node holds.
const CA_MAX: usize = 1536;
/// A TLS record, as the TLS stack must be able to read one.
const TLS_READ: usize = 16_640;
const TLS_WRITE: usize = 2_048;
const SOCKET_BUF: usize = 2_048;

/// What the board hands the network: the pieces that can be taken once.
pub struct Parts {
    pub wifi: WIFI<'static>,
    pub rng: Rng,
    pub spawner: Spawner,
}

type Device = Interface;

static RESOURCES: StaticCell<StackResources<6>> = StaticCell::new();

#[embassy_executor::task]
async fn net_task(mut runner: Runner<'static, Device>) -> ! {
    runner.run().await
}

/// Keeps the link up: join the networks in order, and again when it drops.
#[embassy_executor::task]
async fn wifi_task(mut ctl: WifiController<'static>, nets: Vec<(String, String)>) {
    let mut i = 0usize;
    loop {
        let Some((ssid, pass)) = nets.get(i % nets.len().max(1)) else {
            Timer::after(Duration::from_secs(60)).await;
            continue;
        };
        i += 1;
        let auth = match Password::try_from(pass.as_str()) {
            Ok(p) if !pass.is_empty() => AuthenticationMethodConfig::Wpa2Personal(p),
            Ok(_) => AuthenticationMethodConfig::Open,
            Err(_) => {
                Timer::after(Duration::from_secs(5)).await;
                continue;
            }
        };
        let Ok(ssid) = Ssid::try_from(ssid.as_str()) else {
            Timer::after(Duration::from_secs(5)).await;
            continue;
        };
        let station = StationConfig::default()
            .with_ssid(ssid)
            .with_authentication(auth);
        if ctl.set_config(&WifiConfig::Station(station)).is_err() {
            Timer::after(Duration::from_secs(5)).await;
            continue;
        }
        match ctl.connect_async().await {
            Ok(_) => {
                // Up until the access point drops it; then the next network.
                let _ = ctl.wait_for_disconnect_async().await;
                Timer::after(Duration::from_secs(1)).await;
            }
            Err(_) => Timer::after(Duration::from_secs(5)).await,
        }
    }
}

pub struct EspNetwork {
    parts: Option<Parts>,
    region: Vec<u8>,
    stack: Option<Stack<'static>>,
    rng: Option<Rng>,
    last: Option<(IpAddress, u16, String)>,
}

impl EspNetwork {
    pub fn new(parts: Parts, region: &[u8]) -> Self {
        Self {
            parts: Some(parts),
            region: region.to_vec(),
            stack: None,
            rng: None,
            last: None,
        }
    }

    /// A network that was already handed out: it says so.
    pub fn unavailable() -> Self {
        Self {
            parts: None,
            region: Vec::new(),
            stack: None,
            rng: None,
            last: None,
        }
    }

    fn networks(&self) -> Vec<(String, String)> {
        let Ok(cfg) = Config::parse(&self.region) else {
            return Vec::new();
        };
        let mut v = Vec::new();
        for i in 1..=NETWORKS {
            let (s, p) = if i == 1 {
                ("wifi.ssid".to_string(), "wifi.password".to_string())
            } else {
                (alloc::format!("wifi.{i}.ssid"), alloc::format!("wifi.{i}.password"))
            };
            if let Some(ssid) = cfg.text(&s) {
                v.push((ssid.to_string(), cfg.text(&p).unwrap_or("").to_string()));
            }
        }
        v
    }

    /// Start the radio and the stack, once; then wait for an address.
    async fn link(&mut self) -> Result<Stack<'static>, NetError> {
        if self.stack.is_none() {
            let parts = self.parts.take().ok_or(NetError::Unavailable)?;
            let nets = self.networks();
            if nets.is_empty() {
                return Err(NetError::NoLink);
            }
            let ctl = WifiController::new(parts.wifi, Default::default())
                .map_err(|_| NetError::NoLink)?;
            let rng = parts.rng;
            let seed = u64::from(rng.random()) << 32 | u64::from(rng.random());
            let (stack, runner) = embassy_net::new(
                Interface::station(),
                NetConfig::dhcpv4(Default::default()),
                RESOURCES.init(StackResources::new()),
                seed,
            );
            parts
                .spawner
                .spawn(net_task(runner).map_err(|_| NetError::NoLink)?);
            parts
                .spawner
                .spawn(wifi_task(ctl, nets).map_err(|_| NetError::NoLink)?);
            self.stack = Some(stack);
            self.rng = Some(rng);
        }
        let stack = self.stack.ok_or(NetError::Unavailable)?;
        match select(stack.wait_config_up(), Timer::after(LINK_WAIT)).await {
            Either::First(()) => Ok(stack),
            Either::Second(()) => Err(NetError::NoLink),
        }
    }
}

/// An endpoint to try: an address and a port.
struct Endpoint {
    addr: IpAddress,
    port: u16,
    /// The name the certificate must carry.
    name: String,
}

/// The endpoints the ways lead to, in the order declared.
async fn endpoints(
    stack: Stack<'static>,
    prov: &Provisioned<'_>,
    last: Option<(IpAddress, u16, String)>,
) -> Vec<Endpoint> {
    let mut v = Vec::new();
    for c in prov.candidates() {
        match c.target {
            Target::Address(hp) => {
                if let Some((host, port)) = hp.rsplit_once(':') {
                    if let Ok(port) = port.parse() {
                        for addr in resolve(stack, host).await {
                            v.push(Endpoint {
                                addr,
                                port,
                                name: host.to_string(),
                            });
                        }
                    }
                }
            }
            Target::Mdns(name) => {
                for addr in resolve(stack, name).await {
                    v.push(Endpoint {
                        addr,
                        port: prov.port,
                        name: name.to_string(),
                    });
                }
            }
            Target::Dns(names) => {
                for n in dns_names(names) {
                    for addr in resolve(stack, n).await {
                        v.push(Endpoint {
                            addr,
                            port: prov.port,
                            name: n.to_string(),
                        });
                    }
                }
            }
            // The WebSocket way is not built on this runtime.
            Target::Public(_) => {}
            Target::LastKnown => {
                if let Some((addr, port, name)) = &last {
                    v.push(Endpoint {
                        addr: *addr,
                        port: *port,
                        name: name.clone(),
                    });
                }
            }
        }
    }
    v
}

/// An address literal as it is, a name through DNS (and `.local` through mDNS).
async fn resolve(stack: Stack<'static>, host: &str) -> Vec<IpAddress> {
    if let Ok(ip) = host.parse::<core::net::Ipv4Addr>() {
        return alloc::vec![IpAddress::Ipv4(ip)];
    }
    match select(stack.dns_query(host, DnsQueryType::A), Timer::after(WAY_WAIT)).await {
        Either::First(Ok(a)) => a.into_iter().collect(),
        _ => Vec::new(),
    }
}

/// The TLS stack's cryptography: a random source, and a verifier that checks the
/// server's chain to the provisioned CA. The node presents no certificate of its
/// own: the broker authenticates it by its user name and password.
struct Provider<'a> {
    rng: CryptoRng,
    verifier: CertVerifier<'a, Aes128GcmSha256, NoClock, 4096>,
}


/// `esp-hal`'s generator is a true random source while the radio is on, which it
/// is whenever this runs; it only lacks the marker trait the TLS stack asks for.
struct CryptoRng(Rng);

impl rand_core::RngCore for CryptoRng {
    fn next_u32(&mut self) -> u32 {
        self.0.random()
    }
    fn next_u64(&mut self) -> u64 {
        u64::from(self.0.random()) << 32 | u64::from(self.0.random())
    }
    fn fill_bytes(&mut self, dest: &mut [u8]) {
        self.0.read(dest);
    }
    fn try_fill_bytes(&mut self, dest: &mut [u8]) -> Result<(), rand_core::Error> {
        self.0.read(dest);
        Ok(())
    }
}
impl rand_core::CryptoRng for CryptoRng {}

impl CryptoProvider for Provider<'_> {
    type CipherSuite = Aes128GcmSha256;
    type Signature = [u8; 0];

    fn rng(&mut self) -> impl embedded_tls::CryptoRngCore {
        &mut self.rng
    }

    fn verifier(&mut self) -> Result<&mut impl TlsVerifier<Aes128GcmSha256>, embedded_tls::TlsError> {
        Ok(&mut self.verifier)
    }
}

/// The buffers one session needs, on the heap while it lives.
struct Buffers {
    rx: [u8; SOCKET_BUF],
    tx: [u8; SOCKET_BUF],
    tls_read: [u8; TLS_READ],
    tls_write: [u8; TLS_WRITE],
    ca: [u8; CA_MAX],
}

type Tls = TlsConnection<'static, TcpSocket<'static>, Aes128GcmSha256>;

/// An open MQTT session. It owns its buffers: the connection borrows them for as
/// long as it lives, so they are freed after it, in `Drop`.
pub struct EspSession {
    client: ManuallyDrop<Client<Tls>>,
    buffers: *mut Buffers,
}

// SAFETY: the session is made and used on the executor's one core, like the ADC.
unsafe impl Send for EspSession {}

impl Drop for EspSession {
    fn drop(&mut self) {
        // SAFETY: `client` is dropped exactly once, before the buffers it borrows
        // are freed, and `buffers` came from `Box::into_raw` in `open`.
        unsafe {
            ManuallyDrop::drop(&mut self.client);
            drop(Box::from_raw(self.buffers));
        }
    }
}

impl Mqtt for EspSession {
    async fn publish(&mut self, topic: &str, payload: &[u8], retain: bool) -> Result<(), NetError> {
        self.client.publish(topic, payload, retain).await
    }
    async fn subscribe(&mut self, filter: &str) -> Result<(), NetError> {
        self.client.subscribe(filter).await
    }
    async fn next(&mut self, topic: &mut [u8], payload: &mut [u8]) -> Result<Incoming, NetError> {
        self.client.next(topic, payload).await
    }
}

/// Connect, secure and open one session on `ep`.
async fn open(
    stack: Stack<'static>,
    ep: &Endpoint,
    ca_pem: &[u8],
    cred: Credentials<'_>,
    with: Connect<'_>,
    rng: Rng,
) -> Result<EspSession, NetError> {
    let raw = Box::into_raw(Box::new(Buffers {
        rx: [0; SOCKET_BUF],
        tx: [0; SOCKET_BUF],
        tls_read: [0; TLS_READ],
        tls_write: [0; TLS_WRITE],
        ca: [0; CA_MAX],
    }));
    // SAFETY: `raw` is unique and lives until the session (or this function on an
    // error) frees it; the borrows below end before it is freed.
    let b: &'static mut Buffers = unsafe { &mut *raw };
    let free = |raw: *mut Buffers| {
        // SAFETY: reached only when no connection borrowing the buffers exists.
        drop(unsafe { Box::from_raw(raw) });
    };
    let Some(ca_len) = pem::to_der(ca_pem, &mut b.ca) else {
        free(raw);
        return Err(NetError::NoBroker);
    };
    let Buffers {
        rx,
        tx,
        tls_read,
        tls_write,
        ca,
    } = b;
    let mut socket = TcpSocket::new(stack, rx, tx);
    // Without a keep-alive in MQTT, the link's own notices a dead broker.
    socket.set_keep_alive(Some(Duration::from_secs(20)));
    socket.set_timeout(Some(Duration::from_secs(60)));
    let connected = select(
        socket.connect(IpEndpoint::new(ep.addr, ep.port)),
        Timer::after(WAY_WAIT),
    )
    .await;
    if !matches!(connected, Either::First(Ok(()))) {
        // The socket borrows the buffers: it goes before they do.
        drop(socket);
        free(raw);
        return Err(NetError::NoBroker);
    }
    let ca_der: &'static [u8] = &ca[..ca_len];
    // The certificate must chain to the provisioned CA and carry the name this way
    // reached the broker by (its mDNS name, a DNS name, or the host of `address`):
    // names find a machine, and the CA decides whether it is the right one.
    let config = TlsConfig::new().with_server_name(&ep.name);
    let mut tls: Tls = TlsConnection::new(socket, tls_read, tls_write);
    let provider = Provider {
        rng: CryptoRng(rng),
        verifier: CertVerifier::new(Certificate::X509(ca_der)),
    };
    let opened = select(
        tls.open(TlsContext::new(&config, provider)),
        Timer::after(WAY_WAIT),
    )
    .await;
    if !matches!(opened, Either::First(Ok(()))) {
        drop(tls);
        free(raw);
        return Err(NetError::NoBroker);
    }
    match Client::connect(tls, cred, with).await {
        Ok(client) => Ok(EspSession {
            client: ManuallyDrop::new(client),
            buffers: raw,
        }),
        Err(e) => {
            free(raw);
            Err(e)
        }
    }
}

/// The bus a node was provisioned for: the one that has a way list.
fn bus_of<'a>(cfg: &Config<'a>) -> Option<&'a str> {
    cfg.iter().find_map(|(k, _)| {
        let rest = k.strip_prefix("mqtt.")?;
        rest.strip_suffix(".discovery")
    })
}

impl Network for EspNetwork {
    type Session = EspSession;

    async fn connect(&mut self, with: Connect<'_>) -> Result<EspSession, NetError> {
        let stack = self.link().await?;
        let rng = self.rng.clone().ok_or(NetError::Unavailable)?;
        let region = self.region.clone();
        let cfg = Config::parse(&region).map_err(|_| NetError::NoBroker)?;
        let bus = bus_of(&cfg).ok_or(NetError::NoBroker)?;
        let prov = Provisioned::read(&cfg, bus).ok_or(NetError::NoBroker)?;
        let key = |f: &str| alloc::format!("mqtt.{bus}.{f}");
        let user = cfg.text(&key("username")).unwrap_or("");
        let pass = cfg.get(&key("password")).unwrap_or(&[]);
        let ca = cfg.get(&key("ca")).ok_or(NetError::NoBroker)?;
        let device = cfg
            .get(config::KEY_DEVICE)
            .map(hex)
            .unwrap_or_else(|| "fiducial".to_string());
        let cred = Credentials {
            client_id: &device,
            username: user,
            password: pass,
        };
        let mut result = Err(NetError::NoBroker);
        for ep in endpoints(stack, &prov, self.last.clone()).await {
            match open(stack, &ep, ca, cred, with, rng.clone()).await {
                Ok(s) => {
                    self.last = Some((ep.addr, ep.port, ep.name.clone()));
                    return Ok(s);
                }
                // A broker that refuses the credential is the answer, not a reason
                // to try another way with it.
                Err(NetError::Refused) => return Err(NetError::Refused),
                Err(e) => result = Err(e),
            }
        }
        result
    }
}

fn hex(id: &[u8]) -> String {
    use core::fmt::Write;
    let mut s = String::new();
    for b in id {
        let _ = write!(s, "{b:02x}");
    }
    s
}
