//! How a node finds the broker: the deploy target's half of `[[bus]] discovery`.
//!
//! A node resolves the list in order and accepts an endpoint only when its
//! product and deployment match what was provisioned and its certificate
//! chains to the provisioned CA — names find a machine, identity decides.
//!
//! - `mdns`: an Avahi daemon in its own container, on the host network, with its
//!   own host name, so the machine's hostname is never touched and several
//!   machines all called `raspberrypi` never collide. It advertises
//!   `_mqtt._tcp` with the product and deployment in the TXT record.
//! - `dns`: a small service that keeps the declared LAN names pointing at the
//!   machine's current LAN address, through the `dns` adapter contract.
//! - `last-known`: the node's own memory; nothing is derived here.
//!
//! mDNS host names are one label, so a second deployment is
//! `<deployment>-<slug>.local`, not `<deployment>.<slug>.local`.

use anyhow::{bail, Result};

use crate::config::{Config, Reach};
use crate::topology::Bus;

use super::Service;

#[derive(Debug, Clone)]
pub struct Discovery {
    pub bus: String,
    pub order: Vec<String>,
    pub product: String,
    pub deployment: String,
    pub broker_port: u16,
    /// The mDNS host name, e.g. `noark-pametna-skola.local`.
    pub mdns: Option<String>,
    /// The names `dns` keeps current: the declared LAN hosts that are not `.local`.
    pub dns: Vec<String>,
    /// The `address` way's `host:port`, as declared.
    pub address: Option<String>,
    /// The `public` way's `wss://` URL, from the public host it names.
    pub public: Option<String>,
    /// The host name inside `public`, which Caddy answers `/mqtt` on.
    pub public_host: Option<String>,
}

impl Discovery {
    /// Whether a node on the local network can reach the broker's own port: any
    /// way but `public` and `last-known` points at it. Without one, the port is
    /// not published on the host at all.
    pub fn direct(&self) -> bool {
        self.order
            .iter()
            .any(|w| matches!(w.as_str(), "address" | "mdns" | "dns"))
    }
}

/// The port of Mosquitto's WebSocket listener. It is never published on the host:
/// only Caddy, on the Compose network, reaches it.
pub const WS_PORT: u16 = 9001;

/// The path the broker's WebSocket listener is served on, behind the public host.
pub const WS_PATH: &str = "/mqtt";

pub const AVAHI_CONF: &str = "deploy/avahi/avahi-daemon.conf";
pub const AVAHI_SERVICE: &str = "deploy/avahi/mqtt.service";
pub const DNS_SCRIPT: &str = "deploy/dns/update.sh";

