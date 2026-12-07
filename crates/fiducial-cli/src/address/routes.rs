use std::path::Path;

use super::{Pattern, ResolvedMount, Seg, Space};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    pub pattern: Pattern,
    pub subtree: bool,
    pub source: String,
}

fn segment(name: &str) -> Option<(Option<Seg>, bool)> {
    if name.starts_with('_')
        || (name.starts_with('(') && name.ends_with(')'))
        || name.starts_with('@')
    {
        return Some((None, false));
    }
    if name.starts_with("[[...") || name.starts_with("[...") {
        return Some((None, true));
    }
    if name.starts_with("[[") && name.ends_with("]]") {
        return None;
    }
    if name.starts_with('[') && name.ends_with(']') {
        return Some((Some(Seg::Star), false));
    }
    Some((Some(Seg::Lit(name.to_string())), false))
}

fn route_of(parts: &[&str], source: &str) -> Vec<Route> {
    let mut variants: Vec<(Vec<Seg>, bool)> = vec![(Vec::new(), false)];
    for part in parts {
        match segment(part) {
            Some((Some(s), _)) => variants.iter_mut().for_each(|(v, _)| v.push(s.clone())),
            Some((None, true)) => variants.iter_mut().for_each(|(_, sub)| *sub = true),
            Some((None, false)) => {}
            None => {
                let mut with = variants.clone();
                with.iter_mut().for_each(|(v, _)| v.push(Seg::Star));
                variants.extend(with);
            }
        }
    }
    variants
        .into_iter()
        .map(|(segs, subtree)| Route {
            pattern: Pattern(segs),
            subtree,
            source: source.to_string(),
        })
        .collect()
}

fn files(dir: &Path, rel: &str, out: &mut Vec<String>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = read.filter_map(|e| e.ok()).collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().to_string();
        let path = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        if e.path().is_dir() {
            if name != "node_modules" {
                files(&e.path(), &path, out);
            }
        } else {
            out.push(path);
        }
    }
}

pub fn calls_validator(root: &Path, unit: &str) -> bool {
    fn scan(dir: &Path) -> bool {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return false;
        };
        for e in entries.filter_map(|e| e.ok()) {
            let path = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if path.is_dir() {
                if matches!(
                    name.as_str(),
                    "node_modules" | "dist" | ".astro" | ".next" | ".svelte-kit" | ".wrangler"
                ) {
                    continue;
                }
                if scan(&path) {
                    return true;
                }
            } else if !name.ends_with(".generated.ts")
                && [".ts", ".tsx", ".js", ".mjs", ".astro", ".svelte"]
                    .iter()
                    .any(|x| name.ends_with(x))
                && std::fs::read_to_string(&path).is_ok_and(|t| {
                    t.lines().any(|l| {
                        let l = l.trim_start();
                        !l.starts_with("//") && !l.starts_with('*') && l.contains("provisionable(")
                    })
                })
            {
                return true;
            }
        }
        false
    }
    scan(&root.join("apps").join(unit))
}

pub fn enumerate(root: &Path, unit: &str, framework: &str) -> Option<Vec<Route>> {
    let app = root.join("apps").join(unit);
    let mut found = Vec::new();
    match framework {
        "astro" => {
            let base = app.join("src/pages");
            let mut all = Vec::new();
            files(&base, "", &mut all);
            for f in all {
                let Some((stem, ext)) = f.rsplit_once('.') else {
                    continue;
                };
                if !["astro", "md", "mdx", "html", "ts", "js"].contains(&ext) {
                    continue;
                }
                let mut parts: Vec<&str> = stem.split('/').collect();
                if parts.last() == Some(&"index") {
                    parts.pop();
                }
                if parts.iter().any(|p| p.starts_with('_')) {
                    continue;
                }
                found.extend(route_of(&parts, &format!("apps/{unit}/src/pages/{f}")));
            }
        }
        "next" => {
            for dir in ["src/app", "app"] {
                let base = app.join(dir);
                if !base.is_dir() {
                    continue;
                }
                let mut all = Vec::new();
                files(&base, "", &mut all);
                for f in all {
                    let (dirs, file) = f.rsplit_once('/').unwrap_or(("", f.as_str()));
                    let is_route = file.rsplit_once('.').is_some_and(|(n, e)| {
                        (n == "page" && ["tsx", "jsx", "ts", "js", "mdx"].contains(&e))
                            || (n == "route" && ["ts", "js"].contains(&e))
                    });
                    if !is_route {
                        continue;
                    }
                    let parts: Vec<&str> = dirs.split('/').filter(|p| !p.is_empty()).collect();
                    found.extend(route_of(&parts, &format!("apps/{unit}/{dir}/{f}")));
                }
                break;
            }
        }
        "sveltekit" => {
            let base = app.join("src/routes");
            let mut all = Vec::new();
            files(&base, "", &mut all);
            for f in all {
                let (dirs, file) = f.rsplit_once('/').unwrap_or(("", f.as_str()));
                if file != "+page.svelte" && !file.starts_with("+server.") {
                    continue;
                }
                let parts: Vec<&str> = dirs.split('/').filter(|p| !p.is_empty()).collect();
                found.extend(route_of(&parts, &format!("apps/{unit}/src/routes/{f}")));
            }
        }
        _ => return None,
    }
    found.sort_by(|a, b| {
        a.source
            .cmp(&b.source)
            .then(a.pattern.render().cmp(&b.pattern.render()))
    });
    found.dedup();
    Some(found)
}

