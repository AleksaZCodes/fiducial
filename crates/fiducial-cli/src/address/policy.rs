use std::collections::{BTreeMap, BTreeSet};

use super::{HostName, Space, Trust, Unit};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Policy {
    pub trust: Trust,
    pub session_cookie: bool,
    pub cookie_domain: Option<String>,
    pub connect_src: Vec<String>,
    pub frame_ancestors: Vec<String>,
    pub cors_credentialed: Vec<String>,
    pub cors_plain: Vec<String>,
    pub runtime_origins: bool,
}

pub fn origin(h: &HostName) -> String {
    format!("https://{}", h.name)
}

impl Space {
    pub fn hosts_of(&self, unit: &str) -> Vec<&HostName> {
        let mut seen = BTreeSet::new();
        self.mounts
            .iter()
            .filter(|m| m.unit == unit)
            .filter(|m| seen.insert(m.host.name.clone()))
            .map(|m| &m.host)
            .collect()
    }

    fn origins_of(&self, unit: &Unit, exclude: &BTreeSet<String>) -> Vec<String> {
        self.hosts_of(&unit.id)
            .into_iter()
            .filter(|h| !exclude.contains(&h.name))
            .map(origin)
            .collect()
    }

    pub fn callers_of(&self, unit: &str) -> Vec<&Unit> {
        self.units
            .values()
            .filter(|u| u.calls.iter().any(|c| c == unit))
            .collect()
    }

    pub fn policy(&self, unit_id: &str) -> Policy {
        let unit = &self.units[unit_id];
        let own: BTreeSet<String> = self
            .hosts_of(unit_id)
            .iter()
            .map(|h| h.name.clone())
            .collect();

        let mut connect_src = Vec::new();
        let mut runtime_origins = false;
        for c in &unit.calls {
            if let Some(callee) = self.units.get(c) {
                connect_src.extend(self.origins_of(callee, &own));
                runtime_origins |= callee.provisions_hosts;
            }
        }
        connect_src.sort();
        connect_src.dedup();

        let mut frame_ancestors = Vec::new();
        let mut cors_credentialed = Vec::new();
        let mut cors_plain = Vec::new();
        for caller in self.callers_of(unit_id) {
            let origins = self.origins_of(caller, &BTreeSet::new());
            runtime_origins |= caller.provisions_hosts;
            match caller.trust {
                Trust::Shared => {
                    frame_ancestors.extend(origins.clone());
                    cors_credentialed.extend(origins);
                }
                Trust::Isolated => cors_plain.extend(origins),
            }
        }
        if unit.trust == Trust::Isolated {
            cors_plain.append(&mut cors_credentialed);
        }
        for v in [
            &mut frame_ancestors,
            &mut cors_credentialed,
            &mut cors_plain,
        ] {
            v.sort();
            v.dedup();
        }
        if !frame_ancestors.is_empty() {
            frame_ancestors.insert(0, "'self'".to_string());
        }

        Policy {
            trust: unit.trust,
            session_cookie: unit.trust == Trust::Shared,
            cookie_domain: self
                .cookie_domain()
                .ok()
                .flatten()
                .filter(|_| unit.trust == Trust::Shared),
            connect_src,
            frame_ancestors,
            cors_credentialed,
            cors_plain,
            runtime_origins,
        }
    }

