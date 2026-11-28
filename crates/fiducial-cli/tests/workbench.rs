use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use fiducial_declare::gate::{declare, Artifact, Candidate, Confirmation};
use fiducial_declare::keys::generate;
use fiducial_declare::manifest::{public_key_file, Disposition};

const CANARY: &str = "CANARY-PRIVATE-DOCUMENT-TEXT-91c2";

fn fid(dir: &Path, sessions: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fid"))
        .args(args)
        .current_dir(dir)
        .env("FIDUCIAL_WORKBENCH_DIR", sessions)
        .env("PATH", dir.join("no-tools"))
        .output()
        .unwrap()
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join(".git")).unwrap();
    fs::create_dir_all(dir.path().join("no-tools")).unwrap();
    dir
}

fn dead_session(sessions: &Path, id: &str) -> PathBuf {
    let dir = sessions.join(format!("fiducial-workbench-{id}"));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("original.txt"), CANARY).unwrap();
    fs::write(
        dir.join("session.json"),
        format!(r#"{{"id":"{id}","pid":4294967,"deadline":9999999999}}"#),
    )
    .unwrap();
    dir
}

#[test]
fn setup_writes_the_guard_rails_and_is_idempotent() {
    let repo = repo();
    let sessions = repo.path().join("..").join("unused-sessions");
    let first = fid(repo.path(), &sessions, &["workbench", "setup"]);
    assert!(first.status.success(), "{}", text(&first));
    let agents = fs::read_to_string(repo.path().join("AGENTS.md")).unwrap();
    assert!(agents.contains("Never read, list, open, search"));
    let settings = fs::read_to_string(repo.path().join(".claude/settings.json")).unwrap();
    assert!(settings.contains("Read(//"));
    assert!(fs::read_to_string(repo.path().join(".gitignore"))
        .unwrap()
        .contains("fiducial-workbench-*/"));
    assert!(repo.path().join(".git/hooks/pre-commit").exists());

    let second = fid(repo.path(), &sessions, &["workbench", "setup"]);
    assert!(
        text(&second).contains("already in place"),
        "{}",
        text(&second)
    );
}

#[test]
fn status_and_sweep_show_ids_and_counts_never_content() {
    let repo = repo();
    let scratch = tempfile::tempdir().unwrap();
    let sessions = scratch.path().join("sessions");
    fs::create_dir_all(&sessions).unwrap();
    let work = dead_session(&sessions, "abc123");

    let status = fid(repo.path(), &sessions, &["workbench", "status"]);
    let shown = text(&status);
    assert!(shown.contains("sessions: 1"), "{shown}");
    assert!(shown.contains("abc123 dead"), "{shown}");
    assert!(!shown.contains(CANARY));
    assert!(!shown.contains(scratch.path().to_str().unwrap()));

    let sweep = fid(repo.path(), &sessions, &["workbench", "sweep"]);
    let shown = text(&sweep);
    assert!(shown.contains("wiped: 1"), "{shown}");
    assert!(!shown.contains(CANARY));
    assert!(!work.exists());
}

#[test]
fn declare_check_fails_on_session_paths_and_unsigned_assets() {
    let repo = repo();
    let sessions = repo.path().join("..").join("unused-sessions");
    let clean = fid(repo.path(), &sessions, &["declare", "check"]);
    assert!(clean.status.success(), "{}", text(&clean));

    fs::create_dir_all(repo.path().join("work/fiducial-workbench-1")).unwrap();
    fs::create_dir_all(repo.path().join("declared/sneaky")).unwrap();
    fs::write(repo.path().join("declared/sneaky/a.png"), b"x").unwrap();
    let dirty = fid(repo.path(), &sessions, &["declare", "check"]);
    assert!(!dirty.status.success());
    let shown = text(&dirty);
    assert!(
        shown.contains("session-path: work/fiducial-workbench-1"),
        "{shown}"
    );
    assert!(shown.contains("declared/sneaky"), "{shown}");
}

