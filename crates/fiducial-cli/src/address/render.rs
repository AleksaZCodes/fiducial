use super::{policy::Policy, Space};

pub const RESOLVER_TS: &str = r#"export type Mount = { readonly host: string; readonly path: string; readonly unit: string };

export type Table = {
  readonly hosts: readonly string[];
  readonly mounts: readonly Mount[];
  readonly provisioned?: string | null;
};

function decodePath(path: string): string {
  return path.replace(/\\/g, "/").replace(/%([0-9a-f]{2})/gi, (m, h) => {
    const c = String.fromCharCode(parseInt(h, 16));
    if (c === "/" || c === "\\") return "/";
    return /[A-Za-z0-9._~-]/.test(c) ? c : m;
  });
}

export function normalizePath(path: string): string[] {
  const out: string[] = [];
  for (const seg of decodePath(path.split(/[?#]/)[0]).split("/")) {
    if (seg === "" || seg === ".") continue;
    if (seg === "..") out.pop();
    else out.push(seg);
  }
  return out;
}

function hostMatches(pattern: string, host: string): boolean {
  if (!pattern.startsWith("*.")) return pattern === host;
  const base = pattern.slice(2);
  if (!host.endsWith("." + base)) return false;
  const label = host.slice(0, host.length - base.length - 1);
  return label.length > 0 && !label.includes(".");
}

export function hostOf(hosts: readonly string[], host: string): string | null {
  const h = host.toLowerCase().split(":")[0].replace(/\.$/, "");
  return (
    hosts.find((x) => !x.startsWith("*.") && x === h) ??
    hosts.find((x) => x.startsWith("*.") && hostMatches(x, h)) ??
    null
  );
}

function covers(pattern: readonly string[], path: readonly string[]): boolean {
  return path.length >= pattern.length && pattern.every((p, i) => p === "*" || p === path[i]);
}

function compare(a: readonly string[], b: readonly string[]): number {
  for (let i = 0; i < Math.min(a.length, b.length); i++) {
    if (a[i] === b[i]) continue;
    if (a[i] === "*") return -1;
    if (b[i] === "*") return 1;
    return a[i] < b[i] ? -1 : 1;
  }
  return a.length - b.length;
}

export function resolve(table: Table, host: string, path: string): string | null {
  const known = hostOf(table.hosts, host);
  if (known === null) {
    const h = host.toLowerCase().split(":")[0].replace(/\.$/, "");
    const inside = table.hosts.some((x) => {
      const base = x.startsWith("*.") ? x.slice(2) : x;
      return h === base || h.endsWith("." + base);
    });
    return inside ? null : table.provisioned ?? null;
  }
  const segs = normalizePath(path);
  let best: { pattern: string[]; unit: string } | null = null;
  for (const m of table.mounts) {
    if (m.host !== known) continue;
    const pattern = normalizePath(m.path);
    if (!covers(pattern, segs)) continue;
    if (best === null || compare(pattern, best.pattern) > 0) best = { pattern, unit: m.unit };
  }
  return best === null ? null : best.unit;
}
"#;

pub fn q(v: &str) -> String {
    serde_json::to_string(v).unwrap_or_default()
}

pub fn list(v: &[String]) -> String {
    if v.is_empty() {
        "[]".to_string()
    } else {
        format!(
            "[{}]",
            v.iter().map(|s| q(s)).collect::<Vec<_>>().join(", ")
        )
    }
}

pub fn mount_rows(space: &Space, pick: impl Fn(&super::ResolvedMount) -> bool) -> String {
    let rows: Vec<String> = space
        .mounts
        .iter()
        .filter(|m| pick(m))
        .map(|m| {
            format!(
                "  {{ host: {}, path: {}, unit: {} }},\n",
                q(&m.host.name),
                q(&m.pattern.render()),
                q(&m.unit)
            )
        })
        .collect();
    rows.concat()
}

pub const DERIVED: &str = "// Derived by fid-address from [hosts], [[mounts]] and [apps] in fiducial.toml — do not edit.\n";

pub fn framework_dir(framework: &str) -> &'static str {
    match framework {
        "react-router" => "app",
        "tanstack-start" => "src",
        _ => "src/generated",
    }
}

pub fn module_path(space: &Space, unit: &str) -> String {
    let framework = &space.units[unit].framework;
    format!(
        "apps/{unit}/{}/address.generated.ts",
        framework_dir(framework)
    )
}

pub fn unit_module(space: &Space, unit: &str) -> String {
    let provisioned = space.provisioner().map(|p| p.id.as_str()) == Some(unit);
    let own_hosts: Vec<String> = if provisioned {
        space.hosts.values().map(|h| h.name.clone()).collect()
    } else {
        space
            .hosts_of(unit)
            .iter()
            .map(|h| h.name.clone())
            .collect()
    };
    let on_my_hosts = |m: &super::ResolvedMount| own_hosts.contains(&m.host.name);
    let policy = space.policy(unit);

    let mut s = String::from(DERIVED);
    s.push('\n');
    s.push_str(RESOLVER_TS);
    s.push_str(&format!("\nexport const unit = {};\n", q(unit)));
    let mut shown_hosts = own_hosts.clone();
    shown_hosts.sort();
    s.push_str(&format!(
        "\nexport const hosts: readonly string[] = {};\n",
        list(&shown_hosts)
    ));
    s.push_str("\nexport const mounts: readonly Mount[] = [\n");
    s.push_str(&mount_rows(space, |m| m.unit == unit));
    s.push_str("];\n\nexport const reserved: readonly Mount[] = [\n");
    s.push_str(&mount_rows(space, |m| m.unit != unit && on_my_hosts(m)));
    s.push_str("];\n");
    s.push_str(&format!(
        "\nexport const provisionsHosts = {provisioned};\n"
    ));
    s.push_str(
        "\nconst table: Table = { hosts, mounts: [...mounts, ...reserved], provisioned: provisionsHosts ? unit : null };\n\
         \nexport function ownerOf(host: string, path: string): string | null {\n  return resolve(table, host, path);\n}\n\
         \nexport function isReserved(host: string, path: string): boolean {\n  const owner = ownerOf(host, path);\n  return owner !== null && owner !== unit;\n}\n",
    );
    s.push_str(&policy_ts(&policy));
    if provisioned || policy.runtime_origins {
        s.push_str(&provisioning_ts(space));
    }
    s
}

fn provisioning_ts(space: &Space) -> String {
    let mut declared: Vec<String> = space.hosts.values().map(|h| h.base.clone()).collect();
    declared.sort();
    declared.dedup();
    format!(
        "\nconst declaredDomains: readonly string[] = {};\n\
         \nexport function provisionable(hostname: string): boolean {{\n  const h = hostname.trim().toLowerCase();\n  if (h.length === 0 || h.length > 253) return false;\n  const labels = h.split(\".\");\n  if (labels.length < 2) return false;\n  if (!labels.every((l) => /^[a-z0-9]([a-z0-9-]{{0,61}}[a-z0-9])?$/.test(l))) return false;\n  if (/^[0-9]+$/.test(labels[labels.length - 1])) return false;\n  return !declaredDomains.some((d) => h === d || h.endsWith(\".\" + d) || d.endsWith(\".\" + h));\n}}\n\
         \nexport function runtimeOriginAllowed(origin: string, registered: (hostname: string) => boolean): boolean {{\n  let url: URL;\n  try {{\n    url = new URL(origin);\n  }} catch {{\n    return false;\n  }}\n  if (url.protocol !== \"https:\" || url.origin !== origin) return false;\n  return provisionable(url.hostname) && registered(url.hostname);\n}}\n",
        list(&declared)
    )
}

fn policy_ts(p: &Policy) -> String {
    let trust = match p.trust {
        super::Trust::Shared => "shared",
        super::Trust::Isolated => "isolated",
    };
    let cookie = p
        .cookie_domain
        .as_deref()
        .map(q)
        .unwrap_or_else(|| "null".to_string());
    format!(
        "\nexport const policy = {{\n  trust: {} as \"shared\" | \"isolated\",\n  sessionCookie: {},\n  cookieDomain: {} as string | null,\n  connectSrc: {} as readonly string[],\n  frameAncestors: {} as readonly string[],\n  cors: {{ credentialed: {} as readonly string[], plain: {} as readonly string[] }},\n}};\n\
         \nfunction originMatches(pattern: string, origin: string): boolean {{\n  const wildcard = pattern.indexOf(\"://*.\");\n  if (wildcard < 0) return pattern === origin;\n  const scheme = pattern.slice(0, wildcard + 3);\n  if (!origin.startsWith(scheme)) return false;\n  return hostOf([pattern.slice(wildcard + 3)], origin.slice(scheme.length)) !== null;\n}}\n\
         \nexport function originAllowed(origin: string, credentialed: boolean): boolean {{\n  const list = credentialed ? policy.cors.credentialed : [...policy.cors.credentialed, ...policy.cors.plain];\n  return list.some((p) => originMatches(p, origin));\n}}\n",
        q(trust),
        p.session_cookie,
        cookie,
        list(&p.connect_src),
        list(&p.frame_ancestors),
        list(&p.cors_credentialed),
        list(&p.cors_plain),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::address::Resolution;
    use crate::config::Config;

    pub const SPLIT: &str = r#"
[hosts]
main = "aleksa.works"
gifts = "from.aleksa.works"
spaces = "*.aleksa.works"
[apps.web]
framework = "astro"
[apps.gift]
framework = "astro"
trust = "isolated"
[apps.card]
framework = "astro"
trust = "isolated"
[apps.thanks]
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
app = "gift"
[[mounts]]
host = "gifts"
path = "/to/*/card"
app = "card"
[[mounts]]
host = "gifts"
path = "/to/that/those/*"
app = "thanks"
[[mounts]]
host = "spaces"
path = "/"
app = "spaces"
"#;

    #[test]
    fn the_generated_resolver_agrees_with_the_rust_one_on_every_request() {
        let cfg: Config = toml::from_str(&format!(
            "[product]\nname = \"p\"\nversion = \"0.1.0\"\n{SPLIT}"
        ))
        .unwrap();
        let (space, problems) = Space::from_config(&cfg);
        assert!(problems.is_empty(), "{problems:?}");
        let dir = tempfile::tempdir().unwrap();
        for u in space.units.keys() {
            std::fs::write(dir.path().join(format!("{u}.ts")), unit_module(&space, u)).unwrap();
        }
        let hosts = [
            "aleksa.works",
            "from.aleksa.works",
            "FROM.aleksa.works:8787",
            "alex.aleksa.works",
            "a.b.aleksa.works",
            "x.from.aleksa.works",
            "customer.example",
        ];
        let paths = [
            "/",
            "/to",
            "/to/",
            "/to/alex",
            "/to/alex/card",
            "/to/alex/card/x",
            "/to/alex/other",
            "/to/that/those/z",
            "/to/that/card",
            "/to/that/those",
            "/to/y/card",
            "/other",
            "/to/%2e%2e/admin",
            "/to//a/./b",
            "/to/../to/x/card",
            "/a?b=/to",
            "/to/x/card#f",
            "/t%6f/x/card",
            "/to%2fx%2fcard",
            "/to\\x\\card",
            "/to/%252e%252e/admin",
            "/to/x%2Fcard",
            "/caf%c3%a9",
        ];
        let mut script = String::from("const out = [];\n");
        for u in space.units.keys() {
            script.push_str(&format!("import * as m_{} from \"./{u}.ts\";\n", u));
        }
        script.push_str(&format!(
            "const hosts = {};\nconst paths = {};\n",
            serde_json::to_string(&hosts).unwrap(),
            serde_json::to_string(&paths).unwrap()
        ));
        for u in space.units.keys() {
            script.push_str(&format!(
                "for (const h of hosts) for (const p of paths) out.push([\"{u}\", h, p, m_{u}.ownerOf(h, p)]);\n"
            ));
        }
        script.push_str("console.log(JSON.stringify(out));\n");
        std::fs::write(dir.path().join("run.mts"), script).unwrap();
        let ran = std::process::Command::new("node")
            .args(["--experimental-strip-types", "--no-warnings", "run.mts"])
            .current_dir(dir.path())
            .output()
            .expect("node runs the derived TypeScript");
        assert!(
            ran.status.success(),
            "{}",
            String::from_utf8_lossy(&ran.stderr)
        );
        let rows: Vec<(String, String, String, Option<String>)> =
            serde_json::from_slice(&ran.stdout).unwrap();
        let mut checked = 0;
        for (unit, host, path, got) in rows {
            let own = space
                .hosts_of(&unit)
                .iter()
                .any(|h| h.matches(host.to_ascii_lowercase().split(':').next().unwrap_or("")));
            let provisioner = space.provisioner().map(|p| p.id.clone());
            if !own && provisioner.as_deref() != Some(unit.as_str()) {
                continue;
            }
            let want = match space.resolve(&host, &path) {
                Resolution::Unit(u) => Some(u),
                Resolution::NotFound => None,
            };
            assert_eq!(got, want, "{unit}: {host}{path}");
            checked += 1;
        }
        assert!(checked > 150, "{checked}");
    }

    #[test]
    fn a_unit_module_lists_its_mounts_and_what_others_reserve_on_its_hosts() {
        let cfg: Config = toml::from_str(&format!(
            "[product]\nname = \"p\"\nversion = \"0.1.0\"\n{SPLIT}"
        ))
        .unwrap();
        let (space, _) = Space::from_config(&cfg);
        let gift = unit_module(&space, "gift");
        assert!(gift.contains("{ host: \"from.aleksa.works\", path: \"/to\", unit: \"gift\" }"));
        assert!(
            gift.contains("{ host: \"from.aleksa.works\", path: \"/to/*/card\", unit: \"card\" }")
        );
        assert!(!gift.contains("unit: \"web\""));
        assert!(unit_module(&space, "spaces").contains("provisionsHosts = true"));
        assert_eq!(
            module_path(&space, "gift"),
            "apps/gift/src/generated/address.generated.ts"
        );
    }
}
