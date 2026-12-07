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

fn astro_split(tmp: &Path, extra_apps: &str, mounts: &str) -> PathBuf {
    assert!(run(tmp, &["new", "p"]).status.success());
    let root = tmp.join("p");
    for args in [
        vec!["add", "design"],
        vec!["add", "app", "astro"],
        vec!["add", "app", "astro", "--name", "gift"],
    ] {
        let out = run(&root, &args);
        assert!(out.status.success(), "{args:?}: {}", text(&out));
    }
    let path = root.join("fiducial.toml");
    let config = std::fs::read_to_string(&path).unwrap();
    let config = config.replace("[apps.gift]\nframework = \"astro\"\n", "");
    std::fs::write(
        &path,
        format!(
            "{config}\n[hosts]\nmain = \"aleksa.works\"\ngifts = \"from.aleksa.works\"\n\n\
             [apps.web]\nframework = \"astro\"\ncalls = [\"gift\"]\n\n\
             [apps.gift]\nframework = \"astro\"\ntrust = \"isolated\"\n{extra_apps}\n\
             [[mounts]]\nhost = \"main\"\npath = \"/\"\napp = \"web\"\n\n\
             [[mounts]]\nhost = \"gifts\"\npath = \"/to\"\napp = \"gift\"\n{mounts}"
        ),
    )
    .unwrap();
    root
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

#[test]
fn each_unit_gets_its_own_router_module_and_headers() {
    let tmp = tempfile::tempdir().unwrap();
    let root = astro_split(tmp.path(), "", "");
    let out = run(&root, &["derive"]);
    assert!(out.status.success(), "{}", text(&out));

    let web = read(&root, "apps/web/src/generated/address.generated.ts");
    let gift = read(&root, "apps/gift/src/generated/address.generated.ts");
    assert!(web.contains("export const unit = \"web\""));
    assert!(gift.contains("export const unit = \"gift\""));
    assert!(gift.contains("{ host: \"from.aleksa.works\", path: \"/to\", unit: \"gift\" }"));
    assert!(
        !web.contains("path: \"/to\""),
        "web is not on the gifts host"
    );

    let web_headers = read(&root, "apps/web/public/_headers");
    assert!(
        web_headers.contains("connect-src 'self' https://from.aleksa.works;"),
        "{web_headers}"
    );
    assert!(web_headers.contains("frame-ancestors 'none'"));
    let gift_headers = read(&root, "apps/gift/public/_headers");
    assert!(
        gift_headers.contains("frame-ancestors 'self' https://aleksa.works;"),
        "{gift_headers}"
    );
    assert!(gift_headers.contains("X-Frame-Options: SAMEORIGIN"));

    let check = run(&root, &["derive", "--check"]);
    assert!(check.status.success(), "{}", text(&check));
}

#[test]
fn moving_a_mount_makes_the_derived_modules_stale_until_derived() {
    let tmp = tempfile::tempdir().unwrap();
    let root = astro_split(tmp.path(), "", "");
    assert!(run(&root, &["derive"]).status.success());
    let path = root.join("fiducial.toml");
    let config = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, config.replace("path = \"/to\"", "path = \"/gifts\"")).unwrap();
    let t = text(&run(&root, &["derive", "--check"]));
    assert!(t.contains("fiducial.toml#mounts"), "{t}");
    assert!(run(&root, &["derive"]).status.success());
    assert!(run(&root, &["derive", "--check"]).status.success());
    assert!(
        read(&root, "apps/gift/src/generated/address.generated.ts").contains("path: \"/gifts\"")
    );
}

#[test]
fn a_route_inside_a_more_specific_mount_of_another_unit_fails_the_check() {
    let tmp = tempfile::tempdir().unwrap();
    let root = astro_split(tmp.path(), "", "");
    let path = root.join("fiducial.toml");
    let config = std::fs::read_to_string(&path).unwrap();
    let config = config
        .replace("gifts = \"from.aleksa.works\"\n", "")
        .replace(
            "host = \"gifts\"\npath = \"/to\"",
            "host = \"main\"\npath = \"/to\"",
        );
    std::fs::write(&path, config).unwrap();
    let pages = root.join("apps/web/src/pages/to");
    std::fs::create_dir_all(&pages).unwrap();
    std::fs::write(pages.join("index.astro"), "<p>x</p>").unwrap();
    let derived = run(&root, &["derive"]);
    assert!(derived.status.success(), "{}", text(&derived));
    let out = run(&root, &["derive", "--check"]);
    let t = text(&out);
    assert!(!out.status.success(), "{t}");
    assert!(
        t.contains("apps/web/src/pages/to/index.astro: route `/to` on aleksa.works falls inside the mount aleksa.works /to owned by `gift`"),
        "{t}"
    );
}

#[test]
fn a_cookie_domain_over_an_isolated_host_fails_naming_both() {
    let tmp = tempfile::tempdir().unwrap();
    let root = astro_split(
        tmp.path(),
        "\n[apps.dash]\nframework = \"astro\"\n",
        "\n[[mounts]]\nhost = \"dash\"\npath = \"/\"\napp = \"dash\"\n",
    );
    let path = root.join("fiducial.toml");
    let config = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        config.replace(
            "gifts = \"from.aleksa.works\"\n",
            "gifts = \"from.aleksa.works\"\ndash = \"app.aleksa.works\"\n",
        ),
    )
    .unwrap();
    let out = run(&root, &["derive", "--check"]);
    let t = text(&out);
    assert!(!out.status.success(), "{t}");
    assert!(t.contains("Domain=aleksa.works"), "{t}");
    assert!(
        t.contains("`from.aleksa.works`, served by isolated app `gift`"),
        "{t}"
    );
}
