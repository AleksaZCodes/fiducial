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

#[test]
fn the_validator_refuses_every_declared_domain_and_what_is_not_a_hostname() {
    let tmp = tempfile::tempdir().unwrap();
    let root = example(tmp.path());
    let dir = root.join("apps/spaces/src/generated");
    let script = r#"
import { provisionable, runtimeOriginAllowed, ownerOf } from "./address.generated.ts";
const names = [
  "customer.example", "shop.customer.example", "xn--bcher-kva.example", "a-b.example",
  "aleksa.works", "from.aleksa.works", "alex.aleksa.works", "deep.alex.aleksa.works",
  "ALEKSA.WORKS", " aleksa.works ", "works", "localhost", "10.0.0.1", "1.2.3.4",
  "", "-a.example", "a-.example", "a..example", "a.example.", "a b.example", "a/b.example",
  "a.example:8080", "x".repeat(64) + ".example", "evil.aleksa.works.example",
];
const registered = (h) => h === "customer.example";
const origins = [
  "https://customer.example", "http://customer.example", "https://customer.example:8443",
  "https://customer.example/x", "https://shop.customer.example", "https://aleksa.works",
  "https://alex.aleksa.works", "not a url",
];
console.log(JSON.stringify({
  owners: [["alex.aleksa.works", ownerOf("alex.aleksa.works", "/")], ["a.b.aleksa.works", ownerOf("a.b.aleksa.works", "/")], ["x.from.aleksa.works", ownerOf("x.from.aleksa.works", "/")], ["customer.example", ownerOf("customer.example", "/")]],
  names: names.map((n) => [n, provisionable(n)]),
  origins: origins.map((o) => [o, runtimeOriginAllowed(o, registered)]),
}));
"#;
    std::fs::write(dir.join("check.mts"), script).unwrap();
    let ran = Command::new("node")
        .args(["--experimental-strip-types", "--no-warnings", "check.mts"])
        .current_dir(&dir)
        .output()
        .expect("node runs the derived TypeScript");
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&ran.stdout).unwrap();
    let accepted = |key: &str| -> Vec<String> {
        v[key]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r[1].as_bool().unwrap())
            .map(|r| r[0].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(
        accepted("names"),
        [
            "customer.example",
            "shop.customer.example",
            "xn--bcher-kva.example",
            "a-b.example",
            "evil.aleksa.works.example"
        ]
    );
    assert_eq!(
        accepted("origins"),
        ["https://customer.example", "https://customer.example:8443"]
    );
}

#[test]
fn a_provisioning_app_that_never_calls_the_validator_fails_the_check() {
    let tmp = tempfile::tempdir().unwrap();
    let root = example(tmp.path());
    std::fs::remove_file(root.join("apps/spaces/src/lib/hostnames.ts")).unwrap();
    let out = run(&root, &["derive", "--check"]);
    let t = text(&out);
    assert!(!out.status.success(), "{t}");
    assert!(
        t.contains("`spaces` provisions hosts but nothing in apps/spaces/ calls `provisionable(`"),
        "{t}"
    );
}

#[test]
fn the_provisioner_catches_every_hostname_and_lists_its_token_as_a_required_secret() {
    let tmp = tempfile::tempdir().unwrap();
    let root = example(tmp.path());
    let raw = std::fs::read_to_string(root.join("apps/spaces/wrangler.jsonc")).unwrap();
    assert!(
        raw.contains(r#"{ "pattern": "*/*", "zone_name": "aleksa.works" }"#),
        "{raw}"
    );
    assert!(
        raw.contains("//   wrangler secret put CLOUDFLARE_API_TOKEN"),
        "{raw}"
    );
    assert!(raw.contains("Zone > SSL and Certificates > Edit"), "{raw}");
    assert!(raw.contains("Fiducial never creates or stores it"), "{raw}");
    assert!(!raw.contains("CLOUDFLARE_API_TOKEN\":"), "{raw}");
    for other in ["web", "gift", "card", "thanks"] {
        let o = std::fs::read_to_string(root.join(format!("apps/{other}/wrangler.jsonc"))).unwrap();
        assert!(!o.contains("CLOUDFLARE_API_TOKEN"), "{other}: {o}");
        assert!(!o.contains("\"*/*\""), "{other}: {o}");
    }
}

#[test]
fn without_a_zone_the_customer_hostnames_have_nowhere_to_live() {
    let tmp = tempfile::tempdir().unwrap();
    let root = example(tmp.path());
    let toml = std::fs::read_to_string(root.join("fiducial.toml")).unwrap();
    std::fs::write(
        root.join("fiducial.toml"),
        toml.replace(
            "zones = [\"aleksa.works\"]",
            "zones = [\"a.test\", \"b.test\"]",
        ),
    )
    .unwrap();
    let out = run(&root, &["derive"]);
    let t = text(&out);
    assert!(!out.status.success(), "{t}");
    assert!(t.contains("zones has no zone for host"), "{t}");
}

#[test]
fn a_comment_that_mentions_the_validator_does_not_count_as_calling_it() {
    let tmp = tempfile::tempdir().unwrap();
    let root = example(tmp.path());
    std::fs::write(
        root.join("apps/spaces/src/lib/hostnames.ts"),
        "// provisionable(hostname) goes here\nexport const todo = true;\n",
    )
    .unwrap();
    let out = run(&root, &["derive", "--check"]);
    assert!(!out.status.success(), "{}", text(&out));
}
