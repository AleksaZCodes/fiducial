//! The `fid-compose` pipeline: the self-hosted deploy, derived.
//!
//! `[adapters] deploy = "compose"` ships a product to one Linux host running
//! Docker Compose, with no vendor account and no required internet. What runs
//! is already declared, so the file is derived rather than written a second
//! time (`docs/specs/2026-11-01-a-self-hosted-target.md`).
//!
//! **A list of services, from several sources.** Nothing here is specific to one
//! kind of product:
//!
//! - **apps** — each app of each host node in `topology.toml`, when there is one
//!   (without a topology, one service named `server`);
//! - **the broker** — Mosquitto, only when the topology declares a bus with a
//!   `broker`; this is the building-controller use case, and what makes the
//!   broker's config and topic ACL derivable;
//! - **the model server** — Ollama, when `[adapters] ai = "ollama"`;
//! - **declared services** — `[[deploy.services]]`: a database, a cache, a
//!   worker, anything with an image.
//!
//! Caddy proxies one of them (`[deploy] proxy`, default the first app).
//!
//! Outputs, all derived and gated by `fid derive --check`:
//!
//! - `deploy/compose.yaml` and `deploy/Caddyfile`, always;
//! - `deploy/mosquitto/mosquitto.conf` and `deploy/mosquitto/acl`, when there is
//!   a broker.
//!
//! **What the ACL is derived from.** Each topic in the topology has a direction
//! (`up`: a device publishes; `down`: the server publishes and the device
//! reads; `will`: the broker publishes on a device's behalf). A device may only
//! touch its own subtree, `<product>/<device>/<topic>`, which is `can()`'s rule
//! that a device may always act on itself and nothing else. The server may read
//! every device's `up` topics and write its `down` topics. Grants a product
//! stores beyond that are runtime data and are not enumerated here.

mod discovery;
mod space;

use std::collections::BTreeSet;
use std::path::Path;

use anyhow::{bail, Result};

use crate::config::{ComposeService, Config};
use crate::topology::{Direction, NodeKind, Topology};

/// The port the proxied service listens on unless `[deploy] proxy_port` says so.
pub const DEFAULT_PORT: u16 = 8080;

/// Files this pipeline can derive, relative to the product root.
pub const OUTPUTS: [&str; 4] = [
    "deploy/compose.yaml",
    "deploy/Caddyfile",
    "deploy/mosquitto/mosquitto.conf",
    "deploy/mosquitto/acl",
];

/// The outputs every product gets; the broker's are added when there is one.
pub const ALWAYS: [&str; 2] = ["deploy/compose.yaml", "deploy/Caddyfile"];

/// One service in the Compose file.
pub struct Service {
    pub name: String,
    pub image: String,
    pub platform: Option<&'static str>,
    pub ports: Vec<String>,
    pub environment: Vec<(String, String)>,
    pub volumes: Vec<String>,
    pub depends_on: Vec<(String, &'static str)>,
    pub healthcheck: Option<String>,
    /// Extra lines, already indented, for what the generic fields cannot say.
    pub extra: String,
    pub command: Option<String>,
    pub labels: Vec<(String, String)>,
    /// `network_mode: host`, for a service that must see the machine's LAN.
    pub host_network: bool,
}

/// The facts the derivation reads, gathered once.
pub struct Plan {
    pub product: String,
    /// The host ports published for Caddy, so a machine that already holds 80
    /// and 443 can run the stack beside it.
    pub https_port: u16,
    pub http_port: u16,
    pub host: String,
    pub acme: bool,
    /// `[security] hsts_preload`, applied to the HSTS header on a public domain.
    pub preload: bool,
    /// `[brand] noindex = true`: every site sends `X-Robots-Tag: noindex, nofollow`.
    pub noindex: bool,
    /// The web app's static export, served by Caddy, and the prefix still
    /// proxied to the server.
    pub static_dir: Option<String>,
    pub api_prefix: String,
    pub services: Vec<Service>,
    pub proxy: String,
    pub proxy_port: u16,
    /// Hosts and mounts, when the product declares an address space: one site
    /// per host, in place of the single proxied site above.
    pub space: Option<space::SpacePlan>,
    /// The MQTT broker, when the topology declares one.
    pub broker: Option<Broker>,
    /// How nodes find the broker, when a bus declares it.
    pub discovery: Option<discovery::Discovery>,
    /// The machine's own Wi-Fi network, when `[deploy] access_point` names one.
    pub access_point: Option<discovery::AccessPoint>,
    pub devices: Vec<String>,
    pub topics: Vec<(String, Direction)>,
}

pub struct Broker {
    pub tls: bool,
}

/// `linux/arm64` or `linux/amd64`, from a free-text target triple.
fn platform(target: &str) -> Option<&'static str> {
    let t = target.to_ascii_lowercase();
    if t.contains("aarch64") || t.contains("arm64") {
        Some("linux/arm64")
    } else if t.contains("x86_64") || t.contains("amd64") {
        Some("linux/amd64")
    } else {
        None
    }
}

fn image_of(registry: &str, product: &str, app: &str) -> String {
    if registry.is_empty() {
        format!("{product}-{app}:latest")
    } else {
        format!("{}/{product}-{app}:latest", registry.trim_end_matches('/'))
    }
}

