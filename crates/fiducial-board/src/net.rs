//! The node's network: how it finds the broker and what it does once it has.
//!
//! What a node knows about the broker is *ways*, in order, never an address
//! typed into firmware: `fid provision` writes the list and the names each way
//! uses (see the address-space and node-network specs), and a runtime turns a
//! [`Candidate`] into a connection with its own transport. Everything that is
//! decision rather than transport lives here once, so it is tested once on the
//! host and is the same on every runtime: the order, which ways have data, the
//! rule for accepting an endpoint, the backoff, and the keys.
//!
//! The ways, and the deployment each one is for:
//!
//! | Way | Target | For |
//! |---|---|---|
//! | `address` | a declared `host:port` | the Pi's own access point; a routed LAN with no DNS |
//! | `mdns` | a `.local` name | one LAN |
//! | `dns` | names that resolve | several LANs behind routers |
//! | `public` | a `wss://` URL | the internet, through the tunnel |
//! | `last-known` | what worked before | everything, tried when nothing else answers |
//!
//! Names find a machine; identity decides. A candidate that answers is accepted
//! only by [`accepts`], and the transport adds the rest (the certificate chain,
//! the per-device credential).

/// One way to find the broker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// A declared `host:port`.
    Address,
    /// An mDNS name.
    Mdns,
    /// Names that resolve through DNS.
    Dns,
    /// A public `wss://` URL.
    Public,
    /// The endpoint that worked last time.
    LastKnown,
}

impl Way {
    /// The way spelled `name` in a declaration, `None` for an unknown one.
    pub fn parse(name: &str) -> Option<Way> {
        Some(match name {
            "address" => Way::Address,
            "mdns" => Way::Mdns,
            "dns" => Way::Dns,
            "public" => Way::Public,
            "last-known" => Way::LastKnown,
            _ => return None,
        })
    }

    /// The way's name in a declaration.
    pub fn name(self) -> &'static str {
        match self {
            Way::Address => "address",
            Way::Mdns => "mdns",
            Way::Dns => "dns",
            Way::Public => "public",
            Way::LastKnown => "last-known",
        }
    }
}

/// What a way points at, borrowed from the provisioned config.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target<'a> {
    /// `host:port`, connected to as it stands.
    Address(&'a str),
    /// A `.local` name, resolved by mDNS.
    Mdns(&'a str),
    /// A name, resolved by DNS.
    Dns(&'a str),
    /// A `wss://` URL.
    Public(&'a str),
    /// The runtime's own memory of the last good endpoint.
    LastKnown,
}

/// A way and where it leads: one thing to try.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Candidate<'a> {
    /// The way.
    pub way: Way,
    /// Where it leads.
    pub target: Target<'a>,
}

impl Candidate<'_> {
    /// Whether the connection to this candidate is TLS-pinned to the
    /// provisioned CA (`true`), or validated against the public roots and the
    /// host name (`false`, only the `public` way).
    pub fn pinned(&self) -> bool {
        !matches!(self.way, Way::Public)
    }
}

/// What `fid provision` wrote about reaching one bus's broker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Provisioned<'a> {
    /// The ways, comma separated, in order.
    pub ways: &'a str,
    /// The `address` way's `host:port`.
    pub address: Option<&'a str>,
    /// The `mdns` way's name.
    pub mdns: Option<&'a str>,
    /// The `dns` way's names, comma separated.
    pub dns: Option<&'a str>,
    /// The `public` way's URL.
    pub public: Option<&'a str>,
    /// The broker's TLS port on the direct ways; 8883 where none was written.
    pub port: u16,
}

/// The port a broker listens on when nothing says otherwise.
pub const DEFAULT_PORT: u16 = 8883;

/// A small fixed-size text buffer for building a key without an allocator.
struct Key {
    buf: [u8; 96],
    len: usize,
}

