//! The address space on a self-hosted target: one Caddy site per host, its
//! mounts in precedence order.
//!
//! Which unit answers an address is decided by `address::Space::owner`, the one
//! implementation of precedence. Caddy is given the same decision as an ordered
//! list: on a host, the mounts that cover a request are tried from the most
//! specific, and `Pattern::specificity` is a total order, so the first match is
//! exactly the one `owner` picks (`caddy_order_is_the_resolvers` runs both over
//! a corpus). Nothing here compares two patterns itself.
//!
//! A request path with a `.` or `..` segment, or an empty one (`//`), is
//! refused with 400 rather than normalised: the resolver normalises before it
//! decides, a proxy that forwards the raw path would not, and a browser never
//! sends one.

use std::collections::BTreeMap;

use anyhow::{bail, Result};

use crate::address::{Pattern, Seg, Space};
use crate::config::{Config, Reach};

use super::{Service, DEFAULT_PORT};

/// What answers a mount.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// A container, reverse-proxied.
    Service { name: String, port: u16 },
    /// A build output served as files, mounted into Caddy at `/srv/<unit>`.
    Static { unit: String },
}

#[derive(Debug, Clone)]
pub struct Route {
    pub pattern: Pattern,
    pub target: Target,
}

#[derive(Debug, Clone)]
pub struct Site {
    pub id: String,
    pub name: String,
    pub reach: Reach,
    /// Most specific first.
    pub routes: Vec<Route>,
}

#[derive(Debug, Clone)]
pub struct SpacePlan {
    pub sites: Vec<Site>,
    /// (unit, directory relative to the product root) for each static unit.
    pub statics: Vec<(String, String)>,
}

/// The mounts of one host, most specific first.
pub fn ordered(space: &Space, host_id: &str) -> Vec<usize> {
    let mut v: Vec<usize> = (0..space.mounts.len())
        .filter(|i| space.mounts[*i].host_id == host_id)
        .collect();
    v.sort_by(|a, b| {
        space.mounts[*b]
            .pattern
            .specificity(&space.mounts[*a].pattern)
    });
    v
}

/// A path pattern as an anchored RE2 expression over the request path.
///
/// Segment by segment, so it covers what `Pattern::covers` covers: every path
/// with the pattern as a prefix of whole segments (`/to` covers `/to` and
/// `/to/x`, not `/tomato`), a `*` standing for exactly one segment.
pub fn regex_of(p: &Pattern) -> String {
    let mut s = String::from("^");
    for seg in &p.0 {
        s.push('/');
        match seg {
            Seg::Lit(l) => s.push_str(&escape(l)),
            Seg::Star => s.push_str("[^/]+"),
        }
    }
    s.push_str("(/.*)?$");
    s
}

fn escape(lit: &str) -> String {
    let mut o = String::new();
    for c in lit.chars() {
        if "\\.+*?()|[]{}^$#& ".contains(c) {
            o.push('\\');
        }
        o.push(c);
    }
    o
}

