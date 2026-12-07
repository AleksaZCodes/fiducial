//! End-to-end: `fid add legal` → `fid derive` → the gate.
//!
//! The unit tests in `src/legal.rs` cover rendering; `src/config.rs` covers
//! validation. These cover the property that matters to a product: the
//! declared facts reach the generated TypeScript file, through the real binary,
//! on a real scaffold.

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

/// A scaffolded product with `brand`, `i18n`, and `legal` installed and derived.
fn legal_product(tmp: &Path) -> PathBuf {
    assert!(run(tmp, &["new", "p"]).status.success(), "fid new");
    let root = tmp.join("p");
    assert!(
        run(&root, &["add", "brand"]).status.success(),
        "fid add brand"
    );
    assert!(
        run(&root, &["add", "i18n"]).status.success(),
        "fid add i18n"
    );
    assert!(
        run(&root, &["add", "legal"]).status.success(),
        "fid add legal"
    );
    assert!(run(&root, &["derive"]).status.success(), "fid derive");
    root
}

// ── Installation ──────────────────────────────────────────────────────────────

/// Installing `legal` writes the pipeline file.
#[test]
fn installing_legal_adds_the_pipeline() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(run(tmp.path(), &["new", "p"]).status.success());
    let root = tmp.path().join("p");
    assert!(run(&root, &["add", "legal"]).status.success());

    assert!(
        root.join("pipelines/legal.toml").exists(),
        "pipeline file written"
    );
}

// ── Derivation ────────────────────────────────────────────────────────────────

/// After a full setup and `fid derive`, the generated file exists and exports
/// the expected TypeScript symbols.
#[test]
fn derive_writes_legal_ts() {
    let tmp = tempfile::tempdir().unwrap();
    let root = legal_product(tmp.path());

    let ts = std::fs::read_to_string(root.join("apps/web/src/generated/legal.ts")).unwrap();
    assert!(ts.contains("export type LegalPage ="), "{ts}");
    assert!(ts.contains("\"privacy\""), "{ts}");
    assert!(ts.contains("\"imprint\""), "{ts}"); // EU jurisdiction includes imprint
    assert!(ts.contains("export interface LegalPageContent"), "{ts}");
    assert!(ts.contains("export type LegalCatalog"), "{ts}");
    assert!(ts.contains("legalCatalogs"), "{ts}");
    assert!(ts.contains("GDPR COMPLIANCE CHECKLIST"), "{ts}");
    assert!(ts.contains("Example LLC"), "{ts}");
    assert!(ts.contains("example.com"), "{ts}");
    assert!(ts.contains("privacy@example.com"), "{ts}");
}

// ── The gate ─────────────────────────────────────────────────────────────────

/// Hand-editing the generated file causes `fid derive --check` to fail.
#[test]
fn check_catches_a_hand_edited_legal_ts() {
    let tmp = tempfile::tempdir().unwrap();
    let root = legal_product(tmp.path());

    let path = root.join("apps/web/src/generated/legal.ts");
    std::fs::write(&path, "// hand-edited\n").unwrap();
    let out = run(&root, &["derive", "--check"]);
    assert!(!out.status.success(), "should fail after hand-edit");
    let t = text(&out);
    assert!(t.contains("legal.ts"), "{t}");
}

/// `fid doctor` passes after `fid add legal` (with brand and i18n also installed).
#[test]
fn doctor_is_clean_after_installing_legal() {
    let tmp = tempfile::tempdir().unwrap();
    let root = legal_product(tmp.path());

    let out = run(&root, &["doctor"]);
    assert!(out.status.success(), "{}", text(&out));

    let skill =
        std::fs::read_to_string(root.join(".agents/skills/fiducial-legal/SKILL.md")).unwrap();
    assert!(
        skill.starts_with("---\nname: fiducial-legal\n"),
        "an Agent Skill: {skill}"
    );
    assert!(
        !root.join(".fiducial/skills/legal.md").exists(),
        "no second copy"
    );
}

