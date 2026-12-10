//! The node's link to its broker under the `esp-idf` runtime: Wi-Fi, SNTP, and an
//! MQTT 3.1.1 session found through the ways `fid provision` wrote. Derived with
//! the runner; do not edit.
//!
//! The order the ways are tried in, what each one points at, and the reconnect
//! delays are `fiducial_board::net`, which every runtime shares; this file is the
//! transport only: `esp-idf-svc`'s Wi-Fi, its mDNS and DNS, and its MQTT client
//! (TCP+TLS for the direct ways, WebSocket over TLS for `public`).

use std::time::Duration;

use embassy_futures::select::{select, Either};
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::modem::Modem;
use esp_idf_svc::mqtt::client::{
    EspAsyncMqttClient, EspAsyncMqttConnection, EventPayload, LwtConfiguration,
    MqttClientConfiguration, QoS,
};
use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs, NvsDefault};
use esp_idf_svc::sntp::EspSntp;
use esp_idf_svc::sys;
use esp_idf_svc::timer::EspTaskTimerService;
use esp_idf_svc::tls::X509;
use esp_idf_svc::wifi::{AsyncWifi, AuthMethod, ClientConfiguration, Configuration, EspWifi};
use fiducial_board::config::{self, Config};
use fiducial_board::net::{
    dns_names, Candidate, Connect, Incoming, Mqtt, NetError, Network, Provisioned, Target, Way,
};

/// How long one way may take to answer before the next is tried.
const WAY_TIMEOUT: Duration = Duration::from_secs(10);
/// How long joining one Wi-Fi network may take.
const JOIN_TIMEOUT: Duration = Duration::from_secs(20);
/// The most Wi-Fi networks a node knows: `wifi.ssid`, then `wifi.2.ssid` and so on.
const NETWORKS: usize = 4;

/// What the board hands the network: the pieces that can be taken once.
pub struct Parts {
    pub modem: Modem<'static>,
    pub sysloop: EspSystemEventLoop,
    pub nvs: EspDefaultNvsPartition,
    pub timers: EspTaskTimerService,
}

pub struct IdfNetwork {
    parts: Option<Parts>,
    region: Vec<u8>,
    wifi: Option<AsyncWifi<EspWifi<'static>>>,
    sntp: Option<EspSntp<'static>>,
    last: Option<EspNvs<NvsDefault>>,
}

impl IdfNetwork {
    pub fn new(parts: Parts, region: &[u8]) -> Self {
        let last = EspNvs::new(parts.nvs.clone(), "fid_net", true).ok();
        Self {
            parts: Some(parts),
            region: region.to_vec(),
            wifi: None,
            sntp: None,
            last,
        }
    }

    /// A network that was already handed out: it says so.
    pub fn unavailable() -> Self {
        Self {
            parts: None,
            region: Vec::new(),
            wifi: None,
            sntp: None,
            last: None,
        }
    }

    fn config(&self) -> Option<Config<'_>> {
        Config::parse(&self.region).ok()
    }

    /// The Wi-Fi networks the node was given, in order.
    fn networks(&self) -> Vec<(String, String)> {
        let Some(cfg) = self.config() else {
            return Vec::new();
        };
        let mut v = Vec::new();
        for i in 1..=NETWORKS {
            let (s, p) = if i == 1 {
                ("wifi.ssid".to_string(), "wifi.password".to_string())
            } else {
                (format!("wifi.{i}.ssid"), format!("wifi.{i}.password"))
            };
            if let Some(ssid) = cfg.text(&s) {
                v.push((ssid.to_string(), cfg.text(&p).unwrap_or("").to_string()));
            }
        }
        v
    }

    /// Join the first Wi-Fi network that answers.
    async fn join(&mut self) -> Result<(), NetError> {
        if self.wifi.is_none() {
            let parts = self.parts.take().ok_or(NetError::Unavailable)?;
            let driver = EspWifi::new(parts.modem, parts.sysloop.clone(), Some(parts.nvs))
                .map_err(|_| NetError::NoLink)?;
            self.wifi = Some(
                AsyncWifi::wrap(driver, parts.sysloop, parts.timers)
                    .map_err(|_| NetError::NoLink)?,
            );
        }
        let networks = self.networks();
        let wifi = self.wifi.as_mut().ok_or(NetError::Unavailable)?;
        if wifi.is_connected().unwrap_or(false) {
            return Ok(());
        }
        for (ssid, password) in networks {
            let Ok(ssid) = ssid.as_str().try_into() else {
                continue;
            };
            let Ok(pass) = password.as_str().try_into() else {
                continue;
            };
            let auth = if password.is_empty() {
                AuthMethod::None
            } else {
                AuthMethod::WPA2Personal
            };
            let conf = Configuration::Client(ClientConfiguration {
                ssid,
                password: pass,
                auth_method: auth,
                ..Default::default()
            });
            if wifi.set_configuration(&conf).is_err() {
                continue;
            }
            let up = async {
                if !wifi.is_started().unwrap_or(false) {
                    wifi.start().await?;
                }
                wifi.connect().await?;
                wifi.wait_netif_up().await
            };
            if let Either::First(Ok(())) =
                select(up, sleep(JOIN_TIMEOUT)).await
            {
                if self.sntp.is_none() {
                    // Keeps the clock right once there is a route out; it resyncs
                    // hourly by default.
                    self.sntp = EspSntp::new_default().ok();
                }
                return Ok(());
            }
            let _ = wifi.disconnect().await;
        }
        Err(NetError::NoLink)
    }
}