    pub fn cookie_domain(&self) -> Result<Option<String>, Vec<String>> {
        let mut bases: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for u in self.units.values().filter(|u| u.trust == Trust::Shared) {
            for h in self.hosts_of(&u.id) {
                bases.entry(h.base.clone()).or_default().push(u.id.clone());
            }
        }
        let provisioned_shared = self.provisioner().is_some_and(|u| u.trust == Trust::Shared);
        // The same shared units on every host: each host is a whole copy of the
        // product (a LAN name and a public name for one site), so no session
        // crosses from one host to another and a host-only cookie is enough.
        let mut sets: Vec<Vec<&String>> = bases
            .values()
            .map(|v| {
                let mut v: Vec<&String> = v.iter().collect();
                v.sort();
                v.dedup();
                v
            })
            .collect();
        sets.dedup();
        if !provisioned_shared && sets.len() == 1 {
            return Ok(None);
        }
        let distinct = bases.len() + usize::from(provisioned_shared);
        if distinct <= 1 {
            return Ok(None);
        }
        let units_of = |b: &String| bases[b].join(", ");
        if provisioned_shared {
            let p = self.provisioner().map(|u| u.id.clone()).unwrap_or_default();
            return Err(vec![format!(
                "session cookie: shared app `{p}` serves provisioned hosts, which no parent \
                 Domain can cover, and shared apps also serve {}. Keep the session cookie \
                 host-only by serving one host from shared apps, or make `{p}` isolated.",
                bases
                    .keys()
                    .map(|b| format!("`{b}` ({})", units_of(b)))
                    .collect::<Vec<_>>()
                    .join(", ")
            )]);
        }
        let mut domain: Vec<&str> = bases
            .keys()
            .next()
            .map(|b| b.split('.').collect())
            .unwrap_or_default();
        domain.reverse();
        for b in bases.keys() {
            let rev: Vec<&str> = b.split('.').rev().collect();
            let n = domain.iter().zip(&rev).take_while(|(a, b)| a == b).count();
            domain.truncate(n);
        }
        domain.reverse();
        if domain.len() < 2 {
            return Err(vec![format!(
                "session cookie: shared apps on {} have no common parent domain to scope a \
                 shared session cookie to",
                bases
                    .keys()
                    .map(|b| format!("`{b}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            )]);
        }
        let domain = domain.join(".");

        let shared_hosts = bases
            .keys()
            .map(|b| format!("`{b}` ({})", units_of(b)))
            .collect::<Vec<_>>()
            .join(" and ");
        let mut problems = Vec::new();
        for m in &self.mounts {
            let served_by_isolated = self.units[&m.unit].trust == Trust::Isolated;
            if !m.host.covered_by_domain(&domain) {
                continue;
            }
            if m.host.wildcard {
                problems.push(format!(
                    "session cookie: shared apps on {shared_hosts} need Domain={domain}, which \
                     would also cover the wildcard host `{}` (served by `{}`)",
                    m.host.name, m.unit
                ));
            } else if served_by_isolated {
                problems.push(format!(
                    "session cookie: shared apps on {shared_hosts} need Domain={domain}, which \
                     would also cover `{}`, served by isolated app `{}`",
                    m.host.name, m.unit
                ));
            }
        }
        if problems.is_empty() {
            Ok(Some(domain))
        } else {
            problems.sort();
            problems.dedup();
            Err(problems)
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::address::Space;
    use crate::config::Config;

    fn space(extra: &str) -> (Space, Vec<String>) {
        let cfg: Config = toml::from_str(&format!(
            "[product]\nname = \"p\"\nversion = \"0.1.0\"\n{extra}"
        ))
        .unwrap();
        Space::from_config(&cfg)
    }

    const HOSTS: &str = "[hosts]\nmain = \"aleksa.works\"\nblog = \"blog.aleksa.works\"\ngifts = \"from.aleksa.works\"\nspaces = \"*.aleksa.works\"\n";

    fn mounts(pairs: &[(&str, &str)]) -> String {
        pairs
            .iter()
            .map(|(h, a)| format!("[[mounts]]\nhost=\"{h}\"\npath=\"/\"\napp=\"{a}\"\n"))
            .collect()
    }

    #[test]
    fn one_shared_host_keeps_the_cookie_host_only() {
        let (s, p) = space(&format!(
            "{HOSTS}[apps.web]\n[apps.gift]\ntrust=\"isolated\"\n[apps.spaces]\ntrust=\"isolated\"\n{}",
            mounts(&[("main", "web"), ("gifts", "gift"), ("spaces", "spaces"), ("blog", "gift")])
        ));
        assert!(p.is_empty(), "{p:?}");
        assert_eq!(s.cookie_domain(), Ok(None));
    }

    #[test]
    fn a_parent_domain_that_covers_an_isolated_or_wildcard_host_fails_naming_it() {
        let (_, p) = space(&format!(
            "{HOSTS}[apps.web]\n[apps.blog]\n[apps.gift]\ntrust=\"isolated\"\n[apps.spaces]\ntrust=\"isolated\"\n{}",
            mounts(&[("main", "web"), ("blog", "blog"), ("gifts", "gift"), ("spaces", "spaces")])
        ));
        let p = p.join("\n");
        assert!(p.contains("Domain=aleksa.works"), "{p}");
        assert!(
            p.contains("wildcard host `*.aleksa.works` (served by `spaces`)"),
            "{p}"
        );
        assert!(
            p.contains("`from.aleksa.works`, served by isolated app `gift`"),
            "{p}"
        );
    }

    #[test]
    fn shared_units_on_two_hosts_get_the_parent_domain_when_nothing_else_is_under_it() {
        let (s, p) = space(
            "[hosts]\nmain = \"aleksa.works\"\napp = \"app.aleksa.works\"\n[apps.web]\n[apps.dash]\n\
             [[mounts]]\nhost=\"main\"\npath=\"/\"\napp=\"web\"\n[[mounts]]\nhost=\"app\"\npath=\"/\"\napp=\"dash\"\n",
        );
        assert!(p.is_empty(), "{p:?}");
        assert_eq!(s.cookie_domain(), Ok(Some("aleksa.works".to_string())));
        assert_eq!(
            s.policy("web").cookie_domain.as_deref(),
            Some("aleksa.works")
        );
    }

    #[test]
    fn the_same_shared_units_on_unrelated_hosts_need_no_shared_cookie() {
        // One site, two names: every host holds the whole product, so each
        // keeps its own host-only session cookie.
        let (s, p) = space(
            "[hosts]\nlan = \"school.local\"\npublic = \"school.example.com\"\n[apps.web]\n[apps.server]\n\
             [[mounts]]\nhost=\"lan\"\npath=\"/\"\napp=\"web\"\n[[mounts]]\nhost=\"lan\"\npath=\"/api\"\napp=\"server\"\n\
             [[mounts]]\nhost=\"public\"\npath=\"/\"\napp=\"web\"\n[[mounts]]\nhost=\"public\"\npath=\"/api\"\napp=\"server\"\n",
        );
        assert!(p.is_empty(), "{p:?}");
        assert_eq!(s.cookie_domain(), Ok(None));
    }

    #[test]
    fn hosts_with_no_common_parent_name_the_hosts() {
        let (_, p) = space(
            "[hosts]\na = \"one.test\"\nb = \"two.example\"\n[apps.x]\n[apps.y]\n\
             [[mounts]]\nhost=\"a\"\npath=\"/\"\napp=\"x\"\n[[mounts]]\nhost=\"b\"\npath=\"/\"\napp=\"y\"\n",
        );
        assert!(p.join("\n").contains("no common parent domain"), "{p:?}");
    }

    #[test]
    fn a_shared_provisioner_cannot_share_a_cookie_with_other_hosts() {
        let (_, p) = space(
            "[hosts]\na = \"one.test\"\nb = \"two.one.test\"\n[apps.x]\n[apps.y]\nprovisions_hosts=true\n\
             [[mounts]]\nhost=\"a\"\npath=\"/\"\napp=\"x\"\n[[mounts]]\nhost=\"b\"\npath=\"/\"\napp=\"y\"\n",
        );
        assert!(p.join("\n").contains("serves provisioned hosts"), "{p:?}");
    }

    #[test]
    fn csp_cors_and_framing_follow_calls_and_trust() {
        let (s, p) = space(
            "[hosts]\nmain = \"a.test\"\nembed = \"e.a.test\"\napi = \"api.other.test\"\nspaces = \"*.a.test\"\n\
             [apps.web]\ncalls = [\"api\", \"embed\"]\n[apps.embed]\ntrust=\"isolated\"\n[apps.api]\ntrust=\"isolated\"\n\
             [apps.spaces]\ntrust=\"isolated\"\ncalls=[\"api\"]\n\
             [[mounts]]\nhost=\"main\"\npath=\"/\"\napp=\"web\"\n[[mounts]]\nhost=\"embed\"\npath=\"/\"\napp=\"embed\"\n\
             [[mounts]]\nhost=\"api\"\npath=\"/\"\napp=\"api\"\n[[mounts]]\nhost=\"spaces\"\npath=\"/\"\napp=\"spaces\"\n",
        );
        assert!(p.is_empty(), "{p:?}");
        let web = s.policy("web");
        assert_eq!(
            web.connect_src,
            ["https://api.other.test", "https://e.a.test"]
        );
        assert!(web.frame_ancestors.is_empty());
        let embed = s.policy("embed");
        assert_eq!(embed.frame_ancestors, ["'self'", "https://a.test"]);
        assert_eq!(embed.cors_credentialed, Vec::<String>::new());
        let api = s.policy("api");
        assert_eq!(api.cors_plain, ["https://*.a.test", "https://a.test"]);
        assert!(api.cors_credentialed.is_empty());
        assert!(!api.session_cookie && web.session_cookie);
    }
}
