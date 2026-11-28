use std::fs;

use fiducial_declare::gate::{declare, Artifact, Candidate, Confirmation};
use fiducial_declare::keys::generate;
use fiducial_declare::manifest::{public_key_file, Disposition};
use fiducial_declare::repo::{check, check_paths, forbidden_path, RepoCheck};
use fiducial_declare::{DECLARED_DIR, PUBLIC_KEY_PATH};

fn product() -> (tempfile::TempDir, ed25519_dalek::SigningKey) {
    let root = tempfile::tempdir().unwrap();
    let key = generate();
    fs::create_dir_all(root.path().join("declarations")).unwrap();
    fs::write(
        root.path().join(PUBLIC_KEY_PATH),
        serde_json::to_vec(&public_key_file(&key)).unwrap(),
    )
    .unwrap();
    let c = Candidate {
        id: "notice".into(),
        title: "Notice".into(),
        disposition: Disposition::Public,
        blocks: vec![],
        artifacts: vec![Artifact {
            name: "notice.pdf".into(),
            bytes: b"pdf".to_vec(),
            text_layers: vec!["hello".into()],
            metadata: Default::default(),
        }],
    };
    declare(
        &c,
        &Confirmation {
            typed_title: "Notice".into(),
            public_confirmed: true,
        },
        &root.path().join(DECLARED_DIR),
        &key,
        "t",
    )
    .unwrap();
    (root, key)
}

#[test]
fn a_clean_product_passes() {
    let (root, _) = product();
    assert!(check(&RepoCheck::standard(root.path())).is_empty());
}

#[test]
fn session_paths_fail() {
    let (root, _) = product();
    fs::create_dir_all(root.path().join("a").join("fiducial-workbench-abc")).unwrap();
    fs::write(root.path().join("scan.fid-session"), b"x").unwrap();
    fs::create_dir_all(root.path().join(".fiducial-workbench")).unwrap();
    let found = check(&RepoCheck::standard(root.path()));
    let paths: Vec<_> = found.iter().map(|v| v.path.as_str()).collect();
    assert!(paths.contains(&"a/fiducial-workbench-abc"));
    assert!(paths.contains(&"scan.fid-session"));
    assert!(paths.contains(&".fiducial-workbench"));
    assert!(found.iter().all(|v| v.code == "session-path"));
}

#[test]
fn unsigned_and_tampered_assets_fail() {
    let (root, _) = product();
    let declared = root.path().join(DECLARED_DIR);
    fs::write(declared.join("loose.pdf"), b"x").unwrap();
    fs::create_dir_all(declared.join("sneaky")).unwrap();
    fs::write(declared.join("sneaky").join("a.png"), b"x").unwrap();
    fs::write(declared.join("notice").join("notice.pdf"), b"changed").unwrap();
    let found = check(&RepoCheck::standard(root.path()));
    let codes: Vec<_> = found
        .iter()
        .map(|v| (v.path.as_str(), v.code.as_str()))
        .collect();
    assert!(codes.contains(&("declared/loose.pdf", "unsigned-asset")));
    assert!(codes.contains(&("declared/sneaky", "unsigned-asset:manifest-missing")));
    assert!(codes.contains(&(
        "declared/notice",
        "manifest-invalid:hash-mismatch:notice.pdf"
    )));
}

#[test]
fn a_missing_public_key_fails() {
    let (root, _) = product();
    fs::remove_file(root.path().join(PUBLIC_KEY_PATH)).unwrap();
    let found = check(&RepoCheck::standard(root.path()));
    assert!(found.iter().any(|v| v.code == "public-key-missing"));
}

#[test]
fn staged_paths_are_checked() {
    let (root, _) = product();
    let opts = RepoCheck::standard(root.path());
    let staged = vec![
        "src/lib.rs".to_string(),
        "tmp/fiducial-workbench-1000/session.json".to_string(),
    ];
    let found = check_paths(&opts, &staged);
    assert_eq!(found.len(), 1);
    assert!(forbidden_path("x\\.fiducial-workbench\\y"));
    assert!(!forbidden_path("docs/workbench.md"));
}