pub fn plan(config: &Config, t: Option<&Topology>) -> Result<Plan> {
    let vendor = config.adapters.get("deploy").unwrap_or("");
    if vendor != "compose" {
        bail!(
            "fid-compose: [adapters] deploy = \"{}\" — this executor derives the \
             self-hosted target. Set deploy = \"compose\", or remove \
             pipelines/deploy-compose.toml.",
            if vendor.is_empty() { "none" } else { vendor }
        );
    }
    let product = config.product.name.clone();
    let d = &config.deploy;
    let tls = match d.tls.as_str() {
        "" | "internal" => false,
        "acme" => true,
        other => bail!(
            "fid-compose: [deploy] tls = \"{other}\" is not a kind of certificate. \
             Known: internal (Caddy's own CA, for a LAN name; the default), acme (a \
             public domain)."
        ),
    };
    let host = if d.host.is_empty() {
        format!("{product}.local")
    } else {
        d.host.clone()
    };
    if tls && host.ends_with(".local") {
        bail!(
            "fid-compose: [deploy] tls = \"acme\" with host `{host}` — a `.local` name \
             cannot get a public certificate. Declare a public domain in [deploy] host, \
             or use tls = \"internal\"."
        );
    }

    let https_port = if d.https_port == 0 { 443 } else { d.https_port };
    let http_port = if d.http_port == 0 { 80 } else { d.http_port };
    let broker_port = if d.broker_port == 0 {
        8883
    } else {
        d.broker_port
    };
    for (a, an, b, bn) in [
        (https_port, "https_port", http_port, "http_port"),
        (https_port, "https_port", broker_port, "broker_port"),
        (http_port, "http_port", broker_port, "broker_port"),
    ] {
        if a == b {
            bail!(
                "fid-compose: [deploy] {an} and {bn} are both {a}. One host port cannot be \
                 published twice; give each its own."
            );
        }
    }
    if tls && (https_port != 443 || http_port != 80) {
        bail!(
            "fid-compose: [deploy] tls = \"acme\" with https_port = {https_port} and \
             http_port = {http_port} — a public certificate is proven over ports 443 and 80 \
             of the machine, which these do not publish. Keep 443 and 80, or use \
             tls = \"internal\"."
        );
    }

    let mut secrets: Vec<String> = Vec::new();
    if config.adapters.get("auth") == Some("native") {
        secrets.push("SESSION_SECRET".to_string());
    }
    if config.adapters.get("ai") == Some("openrouter") {
        secrets.push("OPENROUTER_API_KEY".to_string());
    }
    let broker = t
        .and_then(|t| t.bus.iter().find(|b| b.broker.is_some()))
        .map(|b| Broker { tls: b.tls });
    let ollama = config.adapters.get("ai") == Some("ollama");
    let sqlite = config.adapters.get("database") == Some("sqlite");

    // Apps: from the topology's host nodes, or one `server`.
    let mut apps: Vec<(String, Option<&'static str>)> = Vec::new();
    if let Some(t) = t {
        for n in t.node.iter().filter(|n| n.kind == NodeKind::Host) {
            let pf = n.target.as_deref().and_then(platform);
            for a in &n.apps {
                apps.push((a.clone(), pf));
            }
        }
    }
    if apps.is_empty() {
        apps.push(("server".to_string(), None));
    }
    let proxy = if d.proxy.is_empty() {
        apps[0].0.clone()
    } else {
        d.proxy.clone()
    };
    let proxy_port = if d.proxy_port == 0 {
        DEFAULT_PORT
    } else {
        d.proxy_port
    };

    let mut services: Vec<Service> = Vec::new();
    for (app, pf) in &apps {
        let mut env: Vec<(String, String)> = Vec::new();
        if sqlite {
            env.push(("DATABASE_PATH".into(), format!("/data/{app}.db")));
        }
        if broker.is_some() {
            env.push(("MQTT_URL".into(), "mqtts://mosquitto:8883".into()));
        }
        if ollama {
            let url = if config.ai.base_url.is_empty() {
                "http://ollama:11434/v1"
            } else {
                config.ai.base_url.as_str()
            };
            env.push(("AI_BASE_URL".into(), url.into()));
            env.push(("AI_MODEL".into(), config.ai.model.clone()));
        }
        let mut depends = Vec::new();
        if broker.is_some() {
            depends.push(("mosquitto".to_string(), "service_started"));
        }
        if ollama {
            depends.push(("ollama".to_string(), "service_started"));
        }
        let health = (*app == proxy)
            .then(|| format!("wget -q --spider http://127.0.0.1:{proxy_port}/healthz || exit 1"));
        // With an address space, a unit's trust decides what it shares: a shared
        // unit reads the product's secrets by their plain names; an isolated one
        // reads its own, named for it, so a cookie one signs the others cannot.
        let isolated = crate::address::Space::is_declared(config)
            && config.apps.get(app).is_some_and(|a| a.trust == "isolated");
        if crate::address::Space::is_declared(config) && config.apps.contains_key(app) {
            env.push((
                "APP_TRUST".into(),
                if isolated { "isolated" } else { "shared" }.into(),
            ));
        }
        let mut extra = String::new();
        if !secrets.is_empty() {
            extra.push_str("      # Secrets, never written here — set them in deploy/.env:\n");
            for name in &secrets {
                if isolated {
                    let own = format!("{name}_{}", app.to_ascii_uppercase().replace('-', "_"));
                    extra.push_str(&format!("      {name}: ${{{own}}}\n"));
                } else {
                    extra.push_str(&format!("      {name}: ${{{name}}}\n"));
                }
            }
        }
        services.push(Service {
            name: app.clone(),
            image: image_of(&d.registry, &product, app),
            platform: *pf,
            ports: Vec::new(),
            environment: env,
            volumes: vec![format!("{app}-data:/data")],
            depends_on: depends,
            healthcheck: health,
            extra,
            command: None,
            labels: Vec::new(),
            host_network: false,
        });
    }

    if broker.is_some() {
        services.push(Service {
            name: "mosquitto".into(),
            image: "eclipse-mosquitto:2".into(),
            platform: None,
            ports: vec![format!("{broker_port}:8883")],
            environment: Vec::new(),
            volumes: vec![
                "./mosquitto/mosquitto.conf:/mosquitto/config/mosquitto.conf:ro".into(),
                "./mosquitto/acl:/mosquitto/config/acl:ro".into(),
                // Provisioned per device at first flash; never in the repository.
                "./mosquitto/passwd:/mosquitto/config/passwd:ro".into(),
                "./certs:/mosquitto/certs:ro".into(),
                "mosquitto-data:/mosquitto/data".into(),
            ],
            depends_on: Vec::new(),
            healthcheck: Some(
                "mosquitto_sub -h localhost -p 1883 -t '$$SYS/broker/uptime' -C 1 -W 3 || exit 1"
                    .into(),
            ),
            extra: String::new(),
            command: None,
            labels: Vec::new(),
            host_network: false,
        });
    }
    if ollama {
        services.push(Service {
            name: "ollama".into(),
            image: "ollama/ollama:latest".into(),
            platform: None,
            ports: Vec::new(),
            environment: Vec::new(),
            volumes: vec!["ollama-models:/root/.ollama".into()],
            depends_on: Vec::new(),
            healthcheck: Some("ollama list || exit 1".into()),
            extra: String::new(),
            command: None,
            labels: Vec::new(),
            host_network: false,
        });
    }
    for x in &d.services {
        services.push(declared(x));
    }
    let mut seen = BTreeSet::new();
    for sv in &services {
        if !seen.insert(sv.name.clone()) {
            bail!(
                "fid-compose: service `{}` is declared twice — an app, the broker or Ollama \
                 already derives it, and [[deploy.services]] lists it again. Rename one.",
                sv.name
            );
        }
    }
    if !services.iter().any(|sv| sv.name == proxy) {
        bail!(
            "fid-compose: [deploy] proxy = \"{proxy}\" names no service. Services: {}.",
            services
                .iter()
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    for sv in &services {
        for (dep, _) in &sv.depends_on {
            if !services.iter().any(|o| &o.name == dep) {
                bail!(
                    "fid-compose: service `{}` depends_on `{dep}`, which is not a service.",
                    sv.name
                );
            }
        }
    }

    let tunnel = config.adapters.get("tunnel") == Some("cloudflare");
    let space = space::plan(config, &services, tunnel)?;
    if let Some(sp) = &space {
        let public: Vec<&str> = sp
            .sites
            .iter()
            .filter(|x| x.reach == crate::config::Reach::Public)
            .map(|x| x.name.as_str())
            .collect();
        if tunnel && !public.is_empty() {
            // Outbound only: no port is published for it. Which names it carries
            // is set where the tunnel is made (a token-managed tunnel); the label
            // records what this file expects, so adding or removing a public host
            // shows up here and in that host's Caddy site, and nowhere else.
            services.push(Service {
                name: "cloudflared".into(),
                image: "cloudflare/cloudflared:latest".into(),
                platform: None,
                ports: Vec::new(),
                environment: Vec::new(),
                volumes: Vec::new(),
                depends_on: vec![("caddy".to_string(), "service_started")],
                healthcheck: None,
                extra: "      # Secret, never written here — set it in deploy/.env:\n      TUNNEL_TOKEN: ${TUNNEL_TOKEN}\n".into(),
                command: Some("tunnel --no-autoupdate run".into()),
                labels: vec![("fiducial.public-hosts".into(), public.join(","))],
                host_network: false,
            });
        }
    }

    let lan = discovery::lan_hosts(config);
    let discovery = discovery::plan(
        config,
        t.and_then(|t| t.bus.iter().find(|b| b.broker.is_some())),
        &lan,
        broker_port,
    )?;
    if let Some(dv) = &discovery {
        services.extend(discovery::services(dv));
        // A broker only the tunnel reaches keeps its own port inside the network.
        if !dv.direct() {
            for sv in services.iter_mut().filter(|s| s.name == "mosquitto") {
                sv.ports.clear();
            }
        }
    }
    if let (Some(dv), None) = (&discovery, &space) {
        if let Some(h) = &dv.public_host {
            if *h != host {
                bail!(
                    "fid-compose: the `public` way names `{h}`, and the product is served on \
                     `{host}`. With one site, the broker's WebSocket route lives on that site: \
                     name it, or declare [hosts] so each host is its own site."
                );
            }
        }
    }

    let access_point = discovery::access_point(config)?;
    let devices = t
        .map(|t| {
            t.node
                .iter()
                .filter(|n| n.kind == NodeKind::Mcu)
                .map(|n| n.id.clone())
                .collect()
        })
        .unwrap_or_default();
    let topics = t
        .map(|t| {
            t.topics()
                .into_iter()
                .map(|x| (x.id, x.direction))
                .collect()
        })
        .unwrap_or_default();
    let static_dir = if d.static_dir.is_empty() {
        None
    } else {
        let dir = d.static_dir.trim_end_matches('/');
        if dir.starts_with('/') || dir.split('/').any(|c| c == "..") {
            bail!(
                "fid-compose: [deploy] static_dir = \"{}\" must be a path inside the product, \
                 relative to its root (e.g. apps/web/out).",
                d.static_dir
            );
        }
        Some(dir.to_string())
    };
    let api_prefix = if d.api_prefix.is_empty() {
        "/api".to_string()
    } else {
        d.api_prefix.trim_end_matches('/').to_string()
    };
    if !api_prefix.starts_with('/') {
        bail!(
            "fid-compose: [deploy] api_prefix = \"{}\" must start with `/`.",
            d.api_prefix
        );
    }
    Ok(Plan {
        product,
        https_port,
        http_port,
        host,
        acme: tls,
        preload: config.security.hsts_preload,
        noindex: config.brand.noindex,
        static_dir,
        api_prefix,
        services,
        proxy,
        proxy_port,
        space,
        broker,
        discovery,
        access_point,
        devices,
        topics,
    })
}

fn declared(x: &ComposeService) -> Service {
    let mut extra = String::new();
    if !x.secrets.is_empty() {
        extra.push_str("      # Secrets, never written here — set them in deploy/.env:\n");
        for name in &x.secrets {
            extra.push_str(&format!("      {name}: ${{{name}}}\n"));
        }
    }
    Service {
        name: x.name.clone(),
        image: x.image.clone(),
        platform: None,
        ports: x.ports.clone(),
        environment: x
            .environment
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        volumes: x.volumes.clone(),
        depends_on: x
            .depends_on
            .iter()
            .map(|d| (d.clone(), "service_started"))
            .collect(),
        healthcheck: (!x.healthcheck.is_empty()).then(|| x.healthcheck.clone()),
        extra,
        command: None,
        labels: Vec::new(),
        host_network: false,
    }
}

const HEADER: &str =
    "Derived by fid-compose from topology.toml, [adapters] and [deploy] — do not edit.";

/// A value that must stay one YAML scalar.
fn q(v: &str) -> String {
    format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\""))
}

pub fn render_compose(p: &Plan) -> String {
    let mut s = format!("# {HEADER}\nname: {}\n\nservices:\n", p.product);
    let mut named: BTreeSet<String> = BTreeSet::new();
    for (i, sv) in p.services.iter().enumerate() {
        if i > 0 {
            s.push('\n');
        }
        s.push_str(&format!("  {}:\n    image: {}\n", sv.name, sv.image));
        if let Some(pl) = sv.platform {
            s.push_str(&format!("    platform: {pl}\n"));
        }
        s.push_str("    restart: unless-stopped\n");
        if sv.host_network {
            s.push_str("    network_mode: host\n");
        }
        if !sv.ports.is_empty() {
            s.push_str("    ports:\n");
            for port in &sv.ports {
                s.push_str(&format!("      - {}\n", q(port)));
            }
        }
        if !sv.environment.is_empty() || !sv.extra.is_empty() {
            s.push_str("    environment:\n");
            for (k, v) in &sv.environment {
                s.push_str(&format!("      {k}: {}\n", q(v)));
            }
            s.push_str(&sv.extra);
        }
        if !sv.volumes.is_empty() {
            s.push_str("    volumes:\n");
            for v in &sv.volumes {
                if let Some((left, _)) = v.split_once(':') {
                    if !left.starts_with('.') && !left.starts_with('/') {
                        named.insert(left.to_string());
                    }
                }
                s.push_str(&format!("      - {v}\n"));
            }
        }
        if let Some(c) = &sv.command {
            s.push_str(&format!("    command: {}\n", q(c)));
        }
        if !sv.labels.is_empty() {
            s.push_str("    labels:\n");
            for (k, v) in &sv.labels {
                s.push_str(&format!("      {k}: {}\n", q(v)));
            }
        }
        if let Some(h) = &sv.healthcheck {
            s.push_str(&format!(
                "    healthcheck:\n      test: [\"CMD-SHELL\", {}]\n      interval: 30s\n      timeout: 5s\n      retries: 3\n",
                q(h)
            ));
        }
        if !sv.depends_on.is_empty() {
            s.push_str("    depends_on:\n");
            for (d, cond) in &sv.depends_on {
                s.push_str(&format!("      {d}:\n        condition: {cond}\n"));
            }
        }
    }
    s.push_str(&format!(
        "\n  caddy:\n    image: caddy:2\n    restart: unless-stopped\n    ports:\n      - \"{}:80\"\n      - \"{}:443\"\n    volumes:\n      - ./Caddyfile:/etc/caddy/Caddyfile:ro\n      - caddy-data:/data\n      - caddy-config:/config\n",
        p.http_port, p.https_port
    ));
    if let Some(dir) = &p.static_dir {
        // Relative to deploy/, where this file lives.
        s.push_str(&format!("      - ../{dir}:/srv/web:ro\n"));
    }
    if let Some(sp) = &p.space {
        for (unit, dir) in &sp.statics {
            s.push_str(&format!("      - ../{dir}:/srv/{unit}:ro\n"));
        }
    } else {
        s.push_str(&format!(
            "    depends_on:\n      {}:\n        condition: service_healthy\n",
            p.proxy
        ));
    }
    named.insert("caddy-data".into());
    named.insert("caddy-config".into());
    s.push_str("\nvolumes:\n");
    for v in &named {
        s.push_str(&format!("  {v}:\n"));
    }
    s
}

/// Where the broker's WebSocket listener is, when `host` is the public host that
/// serves `/mqtt` for the `public` way.
pub(crate) fn ws_route(p: &Plan, host: &str) -> Option<String> {
    let d = p.discovery.as_ref()?;
    (d.public_host.as_deref() == Some(host)).then(|| format!("mosquitto:{}", discovery::WS_PORT))
}

pub fn render_caddyfile(p: &Plan) -> String {
    if let Some(sp) = &p.space {
        return space::render_caddyfile(p, sp);
    }
    let tls = if p.acme {
        "    # A public domain: Caddy gets and renews a certificate itself.\n"
    } else {
        "    tls internal\n"
    };
    let mut s = format!("# {HEADER}\n");
    if p.https_port != 443 {
        // Caddy listens on 443 inside its container; the machine publishes it
        // elsewhere. Its own redirect would send people to 443, so it is
        // replaced by one that names the published port.
        s.push_str(&format!(
            "{{\n    auto_https disable_redirects\n}}\n\nhttp://{host} {{\n    redir https://{host}:{port}{{uri}} permanent\n}}\n\n",
            host = p.host,
            port = p.https_port
        ));
    }
    s.push_str(&format!("{} {{\n{tls}    encode zstd gzip\n", p.host));
    let ws = ws_route(p, &p.host);
    if p.static_dir.is_none() {
        if p.noindex {
            s.push_str("    header X-Robots-Tag \"noindex, nofollow\"\n");
        }
        if let Some(w) = &ws {
            s.push_str(&format!(
                "    handle {} {{\n        reverse_proxy {w}\n    }}\n",
                discovery::WS_PATH
            ));
        }
        s.push_str(&format!(
            "    reverse_proxy {}:{}\n}}\n",
            p.proxy, p.proxy_port
        ));
        return s;
    }
    s.push_str("    header {\n        -Server\n");
    // From the platform's one table. HSTS only over a public certificate: a LAN
    // name on Caddy's own CA has nothing to pin. Never `preload` here: that is a
    // declared choice for a public site, made in `[security]`.
    for (k, v) in crate::security::headers(p.preload) {
        if k == "Strict-Transport-Security" && !p.acme {
            continue;
        }
        s.push_str(&format!("        {k} \"{v}\"\n"));
    }
    if p.noindex {
        s.push_str("        X-Robots-Tag \"noindex, nofollow\"\n");
    }
    s.push_str("    }\n\n");
    if let Some(w) = &ws {
        s.push_str(&format!(
            "    handle {} {{\n        reverse_proxy {w}\n    }}\n\n",
            discovery::WS_PATH
        ));
    }
    s.push_str(&format!(
        "    handle {}/* {{\n        reverse_proxy {}:{}\n    }}\n\n",
        p.api_prefix, p.proxy, p.proxy_port
    ));
    s.push_str(
        "    handle {\n        root * /srv/web\n        try_files {path} {path}/index.html\n        file_server\n    }\n\n    handle_errors {\n        root * /srv/web\n        rewrite * /404.html\n        file_server\n    }\n}\n",
    );
    s
}

pub fn render_mosquitto_conf(p: &Plan) -> String {
    let tls = p.broker.as_ref().is_some_and(|b| b.tls);
    let mut s = format!("# {HEADER}\n");
    s.push_str("persistence true\npersistence_location /mosquitto/data/\nallow_anonymous false\npassword_file /mosquitto/config/passwd\nacl_file /mosquitto/config/acl\n\n");
    s.push_str("listener 8883\n");
    if tls {
        s.push_str("cafile /mosquitto/certs/ca.crt\ncertfile /mosquitto/certs/server.crt\nkeyfile /mosquitto/certs/server.key\n");
    }
    // The `public` way: MQTT over WebSocket, in plain text, because Caddy ends the
    // TLS and proxies `/mqtt` here. Not published on the host.
    if p.discovery.as_ref().is_some_and(|d| d.public.is_some()) {
        s.push_str(&format!(
            "\n# For the `public` way: only Caddy reaches this, on the Compose network.\nlistener {}\nprotocol websockets\n",
            discovery::WS_PORT
        ));
    }
    // Health check only, loopback only.
    s.push_str("\nlistener 1883 127.0.0.1\n");
    s
}

pub fn render_acl(p: &Plan) -> String {
    let root = &p.product;
    let mut s = format!(
        "# {HEADER}\n# A device (its MQTT username is its node id) touches only its own\n# subtree, {root}/<device>/<topic>.\n\n"
    );
    for (id, dir) in &p.topics {
        match dir {
            Direction::Up | Direction::Will => {
                s.push_str(&format!("pattern write {root}/%u/{id}\n"));
            }
            Direction::Down => s.push_str(&format!("pattern read {root}/%u/{id}\n")),
        }
    }
    s.push_str(
        "\n# The server reads what devices report and writes what they obey.\nuser server\n",
    );
    for (id, dir) in &p.topics {
        match dir {
            Direction::Up | Direction::Will => {
                s.push_str(&format!("topic read {root}/+/{id}\n"));
            }
            Direction::Down => s.push_str(&format!("topic write {root}/+/{id}\n")),
        }
    }
    if !p.devices.is_empty() {
        s.push_str(&format!(
            "\n# Devices declared in topology.toml: {}\n",
            p.devices.join(", ")
        ));
    }
    s
}

/// Dispatch one output path to its renderer.
/// The deployment id: `[deploy] deployment`, else the product slug.
pub fn deployment_of(config: &Config) -> String {
    discovery::deployment_of(config)
}

/// What discovery owes, by output name.
pub fn discovery_outputs(p: &Plan) -> Vec<&'static str> {
    let mut v = Vec::new();
    if p.access_point.is_some() {
        v.push(discovery::ACCESS_POINT_SCRIPT);
    }
    if let Some(d) = &p.discovery {
        if d.mdns.is_some() {
            v.extend([discovery::AVAHI_CONF, discovery::AVAHI_SERVICE]);
        }
        if !d.dns.is_empty() {
            v.push(discovery::DNS_SCRIPT);
        }
    }
    v
}