impl core::fmt::Write for Key {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let b = s.as_bytes();
        if self.len + b.len() > self.buf.len() {
            return Err(core::fmt::Error);
        }
        self.buf[self.len..self.len + b.len()].copy_from_slice(b);
        self.len += b.len();
        Ok(())
    }
}

impl Key {
    fn of(bus: &str, field: &str) -> Option<Key> {
        use core::fmt::Write;
        let mut k = Key {
            buf: [0; 96],
            len: 0,
        };
        write!(k, "mqtt.{bus}.{field}").ok()?;
        Some(k)
    }
    fn as_str(&self) -> &str {
        // Only `&str` pieces were written.
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }
}

impl<'a> Provisioned<'a> {
    /// What the region says about the bus `bus`; `None` when it lists no ways.
    pub fn read(cfg: &crate::config::Config<'a>, bus: &str) -> Option<Provisioned<'a>> {
        let get = |field: &str| {
            let k = Key::of(bus, field)?;
            cfg.text(k.as_str())
        };
        let ways = get("discovery")?;
        Some(Provisioned {
            ways,
            address: get("address"),
            mdns: get("mdns"),
            dns: get("dns"),
            public: get("public"),
            port: get("port")
                .and_then(|p| p.parse().ok())
                .unwrap_or(DEFAULT_PORT),
        })
    }

    /// The things to try, in the order declared. A way with no data behind it,
    /// or one this crate does not know, is skipped rather than guessed at; the
    /// declaration is checked when it is derived, so this only happens when a
    /// newer `fid` provisioned an older firmware.
    pub fn candidates(&self) -> impl Iterator<Item = Candidate<'a>> + '_ {
        self.ways.split(',').filter_map(move |w| {
            let way = Way::parse(w.trim())?;
            let target = match way {
                Way::Address => Target::Address(self.address?),
                Way::Mdns => Target::Mdns(self.mdns?),
                Way::Public => Target::Public(self.public?),
                Way::LastKnown => Target::LastKnown,
                // A `dns` way carries several names; `names` walks them.
                Way::Dns => Target::Dns(self.dns?),
            };
            Some(Candidate { way, target })
        })
    }
}

/// The names a `dns` target holds, one at a time.
pub fn dns_names(target: &str) -> impl Iterator<Item = &str> {
    target.split(',').map(str::trim).filter(|n| !n.is_empty())
}

/// What an endpoint says about itself (the TXT record of an mDNS answer, or the
/// retained announcement on the broker).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Announcement<'a> {
    /// The product it serves.
    pub product: &'a str,
    /// The deployment it belongs to.
    pub deployment: &'a str,
}

/// Whether a node provisioned for `product` and `deployment` should accept an
/// endpoint announcing itself as `a`. Both must match exactly: two machines of
/// the same product on one LAN are two deployments, and a node belongs to one.
pub fn accepts(product: &str, deployment: &str, a: &Announcement<'_>) -> bool {
    a.product == product && a.deployment == deployment
}

/// Reconnect delays: 1 s, doubling to 30 s, and back to 1 s after a success.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Backoff {
    next_s: u16,
}

impl Backoff {
    /// The shortest delay.
    pub const MIN_S: u16 = 1;
    /// The longest delay.
    pub const MAX_S: u16 = 30;

    /// A fresh backoff.
    pub const fn new() -> Self {
        Backoff {
            next_s: Self::MIN_S,
        }
    }

    /// How long to wait before the next attempt, in seconds; the one after is
    /// twice as long up to the limit.
    pub fn failed(&mut self) -> u16 {
        let now = self.next_s;
        self.next_s = (self.next_s * 2).min(Self::MAX_S);
        now
    }

    /// A connection was made.
    pub fn succeeded(&mut self) {
        self.next_s = Self::MIN_S;
    }
}

impl Default for Backoff {
    fn default() -> Self {
        Self::new()
    }
}

