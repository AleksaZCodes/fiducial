use std::fs;
use std::path::Path;

use fiducial_declare::agents::{
    deny_rules, setup, AGENTS_BEGIN, ASSISTANT_IGNORE_FILES, HOOK_MARK,
};
use serde_json::Value;

fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join(".git")).unwrap();
    dir
}

#[test]
fn setup_writes_rules_deny_ignores_and_hook() {
    let repo = repo();
    setup(repo.path(), Path::new("/tmp/fiducial-workbench-1000")).unwrap();

    let agents = fs::read_to_string(repo.path().join("AGENTS.md")).unwrap();
    assert!(agents.contains(AGENTS_BEGIN));
    assert!(agents.contains("Never read, list, open, search"));

    let settings: Value = serde_json::from_str(
        &fs::read_to_string(repo.path().join(".claude/settings.json")).unwrap(),
    )
    .unwrap();
    let deny: Vec<&str> = settings["permissions"]["deny"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    assert!(deny.contains(&"Read(//tmp/fiducial-workbench-*/**)"));
    assert!(deny.contains(&"Grep(**/fiducial-workbench-*/**)"));
    assert!(!deny.iter().any(|r| r.contains("1000")));
    assert!(deny.contains(&"Edit(**/fiducial-workbench-*/**)"));
    assert!(deny.contains(&"Bash(*fiducial-workbench-*)"));

    let ignore = fs::read_to_string(repo.path().join(".gitignore")).unwrap();
    assert!(ignore.contains("fiducial-workbench-*/"));
    for name in ASSISTANT_IGNORE_FILES {
        assert!(fs::read_to_string(repo.path().join(name))
            .unwrap()
            .contains("*.fid-session"));
    }

    let hook = fs::read_to_string(repo.path().join(".git/hooks/pre-commit")).unwrap();
    assert!(hook.contains(HOOK_MARK));
    assert!(hook.contains("fid declare check --staged"));
}

#[test]
fn setup_is_idempotent_and_preserves_existing_settings() {
    let repo = repo();
    fs::create_dir_all(repo.path().join(".claude")).unwrap();
    fs::write(
        repo.path().join(".claude/settings.json"),
        r#"{"enabledPlugins":{"x@y":true},"permissions":{"deny":["Read(.env)"],"allow":["Bash(ls)"]}}"#,
    )
    .unwrap();
    fs::write(repo.path().join("AGENTS.md"), "# Mine\n\nKeep this.\n").unwrap();
    fs::write(repo.path().join(".gitignore"), "target/\n").unwrap();

    let root = Path::new("/tmp/fiducial-workbench-1000");
    setup(repo.path(), root).unwrap();
    let first: Vec<String> = ["AGENTS.md", ".gitignore", ".claude/settings.json"]
        .iter()
        .map(|f| fs::read_to_string(repo.path().join(f)).unwrap())
        .collect();
    let second_report = setup(repo.path(), root).unwrap();
    let second: Vec<String> = ["AGENTS.md", ".gitignore", ".claude/settings.json"]
        .iter()
        .map(|f| fs::read_to_string(repo.path().join(f)).unwrap())
        .collect();
    assert_eq!(first, second);
    assert!(second_report.written.is_empty());
    assert!(first[0].contains("Keep this."));
    assert!(first[1].starts_with("target/\n"));
    let settings: Value = serde_json::from_str(&first[2]).unwrap();
    assert_eq!(settings["enabledPlugins"]["x@y"], true);
    assert_eq!(settings["permissions"]["allow"][0], "Bash(ls)");
    assert_eq!(settings["permissions"]["deny"][0], "Read(.env)");
    assert_eq!(first[0].matches(AGENTS_BEGIN).count(), 1);
}

#[test]
fn an_existing_hook_is_extended_not_replaced() {
    let repo = repo();
    fs::create_dir_all(repo.path().join(".git/hooks")).unwrap();
    fs::write(
        repo.path().join(".git/hooks/pre-commit"),
        "#!/bin/sh\necho mine\n",
    )
    .unwrap();
    setup(repo.path(), Path::new("/tmp/fiducial-workbench-1")).unwrap();
    let hook = fs::read_to_string(repo.path().join(".git/hooks/pre-commit")).unwrap();
    assert!(hook.starts_with("#!/bin/sh\necho mine\n"));
    assert_eq!(hook.matches(HOOK_MARK).count(), 1);
}

#[test]
fn deny_rules_cover_every_reading_tool_and_a_custom_root() {
    let rules = deny_rules(Path::new("/home/me/private"));
    for tool in ["Read", "Edit", "Write", "Glob", "Grep"] {
        assert!(rules
            .iter()
            .any(|r| r == &format!("{tool}(//home/me/private/**)")));
        assert!(rules
            .iter()
            .any(|r| r == &format!("{tool}(**/fiducial-workbench-*/**)")));
    }
    let default = deny_rules(Path::new("/var/folders/x/fiducial-workbench-501"));
    assert!(!default.iter().any(|r| r.contains("/var/folders")));
}
