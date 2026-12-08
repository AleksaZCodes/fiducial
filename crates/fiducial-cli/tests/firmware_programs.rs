//! End to end: `fid add capability firmware-programs` → `fid test firmware`.
//!
//! The sample program is compiled and its tests run on the host against the
//! simulated board, from a scaffolded product that resolves the unreleased
//! `fiducial-*` crates from this checkout. Then the same product is broken in
//! the ways `no-chip-in-program` exists to refuse.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn fid() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_fid"))
}

fn run(cwd: &Path, args: &[&str]) -> Output {
    Command::new(fid())
        .args(args)
        .current_dir(cwd)
        .env("NO_COLOR", "1")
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

/// A product with the capability, its crates pointed at this checkout.
fn product(tmp: &Path) -> PathBuf {
    assert!(run(tmp, &["new", "p"]).status.success(), "fid new");
    let root = tmp.join("p");
    let out = run(&root, &["add", "capability", "firmware-programs"]);
    assert!(out.status.success(), "{}", text(&out));
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let repo = repo.canonicalize().unwrap();
    let manifest = root.join("firmware/programs/example/Cargo.toml");
    let mut m = std::fs::read_to_string(&manifest).unwrap();
    m.push_str(&format!(
        "\n[patch.crates-io]\nfiducial-board = {{ path = \"{0}/crates/fiducial-board\" }}\n\
         fiducial-sim = {{ path = \"{0}/crates/fiducial-sim\" }}\n\
         fiducial-core = {{ path = \"{0}/crates/fiducial-core\" }}\n",
        repo.display()
    ));
    std::fs::write(&manifest, m).unwrap();
    root
}

#[test]
fn the_sample_program_passes_on_the_host_and_a_chip_is_then_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let root = product(tmp.path());

    let ok = run(&root, &["test", "firmware"]);
    assert!(ok.status.success(), "{}", text(&ok));
    assert!(text(&ok).contains("✓ example"), "{}", text(&ok));

    // A pin number: refused before any test runs, naming file and line.
    let lib = root.join("firmware/programs/example/src/lib.rs");
    let original = std::fs::read_to_string(&lib).unwrap();
    std::fs::write(&lib, format!("{original}\nfn bad() {{ let _ = GPIO4; }}\n")).unwrap();
    let bad = run(&root, &["test", "firmware"]);
    assert!(!bad.status.success());
    let t = text(&bad);
    assert!(
        t.contains("firmware/programs/example/src/lib.rs:") && t.contains("GPIO4"),
        "{t}"
    );
    assert!(!t.contains("── program example"), "no test ran: {t}");
    std::fs::write(&lib, &original).unwrap();

    // A chip crate in the manifest: also refused, and the sample is the only
    // thing that changed since it passed.
    let manifest = root.join("firmware/programs/example/Cargo.toml");
    let m = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(
        &manifest,
        m.replace(
            "[dependencies]\n",
            "[dependencies]\nembassy-rp = \"0.10\"\n",
        ),
    )
    .unwrap();
    let bad = run(&root, &["test", "firmware"]);
    assert!(!bad.status.success());
    assert!(text(&bad).contains("embassy-rp"), "{}", text(&bad));
}

#[test]
fn a_program_that_fails_its_own_tests_fails_the_command() {
    let tmp = tempfile::tempdir().unwrap();
    let root = product(tmp.path());
    let lib = root.join("firmware/programs/example/src/lib.rs");
    let src = std::fs::read_to_string(&lib).unwrap();
    // Invert the decision: the valve now opens on a full tank.
    std::fs::write(
        &lib,
        src.replace(
            "let low = level.read_mv().await < LOW_MV;",
            "let low = level.read_mv().await >= LOW_MV;",
        ),
    )
    .unwrap();
    let out = run(&root, &["test", "firmware", "example"]);
    assert!(!out.status.success());
    assert!(text(&out).contains("failed: example"), "{}", text(&out));
}

#[test]
fn naming_a_program_that_is_not_there_says_what_is() {
    let tmp = tempfile::tempdir().unwrap();
    let root = product(tmp.path());
    let out = run(&root, &["test", "firmware", "nope"]);
    assert!(!out.status.success());
    assert!(text(&out).contains("example"), "{}", text(&out));
}

#[test]
fn add_firmware_takes_a_runtime_or_a_target_and_installs_the_programs_skeleton() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(run(tmp.path(), &["new", "p"]).status.success(), "fid new");
    let root = tmp.path().join("p");

    // A target names the runtime that has a bring-up for it, and the summary says
    // what that runtime runs on.
    let out = run(&root, &["add", "firmware", "esp32s3"]);
    let t = text(&out);
    assert!(out.status.success(), "{t}");
    assert!(root.join("firmware/programs/example/Cargo.toml").exists());
    assert!(
        t.contains("runtime `embassy`") && t.contains("runs on:") && t.contains("esp32s3"),
        "{t}"
    );

    // A second add of the same thing is not an error to hide behind.
    let again = run(&root, &["add", "firmware", "embassy"]);
    assert!(again.status.success(), "{}", text(&again));

    // A chip family name keeps installing that family's own workspace.
    let legacy = run(&root, &["add", "firmware", "esp32c6"]);
    assert!(legacy.status.success(), "{}", text(&legacy));
    assert!(root.join("firmware/esp32c6").exists());

    // An unknown name lists what is known.
    let bad = run(&root, &["add", "firmware", "avr"]);
    let t = text(&bad);
    assert!(
        !bad.status.success() && t.contains("A runtime: embassy, esp-idf") && t.contains("esp32s3"),
        "{t}"
    );
}