/// Why the network did not do what was asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetError {
    /// This board has no network (no radio, or a runtime without a stack).
    Unavailable,
    /// No Wi-Fi network was joined.
    NoLink,
    /// Every way was tried and none answered and proved itself.
    NoBroker,
    /// The broker refused the credential.
    Refused,
    /// The connection dropped or the broker said something this client cannot read.
    Lost,
    /// A buffer was too small for a topic or a payload.
    TooLarge,
}

/// The message a broker publishes for a node that disappears.
#[derive(Debug, Clone, Copy)]
pub struct Will<'a> {
    /// Topic.
    pub topic: &'a str,
    /// Payload.
    pub payload: &'a [u8],
    /// Whether the broker keeps it.
    pub retain: bool,
}

/// What a session is opened with.
#[derive(Debug, Clone, Copy)]
pub struct Connect<'a> {
    /// The will, published by the broker if the node vanishes.
    pub will: Will<'a>,
    /// Keep-alive in seconds.
    pub keep_alive_s: u16,
}

/// A message that arrived: how much of the caller's buffers it filled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Incoming {
    /// Bytes of topic.
    pub topic_len: usize,
    /// Bytes of payload.
    pub payload_len: usize,
}

/// An MQTT 3.1.1 session.
#[allow(async_fn_in_trait)]
pub trait Mqtt {
    /// Publish `payload` on `topic`, at most once.
    async fn publish(&mut self, topic: &str, payload: &[u8], retain: bool) -> Result<(), NetError>;
    /// Subscribe to `filter`.
    async fn subscribe(&mut self, filter: &str) -> Result<(), NetError>;
    /// The next message from a subscription, written into the buffers.
    ///
    /// A program that must do other work while it waits drops this future (a
    /// `select` against a timer). Whether that loses a message is the runtime's:
    /// `esp-idf` reads from a queue, so it does not; the byte-stream client in
    /// [`crate::mqtt`] reads a packet at a time and does, so a program on it
    /// reconnects after a timeout instead.
    async fn next(&mut self, topic: &mut [u8], payload: &mut [u8]) -> Result<Incoming, NetError>;
}

