use std::collections::{BTreeMap, BTreeSet};

use super::render::{list, q, DERIVED, RESOLVER_TS};
use super::{Pattern, Space};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Edge {
    pub custom_domains: Vec<String>,
    pub routes: Vec<(String, String)>,
    pub notes: Vec<String>,
    pub secrets: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub units: BTreeMap<String, Edge>,
    pub dispatcher: Option<Edge>,
    pub table: Vec<usize>,
}

pub const SAAS_TOKEN: &str = "CLOUDFLARE_API_TOKEN";

pub fn saas_notes(zone: &str) -> Vec<String> {
    vec![
        format!(
            "customer hostnames are Cloudflare for SaaS custom hostnames in zone {zone}: the app calls \
POST /zones/{{zone_id}}/custom_hostnames after `provisionable` accepts the name, and the \
*/* route sends every unclaimed hostname here"
        ),
        format!(
            "a proxied fallback origin record in zone {zone}, set as the zone's fallback origin, must \
exist; wrangler cannot create it"
        ),
        format!(
            "required secret {SAAS_TOKEN}: an API token you create, scoped to zone {zone} only, with \
Zone > SSL and Certificates > Edit (and Zone > Workers Routes > Edit only if this token also \
deploys routes); set it with `wrangler secret put {SAAS_TOKEN}`. Fiducial never creates or stores it"
        ),
    ]
}

pub fn binding(unit: &str) -> String {
    format!("SVC_{}", unit.to_ascii_uppercase().replace('-', "_"))
}

pub fn zone_of<'a>(zones: &'a [String], host: &str) -> Option<&'a str> {
    zones
        .iter()
        .filter(|z| host == z.as_str() || host.ends_with(&format!(".{z}")))
        .max_by_key(|z| z.len())
        .map(String::as_str)
}

fn lit(prefix: &[String]) -> Pattern {
    Pattern(prefix.iter().cloned().map(super::Seg::Lit).collect())
}

fn path_of(p: &Pattern) -> String {
    p.render().trim_end_matches('/').to_string()
}

pub fn plan(space: &Space, zones: &[String]) -> Result<Plan, Vec<String>> {
    let mut plan = Plan::default();
    let mut problems = Vec::new();
    let saas = space.provisioner().is_some();
    for unit in space.units.keys() {
        plan.units.insert(unit.clone(), Edge::default());
    }
    let mut dispatcher = Edge::default();
    let mut table: Vec<usize> = Vec::new();

    for (id, host) in &space.hosts {
        let idx: Vec<usize> = (0..space.mounts.len())
            .filter(|i| &space.mounts[*i].host_id == id)
            .collect();
        let mut prefixes: Vec<Vec<String>> = idx
            .iter()
            .filter(|i| !space.mounts[**i].pattern.is_literal())
            .map(|i| space.mounts[*i].pattern.literal_prefix())
            .collect();
        prefixes.sort();
        prefixes.dedup();
        let groups: Vec<Vec<String>> = prefixes
            .iter()
            .filter(|p| {
                !prefixes
                    .iter()
                    .any(|q| q.len() < p.len() && p[..q.len()] == q[..])
            })
            .cloned()
            .collect();
        let under = |i: usize| {
            let m = &space.mounts[i];
            groups
                .iter()
                .any(|g| m.pattern.0.len() >= g.len() && m.pattern.overlaps(&lit(g)))
        };

        let zone = zone_of(zones, &host.name);
        let mut need_zone = false;
        let route = |edge: &mut Edge, pattern: String, need_zone: &mut bool| match zone {
            Some(z) => edge.routes.push((pattern, z.to_string())),
            None => {
                *need_zone = true;
            }
        };

        let mut root_held = false;
        for &i in &idx {
            let m = &space.mounts[i];
            if !m.pattern.is_literal() || under(i) {
                continue;
            }
            let edge = plan.units.get_mut(&m.unit).expect("declared unit");
            let path = path_of(&m.pattern);
            if path.is_empty() {
                root_held = true;
                if !host.wildcard && !saas {
                    edge.custom_domains.push(host.name.clone());
                } else {
                    route(edge, format!("{}/*", host.name), &mut need_zone);
                    edge.notes.push(dns_note(host));
                }
            } else {
                route(edge, format!("{}{path}", host.name), &mut need_zone);
                route(edge, format!("{}{path}/*", host.name), &mut need_zone);
            }
        }

        let mut dispatched = !groups.is_empty();
        for g in &groups {
            if g.is_empty() {
                root_held = true;
                if !host.wildcard && !saas {
                    dispatcher.custom_domains.push(host.name.clone());
                } else {
                    route(&mut dispatcher, format!("{}/*", host.name), &mut need_zone);
                }
            } else {
                let path = path_of(&lit(g));
                route(
                    &mut dispatcher,
                    format!("{}{path}", host.name),
                    &mut need_zone,
                );
                route(
                    &mut dispatcher,
                    format!("{}{path}/*", host.name),
                    &mut need_zone,
                );
            }
        }
        if !root_held {
            dispatched = true;
            if !host.wildcard && !saas {
                dispatcher.custom_domains.push(host.name.clone());
            } else {
                route(&mut dispatcher, format!("{}/*", host.name), &mut need_zone);
            }
        }
        if dispatched {
            table.extend(idx.iter().copied());
            if host.wildcard || saas {
                dispatcher.notes.push(dns_note(host));
            }
        }
        if need_zone {
            problems.push(format!(
                "[deploy] zones has no zone for host `{}`. Routes need the Cloudflare zone name; \
                 list the domain registered in your account, e.g. zones = [\"{}\"].",
                host.name, host.base
            ));
        }
    }

    if let Some(prov) = space.provisioner() {
        let own = space
            .hosts_of(&prov.id)
            .iter()
            .find_map(|h| zone_of(zones, &h.name));
        let zone = own.or(if zones.len() == 1 {
            zones.first().map(String::as_str)
        } else {
            None
        });
        match zone {
            Some(z) => {
                let edge = plan.units.get_mut(&prov.id).expect("declared unit");
                edge.routes.push(("*/*".to_string(), z.to_string()));
                edge.notes.extend(saas_notes(z));
                edge.secrets.push(SAAS_TOKEN.to_string());
            }
            None => problems.push(format!(
                "[deploy] zones does not say which zone serves the customer hostnames of `{}`. \
                 List the zone that holds its fallback origin, e.g. zones = [\"example.com\"].",
                prov.id
            )),
        }
    }

    for e in plan
        .units
        .values_mut()
        .chain(std::iter::once(&mut dispatcher))
    {
        e.custom_domains.sort();
        e.custom_domains.dedup();
        e.routes.sort();
        e.routes.dedup();
        e.notes.sort();
        e.notes.dedup();
    }
    table.sort();
    table.dedup();
    if !table.is_empty() {
        plan.dispatcher = Some(dispatcher);
    }
    plan.table = table;
    if problems.is_empty() {
        Ok(plan)
    } else {
        problems.sort();
        problems.dedup();
        Err(problems)
    }
}

