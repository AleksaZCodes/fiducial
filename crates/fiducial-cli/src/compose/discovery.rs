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
}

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
    Ok(Some(Discovery {
        bus: b.id.clone(),
        order: b.discovery.clone(),
        product,
        deployment,
        broker_port,
        mdns,
        dns,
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

    #[test]
    fn labels() {
        assert!(is_label("noark-1"));
        assert!(!is_label("-a") && !is_label("A") && !is_label("a.b") && !is_label(""));
    }
}