#[test]
fn declare_verify_accepts_signed_assets_and_refuses_tampered_ones() {
    let repo = repo();
    let sessions = repo.path().join("..").join("unused-sessions");
    let key = generate();
    fs::create_dir_all(repo.path().join("declarations")).unwrap();
    fs::write(
        repo.path().join("declarations/signing-key.pub.json"),
        serde_json::to_vec(&public_key_file(&key)).unwrap(),
    )
    .unwrap();
    let candidate = Candidate {
        id: "notice".into(),
        title: "Notice".into(),
        disposition: Disposition::Public,
        blocks: vec![],
        artifacts: vec![Artifact {
            name: "notice.pdf".into(),
            bytes: b"pdf".to_vec(),
            text_layers: vec![],
            metadata: Default::default(),
        }],
    };
    declare(
        &candidate,
        &Confirmation {
            typed_title: "Notice".into(),
            public_confirmed: true,
        },
        &repo.path().join("declared"),
        &key,
        "t",
    )
    .unwrap();

    let ok = fid(repo.path(), &sessions, &["declare", "verify"]);
    assert!(ok.status.success(), "{}", text(&ok));
    assert!(text(&ok).contains("verified: 1, failed: 0"));

    fs::write(repo.path().join("declared/notice/notice.pdf"), b"changed").unwrap();
    let bad = fid(repo.path(), &sessions, &["declare", "verify"]);
    assert!(!bad.status.success());
    assert!(text(&bad).contains("hash-mismatch:notice.pdf"));
    let guard = fid(repo.path(), &sessions, &["declare", "check"]);
    assert!(!guard.status.success());
}

#[test]
fn keygen_without_a_key_store_fails_cleanly_and_writes_nothing() {
    let repo = repo();
    let sessions = repo.path().join("..").join("unused-sessions");
    let out = fid(repo.path(), &sessions, &["declare", "keygen"]);
    assert!(!out.status.success());
    assert!(!repo.path().join("declarations").exists());
}

#[test]
fn declare_add_refuses_a_descriptor_that_names_a_missing_file() {
    let repo = repo();
    let sessions = repo.path().join("..").join("unused-sessions");
    let out = fid(
        repo.path(),
        &sessions,
        &[
            "declare",
            "add",
            "--id",
            "hero",
            "--title",
            "Hero",
            "--descriptor",
            "asset.json",
            "--file",
            "hero.png",
            "--confirm",
            "Hero",
        ],
    );
    assert!(!out.status.success());
    assert!(!repo.path().join("declared").exists());
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if matches!(
            name.as_str(),
            "target" | "node_modules" | ".git" | "dist" | ".turbo"
        ) {
            continue;
        }
        if path.is_dir() {
            walk(&path, out);
        } else {
            out.push(path);
        }
    }
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap()
        .to_path_buf()
}

#[test]
fn no_build_ci_job_or_dev_server_starts_a_session() {
    let root = workspace_root();
    let mut files = Vec::new();
    walk(&root, &mut files);
    let mut scanned = 0;
    for file in files {
        let name = file.file_name().unwrap().to_string_lossy().to_string();
        let rel = file
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let runs_in_a_build = rel.starts_with(".github/workflows/")
            || name == "package.json"
            || name == "turbo.json"
            || name == "Makefile"
            || name == "justfile"
            || name.ends_with(".sh")
            || name.ends_with(".mjs")
            || name.ends_with(".toml")
                && (rel.contains("/pipelines/") || name == "capability.toml")
            || rel.starts_with("hooks/");
        if !runs_in_a_build {
            continue;
        }
        let Ok(body) = fs::read_to_string(&file) else {
            continue;
        };
        scanned += 1;
        for (n, line) in body.lines().enumerate() {
            let mut rest = line;
            while let Some(at) = rest.find("fid workbench") {
                let after = rest[at + "fid workbench".len()..].trim_start();
                let verb: String = after
                    .chars()
                    .take_while(|c| c.is_ascii_alphabetic())
                    .collect();
                assert!(
                    matches!(verb.as_str(), "setup" | "status" | "sweep"),
                    "{rel}:{}: `fid workbench {verb}` could start a session inside a build",
                    n + 1
                );
                rest = &rest[at + "fid workbench".len()..];
            }
        }
    }
    assert!(scanned > 20, "scanned only {scanned} build files");
}

#[test]
fn only_the_workbench_command_may_begin_a_session() {
    let root = workspace_root();
    let mut files = Vec::new();
    walk(&root.join("crates"), &mut files);
    for file in files {
        if file.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let rel = file
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if rel.starts_with("crates/fiducial-declare/")
            || rel == "crates/fiducial-cli/src/commands/workbench.rs"
            || rel == "crates/fiducial-cli/tests/workbench.rs"
        {
            continue;
        }
        let body = fs::read_to_string(&file).unwrap();
        assert!(
            !body.contains("Session::begin"),
            "{rel} begins a session; only `fid workbench` may"
        );
    }
}