async fn sleep(d: Duration) {
    // A task-timer wait that wakes the executor, so the rest of the program runs.
    if let Ok(timers) = EspTaskTimerService::new() {
        if let Ok(mut t) = timers.timer_async() {
            let _ = t.after(d).await;
        }
    }
}

/// A broker endpoint to try: where to connect, and how to trust it.
struct Endpoint {
    url: String,
    /// The certificate chain must lead to the provisioned CA (true), or to a root
    /// in the public bundle (false).
    pinned: bool,
    /// The certificate's name is not the address connected to (an mDNS address).
    skip_name_check: bool,
}

impl Network for IdfNetwork {
    type Session = IdfSession;

    async fn connect(&mut self, with: Connect<'_>) -> Result<IdfSession, NetError> {
        self.join().await?;
        let region = self.region.clone();
        let cfg = Config::parse(&region).map_err(|_| NetError::NoBroker)?;
        let bus = bus_of(&cfg).ok_or(NetError::NoBroker)?;
        let prov = Provisioned::read(&cfg, bus).ok_or(NetError::NoBroker)?;
        let key = |f: &str| format!("mqtt.{bus}.{f}");
        let user = cfg.text(&key("username")).unwrap_or("");
        let pass = cfg.text(&key("password")).unwrap_or("");
        let ca = cfg.get(&key("ca")).map(pem_until_nul);
        let device = cfg
            .get(config::KEY_DEVICE)
            .map(hex)
            .unwrap_or_else(|| "fiducial".to_string());

        let last = self.last_endpoint();
        for ep in endpoints(&prov, last.as_deref()) {
            let mut conf = MqttClientConfiguration {
                client_id: Some(&device),
                username: (!user.is_empty()).then_some(user),
                password: (!pass.is_empty()).then_some(pass),
                keep_alive_interval: Some(Duration::from_secs(with.keep_alive_s as u64)),
                lwt: Some(LwtConfiguration {
                    topic: with.will.topic,
                    payload: with.will.payload,
                    qos: QoS::AtLeastOnce,
                    retain: with.will.retain,
                }),
                skip_cert_common_name_check: ep.skip_name_check,
                // The client reconnects by itself; the program learns of a drop
                // from the session and starts over through the ways.
                reconnect_timeout: None,
                ..Default::default()
            };
            if ep.pinned {
                match ca {
                    Some(c) => conf.server_certificate = Some(X509::pem_until_nul(c)),
                    None => continue,
                }
            } else {
                conf.crt_bundle_attach = Some(sys::esp_crt_bundle_attach);
            }
            let Ok((client, mut conn)) = EspAsyncMqttClient::new(&ep.url, &conf) else {
                continue;
            };
            let up = async {
                loop {
                    match conn.next().await {
                        Ok(e) => match e.payload() {
                            EventPayload::Connected(_) => return Ok(()),
                            EventPayload::Error(_) | EventPayload::Disconnected => {
                                return Err(NetError::Refused)
                            }
                            _ => {}
                        },
                        Err(_) => return Err(NetError::Lost),
                    }
                }
            };
            if let Either::First(Ok(())) = select(up, sleep(WAY_TIMEOUT)).await {
                self.remember(&ep.url);
                return Ok(IdfSession { client, conn });
            }
        }
        Err(NetError::NoBroker)
    }
}

impl IdfNetwork {
    fn last_endpoint(&self) -> Option<String> {
        let nvs = self.last.as_ref()?;
        let mut buf = [0u8; 160];
        nvs.get_str("last", &mut buf).ok().flatten().map(str::to_string)
    }