fn dns_note(host: &super::HostName) -> String {
    if host.wildcard {
        format!(
            "a proxied wildcard DNS record for {} must exist; wrangler cannot create one. \
             Cloudflare's * matches subdomains of any depth, so refuse hosts the app's \
             address module does not own",
            host.name
        )
    } else {
        format!(
            "a proxied DNS record for {} must exist; wrangler cannot create one",
            host.name
        )
    }
}

pub fn bound_units(space: &Space, plan: &Plan) -> BTreeSet<String> {
    let mut v: BTreeSet<String> = plan
        .table
        .iter()
        .map(|i| space.mounts[*i].unit.clone())
        .collect();
    for u in space.units.values() {
        v.extend(u.calls.iter().cloned());
    }
    v
}

pub fn dispatcher_ts(space: &Space, mounts: &[usize], suffix: &str) -> String {
    let mut hosts: Vec<String> = mounts
        .iter()
        .map(|i| space.mounts[*i].host.name.clone())
        .collect();
    hosts.sort();
    hosts.dedup();
    let units: BTreeSet<&str> = mounts
        .iter()
        .map(|i| space.mounts[*i].unit.as_str())
        .collect();
    let provisioned = space.provisioner().map(|p| p.id.clone());
    let mut s = String::from(DERIVED);
    s.push('\n');
    s.push_str(RESOLVER_TS);
    s.push_str(&format!(
        "\nconst table: Table = {{\n  hosts: {},\n  mounts: [\n",
        list(&hosts)
    ));
    for i in mounts {
        let m = &space.mounts[*i];
        s.push_str(&format!(
            "    {{ host: {}, path: {}, unit: {} }},\n",
            q(&m.host.name),
            q(&m.pattern.render()),
            q(&m.unit)
        ));
    }
    s.push_str(&format!(
        "  ],\n  provisioned: {},\n}};\n",
        provisioned
            .filter(|p| units.contains(p.as_str()))
            .map(|p| q(&p))
            .unwrap_or_else(|| "null".to_string())
    ));
    s.push_str("\nconst bindings: Record<string, string> = {\n");
    for u in &units {
        s.push_str(&format!("  {}: {},\n", q(u), q(&binding(u))));
    }
    s.push_str("};\n");
    s.push_str(&format!("\nconst suffix = {};\n", q(suffix)));
    s.push_str(
        "\ntype Service = { fetch(request: Request): Promise<Response> };\n\
         \nexport default {\n  async fetch(request: Request, env: Record<string, Service>): Promise<Response> {\n    const url = new URL(request.url);\n    let host = url.hostname;\n    if (suffix !== \"\" && host.endsWith(suffix)) host = host.slice(0, host.length - suffix.length);\n    const unit = resolve(table, host, url.pathname);\n    if (unit === null) return new Response(\"Not Found\", { status: 404 });\n    return env[bindings[unit]].fetch(request);\n  },\n};\n",
    );
    s
}