fn render_discovery(p: &Plan, out: &str, f: fn(&discovery::Discovery) -> String) -> Result<String> {
    let owed = discovery_outputs(p);
    match (&p.discovery, owed.contains(&out)) {
        (Some(d), true) => Ok(f(d)),
        _ => bail!(
            "fid-compose: output `{out}` is for a bus whose `discovery` lists the way that \
             derives it; no [[bus]] does"
        ),
    }
}

pub fn render(p: &Plan, out: &str) -> Result<String> {
    let needs_broker = out.contains("mosquitto/");
    if needs_broker && p.broker.is_none() {
        bail!(
            "fid-compose: output `{out}` needs an MQTT broker, and topology.toml declares \
             no [[bus]] with `broker = \"<host>\"`"
        );
    }
    Ok(match out {
        "deploy/compose.yaml" => render_compose(p),
        "deploy/Caddyfile" => render_caddyfile(p),
        "deploy/mosquitto/mosquitto.conf" => render_mosquitto_conf(p),
        "deploy/mosquitto/acl" => render_acl(p),
        discovery::AVAHI_CONF => render_discovery(p, out, discovery::render_avahi_conf)?,
        discovery::AVAHI_SERVICE => render_discovery(p, out, discovery::render_avahi_service)?,
        discovery::DNS_SCRIPT => render_discovery(p, out, discovery::render_dns_script)?,
        discovery::ACCESS_POINT_SCRIPT => match &p.access_point {
            Some(a) => discovery::render_access_point(a),
            None => bail!(
                "fid-compose: output `{out}` is for a product that declares [deploy] access_point; \
                 this one does not"
            ),
        },
        other => bail!(
            "fid-compose: unknown output `{other}` (supported: {})",
            OUTPUTS.join(", ")
        ),
    })
}