    fn remember(&mut self, url: &str) {
        if let Some(nvs) = self.last.as_mut() {
            let _ = nvs.set_str("last", url);
        }
    }
}

/// The endpoints the ways lead to, in the order declared. `last` is the
/// `last-known` way's memory; an endpoint that came from it is pinned unless it
/// is a `wss` URL.
fn endpoints(prov: &Provisioned<'_>, last: Option<&str>) -> Vec<Endpoint> {
    let mut v = Vec::new();
    for Candidate { way, target } in prov.candidates() {
        match target {
            Target::Address(hp) => v.push(Endpoint {
                url: format!("mqtts://{hp}"),
                pinned: true,
                skip_name_check: true,
            }),
            Target::Mdns(name) => {
                if let Some(ip) = resolve_mdns(name) {
                    v.push(Endpoint {
                        url: format!("mqtts://{ip}:{}", prov.port),
                        pinned: true,
                        // The certificate names the product, not an address.
                        skip_name_check: true,
                    });
                }
            }
            Target::Dns(names) => {
                for n in dns_names(names) {
                    v.push(Endpoint {
                        url: format!("mqtts://{n}:{}", prov.port),
                        pinned: true,
                        skip_name_check: false,
                    });
                }
            }
            Target::Public(url) => v.push(Endpoint {
                url: url.to_string(),
                pinned: false,
                skip_name_check: false,
            }),
            Target::LastKnown => {
                if let Some(u) = last {
                    v.push(Endpoint {
                        url: u.to_string(),
                        pinned: !u.starts_with("wss://"),
                        skip_name_check: !u.starts_with("wss://"),
                    });
                }
            }
        }
        let _ = way;
    }
    v
}

/// The address an mDNS name answers with. The component is built in only for a
/// unit whose buses list the `mdns` way; without it the way has no answer, and
/// the next is tried.
#[cfg(any(esp_idf_comp_mdns_enabled, esp_idf_comp_espressif__mdns_enabled))]
fn resolve_mdns(name: &str) -> Option<std::net::Ipv4Addr> {
    let host = name.strip_suffix(".local").unwrap_or(name);
    let mdns = esp_idf_svc::mdns::EspMdns::take().ok()?;
    mdns.query_a(host, Duration::from_secs(3)).ok()
}

#[cfg(not(any(esp_idf_comp_mdns_enabled, esp_idf_comp_espressif__mdns_enabled)))]
fn resolve_mdns(_: &str) -> Option<std::net::Ipv4Addr> {
    None
}

/// The bus a node was provisioned for: the one that has a way list.
fn bus_of<'a>(cfg: &Config<'a>) -> Option<&'a str> {
    cfg.iter().find_map(|(k, _)| {
        k.strip_prefix("mqtt.")
            .and_then(|r| r.strip_suffix(".discovery"))
    })
}

/// A PEM certificate with the NUL the TLS library wants after it, kept for the
/// life of the program.
fn pem_until_nul(pem: &[u8]) -> &'static [u8] {
    let mut v = pem.to_vec();
    if v.last() != Some(&0) {
        v.push(0);
    }
    Box::leak(v.into_boxed_slice())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub struct IdfSession {
    client: EspAsyncMqttClient,
    conn: EspAsyncMqttConnection,
}

impl Mqtt for IdfSession {
    async fn publish(&mut self, topic: &str, payload: &[u8], retain: bool) -> Result<(), NetError> {
        self.client
            .publish(topic, QoS::AtMostOnce, retain, payload)
            .await
            .map(|_| ())
            .map_err(|_| NetError::Lost)
    }

    async fn subscribe(&mut self, filter: &str) -> Result<(), NetError> {
        self.client
            .subscribe(filter, QoS::AtLeastOnce)
            .await
            .map(|_| ())
            .map_err(|_| NetError::Lost)
    }

    async fn next(&mut self, topic: &mut [u8], payload: &mut [u8]) -> Result<Incoming, NetError> {
        loop {
            let event = self.conn.next().await.map_err(|_| NetError::Lost)?;
            match event.payload() {
                EventPayload::Received {
                    topic: Some(t),
                    data,
                    ..
                } => {
                    if t.len() > topic.len() || data.len() > payload.len() {
                        return Err(NetError::TooLarge);
                    }
                    topic[..t.len()].copy_from_slice(t.as_bytes());
                    payload[..data.len()].copy_from_slice(data);
                    return Ok(Incoming {
                        topic_len: t.len(),
                        payload_len: data.len(),
                    });
                }
                EventPayload::Disconnected | EventPayload::Error(_) => return Err(NetError::Lost),
                _ => {}
            }
        }
    }
}
