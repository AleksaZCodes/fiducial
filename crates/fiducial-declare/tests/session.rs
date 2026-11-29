use std::fs;
use std::time::Duration;

use fiducial_declare::leak;
use fiducial_declare::session::{
    list, sweep, Session, SessionError, SessionOptions, SESSION_PREFIX,
};

fn options(root: &std::path::Path, repo: Option<&std::path::Path>) -> SessionOptions {
    SessionOptions {
        root: root.to_path_buf(),
        repository: repo.map(|p| p.to_path_buf()),
        timeout: Duration::from_secs(600),
        require_interactive: false,
        allow_build_context: true,
    }
}

const CANARY: &[u8] = b"CANARY-ORIGINAL-BYTES-7f3a9c";

#[test]
fn finish_wipes_the_workspace_and_leaves_no_trace() {
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path().join("sessions");
    let session = Session::begin(&options(&root, None)).unwrap();
    let work = session.workspace().to_path_buf();
    fs::write(session.path("original.bin").unwrap(), CANARY).unwrap();
    fs::create_dir_all(work.join("pages")).unwrap();
    fs::write(work.join("pages").join("1.png"), CANARY).unwrap();
    assert!(work.exists());
    session.finish().unwrap();
    assert!(!work.exists());
    assert!(!root.exists());
    let hits = leak::scan(&[scratch.path().to_path_buf()], &[CANARY]);
    assert!(hits.is_empty());
}

#[cfg(unix)]
#[test]
fn wiping_never_zeroes_an_original_hard_linked_into_the_workspace() {
    let scratch = tempfile::tempdir().unwrap();
    let original = scratch.path().join("original.pdf");
    fs::write(&original, CANARY).unwrap();
    let session = Session::begin(&options(&scratch.path().join("sessions"), None)).unwrap();
    fs::hard_link(&original, session.path("linked.pdf").unwrap()).unwrap();
    session.finish().unwrap();
    assert_eq!(fs::read(&original).unwrap(), CANARY);
}

#[test]
fn dropping_a_session_wipes_it_even_on_panic() {
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path().join("sessions");
    let opts = options(&root, None);
    let result = std::panic::catch_unwind(|| {
        let session = Session::begin(&opts).unwrap();
        fs::write(session.path("original.bin").unwrap(), CANARY).unwrap();
        panic!("simulated crash inside a session");
    });
    assert!(result.is_err());
    assert!(leak::scan(&[scratch.path().to_path_buf()], &[CANARY]).is_empty());
    assert!(list(&root).is_empty());
}

#[cfg(unix)]
#[test]
fn the_workspace_is_private_to_the_owner() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path().join("sessions");
    let session = Session::begin(&options(&root, None)).unwrap();
    let mode = fs::metadata(session.workspace())
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    let root_mode = fs::metadata(&root).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);
    assert_eq!(root_mode, 0o700);
}

#[cfg(unix)]
#[test]
fn a_shared_root_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path().join("sessions");
    fs::create_dir(&root).unwrap();
    fs::set_permissions(&root, fs::Permissions::from_mode(0o755)).unwrap();
    let err = Session::begin(&options(&root, None)).err().unwrap();
    assert!(matches!(err, SessionError::NotPrivate));
}

#[test]
fn a_root_inside_the_repository_is_refused() {
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path().join("scratch").join("sessions");
    let err = Session::begin(&options(&root, Some(repo.path())))
        .err()
        .unwrap();
    assert!(matches!(err, SessionError::InsideRepository));
    assert!(!root.exists());
}

#[test]
fn a_crashed_session_is_wiped_at_next_start() {
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path().join("sessions");
    let opts = options(&root, None);
    let session = Session::begin(&opts).unwrap();
    let stale = session
        .workspace()
        .parent()
        .unwrap()
        .join(format!("{SESSION_PREFIX}dead"));
    fs::create_dir_all(&stale).unwrap();
    fs::write(stale.join("original.bin"), CANARY).unwrap();
    fs::write(
        stale.join("session.json"),
        r#"{"id":"dead","pid":4294967,"deadline":9999999999}"#,
    )
    .unwrap();
    let summaries = list(&root);
    assert_eq!(summaries.len(), 2);
    let second = Session::begin(&opts).unwrap();
    assert!(!stale.exists());
    assert_eq!(list(&root).len(), 2);
    drop(second);
    drop(session);
    assert!(leak::scan(&[scratch.path().to_path_buf()], &[CANARY]).is_empty());
}

#[test]
fn an_expired_session_is_swept_even_if_its_process_lives() {
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path().join("sessions");
    let opts = options(&root, None);
    let session = Session::begin(&opts).unwrap();
    let old = session
        .workspace()
        .parent()
        .unwrap()
        .join(format!("{SESSION_PREFIX}old"));
    fs::create_dir_all(&old).unwrap();
    fs::write(old.join("original.bin"), CANARY).unwrap();
    fs::write(
        old.join("session.json"),
        format!(
            r#"{{"id":"old","pid":{},"deadline":1}}"#,
            std::process::id()
        ),
    )
    .unwrap();
    assert_eq!(sweep(&root).unwrap(), 1);
    assert!(!old.exists());
    assert!(session.workspace().exists());
}

#[test]
fn workspace_paths_cannot_escape() {
    let scratch = tempfile::tempdir().unwrap();
    let session = Session::begin(&options(&scratch.path().join("s"), None)).unwrap();
    assert!(session.path("../x").is_err());
    assert!(session.path("/etc/passwd").is_err());
    assert!(session.path("ok.bin").is_ok());
}