/// Work out the sites, or say why the declaration cannot be served.
///
/// `services` are the containers the product already runs: a mounted unit must
/// be one of them, or a static build output.
pub fn plan(config: &Config, services: &[Service], tunnel: bool) -> Result<Option<SpacePlan>> {
    if !Space::is_declared(config) {
        return Ok(None);
    }
    let (space, problems) = Space::from_config(config);
    if !problems.is_empty() {
        bail!(
            "fid-compose: the address space does not hold together:\n  {}",
            problems.join("\n  ")
        );
    }
    if !config.deploy.static_dir.is_empty() || !config.deploy.proxy.is_empty() {
        bail!(
            "fid-compose: [deploy] static_dir and proxy serve one site; with [hosts] or \
             [[mounts]] declared, say it per unit: [apps.<name>.deploy] static_dir = \"…\" \
             for files, and a mount for the service."
        );
    }

    let mut statics: Vec<(String, String)> = Vec::new();
    let mut targets: BTreeMap<String, Target> = BTreeMap::new();
    for m in &space.mounts {
        if targets.contains_key(&m.unit) {
            continue;
        }
        let app = config.apps.get(&m.unit);
        let dir = app
            .map(|a| a.deploy.static_dir.trim_end_matches('/'))
            .unwrap_or("");
        let target = if !dir.is_empty() {
            if dir.starts_with('/') || dir.split('/').any(|c| c == "..") {
                bail!(
                    "fid-compose: [apps.{}.deploy] static_dir = \"{dir}\" must be a path inside \
                     the product, relative to its root.",
                    m.unit
                );
            }
            statics.push((m.unit.clone(), dir.to_string()));
            Target::Static {
                unit: m.unit.clone(),
            }
        } else if services.iter().any(|s| s.name == m.unit) {
            let port = app.map(|a| a.deploy.proxy_port).filter(|p| *p != 0);
            Target::Service {
                name: m.unit.clone(),
                port: port.unwrap_or(DEFAULT_PORT),
            }
        } else {
            bail!(
                "fid-compose: [[mounts]] sends `{}` to unit `{}`, which is neither a service \
                 (an app of a host node, or [[deploy.services]]) nor a static build output \
                 ([apps.{}.deploy] static_dir). Services: {}.",
                m.pattern.render(),
                m.unit,
                m.unit,
                services
                    .iter()
                    .map(|s| s.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        };
        targets.insert(m.unit.clone(), target);
    }

    let mut sites = Vec::new();
    for (id, host) in &space.hosts {
        if host.reach == Reach::Public && !tunnel {
            bail!(
                "fid-compose: host `{id}` ({}) has reach = \"public\", but [adapters] tunnel is \
                 \"none\": a self-hosted machine is reached from the internet only through a \
                 tunnel. Set tunnel = \"cloudflare\", or declare the host with reach = \"lan\".",
                host.name
            );
        }
        let routes = ordered(&space, id)
            .into_iter()
            .map(|i| Route {
                pattern: space.mounts[i].pattern.clone(),
                target: targets[&space.mounts[i].unit].clone(),
            })
            .collect();
        sites.push(Site {
            id: id.clone(),
            name: host.name.clone(),
            reach: host.reach,
            routes,
        });
    }
    Ok(Some(SpacePlan { sites, statics }))
}

/// The Caddyfile: one site per host.
pub fn render_caddyfile(p: &super::Plan, sp: &SpacePlan) -> String {
    let mut s = format!("# {}\n", super::HEADER);
    let lan_off_443 = p.https_port != 443 && sp.sites.iter().any(|x| x.reach == Reach::Lan);
    if lan_off_443 {
        s.push_str("{\n    auto_https disable_redirects\n}\n\n");
    }
    for site in &sp.sites {
        let public = site.reach == Reach::Public;
        s.push_str(&format!(
            "# host `{}`, reached from the {}\n",
            site.id,
            if public {
                "internet, through the tunnel"
            } else {
                "local network"
            }
        ));
        if public {
            // TLS ends at the tunnel's edge; Caddy answers it in plain HTTP.
            s.push_str(&format!("http://{} {{\n", site.name));
        } else {
            if p.https_port != 443 {
                s.push_str(&format!(
                    "http://{host} {{\n    redir https://{host}:{port}{{uri}} permanent\n}}\n\n",
                    host = site.name,
                    port = p.https_port
                ));
            }
            s.push_str(&format!("{} {{\n    tls internal\n", site.name));
        }
        s.push_str("    encode zstd gzip\n    header {\n        -Server\n");
        for (k, v) in crate::security::headers(p.preload) {
            if k == "Strict-Transport-Security" && !public {
                continue;
            }
            s.push_str(&format!("        {k} \"{v}\"\n"));
        }
        if p.noindex {
            s.push_str("        X-Robots-Tag \"noindex, nofollow\"\n");
        }
        s.push_str("    }\n\n    route {\n");
        s.push_str("        @odd path_regexp odd (^|/)\\.\\.?(/|$)|//\n        respond @odd 400\n");
        if let Some(w) = super::ws_route(p, &site.name) {
            s.push_str(&format!(
                "\n        @ws path {}\n        reverse_proxy @ws {w}\n",
                super::discovery::WS_PATH
            ));
        }
        for (i, r) in site.routes.iter().enumerate() {
            s.push_str(&format!(
                "\n        @r{i} path_regexp r{i} {}\n",
                regex_of(&r.pattern)
            ));
            match &r.target {
                Target::Service { name, port } => {
                    s.push_str(&format!("        reverse_proxy @r{i} {name}:{port}\n"));
                }
                Target::Static { unit } => {
                    s.push_str(&format!(
                        "        root @r{i} /srv/{unit}\n        try_files @r{i} {{path}} {{path}}/index.html\n        file_server @r{i}\n"
                    ));
                }
            }
        }
        s.push_str("\n        respond \"Not found\" 404\n    }\n}\n\n");
    }
    s.truncate(s.trim_end().len());
    s.push('\n');
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn space(toml: &str) -> Space {
        let cfg: Config = toml::from_str(&format!("[product]\nname = \"p\"\n{toml}")).unwrap();
        let (s, problems) = Space::from_config(&cfg);
        assert!(problems.is_empty(), "{problems:?}");
        s
    }

    /// Caddy tries the mounts of a host in `ordered` order and the first whose
    /// expression matches answers. That must be the mount `owner` picks.
    #[test]
    fn caddy_order_is_the_resolvers() {
        let s = space(
            "[hosts.a]\nname = \"a.example.com\"\n\
             [apps.web]\nframework = \"astro\"\n[apps.api]\nframework = \"hono\"\n\
             [apps.gift]\nframework = \"astro\"\n[apps.admin]\nframework = \"astro\"\n\
             [[mounts]]\nhost = \"a\"\npath = \"/\"\napp = \"web\"\n\
             [[mounts]]\nhost = \"a\"\npath = \"/api\"\napp = \"api\"\n\
             [[mounts]]\nhost = \"a\"\npath = \"/to\"\napp = \"gift\"\n\
             [[mounts]]\nhost = \"a\"\npath = \"/to/*/edit\"\napp = \"admin\"\n\
             [[mounts]]\nhost = \"a\"\npath = \"/to/x\"\napp = \"api\"\n",
        );
        let order = ordered(&s, "a");
        let compiled: Vec<(usize, regex::Regex)> = order
            .iter()
            .map(|i| {
                (
                    *i,
                    regex::Regex::new(&regex_of(&s.mounts[*i].pattern)).unwrap(),
                )
            })
            .collect();
        for path in [
            "/",
            "/x",
            "/api",
            "/api/v1/x",
            "/apix",
            "/to",
            "/to/",
            "/to/y",
            "/to/x",
            "/to/x/more",
            "/to/y/edit",
            "/to/y/edit/z",
            "/to/y/other",
            "/tomato",
            "/to/x/edit",
        ] {
            let by_caddy = compiled
                .iter()
                .find(|(_, re)| re.is_match(path))
                .map(|(i, _)| *i);
            let by_resolver = match s.owner("a.example.com", path) {
                crate::address::Owner::Mount(i) => Some(i),
                _ => None,
            };
            assert_eq!(by_caddy, by_resolver, "{path}");
        }
    }

    #[test]
    fn a_pattern_covers_whole_segments_and_escapes_literals() {
        let p = Pattern::parse("/to/*/a.b").unwrap();
        let re = regex::Regex::new(&regex_of(&p)).unwrap();
        assert!(re.is_match("/to/x/a.b") && re.is_match("/to/x/a.b/c"));
        assert!(!re.is_match("/to/x/aXb") && !re.is_match("/to/a.b"));
        let root = regex::Regex::new(&regex_of(&Pattern::parse("/").unwrap())).unwrap();
        assert!(root.is_match("/") && root.is_match("/any/thing"));
    }

    #[test]
    fn dot_segments_and_double_slashes_are_refused_by_the_odd_matcher() {
        let re = regex::Regex::new(r"(^|/)\.\.?(/|$)|//").unwrap();
        for bad in ["/to/../admin", "/a/./b", "/..", "/a//b"] {
            assert!(re.is_match(bad), "{bad}");
        }
        for good in ["/to/x", "/a.b/c", "/.well-known/x", "/a..b"] {
            assert!(!re.is_match(good), "{good}");
        }
    }
}