/// Without `[brand]`, `fid derive` fails with a clear message naming the
/// missing capability.
#[test]
fn derive_fails_without_brand() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(run(tmp.path(), &["new", "p"]).status.success());
    let root = tmp.path().join("p");

    // Install i18n and legal, but not brand.
    assert!(run(&root, &["add", "i18n"]).status.success());
    assert!(run(&root, &["add", "legal"]).status.success());

    let out = run(&root, &["derive"]);
    assert!(!out.status.success(), "should fail without brand");
    let t = text(&out);
    assert!(
        t.contains("brand") || t.contains("[brand]"),
        "error should mention brand: {t}"
    );
}

/// The legal pipeline does not generate consent.ts; that belongs to the
/// `consent` capability's own pipeline.
#[test]
fn legal_pipeline_does_not_write_consent_ts() {
    let tmp = tempfile::tempdir().unwrap();
    let root = legal_product(tmp.path());
    assert!(
        !root.join("apps/web/src/generated/consent.ts").exists(),
        "consent.ts must not exist after `fid add legal` alone"
    );
    assert!(
        !root
            .join("apps/web/src/components/cookie-consent.tsx")
            .exists(),
        "banner must not exist after `fid add legal` alone"
    );
}

// ── Commit 6: cookieless wording and RS distance selling ──────────────────────

/// Every generated legal page carries the generated-wording review marker.
#[test]
fn every_page_carries_a_review_marker() {
    let tmp = tempfile::tempdir().unwrap();
    let root = legal_product(tmp.path());

    let ts = std::fs::read_to_string(root.join("apps/web/src/generated/legal.ts")).unwrap();
    assert!(ts.contains("generated by `fid derive`"), "{ts}");
    assert!(ts.contains("not by a lawyer"), "{ts}");
}

/// RS jurisdiction exposes a distance-selling page.
#[test]
fn rs_includes_distance_selling_page() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(run(tmp.path(), &["new", "p"]).status.success());
    let root = tmp.path().join("p");
    for cap in ["brand", "i18n", "legal"] {
        assert!(run(&root, &["add", cap]).status.success(), "add {cap}");
    }

    let path = root.join("fiducial.toml");
    let config = std::fs::read_to_string(&path).unwrap();
    let config = config.replace("jurisdiction = \"EU\"", "jurisdiction = \"RS\"");
    std::fs::write(&path, config).unwrap();

    let out = run(&root, &["derive"]);
    assert!(out.status.success(), "derive: {}", text(&out));

    let ts = std::fs::read_to_string(root.join("apps/web/src/generated/legal.ts")).unwrap();
    assert!(ts.contains("\"distance-selling\""), "{ts}");
    assert!(ts.contains("Right of Withdrawal"), "{ts}");
    assert!(ts.contains("Pravo na odustanak"), "{ts}");
    assert!(ts.contains("Zakon o zaštiti potrošača"), "{ts}");
    assert!(ts.contains("čl. 36"), "{ts}");
}

/// RS distance-selling page includes the made-to-measure exception.
#[test]
fn rs_distance_selling_names_made_to_measure_exception() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(run(tmp.path(), &["new", "p"]).status.success());
    let root = tmp.path().join("p");
    for cap in ["brand", "i18n", "legal"] {
        assert!(run(&root, &["add", cap]).status.success(), "add {cap}");
    }

    let path = root.join("fiducial.toml");
    let config = std::fs::read_to_string(&path).unwrap();
    let config = config.replace("jurisdiction = \"EU\"", "jurisdiction = \"RS\"");
    std::fs::write(&path, config).unwrap();

    assert!(run(&root, &["derive"]).status.success());

    let ts = std::fs::read_to_string(root.join("apps/web/src/generated/legal.ts")).unwrap();
    assert!(
        ts.contains("made-to-measure") || ts.contains("izrada po meri"),
        "{ts}"
    );
    assert!(
        ts.contains("specification") || ts.contains("posebnim zahtevima"),
        "{ts}"
    );
}

/// Non-RS jurisdiction does not expose a distance-selling page.
#[test]
fn non_rs_jurisdiction_has_no_distance_selling_page() {
    let tmp = tempfile::tempdir().unwrap();
    let root = legal_product(tmp.path());

    let ts = std::fs::read_to_string(root.join("apps/web/src/generated/legal.ts")).unwrap();
    assert!(!ts.contains("\"distance-selling\""), "{ts}");
}