/// The topology, when the product has one. A product that is only an app and a
/// database declares none.
pub fn topology_if_any(root: &Path, decl: &str) -> Result<Option<Topology>> {
    if root.join(decl).exists() {
        Ok(Some(crate::topology::load(root, decl)?))
    } else {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SITE: &str = r#"
[[system]]
id = "site"
nodes = ["room_1", "server"]

[[node]]
id = "room_1"
kind = "mcu"
firmware = "room"

[[node]]
id = "server"
kind = "host"
target = "aarch64-unknown-linux-gnu"
apps = ["server"]

[[bus]]
id = "lan"
type = "ethernet"
protocol = "mqtt"
tls = true
broker = "server"
connect = ["room_1.wifi", "server.eth0"]
"#;

    fn config(extra: &str) -> Config {
        toml::from_str(&format!(
            "[product]\nname = \"building\"\nversion = \"0.1.0\"\n\n[adapters]\ndeploy = \"compose\"\n{extra}"
        ))
        .unwrap()
    }

    fn site() -> Topology {
        toml::from_str(SITE).unwrap()
    }

    #[test]
    fn the_building_use_case_gets_its_broker_and_acl() {
        let p = plan(
            &config(
                "ai = \"ollama\"\nauth = \"native\"\ndatabase = \"sqlite\"\n\n[ai]\nmodel = \"llama3.2\"\n",
            ),
            Some(&site()),
        )
        .unwrap();
        let c = render_compose(&p);
        for s in ["server:", "mosquitto:", "caddy:", "ollama:"] {
            assert!(c.contains(&format!("  {s}")), "{s}\n{c}");
        }
        assert!(c.contains("platform: linux/arm64"));
        assert!(c.contains("SESSION_SECRET: ${SESSION_SECRET}"));
        assert!(c.contains("DATABASE_PATH: \"/data/server.db\""), "{c}");
        assert!(c.contains("AI_MODEL: \"llama3.2\""), "{c}");
        assert!(c.contains("AI_BASE_URL: \"http://ollama:11434/v1\""), "{c}");
        let a = render_acl(&p);
        assert!(a.contains("pattern write building/%u/state"));
        assert!(a.contains("pattern read building/%u/command"));
        assert!(a.contains("topic write building/+/command"));
        assert!(!a.contains("pattern write building/%u/command"));
    }

    #[test]
    fn without_a_topology_it_is_one_app_and_a_proxy() {
        let p = plan(&config(""), None).unwrap();
        let c = render_compose(&p);
        assert!(c.contains("  server:") && c.contains("  caddy:"), "{c}");
        assert!(!c.contains("mosquitto") && !c.contains("ollama"), "{c}");
        assert!(render_caddyfile(&p).contains("reverse_proxy server:8080"));
        assert!(p.broker.is_none());
    }

    #[test]
    fn declared_services_sit_beside_the_derived_ones() {
        let cfg: Config = toml::from_str(
            r#"
[product]
name = "shop"
version = "0.1.0"

[adapters]
deploy = "compose"

[deploy]
proxy = "web"
proxy_port = 3000

[[deploy.services]]
name = "db"
image = "postgres:17"
volumes = ["db-data:/var/lib/postgresql/data"]
secrets = ["POSTGRES_PASSWORD"]
healthcheck = "pg_isready -U postgres"

[[deploy.services]]
name = "web"
image = "ghcr.io/me/shop-web:latest"
depends_on = ["db"]
"#,
        )
        .unwrap();
        let p = plan(&cfg, None).unwrap();
        let c = render_compose(&p);
        assert!(c.contains("  db:\n    image: postgres:17"), "{c}");
        assert!(c.contains("POSTGRES_PASSWORD: ${POSTGRES_PASSWORD}"), "{c}");
        assert!(c.contains("  db-data:"), "named volume declared: {c}");
        assert!(render_caddyfile(&p).contains("reverse_proxy web:3000"));
    }

    #[test]
    fn a_static_export_is_served_by_caddy_with_the_api_proxied() {
        let cfg: Config = toml::from_str(
            "[product]\nname = \"site\"\nversion = \"0.1.0\"\n\n[adapters]\ndeploy = \"compose\"\n\n[deploy]\nstatic_dir = \"apps/web/out/\"\n",
        )
        .unwrap();
        let p = plan(&cfg, None).unwrap();
        let caddy = render_caddyfile(&p);
        assert!(
            caddy.contains("handle /api/* {\n        reverse_proxy server:8080"),
            "{caddy}"
        );
        assert!(
            caddy.contains("root * /srv/web") && caddy.contains("file_server"),
            "{caddy}"
        );
        assert!(caddy.contains("X-Frame-Options \"DENY\""), "{caddy}");
        assert!(
            !caddy.contains("Strict-Transport-Security"),
            "no HSTS on a LAN name: {caddy}"
        );
        assert!(render_compose(&p).contains("      - ../apps/web/out:/srv/web:ro"));
        let e = plan(
            &toml::from_str::<Config>(
                "[product]\nname = \"s\"\nversion = \"0.1.0\"\n\n[adapters]\ndeploy = \"compose\"\n\n[deploy]\nstatic_dir = \"../elsewhere\"\n",
            )
            .unwrap(),
            None,
        )
        .err()
        .unwrap()
        .to_string();
        assert!(e.contains("inside the product"), "{e}");
    }

    #[test]
    fn a_public_domain_gets_hsts_and_every_header_from_the_one_table() {
        let cfg: Config = toml::from_str(
            "[product]\nname = \"site\"\nversion = \"0.1.0\"\n\n[adapters]\ndeploy = \"compose\"\n\n[deploy]\nhost = \"example.org\"\ntls = \"acme\"\nstatic_dir = \"apps/web/out\"\n",
        )
        .unwrap();
        let caddy = render_caddyfile(&plan(&cfg, None).unwrap());
        for (k, v) in crate::security::headers(false) {
            assert!(
                caddy.contains(&format!("{k} \"{v}\"")),
                "Caddyfile lacks {k}"
            );
        }
        assert!(!caddy.contains("preload"), "{caddy}");

        // Preload only when the product declares it.
        let mut with_preload = cfg;
        with_preload.security.hsts_preload = true;
        let caddy = render_caddyfile(&plan(&with_preload, None).unwrap());
        assert!(caddy.contains("includeSubDomains; preload"), "{caddy}");
    }

    #[test]
    fn a_site_that_is_not_indexable_sends_noindex_on_every_path() {
        for extra in ["", "static_dir = \"apps/web/out\"\n"] {
            let mut cfg: Config = toml::from_str(&format!(
                "[product]\nname = \"site\"\nversion = \"0.1.0\"\n\n[adapters]\ndeploy = \"compose\"\n\n[deploy]\nhost = \"example.org\"\ntls = \"acme\"\n{extra}"
            ))
            .unwrap();
            let caddy = render_caddyfile(&plan(&cfg, None).unwrap());
            assert!(!caddy.contains("X-Robots-Tag"), "{caddy}");
            cfg.brand.noindex = true;
            let caddy = render_caddyfile(&plan(&cfg, None).unwrap());
            assert!(
                caddy.contains("X-Robots-Tag \"noindex, nofollow\""),
                "{caddy}"
            );
        }
    }

    #[test]
    fn a_duplicate_or_unknown_service_is_named() {
        let cfg: Config = toml::from_str(
            "[product]\nname = \"p\"\nversion = \"0.1.0\"\n\n[adapters]\ndeploy = \"compose\"\n\n[[deploy.services]]\nname = \"server\"\nimage = \"x\"\n",
        )
        .unwrap();
        let e = plan(&cfg, None).err().unwrap().to_string();
        assert!(e.contains("`server` is declared twice"), "{e}");
        let cfg: Config = toml::from_str(
            "[product]\nname = \"p\"\nversion = \"0.1.0\"\n\n[adapters]\ndeploy = \"compose\"\n\n[deploy]\nproxy = \"nope\"\n",
        )
        .unwrap();
        let e = plan(&cfg, None).err().unwrap().to_string();
        assert!(e.contains("names no service"), "{e}");
    }

    #[test]
    fn a_lan_name_cannot_ask_for_a_public_certificate() {
        let cfg: Config = toml::from_str(
            "[product]\nname = \"b\"\nversion = \"0.1.0\"\n\n[adapters]\ndeploy = \"compose\"\n\n[deploy]\ntls = \"acme\"\n",
        )
        .unwrap();
        let e = plan(&cfg, Some(&site())).err().unwrap().to_string();
        assert!(e.contains("cannot get a public certificate"), "{e}");
    }

    #[test]
    fn the_published_ports_are_declarable_and_default_to_the_usual_ones() {
        let d = render_compose(&plan(&config(""), None).unwrap());
        assert!(d.contains("\"80:80\"") && d.contains("\"443:443\""), "{d}");
        let cfg = config("\n[deploy]\nhttps_port = 8443\nhttp_port = 8080\nbroker_port = 8884\n");
        let p = plan(&cfg, Some(&site())).unwrap();
        let d = render_compose(&p);
        assert!(
            d.contains("\"8080:80\"") && d.contains("\"8443:443\""),
            "{d}"
        );
        assert!(
            d.contains("\"8884:8883\""),
            "the broker keeps 8883 inside: {d}"
        );
        // Caddy's own redirect would name 443, so it is replaced.
        let c = render_caddyfile(&p);
        assert!(c.contains("auto_https disable_redirects"), "{c}");
        assert!(
            c.contains("redir https://building.local:8443{uri} permanent"),
            "{c}"
        );
        assert!(!render_caddyfile(&plan(&config(""), None).unwrap()).contains("disable_redirects"));
    }

    #[test]
    fn two_equal_ports_and_a_public_certificate_off_443_are_refused() {
        let e = plan(
            &config("\n[deploy]\nhttps_port = 8443\nhttp_port = 8443\n"),
            None,
        )
        .err()
        .unwrap()
        .to_string();
        assert!(e.contains("https_port and http_port are both 8443"), "{e}");
        let e = plan(&config("\n[deploy]\nbroker_port = 80\n"), None)
            .err()
            .unwrap()
            .to_string();
        assert!(e.contains("http_port and broker_port are both 80"), "{e}");
        let e = plan(
            &config("\n[deploy]\ntls = \"acme\"\nhost = \"example.com\"\nhttps_port = 8443\n"),
            None,
        )
        .err()
        .unwrap()
        .to_string();
        assert!(
            e.contains("public certificate is proven over ports 443 and 80"),
            "{e}"
        );
    }

    const SPACE: &str = "\n[deploy]\nhttps_port = 8443\nhttp_port = 8080\n\n\
        [hosts.lan]\nname = \"building.local\"\nreach = \"lan\"\n\n\
        [apps.web]\nframework = \"astro\"\n[apps.web.deploy]\nstatic_dir = \"apps/web/dist\"\n\n\
        [apps.server]\nframework = \"hono\"\n\n\
        [[mounts]]\nhost = \"lan\"\npath = \"/\"\napp = \"web\"\n\n\
        [[mounts]]\nhost = \"lan\"\npath = \"/api\"\napp = \"server\"\n";
    const PUBLIC: &str =
        "\n[hosts.public]\nname = \"building.example.com\"\nreach = \"public\"\n\n\
        [[mounts]]\nhost = \"public\"\npath = \"/\"\napp = \"web\"\n\n\
        [[mounts]]\nhost = \"public\"\npath = \"/api\"\napp = \"server\"\n";

    fn space_config(extra: &str, tunnel: &str) -> Config {
        let mut c = config(&format!("{SPACE}{extra}"));
        if !tunnel.is_empty() {
            c.adapters
                .selected
                .insert("tunnel".into(), tunnel.to_string());
        }
        c
    }

    #[test]
    fn a_lan_host_is_one_caddy_site_with_its_mounts_most_specific_first() {
        let p = plan(&space_config("", ""), Some(&site())).unwrap();
        let c = render_caddyfile(&p);
        assert!(c.contains("building.local {\n    tls internal"), "{c}");
        let api = c.find("reverse_proxy @r0 server:8080").expect(&c);
        let web = c.find("file_server @r1").expect(&c);
        assert!(api < web, "/api is tried before /: {c}");
        assert!(c.contains("@r0 path_regexp r0 ^/api(/.*)?$"), "{c}");
        assert!(c.contains("root @r1 /srv/web"), "{c}");
        assert!(
            c.contains("respond @odd 400") && c.contains("respond \"Not found\" 404"),
            "{c}"
        );
        assert!(
            !c.contains("Strict-Transport-Security"),
            "no HSTS on a LAN name: {c}"
        );
        // The static build is mounted into Caddy, which waits for nothing.
        let d = render_compose(&p);
        assert!(d.contains("../apps/web/dist:/srv/web:ro"), "{d}");
        assert!(!d.contains("cloudflared"), "{d}");
    }

    #[test]
    fn a_public_host_needs_a_tunnel_and_is_refused_by_name_without_one() {
        let e = plan(&space_config(PUBLIC, "none"), Some(&site()))
            .err()
            .unwrap()
            .to_string();
        assert!(
            e.contains("host `public`") && e.contains("tunnel is \"none\""),
            "{e}"
        );
        let e = plan(&space_config(PUBLIC, ""), Some(&site()))
            .err()
            .unwrap()
            .to_string();
        assert!(e.contains("host `public`"), "{e}");
    }

    #[test]
    fn adding_a_public_host_changes_only_the_tunnel_service_and_that_hosts_site() {
        let lan = plan(&space_config("", "cloudflare"), Some(&site())).unwrap();
        let both = plan(&space_config(PUBLIC, "cloudflare"), Some(&site())).unwrap();
        // Compose: the only new service is cloudflared; nothing else moves.
        let (a, b) = (render_compose(&lan), render_compose(&both));
        let strip = |s: &str| {
            let i = s.find("  cloudflared:").unwrap_or(s.len());
            let j = s[i..].find("\n\n").map(|j| i + j + 2).unwrap_or(s.len());
            format!("{}{}", &s[..i], &s[j..])
        };
        assert_eq!(strip(&b), a, "{b}");
        assert!(
            b.contains("fiducial.public-hosts: \"building.example.com\""),
            "{b}"
        );
        assert!(b.contains("TUNNEL_TOKEN: ${TUNNEL_TOKEN}"), "{b}");
        // Caddy: the LAN site is byte for byte the same; one http site is added.
        let (ca, cb) = (render_caddyfile(&lan), render_caddyfile(&both));
        assert!(
            cb.starts_with(ca.trim_end())
                || cb.contains(ca.split("# host `lan`").nth(1).unwrap().trim_end()),
            "{cb}"
        );
        assert!(cb.contains("http://building.example.com {"), "{cb}");
        assert!(
            cb.contains("Strict-Transport-Security"),
            "the public site is HTTPS at the edge: {cb}"
        );
    }

    #[test]
    fn the_tunnel_publishes_no_port_and_never_reaches_the_broker() {
        let p = plan(&space_config(PUBLIC, "cloudflare"), Some(&site())).unwrap();
        let d = render_compose(&p);
        let t = &d[d.find("  cloudflared:").unwrap()..];
        let t = &t[..t.find("\n\n").unwrap_or(t.len())];
        assert!(!t.contains("ports:") && !t.contains("mosquitto"), "{t}");
        // Caddy has no site that proxies to the broker, so nothing a tunnel
        // carries can reach it; the broker's port is the LAN's alone.
        let c = render_caddyfile(&p);
        assert!(!c.contains("mosquitto"), "{c}");
        assert!(d.contains("\"8883:8883\""), "{d}");
    }

    #[test]
    fn a_mount_to_nothing_is_named() {
        let cfg = space_config("\n[apps.ghost]\nframework = \"hono\"\n[[mounts]]\nhost = \"lan\"\npath = \"/g\"\napp = \"ghost\"\n", "");
        let e = plan(&cfg, Some(&site())).err().unwrap().to_string();
        assert!(
            e.contains("unit `ghost`") && e.contains("neither a service"),
            "{e}"
        );
    }

    #[test]
    fn an_isolated_unit_reads_secrets_of_its_own() {
        let mut cfg = space_config("", "");
        cfg.adapters.selected.insert("auth".into(), "native".into());
        cfg.apps.get_mut("server").unwrap().trust = "isolated".into();
        let d = render_compose(&plan(&cfg, Some(&site())).unwrap());
        assert!(d.contains("APP_TRUST: \"isolated\""), "{d}");
        assert!(
            d.contains("SESSION_SECRET: ${SESSION_SECRET_SERVER}"),
            "{d}"
        );
    }

    fn with_discovery(list: &str) -> Topology {
        toml::from_str(&SITE.replace(
            "broker = \"server\"\n",
            &format!("broker = \"server\"\ndiscovery = {list}\n"),
        ))
        .unwrap()
    }

    #[test]
    fn the_public_way_adds_a_websocket_listener_and_a_route_on_that_host() {
        let t = with_discovery("[\"mdns\", \"public\"]\npublic = \"public\"");
        let p = plan(&space_config(PUBLIC, "cloudflare"), Some(&t)).unwrap();
        let conf = render(&p, "deploy/mosquitto/mosquitto.conf").unwrap();
        assert!(
            conf.contains("listener 9001\nprotocol websockets"),
            "{conf}"
        );
        let caddy = render_caddyfile(&p);
        let public = caddy.split("# host `public`").nth(1).unwrap();
        assert!(
            public.contains("@ws path /mqtt\n        reverse_proxy @ws mosquitto:9001"),
            "{caddy}"
        );
        // The LAN site has no such route, and the WebSocket port is never published.
        assert_eq!(caddy.matches("mosquitto:9001").count(), 1, "{caddy}");
        let c = render_compose(&p);
        assert!(!c.contains("9001:"), "{c}");
        assert!(
            c.contains("\"8883:8883\""),
            "a direct way keeps the port: {c}"
        );
        // Without the way there is no listener.
        let t = with_discovery("[\"mdns\"]");
        let p = plan(&config(""), Some(&t)).unwrap();
        let conf = render(&p, "deploy/mosquitto/mosquitto.conf").unwrap();
        assert!(!conf.contains("websockets"), "{conf}");
    }

    #[test]
    fn an_access_point_derives_a_hotspot_script_without_its_passphrase() {
        let c = config("\n[deploy]\naccess_point = \"Noark Skola\"\n");
        let p = plan(&c, Some(&site())).unwrap();
        assert!(discovery_outputs(&p).contains(&"deploy/access-point/install.sh"));
        let sh = render(&p, "deploy/access-point/install.sh").unwrap();
        assert!(
            sh.contains("ssid \"Noark Skola\"")
                && sh.contains("ipv4.method shared ipv4.addresses \"10.42.0.1/24\"")
                && sh.contains("ifname \"wlan0\"")
                && sh.contains("wifi-sec.psk \"$ACCESS_POINT_PASSPHRASE\""),
            "{sh}"
        );
        // The script is valid shell, and the secret is read, not written.
        let dir = std::env::temp_dir().join(format!("fid-ap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("install.sh");
        std::fs::write(&f, &sh).unwrap();
        let ok = std::process::Command::new("sh")
            .arg("-n")
            .arg(&f)
            .status()
            .unwrap();
        std::fs::remove_dir_all(&dir).ok();
        assert!(ok.success(), "{sh}");
        // No access point, no script.
        let none = plan(&config(""), Some(&site())).unwrap();
        assert!(!discovery_outputs(&none).contains(&"deploy/access-point/install.sh"));
        assert!(render(&none, "deploy/access-point/install.sh").is_err());
    }

    #[test]
    fn an_access_point_declaration_is_checked() {
        for (extra, want) in [
            ("access_point = \"a\\\"b\"", "no quotes"),
            (
                "access_point = \"x\"\naccess_point_address = \"10.42.0.1\"",
                "prefix length",
            ),
            (
                "access_point = \"x\"\naccess_point_interface = \"wl an0\"",
                "interface name",
            ),
            (
                "access_point_address = \"10.42.0.1/24\"",
                "without [deploy] access_point",
            ),
        ] {
            let e = plan(&config(&format!("\n[deploy]\n{extra}\n")), Some(&site()))
                .err()
                .unwrap()
                .to_string();
            assert!(e.contains(want), "{extra}: {e}");
        }
    }

    #[test]
    fn a_broker_only_the_tunnel_reaches_publishes_no_port() {
        let t = with_discovery("[\"public\"]\npublic = \"public\"");
        let p = plan(&space_config(PUBLIC, "cloudflare"), Some(&t)).unwrap();
        let c = render_compose(&p);
        assert!(!c.contains("8883:8883"), "{c}");
        assert!(c.contains("mosquitto:"), "{c}");
    }

    #[test]
    fn a_single_site_must_be_the_public_host_to_carry_the_route() {
        let c = config("\n[hosts.public]\nname = \"elsewhere.example.com\"\nreach = \"public\"\n");
        let t = with_discovery("[\"public\"]\npublic = \"public\"");
        let e = plan(&c, Some(&t)).err().unwrap().to_string();
        assert!(e.contains("elsewhere.example.com"), "{e}");
    }

    #[test]
    fn mdns_derives_an_avahi_service_that_leaves_the_hostname_alone() {
        let p = plan(
            &config(""),
            Some(&with_discovery("[\"mdns\", \"last-known\"]")),
        )
        .unwrap();
        let d = p.discovery.as_ref().unwrap();
        assert_eq!(d.mdns.as_deref(), Some("building.local"));
        assert!(d.dns.is_empty());
        let c = render_compose(&p);
        assert!(
            c.contains("avahi:") && c.contains("network_mode: host"),
            "{c}"
        );
        assert!(!c.contains("\n  dns:"), "{c}");
        let conf = render(&p, "deploy/avahi/avahi-daemon.conf").unwrap();
        assert!(conf.contains("host-name=building\n"), "{conf}");
        let svc = render(&p, "deploy/avahi/mqtt.service").unwrap();
        assert!(
            svc.contains("_mqtt._tcp")
                && svc.contains("<port>8883</port>")
                && svc.contains("product=building")
                && svc.contains("deployment=building"),
            "{svc}"
        );
        // Nothing here is an address.
        assert!(!svc.contains("192.") && !conf.contains("192."));
        assert!(render(&p, "deploy/dns/update.sh").is_err());
    }

    #[test]
    fn a_second_deployment_has_its_own_name() {
        let t = with_discovery("[\"mdns\"]");
        let p = plan(&config("\n[deploy]\ndeployment = \"school-b\"\n"), Some(&t)).unwrap();
        let d = p.discovery.unwrap();
        assert_eq!(d.mdns.as_deref(), Some("school-b-building.local"));
        assert_eq!(d.deployment, "school-b");
        let e = plan(&config("\n[deploy]\ndeployment = \"School B\"\n"), Some(&t))
            .err()
            .unwrap()
            .to_string();
        assert!(e.contains("must be a DNS label"), "{e}");
    }

    #[test]
    fn dns_keeps_the_lan_names_that_have_a_domain_and_needs_the_adapter() {
        let hosts = "\n[hosts.lan]\nname = \"building.local\"\nreach = \"lan\"\n\n\
            [hosts.dns]\nname = \"lan.building.example.com\"\nreach = \"lan\"\n\n\
            [apps.server]\nframework = \"hono\"\n\n\
            [[mounts]]\nhost = \"lan\"\npath = \"/\"\napp = \"server\"\n\n\
            [[mounts]]\nhost = \"dns\"\npath = \"/\"\napp = \"server\"\n";
        let t = with_discovery("[\"mdns\", \"dns\", \"last-known\"]");
        let e = plan(&config(hosts), Some(&t)).err().unwrap().to_string();
        assert!(e.contains("[adapters] dns is none"), "{e}");

        let mut c = config(hosts);
        c.adapters
            .selected
            .insert("dns".into(), "cloudflare".into());
        let p = plan(&c, Some(&t)).unwrap();
        let d = p.discovery.as_ref().unwrap();
        assert_eq!(d.dns, vec!["lan.building.example.com".to_string()]);
        let compose = render_compose(&p);
        assert!(
            compose.contains("CLOUDFLARE_API_TOKEN: ${CLOUDFLARE_API_TOKEN}"),
            "{compose}"
        );
        let script = render(&p, "deploy/dns/update.sh").unwrap();
        assert!(
            script.contains("NAMES=\"lan.building.example.com\""),
            "{script}"
        );
        assert!(!script.contains("building.local"), "{script}");

        // No domain among the lan hosts: refused by name.
        let e = plan(
            &{
                let mut c = config(&hosts.replace("lan.building.example.com", "x.local"));
                c.adapters
                    .selected
                    .insert("dns".into(), "cloudflare".into());
                c
            },
            Some(&t),
        )
        .err()
        .unwrap()
        .to_string();
        assert!(e.contains("has a domain name"), "{e}");
    }

    #[test]
    fn last_known_alone_derives_nothing() {
        let p = plan(&config(""), Some(&with_discovery("[\"last-known\"]"))).unwrap();
        assert!(discovery_outputs(&p).is_empty());
        assert!(!render_compose(&p).contains("avahi"));
    }
}
