//! `fid add app <kind> --name <dir>` through the real binary: a second app of a
//! kind beside `apps/web/`, declared in `[apps]`, and the product's derived facts
//! written into it and checked like the originals.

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

fn site(tmp: &Path) -> PathBuf {
    let out = run(tmp, &["new", "demo", "--shape", "site"]);
    assert!(out.status.success(), "fid new: {}", text(&out));
    tmp.join("demo")
}

#[test]
fn a_second_app_of_a_kind_is_installed_beside_the_first_and_declared() {
    let tmp = tempfile::tempdir().unwrap();
    let root = site(tmp.path());
    let out = run(&root, &["add", "app", "next", "--name", "marketing"]);
    assert!(out.status.success(), "{}", text(&out));
    let out = run(&root, &["add", "app", "astro", "--name", "docs"]);
    assert!(out.status.success(), "{}", text(&out));

    let pkg = std::fs::read_to_string(root.join("apps/marketing/package.json")).unwrap();
    assert!(pkg.contains("\"name\": \"@demo/marketing\""), "{pkg}");
    assert!(root.join("apps/docs/astro.config.mjs").exists());
    let config = std::fs::read_to_string(root.join("fiducial.toml")).unwrap();
    assert!(
        config.contains("[apps.marketing]\nframework = \"next\""),
        "{config}"
    );
    assert!(
        config.contains("[apps.docs]\nframework = \"astro\""),
        "{config}"
    );
    let lock = std::fs::read_to_string(root.join("fiducial.lock")).unwrap();
    assert!(
        lock.contains("apps/marketing/package.json"),
        "the named app's files are the platform's, recorded in the lock"
    );
    assert!(
        std::fs::read_to_string(root.join("apps/web/package.json"))
            .unwrap()
            .contains("\"name\": \"@demo/web\""),
        "the first app is untouched"
    );
}

#[test]
fn derive_writes_the_products_facts_into_every_named_app_and_check_holds_them() {
    let tmp = tempfile::tempdir().unwrap();
    let root = site(tmp.path());
    assert!(run(&root, &["add", "app", "next", "--name", "marketing"])
        .status
        .success());
    assert!(run(&root, &["add", "app", "astro", "--name", "docs"])
        .status
        .success());
    let out = run(&root, &["derive"]);
    assert!(out.status.success(), "{}", text(&out));

    for app in ["marketing", "docs"] {
        let copy = root.join(format!("apps/{app}/src/generated/messages.ts"));
        assert_eq!(
            std::fs::read(&copy).unwrap(),
            std::fs::read(root.join("apps/web/src/generated/messages.ts")).unwrap(),
            "{app} gets the same typed messages"
        );
        assert!(
            root.join(format!("apps/{app}/public/robots.txt")).exists(),
            "{app} gets the public files"
        );
    }
    assert!(
        root.join("apps/marketing/src/app/tokens.css").exists(),
        "a Next app gets the Next design tokens"
    );
    assert!(
        !root.join("apps/docs/src/app/tokens.css").exists(),
        "an Astro app does not get a Next-only file"
    );
    assert!(
        !root.join("apps/marketing/wrangler.jsonc").exists(),
        "the deploy config is the product's, not copied"
    );

    let out = run(&root, &["derive", "--check"]);
    assert!(out.status.success(), "{}", text(&out));
    std::fs::write(
        root.join("apps/docs/src/generated/messages.ts"),
        "edited by hand",
    )
    .unwrap();
    let out = run(&root, &["derive", "--check"]);
    assert!(!out.status.success());
    assert!(
        text(&out).contains("apps/docs/src/generated/messages.ts: stale"),
        "{}",
        text(&out)
    );
}

#[test]
fn a_name_that_cannot_be_an_app_is_refused_before_anything_is_written() {
    let tmp = tempfile::tempdir().unwrap();
    let root = site(tmp.path());
    let before = std::fs::read_to_string(root.join("fiducial.toml")).unwrap();
    for (args, says) in [
        (
            vec!["add", "app", "next", "--name", "web"],
            "another kind of app uses",
        ),
        (
            vec!["add", "app", "next", "--name", "Bad_Name"],
            "not a usable app name",
        ),
        (
            vec!["add", "app", "next", "--name", "cms"],
            "another kind of app uses",
        ),
        (vec!["add", "app", "api", "--name", "x"], "is not one"),
    ] {
        let out = run(&root, &args);
        assert!(!out.status.success(), "{args:?}");
        assert!(text(&out).contains(says), "{args:?}: {}", text(&out));
    }
    assert!(run(&root, &["add", "app", "next", "--name", "shop"])
        .status
        .success());
    assert!(text(&run(&root, &["add", "app", "next", "--name", "shop"])).contains("already exists"));
    assert_ne!(
        before,
        std::fs::read_to_string(root.join("fiducial.toml")).unwrap()
    );
}

#[test]
fn a_named_app_needs_the_first_web_app() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(run(tmp.path(), &["new", "bare"]).status.success());
    let out = run(
        &tmp.path().join("bare"),
        &["add", "app", "next", "--name", "marketing"],
    );
    assert!(!out.status.success());
    assert!(
        text(&out).contains("Run `fid add app next` first"),
        "{}",
        text(&out)
    );
}
