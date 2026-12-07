use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn run(cwd: &Path, args: &[&str]) -> Output {
    Command::new(PathBuf::from(env!("CARGO_BIN_EXE_fid")))
        .args(args)
        .current_dir(cwd)
        .env("NO_COLOR", "1")
        .env("RUST_BACKTRACE", "0")
        .output()
        .expect("running fid")
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().filter_map(|e| e.ok()) {
        let name = e.file_name();
        if name == "node_modules" || name == ".git" {
            continue;
        }
        if e.path().is_dir() {
            copy_dir(&e.path(), &to.join(&name));
        } else {
            std::fs::copy(e.path(), to.join(&name)).unwrap();
        }
    }
}

fn example(tmp: &Path) -> PathBuf {
    let root = tmp.join("split-site");
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/split-site"),
        &root,
    );
    root
}

fn jsonc(path: &Path) -> serde_json::Value {
    let raw = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let stripped: String = raw
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    serde_json::from_str(&stripped)
        .unwrap_or_else(|e| panic!("{}: {e}\n{stripped}", path.display()))
}

#[derive(Debug)]
struct Route {
    host: String,
    path: String,
    custom: bool,
    worker: String,
}

fn routes_of(root: &Path) -> Vec<Route> {
    let mut configs: Vec<PathBuf> = std::fs::read_dir(root.join("apps"))
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path().join("wrangler.jsonc"))
        .collect();
    configs.push(root.join("deploy/dispatch/wrangler.jsonc"));
    let mut out = Vec::new();
    for c in configs {
        let v = jsonc(&c);
        let worker = v["name"].as_str().unwrap().to_string();
        for r in v["routes"].as_array().cloned().unwrap_or_default() {
            let pattern = r["pattern"].as_str().unwrap();
            let custom = r["custom_domain"].as_bool().unwrap_or(false);
            let (host, path) = match pattern.split_once('/') {
                Some((h, p)) => (h.to_string(), format!("/{p}")),
                None => (pattern.to_string(), "/*".to_string()),
            };
            out.push(Route {
                host,
                path,
                custom,
                worker: worker.clone(),
            });
        }
    }
    out
}

fn cloudflare_worker(routes: &[Route], host: &str, path: &str) -> Option<String> {
    let host_ok = |p: &str| match p.strip_prefix('*') {
        Some(suffix) => host.ends_with(suffix) && host.len() > suffix.len(),
        None => p == host,
    };
    let path_ok = |p: &str| match p.strip_suffix('*') {
        Some(prefix) => path.starts_with(prefix),
        None => p == path,
    };
    routes
        .iter()
        .filter(|r| host_ok(&r.host) && path_ok(&r.path))
        .max_by_key(|r| {
            (
                !r.host.starts_with('*'),
                r.host.len(),
                !r.custom,
                r.path.trim_end_matches('*').len(),
                !r.path.ends_with('*'),
            )
        })
        .map(|r| r.worker.clone())
}

const EXPECTED: &[(&str, &str, &str)] = &[
    ("aleksa.works", "/", "web"),
    ("aleksa.works", "/anything/at/all", "web"),
    ("aleksa.works", "/to", "web"),
    ("from.aleksa.works", "/to", "gift"),
    ("from.aleksa.works", "/to/", "gift"),
    ("from.aleksa.works", "/to/alex", "gift"),
    ("from.aleksa.works", "/to/alex/gift/wrap", "gift"),
    ("from.aleksa.works", "/to/alex/card", "card"),
    ("from.aleksa.works", "/to/alex/card/print", "card"),
    ("from.aleksa.works", "/to/that/card", "card"),
    ("from.aleksa.works", "/to/that/those/z", "thanks"),
    ("from.aleksa.works", "/to/that/those/z/deep", "thanks"),
    ("from.aleksa.works", "/to/that/those", "gift"),
    ("from.aleksa.works", "/to/that/z", "gift"),
    ("from.aleksa.works", "/", "404"),
    ("from.aleksa.works", "/other", "404"),
    ("from.aleksa.works", "/tomato", "404"),
    ("alex.aleksa.works", "/", "spaces"),
    ("alex.aleksa.works", "/to/alex", "spaces"),
    ("a.b.aleksa.works", "/", "404"),
];

