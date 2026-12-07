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

fn product(tmp: &Path, extra: &str) -> PathBuf {
    assert!(run(tmp, &["new", "p"]).status.success());
    let root = tmp.join("p");
    let path = root.join("fiducial.toml");
    let config = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, format!("{config}\n{extra}")).unwrap();
    root
}

#[test]
fn the_ownership_table_is_printed_and_a_valid_space_derives() {
    let tmp = tempfile::tempdir().unwrap();
    let root = product(tmp.path(), SPLIT);
    let out = run(&root, &["derive", "--ownership"]);
    let t = text(&out);
    assert!(out.status.success(), "{t}");
    assert!(t.contains("from.aleksa.works"), "{t}");
    assert!(t.contains("/to"), "{t}");
    assert!(t.contains("it shadows *.aleksa.works"), "{t}");
    assert!(t.contains("(provisioned)"), "{t}");
}

#[test]
fn a_conflict_names_both_declarations_and_the_address() {
    let tmp = tempfile::tempdir().unwrap();
    let dup = format!("{SPLIT}\n[[mounts]]\nhost = \"gifts\"\npath = \"/to/\"\napp = \"web\"\n");
    let root = product(tmp.path(), &dup);
    for args in [["derive", "--check"], ["derive", "--ownership"]] {
        let out = run(&root, &args);
        let t = text(&out);
        assert!(!out.status.success(), "{t}");
        assert!(
            t.contains("from.aleksa.works /to is owned by both `gift-engine` and `web`"),
            "{t}"
        );
    }
}

#[test]
fn a_host_nothing_mounts_fails_the_check() {
    let tmp = tempfile::tempdir().unwrap();
    let root = product(
        tmp.path(),
        "[hosts]\nmain = \"a.test\"\nextra = \"b.test\"\n[apps.web]\n[[mounts]]\nhost = \"main\"\npath = \"/\"\napp = \"web\"\n",
    );
    let out = run(&root, &["derive", "--check"]);
    let t = text(&out);
    assert!(!out.status.success());
    assert!(t.contains("b.test") && t.contains("has no mount"), "{t}");
}

#[test]
fn doctor_reports_an_inconsistent_space() {
    let tmp = tempfile::tempdir().unwrap();
    let root = product(
        tmp.path(),
        "[hosts]\nmain = \"a.test\"\n[apps.web]\n[[mounts]]\nhost = \"main\"\npath = \"/\"\napp = \"ghost\"\n",
    );
    let t = text(&run(&root, &["doctor"]));
    assert!(t.contains("app `ghost` is not declared in [apps]"), "{t}");
}