fn is_label(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 63
        && !s.starts_with('-')
        && !s.ends_with('-')
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

pub fn deployment_of(config: &Config) -> String {
    if config.deploy.deployment.is_empty() {
        config.product.name.clone()
    } else {
        config.deploy.deployment.clone()
    }
}

/// The deploy target's discovery, or `None` when no bus declares any.
pub fn plan(
    config: &Config,
    bus: Option<&Bus>,
    lan_hosts: &[String],
    broker_port: u16,
) -> Result<Option<Discovery>> {
    let deployment = deployment_of(config);
    if !config.deploy.deployment.is_empty() && !is_label(&deployment) {
        bail!(
            "fid-compose: [deploy] deployment = \"{deployment}\" must be a DNS label: lower-case \
             letters, digits and `-`, at most 63, not starting or ending with `-`."
        );
    }
    let Some(b) = bus.filter(|b| !b.discovery.is_empty()) else {
        return Ok(None);
    };
    let product = config.product.name.clone();
    let mdns = if b.discovery.iter().any(|d| d == "mdns") {
        let label = if deployment == product {
            product.clone()
        } else {
            format!("{deployment}-{product}")
        };
        if !is_label(&label) {
            bail!(
                "fid-compose: bus `{}` lists `mdns`, and `{label}` is not a valid mDNS name \
                 (one DNS label). Name the product or [deploy] deployment in lower-case \
                 letters, digits and `-`.",
                b.id
            );
        }
        Some(format!("{label}.local"))
    } else {
        None
    };
    let dns = if b.discovery.iter().any(|d| d == "dns") {
        if config.adapters.get("dns").unwrap_or("none") == "none" {
            bail!(
                "fid-compose: bus `{}` lists `dns` discovery, but [adapters] dns is none. \
                 Select an implementation (cloudflare), or take `dns` out of the list.",
                b.id
            );
        }
        let names: Vec<String> = lan_hosts
            .iter()
            .filter(|n| !n.ends_with(".local"))
            .cloned()
            .collect();
        if names.is_empty() {
            bail!(
                "fid-compose: bus `{}` lists `dns` discovery, and no host with reach = \"lan\" \
                 has a domain name (every one ends in .local). Declare one, e.g. \
                 `lan.{product}.<your domain>`, or take `dns` out of the list.",
                b.id
            );
        }
        names
    } else {
        Vec::new()
    };
    let public = match (&b.public, b.discovery.iter().any(|d| d == "public")) {
        (Some(id), true) => {
            let Some(h) = config.hosts.get(id) else {
                bail!(
                    "fid-compose: bus `{}` lists `public` with `public = \"{id}\"`, and [hosts] \
                     declares no `{id}`. Declare it with reach = \"public\", or name another host.",
                    b.id
                );
            };
            if h.reach() != Reach::Public {
                bail!(
                    "fid-compose: bus `{}` names host `{id}` as its `public` way, and that host's \
                     reach is not \"public\", so the internet cannot reach it.",
                    b.id
                );
            }
            if h.name().starts_with("*.") {
                bail!(
                    "fid-compose: bus `{}` names host `{id}` as its `public` way, and `{}` is a \
                     wildcard: a node needs one name to connect to.",
                    b.id,
                    h.name()
                );
            }
            Some(h.name().to_string())
        }
        _ => None,
    };
    let public_host = public.clone();
    let public = public.map(|h| format!("wss://{h}{WS_PATH}"));
    Ok(Some(Discovery {
        bus: b.id.clone(),
        order: b.discovery.clone(),
        product,
        deployment,
        broker_port,
        mdns,
        dns,
        address: b.address.clone(),
        public,
        public_host,
    }))
}

/// The declared hosts whose reach is `lan`, by name.
pub fn lan_hosts(config: &Config) -> Vec<String> {
    config
        .hosts
        .values()
        .filter(|h| h.reach() == Reach::Lan)
        .map(|h| h.name().to_string())
        .collect()
}

pub fn services(d: &Discovery) -> Vec<Service> {
    let mut v = Vec::new();
    if d.mdns.is_some() {
        v.push(Service {
            name: "avahi".into(),
            image: "ydkn/avahi:latest".into(),
            platform: None,
            ports: Vec::new(),
            environment: Vec::new(),
            volumes: vec![
                "./avahi/avahi-daemon.conf:/etc/avahi/avahi-daemon.conf:ro".into(),
                "./avahi/mqtt.service:/etc/avahi/services/mqtt.service:ro".into(),
            ],
            depends_on: Vec::new(),
            healthcheck: None,
            extra: String::new(),
            command: None,
            labels: vec![("fiducial.discovery".into(), "mdns".into())],
            host_network: true,
        });
    }
    if !d.dns.is_empty() {
        v.push(Service {
            name: "dns".into(),
            image: "alpine:3".into(),
            platform: None,
            ports: Vec::new(),
            environment: Vec::new(),
            volumes: vec!["./dns/update.sh:/update.sh:ro".into()],
            depends_on: Vec::new(),
            healthcheck: None,
            extra: "      # Secrets, never written here — set them in deploy/.env:\n      CLOUDFLARE_API_TOKEN: ${CLOUDFLARE_API_TOKEN}\n      CLOUDFLARE_ZONE_ID: ${CLOUDFLARE_ZONE_ID}\n".into(),
            command: Some("sh /update.sh".into()),
            labels: vec![("fiducial.discovery".into(), "dns".into())],
            host_network: true,
        });
    }
    v
}

pub fn render_avahi_conf(d: &Discovery) -> String {
    let label = d
        .mdns
        .as_deref()
        .and_then(|n| n.strip_suffix(".local"))
        .unwrap_or("");
    format!(
        "# {}\n[server]\nhost-name={label}\ndomain-name=local\nuse-ipv4=yes\nuse-ipv6=no\n\n[publish]\npublish-addresses=yes\npublish-hinfo=no\npublish-workstation=no\n\n[reflector]\n\n[rlimits]\n",
        super::HEADER
    )
}

pub fn render_avahi_service(d: &Discovery) -> String {
    format!(
        "<?xml version=\"1.0\" standalone='no'?>\n<!-- {} -->\n<!DOCTYPE service-group SYSTEM \"avahi-service.dtd\">\n<service-group>\n  <name>{} ({})</name>\n  <service>\n    <type>_mqtt._tcp</type>\n    <port>{}</port>\n    <txt-record>product={}</txt-record>\n    <txt-record>deployment={}</txt-record>\n  </service>\n</service-group>\n",
        super::HEADER,
        d.product,
        d.deployment,
        d.broker_port,
        d.product,
        d.deployment
    )
}

pub fn render_dns_script(d: &Discovery) -> String {
    let names = d.dns.join(" ");
    format!(
        r#"#!/bin/sh
# {header}
# Keeps each name pointing at this machine's current LAN address.
set -eu
NAMES="{names}"
apk add --no-cache curl jq >/dev/null
api=https://api.cloudflare.com/client/v4/zones/$CLOUDFLARE_ZONE_ID/dns_records
auth="Authorization: Bearer $CLOUDFLARE_API_TOKEN"
while true; do
  ip=$(ip route get 1.1.1.1 2>/dev/null | sed -n 's/.* src \([0-9.]*\).*/\1/p')
  if [ -n "$ip" ]; then
    for name in $NAMES; do
      id=$(curl -fsS -H "$auth" "$api?type=A&name=$name" | jq -r '.result[0].id // empty')
      body=$(jq -n --arg n "$name" --arg ip "$ip" '{{type:"A",name:$n,content:$ip,ttl:120,proxied:false}}')
      if [ -n "$id" ]; then
        curl -fsS -X PUT -H "$auth" -H 'Content-Type: application/json' --data "$body" "$api/$id" >/dev/null
      else
        curl -fsS -X POST -H "$auth" -H 'Content-Type: application/json' --data "$body" "$api" >/dev/null
      fi
    done
  fi
  sleep 300
done
"#,
        header = super::HEADER,
        names = names
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(hosts: &str) -> Config {
        toml::from_str(&format!(
            "[product]\nname = \"noark\"\nversion = \"0.1.0\"\n\n[adapters]\ndeploy = \"compose\"\n{hosts}"
        ))
        .unwrap()
    }

    fn bus(extra: &str) -> Bus {
        let t: crate::topology::Topology = toml::from_str(&format!(
            "[[system]]\nid = \"s\"\nnodes = [\"n\"]\n[[node]]\nid = \"n\"\nkind = \"host\"\n\
             [[bus]]\nid = \"b\"\ntype = \"ip\"\nprotocol = \"mqtt\"\nbroker = \"n\"\nconnect = [\"n.eth0\"]\n{extra}"
        ))
        .unwrap();
        t.bus.into_iter().next().unwrap()
    }

    #[test]
    fn the_address_and_public_ways_carry_their_targets() {
        let c = config("\n[hosts.main]\nname = \"pi.example.org\"\nreach = \"public\"\n");
        let b = bus("discovery = [\"address\", \"public\"]\naddress = \"10.42.0.1:8883\"\npublic = \"main\"\n");
        let d = plan(&c, Some(&b), &[], 8883).unwrap().unwrap();
        assert_eq!(d.address.as_deref(), Some("10.42.0.1:8883"));
        assert_eq!(d.public.as_deref(), Some("wss://pi.example.org/mqtt"));
    }

    #[test]
    fn a_public_way_needs_a_public_named_host() {
        let b = bus("discovery = [\"public\"]\npublic = \"main\"\n");
        let none = plan(&config(""), Some(&b), &[], 8883)
            .unwrap_err()
            .to_string();
        assert!(none.contains("declares no `main`"), "{none}");
        let lan = config("\n[hosts.main]\nname = \"pi.local\"\nreach = \"lan\"\n");
        let e = plan(&lan, Some(&b), &[], 8883).unwrap_err().to_string();
        assert!(e.contains("not \"public\""), "{e}");
        let wild = config("\n[hosts.main]\nname = \"*.example.org\"\nreach = \"public\"\n");
        let e = plan(&wild, Some(&b), &[], 8883).unwrap_err().to_string();
        assert!(e.contains("wildcard"), "{e}");
    }

    #[test]
    fn labels() {
        assert!(is_label("noark-1"));
        assert!(!is_label("-a") && !is_label("A") && !is_label("a.b") && !is_label(""));
    }
}

/// The machine's own Wi-Fi network: a NetworkManager hotspot, derived.
#[derive(Debug, Clone)]
pub struct AccessPoint {
    pub ssid: String,
    /// `10.42.0.1/24`: the machine's address on its own network.
    pub address: String,
    pub interface: String,
}

pub const ACCESS_POINT_SCRIPT: &str = "deploy/access-point/install.sh";
/// The secret the install script reads; named by `fid doctor`, never written.
pub const ACCESS_POINT_SECRET: &str = "ACCESS_POINT_PASSPHRASE";

fn ap_address_ok(a: &str) -> bool {
    let Some((ip, len)) = a.split_once('/') else {
        return false;
    };
    ip.parse::<std::net::Ipv4Addr>().is_ok()
        && len.parse::<u8>().is_ok_and(|n| (8..=30).contains(&n))
}

/// The access point `[deploy] access_point` declares, checked.
pub fn access_point(config: &Config) -> Result<Option<AccessPoint>> {
    let d = &config.deploy;
    if d.access_point.is_empty() {
        for (set, name) in [
            (!d.access_point_address.is_empty(), "access_point_address"),
            (
                !d.access_point_interface.is_empty(),
                "access_point_interface",
            ),
        ] {
            if set {
                bail!("fid-compose: [deploy] {name} is set without [deploy] access_point.");
            }
        }
        return Ok(None);
    }
    // An SSID is 1 to 32 bytes; spaces are legal, control characters and quotes
    // would break the script that carries it.
    if d.access_point.len() > 32
        || d.access_point
            .chars()
            .any(|c| c.is_control() || matches!(c, '"' | '\'' | '\\' | '`' | '$'))
    {
        bail!(
            "fid-compose: [deploy] access_point = \"{}\" must be 1 to 32 bytes with no quotes, \
             backslash, backtick, dollar sign or control characters.",
            d.access_point
        );
    }
    let address = if d.access_point_address.is_empty() {
        "10.42.0.1/24".to_string()
    } else {
        d.access_point_address.clone()
    };
    if !ap_address_ok(&address) {
        bail!(
            "fid-compose: [deploy] access_point_address = \"{address}\" must be an IPv4 \
             address and prefix length, such as `10.42.0.1/24`."
        );
    }
    let interface = if d.access_point_interface.is_empty() {
        "wlan0".to_string()
    } else {
        d.access_point_interface.clone()
    };
    if !is_ifname(&interface) {
        bail!(
            "fid-compose: [deploy] access_point_interface = \"{interface}\" is not an interface \
             name (letters, digits, `-`, `_`, `.`; at most 15)."
        );
    }
    Ok(Some(AccessPoint {
        ssid: d.access_point.clone(),
        address,
        interface,
    }))
}

fn is_ifname(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 15
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// The script that makes the machine a Wi-Fi network. NetworkManager's `shared`
/// mode runs the access point, a DHCP server and NAT out of the machine's other
/// connection, so nodes get an address and, if the machine has a route out, one
/// too. Run it once, as root, on the machine; it is idempotent.
pub fn render_access_point(a: &AccessPoint) -> String {
    format!(
        r#"#!/bin/sh
# {header}
# Makes this machine a Wi-Fi network named "{ssid}" at {address}, so nodes join it
# and find the broker at that address. Run as root, once; it can be run again.
#   ACCESS_POINT_PASSPHRASE='<8 to 63 characters>' sh deploy/access-point/install.sh
set -eu
: "${{{secret}:?set {secret}: the network's passphrase, 8 to 63 characters}}"
case ${{#{secret}}} in
  [89]|[1-5][0-9]|6[0-3]) ;;
  *) echo "{secret} must be 8 to 63 characters" >&2; exit 1 ;;
esac
command -v nmcli >/dev/null || {{ echo "NetworkManager (nmcli) is required" >&2; exit 1; }}
name="fiducial-ap"
nmcli -t -f NAME connection show | grep -qx "$name" && nmcli connection delete "$name" >/dev/null
nmcli connection add type wifi ifname "{interface}" con-name "$name" autoconnect yes ssid "{ssid}"   802-11-wireless.mode ap 802-11-wireless.band bg   ipv4.method shared ipv4.addresses "{address}"   wifi-sec.key-mgmt wpa-psk wifi-sec.psk "${secret}" >/dev/null
nmcli connection up "$name"
echo "access point "{ssid}" is up at {address}"
"#,
        header = super::HEADER,
        ssid = a.ssid,
        address = a.address,
        interface = a.interface,
        secret = ACCESS_POINT_SECRET,
    )
}
