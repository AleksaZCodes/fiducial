use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use sha2::{Digest, Sha256};

const GOLDEN: &str = "tests/golden/address-default.txt";

fn run(cwd: &Path, args: &[&str]) -> Output {
    Command::new(PathBuf::from(env!("CARGO_BIN_EXE_fid")))
        .args(args)
        .current_dir(cwd)
        .env("NO_COLOR", "1")
        .env("RUST_BACKTRACE", "0")
        .output()
        .expect("running fid")
}

fn ok(cwd: &Path, args: &[&str]) {
    let out = run(cwd, args);
    assert!(
        out.status.success(),
        "fid {args:?}: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, String>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let path = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if name == ".git" || name == "node_modules" {
            continue;
        }
        if path.is_dir() {
            walk(root, &path, out);
        } else if let Ok(bytes) = std::fs::read(&path) {
            let rel = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .to_string();
            let bytes = match String::from_utf8(bytes) {
                Ok(text) => text
                    .replace(env!("CARGO_PKG_VERSION"), "<version>")
                    .lines()
                    .map(|l| {
                        if rel == "fiducial.lock" && l.starts_with("hash = ") {
                            "hash = \"<hash>\""
                        } else {
                            l
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
                    .into_bytes(),
                Err(raw) => raw.into_bytes(),
            };
            out.insert(rel, format!("{:x}", Sha256::digest(&bytes)));
        }
    }
}

fn snapshot(label: &str, root: &Path) -> String {
    let mut files = BTreeMap::new();
    walk(root, root, &mut files);
    files
        .into_iter()
        .map(|(f, h)| format!("{label} {f} {h}\n"))
        .collect()
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().filter_map(|e| e.ok()) {
        let name = e.file_name();
        if name == "node_modules" || name == ".git" {
            continue;
        }
        let dest = to.join(&name);
        if e.path().is_dir() {
            copy_dir(&e.path(), &dest);
        } else {
            std::fs::copy(e.path(), dest).unwrap();
        }
    }
}

fn products() -> String {
    let tmp = tempfile::tempdir().unwrap();
    let t = tmp.path();
    let mut out = String::new();

    ok(t, &["new", "site1", "--shape", "site"]);
    ok(&t.join("site1"), &["derive"]);
    out.push_str(&snapshot("site", &t.join("site1")));

    ok(t, &["new", "site2", "--shape", "site"]);
    ok(&t.join("site2"), &["add", "app", "astro", "--name", "docs"]);
    ok(&t.join("site2"), &["derive"]);
    out.push_str(&snapshot("site-docs", &t.join("site2")));

    for kind in ["astro", "next"] {
        let name = format!("p-{kind}");
        ok(t, &["new", &name]);
        let root = t.join(&name);
        ok(&root, &["add", "design"]);
        ok(&root, &["add", "app", kind]);
        ok(&root, &["add", "deploy"]);
        ok(&root, &["derive"]);
        out.push_str(&snapshot(&name, &root));
    }

    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sensor-stick");
    copy_dir(&example, &t.join("sensor-stick"));
    out.push_str(&snapshot("sensor-stick", &t.join("sensor-stick")));
    out
}

#[test]
fn products_that_declare_no_address_space_derive_byte_identical_output() {
    let got = products();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(GOLDEN);
    if std::env::var("FIDUCIAL_WRITE_GOLDEN").is_ok() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &got).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path).expect("tests/golden/address-default.txt");
    if got != want {
        let w: Vec<&str> = want.lines().collect();
        let g: Vec<&str> = got.lines().collect();
        let diff: Vec<String> = g
            .iter()
            .filter(|l| !w.contains(l))
            .map(|l| format!("  now:    {l}"))
            .chain(
                w.iter()
                    .filter(|l| !g.contains(l))
                    .map(|l| format!("  golden: {l}")),
            )
            .take(30)
            .collect();
        panic!(
            "an undeclared address space changed what a product derives:\n{}",
            diff.join("\n")
        );
    }
}