fn covers_route(m: &ResolvedMount, r: &Route) -> bool {
    m.pattern.0.len() <= r.pattern.0.len()
        && m.pattern
            .0
            .iter()
            .zip(&r.pattern.0)
            .all(|(a, b)| match (a, b) {
                (Seg::Star, _) => true,
                (Seg::Lit(x), Seg::Lit(y)) => x == y,
                (Seg::Lit(_), Seg::Star) => false,
            })
}

impl Space {
    pub fn route_conflicts(&self, unit: &str, routes: &[Route]) -> Vec<String> {
        let mut out = Vec::new();
        let hosts: Vec<_> = self
            .hosts_of(unit)
            .into_iter()
            .map(|h| h.name.clone())
            .collect();
        for host in hosts {
            for r in routes {
                let covering = |own: bool| {
                    self.mounts
                        .iter()
                        .filter(|m| {
                            m.host.name == host && (m.unit == unit) == own && covers_route(m, r)
                        })
                        .max_by(|a, b| a.pattern.specificity(&b.pattern))
                };
                let (Some(mine), Some(other)) = (covering(true), covering(false)) else {
                    continue;
                };
                if other.pattern.specificity(&mine.pattern) == std::cmp::Ordering::Greater {
                    let m = other;
                    let shown = format!(
                        "{}{}",
                        r.pattern.render().trim_end_matches('/'),
                        if r.subtree { "/**" } else { "" }
                    );
                    out.push(format!(
                        "{}: route `{}` on {host} falls inside the mount {} {} owned by `{}`. \
                         Move the route, or move that mount.",
                        r.source,
                        if shown.is_empty() { "/" } else { &shown },
                        m.host.name,
                        m.pattern.render(),
                        m.unit
                    ));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    fn write(root: &Path, rel: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, "").unwrap();
    }

    fn rendered(rs: &[Route]) -> Vec<String> {
        rs.iter()
            .map(|r| {
                if r.subtree {
                    format!("{}/**", r.pattern.render().trim_end_matches('/'))
                } else {
                    r.pattern.render()
                }
            })
            .collect()
    }

    #[test]
    fn astro_pages_become_routes() {
        let t = tempfile::tempdir().unwrap();
        for f in [
            "index.astro",
            "to/[id].astro",
            "to/[id]/gift.astro",
            "blog/[...slug].astro",
            "_private.astro",
            "feed.xml.ts",
        ] {
            write(t.path(), &format!("apps/web/src/pages/{f}"));
        }
        let r = enumerate(t.path(), "web", "astro").unwrap();
        let mut got = rendered(&r);
        got.sort();
        assert_eq!(got, ["/", "/blog/**", "/feed.xml", "/to/*", "/to/*/gift"]);
    }

    #[test]
    fn next_and_sveltekit_routes_drop_groups_and_read_dynamic_segments() {
        let t = tempfile::tempdir().unwrap();
        for f in [
            "src/app/page.tsx",
            "src/app/(shop)/cart/page.tsx",
            "src/app/api/[id]/route.ts",
            "src/app/docs/[[...rest]]/page.tsx",
        ] {
            write(t.path(), &format!("apps/w/{f}"));
        }
        let mut got = rendered(&enumerate(t.path(), "w", "next").unwrap());
        got.sort();
        assert_eq!(got, ["/", "/api/*", "/cart", "/docs/**"]);
        for f in [
            "src/routes/+page.svelte",
            "src/routes/[lang=x]/about/+page.svelte",
            "src/routes/files/[[opt]]/+page.svelte",
            "src/routes/api/+server.ts",
        ] {
            write(t.path(), &format!("apps/s/{f}"));
        }
        let mut got = rendered(&enumerate(t.path(), "s", "sveltekit").unwrap());
        got.sort();
        assert_eq!(got, ["/", "/*/about", "/api", "/files", "/files/*"]);
        assert!(enumerate(t.path(), "s", "hono").is_none());
    }

    #[test]
    fn a_route_inside_another_units_mount_is_named() {
        let cfg: Config = toml::from_str(
            "[product]\nname=\"p\"\nversion=\"0.1.0\"\n[hosts]\nh=\"x.test\"\n[apps.web]\n[apps.gift]\n\
             [[mounts]]\nhost=\"h\"\npath=\"/\"\napp=\"web\"\n[[mounts]]\nhost=\"h\"\npath=\"/to\"\napp=\"gift\"\n",
        )
        .unwrap();
        let (s, p) = Space::from_config(&cfg);
        assert!(p.is_empty());
        let t = tempfile::tempdir().unwrap();
        for f in [
            "index.astro",
            "about.astro",
            "to/index.astro",
            "[...slug].astro",
        ] {
            write(t.path(), &format!("apps/web/src/pages/{f}"));
        }
        let routes = enumerate(t.path(), "web", "astro").unwrap();
        let c = s.route_conflicts("web", &routes).join("\n");
        assert!(
            c.contains("route `/to` on x.test falls inside the mount x.test /to owned by `gift`"),
            "{c}"
        );
        assert_eq!(c.lines().count(), 1, "{c}");
        write(t.path(), "apps/gift/src/pages/to/[id].astro");
        write(t.path(), "apps/gift/src/pages/index.astro");
        let gift = enumerate(t.path(), "gift", "astro").unwrap();
        assert!(s.route_conflicts("gift", &gift).is_empty());
    }
}