fn node(root: &Path) -> Vec<(String, String, String, String)> {
    let reqs: Vec<(&str, &str)> = EXPECTED.iter().map(|(h, p, _)| (*h, *p)).collect();
    let script = format!(
        r#"
import prod from "{prod}";
import local from "{local}";
const reqs = {reqs};
const env = new Proxy({{}}, {{ get: (_, name) => ({{ fetch: async () => new Response(String(name)) }}) }});
const out = [];
for (const [host, path] of reqs) {{
  const p = await prod.fetch(new Request(`https://${{host}}${{path}}`), env);
  const l = await local.fetch(new Request(`http://${{host}}.localhost:8787${{path}}`), env);
  out.push([host, path, p.status === 404 ? "404" : await p.text(), l.status === 404 ? "404" : await l.text()]);
}}
console.log(JSON.stringify(out));
"#,
        prod = root.join("deploy/dispatch/src/index.ts").display(),
        local = root
            .join(".wrangler/fid-dev/dispatch/src/index.ts")
            .display(),
        reqs = serde_json::to_string(&reqs).unwrap(),
    );
    let file = root.join("run.mts");
    std::fs::write(&file, script).unwrap();
    let ran = Command::new("node")
        .args(["--experimental-strip-types", "--no-warnings"])
        .arg(&file)
        .current_dir(root)
        .output()
        .expect("node runs the derived dispatchers");
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    serde_json::from_slice(&ran.stdout).unwrap()
}

fn unit_of(binding: &str) -> String {
    binding
        .strip_prefix("SVC_")
        .map(|b| b.to_ascii_lowercase().replace('_', "-"))
        .unwrap_or_else(|| binding.to_string())
}

#[test]
fn the_example_derives_what_is_committed() {
    let tmp = tempfile::tempdir().unwrap();
    let root = example(tmp.path());
    let out = run(&root, &["derive", "--check"]);
    assert!(out.status.success(), "{}", text(&out));
}

#[test]
fn locally_and_in_derived_config_every_request_goes_where_the_table_says() {
    let tmp = tempfile::tempdir().unwrap();
    let root = example(tmp.path());
    let dev = run(&root, &["dev", "--print"]);
    assert!(dev.status.success(), "{}", text(&dev));
    let shown = text(&dev);
    assert!(
        shown.contains("http://aleksa.works.localhost:8787/"),
        "{shown}"
    );
    assert!(
        shown.contains("http://from.aleksa.works.localhost:8787/"),
        "{shown}"
    );
    assert!(
        shown.contains("-c .wrangler/fid-dev/dispatch/wrangler.jsonc -c apps/card/wrangler.jsonc"),
        "{shown}"
    );

    let routes = routes_of(&root);
    let workers: BTreeMap<String, String> = std::fs::read_dir(root.join("apps"))
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| {
            let unit = e.file_name().to_string_lossy().to_string();
            let name = jsonc(&e.path().join("wrangler.jsonc"))["name"]
                .as_str()
                .unwrap()
                .to_string();
            (name, unit)
        })
        .collect();

    let results = node(&root);
    for ((host, path, want), (h, p, prod_dispatch, local_dispatch)) in EXPECTED.iter().zip(results)
    {
        assert_eq!((*host, *path), (h.as_str(), p.as_str()));
        let local = unit_of(&local_dispatch);
        let deployed = match cloudflare_worker(&routes, host, path) {
            None => "no route".to_string(),
            Some(w) if w == "split-site-dispatch" => unit_of(&prod_dispatch),
            Some(w) => workers[&w].clone(),
        };
        assert_eq!(local, *want, "local: {host}{path}");
        if *host == "a.b.aleksa.works" {
            continue;
        }
        assert_eq!(deployed, *want, "derived config: {host}{path}");
    }
}

#[test]
fn only_the_mounts_that_need_it_go_through_the_dispatcher() {
    let tmp = tempfile::tempdir().unwrap();
    let root = example(tmp.path());
    let routes = routes_of(&root);
    let to: Vec<&Route> = routes
        .iter()
        .filter(|r| r.worker == "split-site-dispatch")
        .collect();
    assert!(to
        .iter()
        .any(|r| r.host == "from.aleksa.works" && r.path == "/to"));
    assert!(to
        .iter()
        .any(|r| r.host == "from.aleksa.works" && r.path == "/to/*"));
    assert!(routes
        .iter()
        .any(|r| r.worker == "split-site" && r.host == "aleksa.works"));
    assert!(
        !routes
            .iter()
            .any(|r| r.worker == "split-site-card" || r.worker == "split-site-thanks"),
        "a mount with a star in the middle has no native route"
    );
    let gift = jsonc(&root.join("deploy/dispatch/wrangler.jsonc"));
    let services: Vec<&str> = gift["services"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["binding"].as_str().unwrap())
        .collect();
    assert_eq!(services, ["SVC_CARD", "SVC_GIFT", "SVC_THANKS"]);
}