pub fn passthrough_ts() -> String {
    format!(
        "{DERIVED}\ntype Assets = {{ fetch(request: Request): Promise<Response> }};\n\
         \nexport default {{\n  fetch(request: Request, env: {{ ASSETS: Assets }}): Promise<Response> {{\n    return env.ASSETS.fetch(request);\n  }},\n}};\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    fn space(extra: &str) -> Space {
        let cfg: Config = toml::from_str(&format!(
            "[product]\nname = \"p\"\nversion = \"0.1.0\"\n{extra}"
        ))
        .unwrap();
        let (s, p) = Space::from_config(&cfg);
        assert!(p.is_empty(), "{p:?}");
        s
    }

    #[test]
    fn literal_mounts_are_native_routes_and_the_root_is_a_custom_domain() {
        let s = space(
            "[hosts]\nm = \"a.test\"\n[apps.web]\n[apps.blog]\n[[mounts]]\nhost=\"m\"\npath=\"/\"\napp=\"web\"\n[[mounts]]\nhost=\"m\"\npath=\"/blog\"\napp=\"blog\"\n",
        );
        let p = plan(&s, &["a.test".to_string()]).unwrap();
        assert_eq!(p.units["web"].custom_domains, ["a.test"]);
        assert_eq!(
            p.units["blog"].routes,
            [
                ("a.test/blog".to_string(), "a.test".to_string()),
                ("a.test/blog/*".to_string(), "a.test".to_string())
            ]
        );
        assert!(p.dispatcher.is_none());
    }

    #[test]
    fn a_star_in_the_middle_dispatches_the_covering_prefix_and_keeps_the_enclosing_mount() {
        let s = space(
            "[hosts]\nm = \"a.test\"\n[apps.web]\n[apps.gift]\n[apps.card]\n\
             [[mounts]]\nhost=\"m\"\npath=\"/\"\napp=\"web\"\n[[mounts]]\nhost=\"m\"\npath=\"/to\"\napp=\"gift\"\n[[mounts]]\nhost=\"m\"\npath=\"/to/*/card\"\napp=\"card\"\n",
        );
        let p = plan(&s, &["a.test".to_string()]).unwrap();
        assert_eq!(p.units["web"].custom_domains, ["a.test"]);
        assert!(p.units["gift"].routes.is_empty() && p.units["card"].routes.is_empty());
        let d = p.dispatcher.unwrap();
        assert_eq!(
            d.routes.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(),
            ["a.test/to", "a.test/to/*"]
        );
        assert!(d.custom_domains.is_empty());
        assert_eq!(p.table.len(), 3);
    }

    #[test]
    fn a_host_with_no_root_mount_gets_the_dispatcher_so_the_rest_is_a_404() {
        let s = space(
            "[hosts]\ng = \"from.a.test\"\n[apps.gift]\n[[mounts]]\nhost=\"g\"\npath=\"/to\"\napp=\"gift\"\n",
        );
        let p = plan(&s, &["a.test".to_string()]).unwrap();
        assert_eq!(p.dispatcher.unwrap().custom_domains, ["from.a.test"]);
        assert_eq!(p.units["gift"].routes.len(), 2);
    }

    #[test]
    fn a_route_needs_a_declared_zone() {
        let s = space(
            "[hosts]\nm = \"a.test\"\n[apps.web]\n[apps.blog]\n[[mounts]]\nhost=\"m\"\npath=\"/\"\napp=\"web\"\n[[mounts]]\nhost=\"m\"\npath=\"/blog\"\napp=\"blog\"\n",
        );
        let e = plan(&s, &[]).unwrap_err().join("\n");
        assert!(
            e.contains("[deploy] zones has no zone for host `a.test`"),
            "{e}"
        );
    }
}