/// A node's link to its broker.
#[allow(async_fn_in_trait)]
pub trait Network {
    /// The session type.
    type Session: Mqtt;
    /// Join the link, find the broker through the provisioned ways, connect with
    /// the provisioned credential and return the session. Every failure is an
    /// error the program can retry after [`Backoff::failed`] seconds; it must
    /// never stop the program's local work.
    async fn connect(&mut self, with: Connect<'_>) -> Result<Self::Session, NetError>;
}

/// The network of a board that has none.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoNetwork;

/// The session of a board that has no network: it never exists.
#[derive(Debug, Clone, Copy)]
pub struct NoSession;

impl Mqtt for NoSession {
    async fn publish(&mut self, _: &str, _: &[u8], _: bool) -> Result<(), NetError> {
        Err(NetError::Unavailable)
    }
    async fn subscribe(&mut self, _: &str) -> Result<(), NetError> {
        Err(NetError::Unavailable)
    }
    async fn next(&mut self, _: &mut [u8], _: &mut [u8]) -> Result<Incoming, NetError> {
        Err(NetError::Unavailable)
    }
}

impl Network for NoNetwork {
    type Session = NoSession;
    async fn connect(&mut self, _: Connect<'_>) -> Result<NoSession, NetError> {
        Err(NetError::Unavailable)
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::config::{encode, Config};
    use std::vec::Vec;

    fn region(entries: &[(&str, &[u8])]) -> [u8; 512] {
        let mut b = [0xFFu8; 512];
        encode(entries, &mut b).unwrap();
        b
    }

    fn c(way: Way, target: Target<'_>) -> Candidate<'_> {
        Candidate { way, target }
    }

    #[test]
    fn the_ways_come_back_in_the_order_declared_with_their_data() {
        let bytes = region(&[
            ("mqtt.lan.discovery", b"address,mdns,dns,public,last-known"),
            ("mqtt.lan.address", b"10.42.0.1:8883"),
            ("mqtt.lan.mdns", b"pi.local"),
            ("mqtt.lan.dns", b"a.example.org, b.example.org"),
            ("mqtt.lan.public", b"wss://pi.example.org/mqtt"),
            ("mqtt.lan.port", b"8884"),
        ]);
        let cfg = Config::parse(&bytes).unwrap();
        let p = Provisioned::read(&cfg, "lan").unwrap();
        assert_eq!(p.port, 8884);
        let got: Vec<_> = p.candidates().collect();
        assert_eq!(
            got,
            [
                c(Way::Address, Target::Address("10.42.0.1:8883")),
                c(Way::Mdns, Target::Mdns("pi.local")),
                c(Way::Dns, Target::Dns("a.example.org, b.example.org")),
                c(Way::Public, Target::Public("wss://pi.example.org/mqtt")),
                c(Way::LastKnown, Target::LastKnown),
            ]
        );
        let names: Vec<_> = dns_names("a.example.org, b.example.org").collect();
        assert_eq!(names, ["a.example.org", "b.example.org"]);
    }

    #[test]
    fn a_way_with_no_data_is_skipped_and_an_unknown_way_too() {
        let bytes = region(&[
            ("mqtt.lan.discovery", b"address,carrier-pigeon,mdns"),
            ("mqtt.lan.mdns", b"pi.local"),
        ]);
        let cfg = Config::parse(&bytes).unwrap();
        let p = Provisioned::read(&cfg, "lan").unwrap();
        assert_eq!(p.port, DEFAULT_PORT);
        let got: Vec<_> = p.candidates().collect();
        assert_eq!(got, [c(Way::Mdns, Target::Mdns("pi.local"))]);
    }

    #[test]
    fn a_bus_with_no_ways_reads_as_none() {
        let bytes = region(&[("device", b"12345678")]);
        let cfg = Config::parse(&bytes).unwrap();
        assert!(Provisioned::read(&cfg, "lan").is_none());
    }

    #[test]
    fn only_the_public_way_is_validated_against_the_public_roots() {
        assert!(c(Way::Mdns, Target::Mdns("a.local")).pinned());
        assert!(c(Way::Address, Target::Address("10.0.0.1:8883")).pinned());
        assert!(!c(Way::Public, Target::Public("wss://x/mqtt")).pinned());
    }

    #[test]
    fn an_endpoint_is_accepted_only_for_the_product_and_deployment_provisioned() {
        let a = Announcement {
            product: "noark",
            deployment: "school",
        };
        assert!(accepts("noark", "school", &a));
        assert!(!accepts("noark", "lab", &a));
        assert!(!accepts("other", "school", &a));
    }

    #[test]
    fn the_backoff_doubles_to_thirty_seconds_and_resets_after_a_success() {
        let mut b = Backoff::new();
        let seq: [u16; 7] = core::array::from_fn(|_| b.failed());
        assert_eq!(seq, [1, 2, 4, 8, 16, 30, 30]);
        b.succeeded();
        assert_eq!(b.failed(), 1);
    }

    #[test]
    fn every_way_name_round_trips() {
        for w in [
            Way::Address,
            Way::Mdns,
            Way::Dns,
            Way::Public,
            Way::LastKnown,
        ] {
            assert_eq!(Way::parse(w.name()), Some(w));
        }
        assert_eq!(Way::parse("carrier-pigeon"), None);
    }

    #[test]
    fn a_board_with_no_network_says_so() {
        use core::future::Future;
        use core::pin::pin;
        use core::task::{Context, Poll, Waker};
        let mut n = NoNetwork;
        let mut f = pin!(n.connect(Connect {
            will: Will {
                topic: "t",
                payload: b"offline",
                retain: true,
            },
            keep_alive_s: 30,
        }));
        let mut cx = Context::from_waker(Waker::noop());
        let Poll::Ready(r) = f.as_mut().poll(&mut cx) else {
            panic!("a board with no network answers at once")
        };
        assert_eq!(r.err(), Some(NetError::Unavailable));
    }
}
