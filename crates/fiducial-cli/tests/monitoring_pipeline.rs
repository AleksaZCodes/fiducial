//! The `monitoring` capability: what a monitoring and control product measures,
//! drives and schedules, declared once in `monitoring.toml`.

use std::{path::Path, process::Command};

fn fid(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_fid"))
        .args(args)
        .current_dir(dir)
        .env("RUST_BACKTRACE", "0")
        .output()
        .expect("failed to invoke fid")
}

fn text(o: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn ok(root: &Path, args: &[&str]) {
    let out = fid(root, args);
    assert!(out.status.success(), "fid {args:?} failed: {}", text(&out));
}

fn product(tmp: &Path) -> std::path::PathBuf {
    ok(tmp, &["new", "site"]);
    let root = tmp.join("site");
    ok(&root, &["add", "capability", "topology"]);
    ok(&root, &["add", "capability", "monitoring"]);
    ok(&root, &["derive"]);
    ok(&root, &["derive", "--check"]);
    root
}

fn append(root: &Path, file: &str, more: &str) {
    let p = root.join(file);
    let s = std::fs::read_to_string(&p).unwrap();
    std::fs::write(p, s + more).unwrap();
}

fn edit(root: &Path, file: &str, old: &str, new: &str) {
    let p = root.join(file);
    let s = std::fs::read_to_string(&p).unwrap();
    assert!(s.contains(old), "{old:?} not in {file}");
    std::fs::write(p, s.replacen(old, new, 1)).unwrap();
}

#[test]
fn monitoring_needs_topology() {
    let tmp = tempfile::tempdir().unwrap();
    ok(tmp.path(), &["new", "site"]);
    let root = tmp.path().join("site");
    let out = fid(&root, &["add", "capability", "monitoring"]);
    assert!(
        !out.status.success(),
        "monitoring installed without topology"
    );
}

#[test]
fn a_new_point_reaches_firmware_web_and_schema_in_one_derive() {
    let tmp = tempfile::tempdir().unwrap();
    let root = product(tmp.path());
    append(
        &root,
        "monitoring.toml",
        "\n[[point]]\nid = \"humidity\"\nnode = \"controller\"\nkind = \"sensor\"\nunit = \"%\"\nrange = [0, 100]\nbus = \"sensors\"\naddress = 0x62\nquantity = \"relative_humidity\"\ndisplay = true\n",
    );
    let stale = fid(&root, &["derive", "--check"]);
    assert!(!stale.status.success());
    ok(&root, &["derive"]);
    let rs = std::fs::read_to_string(root.join("firmware/controller/generated/points.rs")).unwrap();
    assert!(rs.contains("Humidity = 3,"), "{rs}");
    let cards = std::fs::read_to_string(root.join("apps/web/src/generated/cards.ts")).unwrap();
    assert!(
        cards.contains("{ point: \"humidity\", unit: \"%\", limits: [] }"),
        "{cards}"
    );
    assert!(
        cards.contains("{ point: \"co2\", unit: \"ppm\", limits: [\"threshold\"] }"),
        "{cards}"
    );
    let sql = std::fs::read_to_string(root.join("migrations/0003_monitoring.sql")).unwrap();
    assert!(sql.contains("CREATE TABLE IF NOT EXISTS reading "), "{sql}");
    ok(&root, &["derive", "--check"]);
}

#[test]
fn a_rule_using_a_missing_parameter_and_an_orphan_reading_fail() {
    let tmp = tempfile::tempdir().unwrap();
    let root = product(tmp.path());
    edit(
        &root,
        "monitoring.toml",
        "parameters = [\"threshold\"]",
        "parameters = [\"missing\"]",
    );
    let out = fid(&root, &["derive"]);
    assert!(!out.status.success());
    assert!(
        text(&out).contains(
            "rule `ventilation` reads parameter `missing`, which topology.toml does not declare"
        ),
        "{}",
        text(&out)
    );
    edit(
        &root,
        "monitoring.toml",
        "parameters = [\"missing\"]",
        "parameters = [\"threshold\"]",
    );
    append(
        &root,
        "monitoring.toml",
        "\n[[point]]\nid = \"dust\"\nnode = \"controller\"\nkind = \"sensor\"\nunit = \"%\"\nrange = [0, 100]\nbus = \"sensors\"\naddress = 0x70\n",
    );
    let out = fid(&root, &["derive"]);
    assert!(
        text(&out).contains("point `dust` is read by no rule"),
        "{}",
        text(&out)
    );
}

fn outputs(root: &Path, more: &[&str]) {
    let lines: String = more.iter().map(|o| format!("\n  \"{o}\",")).collect();
    edit(
        root,
        "pipelines/monitoring.toml",
        "  \"migrations/0003_monitoring.sql\",",
        &format!("  \"migrations/0003_monitoring.sql\",{lines}"),
    );
}

#[test]
fn a_reason_needs_its_output_and_a_text_in_every_locale() {
    let tmp = tempfile::tempdir().unwrap();
    let root = product(tmp.path());
    edit(
        &root,
        "monitoring.toml",
        "parameters = [\"threshold\"]",
        "parameters = [\"threshold\"]\nreasons = [\"air_stale\", \"air_fresh\"]",
    );

    let no_output = fid(&root, &["derive"]);
    let e = text(&no_output);
    assert!(!no_output.status.success(), "{e}");
    assert!(
        e.contains("reasons.ts") && e.contains("reasons.<rs|h|json>"),
        "{e}"
    );

    outputs(
        &root,
        &[
            "firmware/controller/generated/reasons.rs",
            "apps/web/src/generated/reasons.ts",
        ],
    );
    let no_catalog = text(&fid(&root, &["derive"]));
    assert!(
        no_catalog.contains("holds no `<locale>.json`"),
        "{no_catalog}"
    );

    std::fs::create_dir_all(root.join("messages")).unwrap();
    std::fs::write(
        root.join("messages/en.json"),
        r#"{ "reason": { "ventilation": { "air_stale": "Air is stale" } } }"#,
    )
    .unwrap();
    std::fs::write(
        root.join("messages/sr.json"),
        r#"{ "reason": { "ventilation": { "air_stale": "Ваздух је устајао", "air_fresh": "Ваздух је свеж" } } }"#,
    )
    .unwrap();
    let missing = text(&fid(&root, &["derive"]));
    assert!(
        missing.contains("messages/en.json: `reason.ventilation.air_fresh`")
            && !missing.contains("sr.json"),
        "{missing}"
    );

    std::fs::write(
        root.join("messages/en.json"),
        r#"{ "reason": { "ventilation": { "air_stale": "Air is stale", "air_fresh": "Air is fresh" } } }"#,
    )
    .unwrap();
    ok(&root, &["derive"]);
    ok(&root, &["derive", "--check"]);
    let rs =
        std::fs::read_to_string(root.join("firmware/controller/generated/reasons.rs")).unwrap();
    assert!(rs.contains("VentilationAirStale = 1,"), "{rs}");
    let ts = std::fs::read_to_string(root.join("apps/web/src/generated/reasons.ts")).unwrap();
    assert!(ts.contains("| \"ventilation.air_fresh\""), "{ts}");

    edit(
        &root,
        "monitoring.toml",
        "\"air_fresh\"]",
        "\"air_fresh\", \"fan_fault\"]",
    );
    assert!(!fid(&root, &["derive", "--check"]).status.success());
}

#[test]
fn a_derived_point_and_a_zone_reach_firmware_and_web() {
    let tmp = tempfile::tempdir().unwrap();
    let root = product(tmp.path());
    append(
        &root,
        "monitoring.toml",
        "\n[[point]]\nid = \"co2_trend\"\nnode = \"controller\"\nkind = \"derived\"\nunit = \"ppm\"\nrange = [0, 5000]\nfrom = [\"co2\"]\ndisplay = true\n\n[[schedule]]\nid = \"plan\"\nscope = \"controller\"\ngranularity = \"5 min\"\ndefault_when_missing = \"occupied\"\ntimezone = \"Europe/Belgrade\"\n",
    );
    let before = text(&fid(&root, &["derive"]));
    assert!(before.contains("timezones"), "{before}");
    outputs(
        &root,
        &[
            "firmware/controller/generated/timezones.rs",
            "firmware/controller/generated/schedules.rs",
        ],
    );
    ok(&root, &["derive"]);
    ok(&root, &["derive", "--check"]);
    let points =
        std::fs::read_to_string(root.join("firmware/controller/generated/points.rs")).unwrap();
    assert!(
        points.contains("Point::Co2Trend => \"derived\""),
        "{points}"
    );
    let cards = std::fs::read_to_string(root.join("apps/web/src/generated/cards.ts")).unwrap();
    assert!(cards.contains("point: \"co2_trend\""), "{cards}");
    let zones =
        std::fs::read_to_string(root.join("firmware/controller/generated/timezones.rs")).unwrap();
    assert!(
        zones.contains("1711846800") && zones.contains("7200"),
        "{zones}"
    );
    let sched =
        std::fs::read_to_string(root.join("firmware/controller/generated/schedules.rs")).unwrap();
    assert!(
        sched.contains("Some(\"Europe/Belgrade\")") || sched.contains("\"Europe/Belgrade\""),
        "{sched}"
    );

    edit(
        &root,
        "monitoring.toml",
        "Europe/Belgrade",
        "America/New_York",
    );
    assert!(!fid(&root, &["derive", "--check"]).status.success());
    ok(&root, &["derive"]);
    let zones =
        std::fs::read_to_string(root.join("firmware/controller/generated/timezones.rs")).unwrap();
    assert!(zones.contains("-18000") && zones.contains("i32"), "{zones}");
}
