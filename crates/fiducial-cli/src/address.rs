use std::cmp::Ordering;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub mod cloudflare;
pub mod policy;
pub mod render;
pub mod routes;

use crate::config::{Config, Reach};
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Mount {
    pub host: String,
    pub path: String,
    pub app: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Seg {
    Lit(String),
    Star,
}
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Pattern(pub Vec<Seg>);
fn decode_path(path: &str) -> String {
    let chars: Vec<char> = path.chars().collect();
    let mut out = String::with_capacity(path.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '%' && i + 2 < chars.len() {
            let pair = chars[i + 1].to_digit(16).zip(chars[i + 2].to_digit(16));
            if let Some((hi, lo)) = pair {
                let c = (hi * 16 + lo) as u8 as char;
                if c == '/' || c == '\\' {
                    out.push('/');
                    i += 3;
                    continue;
                }
                if c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_' | '~') {
                    out.push(c);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(if chars[i] == '\\' { '/' } else { chars[i] });
        i += 1;
    }
    out
}

pub fn normalize_path(path: &str) -> Vec<String> {
    let path = path.split(['?', '#']).next().unwrap_or("");
    let mut out: Vec<String> = Vec::new();
    for seg in decode_path(path).split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            _ => out.push(seg.to_string()),
        }
    }
    out
}

impl Pattern {
    pub fn parse(text: &str) -> Result<Pattern, String> {
        if !text.starts_with('/') {
            return Err(format!("path `{text}` must start with `/`"));
        }
        if text.contains(['?', '#']) {
            return Err(format!("path `{text}` must not carry a query or fragment"));
        }
        let mut segs = Vec::new();
        for s in normalize_path(text) {
            if s == "*" {
                segs.push(Seg::Star);
            } else if s.contains('*') {
                return Err(format!(
                    "path `{text}`: `*` stands for exactly one whole segment, not part of `{s}`"
                ));
            } else {
                segs.push(Seg::Lit(s));
            }
        }
        Ok(Pattern(segs))
    }

    pub fn render(&self) -> String {
        if self.0.is_empty() {
            return "/".into();
        }
        self.0
            .iter()
            .map(|s| match s {
                Seg::Lit(l) => format!("/{l}"),
                Seg::Star => "/*".into(),
            })
            .collect()
    }

    pub fn is_literal(&self) -> bool {
        self.0.iter().all(|s| matches!(s, Seg::Lit(_)))
    }

    pub fn covers(&self, path: &[String]) -> bool {
        path.len() >= self.0.len()
            && self.0.iter().zip(path).all(|(p, s)| match p {
                Seg::Star => true,
                Seg::Lit(l) => l == s,
            })
    }

    pub fn overlaps(&self, other: &Pattern) -> bool {
        self.0.iter().zip(&other.0).all(|(a, b)| match (a, b) {
            (Seg::Lit(x), Seg::Lit(y)) => x == y,
            _ => true,
        })
    }
    pub fn specificity(&self, other: &Pattern) -> Ordering {
        for (a, b) in self.0.iter().zip(&other.0) {
            match (a, b) {
                (Seg::Lit(x), Seg::Lit(y)) if x != y => return x.cmp(y),
                (Seg::Lit(_), Seg::Star) => return Ordering::Greater,
                (Seg::Star, Seg::Lit(_)) => return Ordering::Less,
                _ => {}
            }
        }
        self.0.len().cmp(&other.0.len())
    }

    pub fn literal_prefix(&self) -> Vec<String> {
        self.0
            .iter()
            .map_while(|s| match s {
                Seg::Lit(l) => Some(l.clone()),
                Seg::Star => None,
            })
            .collect()
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostName {
    pub name: String,
    pub wildcard: bool,
    pub base: String,
    pub reach: Reach,
}

impl HostName {
    pub fn parse(text: &str) -> Result<HostName, String> {
        let name = text.to_ascii_lowercase();
        let (wildcard, base) = match name.strip_prefix("*.") {
            Some(rest) => (true, rest.to_string()),
            None => (false, name.clone()),
        };
        if base.is_empty() || base.contains('*') {
            return Err(format!(
                "host `{text}`: a wildcard is exactly one `*` label on the left (`*.example.com`)"
            ));
        }
        for label in base.split('.') {
            let ok = !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
            if !ok {
                return Err(format!("host `{text}` is not a valid host name"));
            }
        }
        Ok(HostName {
            name,
            wildcard,
            base,
            reach: Reach::Public,
        })
    }

    pub fn matches(&self, host: &str) -> bool {
        if !self.wildcard {
            return host == self.name;
        }
        host.strip_suffix(self.base.as_str())
            .and_then(|h| h.strip_suffix('.'))
            .is_some_and(|label| !label.is_empty() && !label.contains('.'))
    }

    pub fn covered_by_domain(&self, domain: &str) -> bool {
        self.base == domain || self.base.ends_with(&format!(".{domain}"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trust {
    Shared,
    Isolated,
}

#[derive(Debug, Clone)]
pub struct Unit {
    pub id: String,
    pub framework: String,
    pub trust: Trust,
    pub calls: Vec<String>,
    pub provisions_hosts: bool,
}

#[derive(Debug, Clone)]
pub struct ResolvedMount {
    pub host_id: String,
    pub host: HostName,
    pub pattern: Pattern,
    pub unit: String,
}

#[derive(Debug, Clone)]
pub struct Space {
    pub declared: bool,
    pub hosts: BTreeMap<String, HostName>,
    pub units: BTreeMap<String, Unit>,
    pub mounts: Vec<ResolvedMount>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Owner {
    Mount(usize),
    Provisioned(String),
    Unowned(String),
    UnknownHost,
}
#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    Unit(String),
    NotFound,
}

pub const DEFAULT_HOST: &str = "main";

fn default_domain(route: &str) -> String {
    route
        .split("://")
        .last()
        .unwrap_or("")
        .split('/')
        .next()
        .unwrap_or("")
        .to_string()
}

impl Space {
    pub fn is_declared(cfg: &Config) -> bool {
        !cfg.hosts.is_empty() || !cfg.mounts.is_empty()
    }
    pub fn from_config(cfg: &Config) -> (Space, Vec<String>) {
        let declared = Self::is_declared(cfg);
        let mut problems = Vec::new();

        let mut units = BTreeMap::new();
        for (id, a) in &cfg.apps {
            let trust = match a.trust.as_str() {
                "" | "shared" => Trust::Shared,
                "isolated" => Trust::Isolated,
                other => {
                    problems.push(format!(
                        "[apps.{id}] trust = \"{other}\" is not a trust level. Use \"shared\" \
                         (the default) or \"isolated\"."
                    ));
                    Trust::Shared
                }
            };
            units.insert(
                id.clone(),
                Unit {
                    id: id.clone(),
                    framework: a.framework.clone(),
                    trust,
                    calls: a.calls.clone(),
                    provisions_hosts: a.provisions_hosts,
                },
            );
        }

        if !declared {
            let unit = if units.is_empty() || units.contains_key("web") {
                "web".to_string()
            } else {
                units.keys().next().cloned().unwrap_or_default()
            };
            units.entry(unit.clone()).or_insert_with(|| Unit {
                id: unit.clone(),
                framework: String::new(),
                trust: Trust::Shared,
                calls: Vec::new(),
                provisions_hosts: false,
            });
            let domain = default_domain(&cfg.deploy.route);
            let host = HostName::parse(&domain).unwrap_or(HostName {
                name: domain.clone(),
                wildcard: false,
                base: domain,
                reach: Reach::Public,
            });
            let mut hosts = BTreeMap::new();
            hosts.insert(DEFAULT_HOST.to_string(), host.clone());
            return (
                Space {
                    declared: false,
                    hosts,
                    mounts: vec![ResolvedMount {
                        host_id: DEFAULT_HOST.into(),
                        host,
                        pattern: Pattern(Vec::new()),
                        unit,
                    }],
                    units,
                },
                problems,
            );
        }

        let mut hosts: BTreeMap<String, HostName> = BTreeMap::new();
        let mut by_name: BTreeMap<String, String> = BTreeMap::new();
        for (id, decl) in &cfg.hosts {
            match HostName::parse(decl.name()) {
                Err(e) => problems.push(format!("[hosts] {id}: {e}")),
                Ok(mut h) => {
                    h.reach = decl.reach();
                    if let Some(first) = by_name.insert(h.name.clone(), id.clone()) {
                        problems.push(format!(
                            "[hosts] `{first}` and `{id}` both declare `{}`. A host is declared once.",
                            h.name
                        ));
                    }
                    hosts.insert(id.clone(), h);
                }
            }
        }

        for (id, u) in &units {
            for c in &u.calls {
                if c == id {
                    problems.push(format!("[apps.{id}] calls itself."));
                } else if !cfg.apps.contains_key(c) {
                    problems.push(format!(
                        "[apps.{id}] calls = [\"{c}\"] names an app that is not declared in [apps]."
                    ));
                }
            }
        }

        let mut mounts: Vec<ResolvedMount> = Vec::new();
        for (i, m) in cfg.mounts.iter().enumerate() {
            let at = format!("[[mounts]] #{} ({} {} -> {})", i + 1, m.host, m.path, m.app);
            let mut ok = true;
            if !hosts.contains_key(&m.host) && !cfg.hosts.contains_key(&m.host) {
                problems.push(format!(
                    "{at}: host `{}` is not declared in [hosts]. Declared: {}.",
                    m.host,
                    list(cfg.hosts.keys())
                ));
                ok = false;
            }
            if !units.contains_key(&m.app) {
                problems.push(format!(
                    "{at}: app `{}` is not declared in [apps]. Declared: {}.",
                    m.app,
                    list(units.keys())
                ));
                ok = false;
            }
            let pattern = match Pattern::parse(&m.path) {
                Ok(p) => p,
                Err(e) => {
                    problems.push(format!("{at}: {e}"));
                    ok = false;
                    Pattern(Vec::new())
                }
            };
            if ok {
                if let Some(host) = hosts.get(&m.host) {
                    mounts.push(ResolvedMount {
                        host_id: m.host.clone(),
                        host: host.clone(),
                        pattern,
                        unit: m.app.clone(),
                    });
                }
            }
        }

        for (i, a) in mounts.iter().enumerate() {
            for b in &mounts[i + 1..] {
                if a.host_id == b.host_id && a.pattern == b.pattern {
                    problems.push(format!(
                        "[[mounts]] {} {} is owned by both `{}` and `{}`. One host and pattern, one unit.",
                        a.host.name,
                        a.pattern.render(),
                        a.unit,
                        b.unit
                    ));
                }
            }
        }

        for (id, h) in &hosts {
            if !mounts.iter().any(|m| &m.host_id == id) {
                problems.push(format!(
                    "[hosts] {id} = \"{}\" has no mount, so nothing owns it. Add a [[mounts]] \
                     entry for it, or remove the host.",
                    h.name
                ));
            }
        }

        let provisioners: Vec<&String> = units
            .values()
            .filter(|u| u.provisions_hosts)
            .map(|u| &u.id)
            .collect();
        if provisioners.len() > 1 {
            problems.push(format!(
                "[apps] {} all set provisions_hosts. Provisioned hosts need one owner and one \
                 routing target, so at most one app holds the grant.",
                provisioners
                    .iter()
                    .map(|p| format!("`{p}`"))
                    .collect::<Vec<_>>()
                    .join(" and ")
            ));
        }

        if !cfg.deploy.route.is_empty() {
            problems.push(format!(
                "[deploy] route = \"{}\" is superseded by [hosts] and [[mounts]], which say \
                 where each app answers. Remove it.",
                cfg.deploy.route
            ));
        }
        let space = Space {
            declared,
            hosts,
            units,
            mounts,
        };
        if problems.is_empty() {
            if let Err(e) = space.cookie_domain() {
                problems.extend(e);
            }
        }
        problems.sort();
        problems.dedup();
        (space, problems)
    }

    pub fn load(root: &std::path::Path, cfg: &Config) -> (Space, Vec<String>) {
        let (mut space, problems) = Space::from_config(cfg);
        for (id, u) in space.units.iter_mut() {
            if u.framework.is_empty() {
                u.framework = crate::apps::framework_of(root, cfg, id);
            }
        }
        (space, problems)
    }

    pub fn provisioner(&self) -> Option<&Unit> {
        self.units.values().find(|u| u.provisions_hosts)
    }

    pub fn host_for(&self, host: &str) -> Option<&str> {
        let host = host.to_ascii_lowercase();
        let host = host.split(':').next().unwrap_or("").trim_end_matches('.');
        self.hosts
            .iter()
            .find(|(_, h)| !h.wildcard && h.name == host)
            .or_else(|| {
                self.hosts
                    .iter()
                    .find(|(_, h)| h.wildcard && h.matches(host))
            })
            .map(|(id, _)| id.as_str())
    }
    pub fn owner(&self, host: &str, path: &str) -> Owner {
        if !self.declared {
            return Owner::Mount(0);
        }
        let Some(host_id) = self.host_for(host) else {
            let bare = host.to_ascii_lowercase();
            let bare = bare.split(':').next().unwrap_or("").trim_end_matches('.');
            let under = self
                .hosts
                .iter()
                .find(|(_, h)| bare == h.base || bare.ends_with(&format!(".{}", h.base)));
            if let Some((id, _)) = under {
                return Owner::Unowned(id.clone());
            }
            return match self.provisioner() {
                Some(u) => Owner::Provisioned(u.id.clone()),
                None => Owner::UnknownHost,
            };
        };
        let segs = normalize_path(path);
        self.mounts
            .iter()
            .enumerate()
            .filter(|(_, m)| m.host_id == host_id && m.pattern.covers(&segs))
            .max_by(|(_, a), (_, b)| a.pattern.specificity(&b.pattern))
            .map(|(i, _)| Owner::Mount(i))
            .unwrap_or_else(|| Owner::Unowned(host_id.to_string()))
    }

    #[cfg(test)]
    pub fn resolve(&self, host: &str, path: &str) -> Resolution {
        match self.owner(host, path) {
            Owner::Mount(i) => Resolution::Unit(self.mounts[i].unit.clone()),
            Owner::Provisioned(u) => Resolution::Unit(u),
            Owner::Unowned(_) | Owner::UnknownHost => Resolution::NotFound,
        }
    }
    pub fn shadowed_by(&self, i: usize) -> Vec<usize> {
        let a = &self.mounts[i];
        let mut v: Vec<usize> = self
            .mounts
            .iter()
            .enumerate()
            .filter(|(j, b)| {
                *j != i
                    && b.host_id == a.host_id
                    && b.pattern.overlaps(&a.pattern)
                    && b.pattern.specificity(&a.pattern) == Ordering::Greater
            })
            .map(|(j, _)| j)
            .collect();
        v.sort_by(|x, y| {
            self.mounts[*y]
                .pattern
                .specificity(&self.mounts[*x].pattern)
        });
        v
    }
    pub fn table(&self) -> String {
        let mut rows: Vec<usize> = (0..self.mounts.len()).collect();
        rows.sort_by(|a, b| {
            let (x, y) = (&self.mounts[*a], &self.mounts[*b]);
            (x.host.wildcard, &x.host.name)
                .cmp(&(y.host.wildcard, &y.host.name))
                .then(y.pattern.specificity(&x.pattern))
        });
        let mut out = String::from("host                       pattern                    unit\n");
        for i in rows {
            let m = &self.mounts[i];
            let shadows: Vec<String> = self
                .shadowed_by(i)
                .into_iter()
                .map(|j| {
                    format!(
                        "{} ({})",
                        self.mounts[j].pattern.render(),
                        self.mounts[j].unit
                    )
                })
                .collect();
            let note = if shadows.is_empty() {
                String::new()
            } else {
                format!("   shadowed by {}", shadows.join(", "))
            };
            out.push_str(&format!(
                "{:<26} {:<26} {}{}\n",
                m.host.name,
                m.pattern.render(),
                m.unit,
                note
            ));
        }
        for (_, h) in self.hosts.iter().filter(|(_, h)| !h.wildcard) {
            if let Some((_, w)) = self
                .hosts
                .iter()
                .find(|(_, w)| w.wildcard && w.matches(&h.name))
            {
                out.push_str(&format!(
                    "{} is a literal host: it shadows {} for every path, mounted or not\n",
                    h.name, w.name
                ));
            }
        }
        if let Some(u) = self.provisioner() {
            out.push_str(&format!(
                "{:<26} {:<26} {}   provisioned hosts, every path\n",
                "(provisioned)", "/", u.id
            ));
        }
        out
    }
}

fn list<'a>(it: impl Iterator<Item = &'a String>) -> String {
    let v: Vec<&str> = it.map(String::as_str).collect();
    if v.is_empty() {
        "none".into()
    } else {
        v.join(", ")
    }
}

pub fn security_framework(out: &str, format: &str) -> &'static str {
    match (
        format,
        out.split('/')
            .skip(2)
            .collect::<Vec<_>>()
            .join("/")
            .as_str(),
    ) {
        ("headers-file", _) => "astro",
        ("ts-objects", _) => "next",
        ("ts-pairs", "app/security.generated.ts") => "react-router",
        _ => "tanstack-start",
    }
}

pub fn expand_pipeline(root: &std::path::Path, cfg: &Config, p: &mut crate::pipeline::Pipeline) {
    if !Space::is_declared(cfg) {
        return;
    }
    if p.executor == "fid-deploy" {
        p.outputs = crate::commands::derive::unit_deploy_outputs(root, cfg);
        return;
    }
    if p.executor != "fid-security" {
        return;
    }
    let (space, _) = Space::from_config(cfg);
    let Some(out) = p.outputs.first().cloned() else {
        return;
    };
    let format = p.args.first().cloned().unwrap_or_default();
    let want = security_framework(&out, &format);
    let rest = out.strip_prefix("apps/web/").unwrap_or(&out).to_string();
    p.outputs = space
        .units
        .keys()
        .filter(|u| {
            let fw = crate::apps::framework_of(root, cfg, u);
            fw == want
        })
        .map(|u| format!("apps/{u}/{rest}"))
        .collect();
}

pub fn builtin_pipeline(root: &std::path::Path, cfg: &Config) -> Option<crate::pipeline::Pipeline> {
    if !Space::is_declared(cfg) {
        return None;
    }
    let (space, _) = Space::load(root, cfg);
    Some(crate::pipeline::Pipeline {
        name: "address".into(),
        executor: "fid-address".into(),
        args: Vec::new(),
        outputs: space
            .units
            .keys()
            .map(|u| render::module_path(&space, u))
            .collect(),
        working_dir: None,
        inputs: Vec::new(),
    })
}

pub fn problems(cfg: &Config) -> Vec<String> {
    Space::from_config(cfg).1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(extra: &str) -> Config {
        toml::from_str(&format!(
            "[product]\nname = \"p\"\nversion = \"0.1.0\"\n{extra}"
        ))
        .unwrap()
    }

    const SPLIT: &str = r#"
[hosts]
main = "aleksa.works"
gifts = "from.aleksa.works"
spaces = "*.aleksa.works"
[apps.web]
framework = "astro"
[apps.gift-engine]
framework = "astro"
trust = "isolated"
[apps.spaces]
framework = "astro"
trust = "isolated"
provisions_hosts = true
[[mounts]]
host = "main"
path = "/"
app = "web"
[[mounts]]
host = "gifts"
path = "/to"
app = "gift-engine"
[[mounts]]
host = "spaces"
path = "/"
app = "spaces"
"#;

    fn space(extra: &str) -> Space {
        let (s, p) = Space::from_config(&cfg(extra));
        assert!(p.is_empty(), "{p:?}");
        s
    }

    fn who(s: &Space, host: &str, path: &str) -> String {
        match s.resolve(host, path) {
            Resolution::Unit(u) => u,
            Resolution::NotFound => "404".into(),
        }
    }

    fn problems_of(extra: &str) -> String {
        Space::from_config(&cfg(extra)).1.join("\n")
    }

    #[test]
    fn the_example_resolves_as_the_brief_says() {
        let s = space(SPLIT);
        assert_eq!(who(&s, "aleksa.works", "/anything"), "web");
        assert_eq!(who(&s, "from.aleksa.works", "/to/alex/gift"), "gift-engine");
        assert_eq!(who(&s, "from.aleksa.works", "/to/"), "gift-engine");
        assert_eq!(who(&s, "from.aleksa.works", "/other"), "404");
        assert_eq!(who(&s, "from.aleksa.works", "/"), "404");
        assert_eq!(who(&s, "alex.aleksa.works", "/x"), "spaces");
        assert_eq!(who(&s, "customer.example", "/x"), "spaces");
        assert_eq!(who(&s, "a.b.aleksa.works", "/x"), "404");
        assert_eq!(who(&s, "x.from.aleksa.works", "/to"), "404");
    }

    #[test]
    fn encoded_dots_slashes_and_letters_normalize_like_their_plain_forms() {
        let plain = vec!["to".to_string(), "x".to_string(), "card".to_string()];
        for p in [
            "/t%6f/x/card",
            "/to%2fx%2Fcard",
            "/to\\x\\card",
            "/to/%2e/x/card",
            "/to/y/%2E%2e/x/card",
        ] {
            assert_eq!(normalize_path(p), plain, "{p}");
        }
        assert_eq!(normalize_path("/a/%252e%252e"), ["a", "%252e%252e"]);
        assert_eq!(normalize_path("/caf%c3%a9"), ["caf%c3%a9"]);
    }

    #[test]
    fn a_wildcard_is_one_label_and_literals_beat_it() {
        let h = HostName::parse("*.aleksa.works").unwrap();
        assert!(h.matches("alex.aleksa.works"));
        assert!(!h.matches("aleksa.works"));
        assert!(!h.matches("a.b.aleksa.works"));
        assert!(HostName::parse("a.*.works").is_err());
        assert!(HostName::parse("*.*.works").is_err());
        let s = space(&SPLIT.replace("provisions_hosts = true", ""));
        assert_eq!(who(&s, "a.b.aleksa.works", "/"), "404");
        assert_eq!(who(&s, "from.aleksa.works", "/zzz"), "404");
        assert_eq!(who(&s, "alex.aleksa.works", "/"), "spaces");
    }

    #[test]
    fn every_pattern_covers_its_subtree_and_star_is_one_segment() {
        let p = Pattern::parse("/to").unwrap();
        let q = Pattern::parse("/to/*").unwrap();
        let n = |s: &str| normalize_path(s);
        assert!(p.covers(&n("/to")) && p.covers(&n("/to/a/b")));
        assert!(!q.covers(&n("/to")));
        assert!(q.covers(&n("/to/alex")) && q.covers(&n("/to/alex/anything")));
        assert!(!p.covers(&n("/tomato")));
    }

    #[test]
    fn paths_are_normalized_before_matching() {
        assert_eq!(normalize_path("/to//a/./b/../c/?x=1#y"), ["to", "a", "c"]);
        assert_eq!(normalize_path("/to/%2e%2e/admin"), ["admin"]);
        assert_eq!(normalize_path("/to/"), ["to"]);
        assert_eq!(normalize_path("/.."), Vec::<String>::new());
    }

    #[test]
    fn precedence_ignores_declaration_order_and_the_literal_wins_at_the_earlier_segment() {
        let body = |a: &str, b: &str| {
            format!(
                "[hosts]\nh = \"x.test\"\n[apps.u1]\n[apps.u2]\n[apps.u3]\n\
                 [[mounts]]\nhost=\"h\"\npath=\"{a}\"\napp=\"u1\"\n\
                 [[mounts]]\nhost=\"h\"\npath=\"{b}\"\napp=\"u2\"\n\
                 [[mounts]]\nhost=\"h\"\npath=\"/\"\napp=\"u3\"\n"
            )
        };
        for (a, b) in [("/to/*/x", "/to/y/*"), ("/to/y/*", "/to/*/x")] {
            let s = space(&body(a, b));
            let want = if a == "/to/*/x" { "u2" } else { "u1" };
            assert_eq!(who(&s, "x.test", "/to/y/x"), want, "{a} {b}");
            assert_eq!(
                who(&s, "x.test", "/to/z/x"),
                if a == "/to/*/x" { "u1" } else { "u2" }
            );
            assert_eq!(who(&s, "x.test", "/to"), "u3");
        }
        let s = space(&body("/to/*", "/to/that/those/*"));
        assert_eq!(who(&s, "x.test", "/to/that/those/z"), "u2");
        assert_eq!(who(&s, "x.test", "/to/that/z"), "u1");
        assert_eq!(who(&s, "x.test", "/to/other"), "u1");
    }

    #[test]
    fn the_table_says_which_mounts_shadow_which() {
        let t = space(SPLIT).table();
        assert!(t.contains("from.aleksa.works"), "{t}");
        assert!(
            t.contains("from.aleksa.works is a literal host: it shadows *.aleksa.works"),
            "{t}"
        );
        assert!(t.contains("(provisioned)"), "{t}");
    }

    #[test]
    fn invariant_1_identical_mounts_and_unmounted_hosts_are_errors() {
        let dup = format!("{SPLIT}[[mounts]]\nhost = \"gifts\"\npath = \"/to/\"\napp = \"web\"\n");
        let p = problems_of(&dup);
        assert!(
            p.contains("from.aleksa.works /to is owned by both `gift-engine` and `web`"),
            "{p}"
        );
        let bare = problems_of("[hosts]\nmain = \"a.test\"\nother = \"b.test\"\n[apps.web]\n[[mounts]]\nhost=\"main\"\npath=\"/\"\napp=\"web\"\n");
        assert!(
            bare.contains("[hosts] other = \"b.test\" has no mount"),
            "{bare}"
        );
    }

    #[test]
    fn invariant_3_mounts_and_calls_reference_declared_things() {
        let p = problems_of(
            "[hosts]\nmain = \"a.test\"\n[apps.web]\ncalls = [\"ghost\"]\n[[mounts]]\nhost=\"nope\"\npath=\"/\"\napp=\"web\"\n[[mounts]]\nhost=\"main\"\npath=\"/\"\napp=\"phantom\"\n",
        );
        assert!(p.contains("host `nope` is not declared in [hosts]"), "{p}");
        assert!(p.contains("app `phantom` is not declared in [apps]"), "{p}");
        assert!(p.contains("calls = [\"ghost\"]"), "{p}");
    }

    #[test]
    fn invariant_5_one_provisioner() {
        let p = problems_of(&SPLIT.replace(
            "[apps.gift-engine]",
            "[apps.gift-engine]\nprovisions_hosts = true",
        ));
        assert!(
            p.contains("`gift-engine` and `spaces` all set provisions_hosts"),
            "{p}"
        );
    }

    #[test]
    fn no_declaration_is_one_host_one_root_mount_one_unit() {
        let s = space("[deploy]\nroute = \"example.com/*\"\ncompatibility_date = \"2025-01-01\"\n");
        assert!(!s.declared);
        assert_eq!(s.hosts[DEFAULT_HOST].name, "example.com");
        assert_eq!(s.mounts.len(), 1);
        assert_eq!(who(&s, "example.com", "/any/where"), "web");
        let s = space("[apps.site]\nframework = \"astro\"\n");
        assert_eq!(s.mounts[0].unit, "site");
    }

    #[test]
    fn a_host_is_a_string_or_a_table_and_both_mean_public_without_reach() {
        let cfg: Config = toml::from_str(
            "[product]\nname = \"p\"\n[hosts]\nmain = \"example.com\"\n\
             [hosts.lan]\nname = \"p.local\"\nreach = \"lan\"\n\
             [hosts.plain]\nname = \"plain.example.com\"\n",
        )
        .unwrap();
        assert_eq!(cfg.hosts["main"].reach(), Reach::Public);
        assert_eq!(cfg.hosts["plain"].reach(), Reach::Public);
        assert_eq!(cfg.hosts["lan"].reach(), Reach::Lan);
        assert_eq!(cfg.hosts["lan"].name(), "p.local");
        let (space, _) = Space::from_config(&cfg);
        assert_eq!(space.hosts["lan"].reach, Reach::Lan);
        assert_eq!(space.hosts["main"].reach, Reach::Public);
        // A table keeps its form when the file is written back.
        let back = toml::to_string(&cfg).unwrap();
        assert!(back.contains("reach = \"lan\""), "{back}");
    }

    #[test]
    fn an_unknown_reach_is_refused() {
        let e = toml::from_str::<Config>(
            "[product]\nname = \"p\"\n[hosts.x]\nname = \"x.local\"\nreach = \"wide\"\n",
        )
        .err()
        .unwrap()
        .to_string();
        assert!(
            e.contains("did not match any variant") || e.contains("wide"),
            "{e}"
        );
    }
}
