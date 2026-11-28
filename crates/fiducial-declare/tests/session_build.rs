use std::time::Duration;

use fiducial_declare::session::{Session, SessionError, SessionOptions};

#[test]
fn a_build_context_never_starts_a_session() {
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path().join("sessions");
    let opts = SessionOptions {
        root: root.clone(),
        repository: None,
        timeout: Duration::from_secs(60),
        require_interactive: false,
        allow_build_context: false,
    };
    for key in ["CI", "GITHUB_ACTIONS", "TURBO_HASH", "npm_lifecycle_event"] {
        std::env::set_var(key, "1");
        let err = Session::begin(&opts).err().unwrap();
        assert!(matches!(err, SessionError::NotInteractive), "{key}");
        assert!(!root.exists(), "{key} must leave nothing behind");
        std::env::remove_var(key);
    }
    std::env::set_var("CI", "false");
    assert!(Session::begin(&opts).is_ok());
    std::env::remove_var("CI");
}

#[test]
fn a_session_needs_a_terminal_unless_told_otherwise() {
    use std::io::IsTerminal;
    if std::io::stdin().is_terminal() {
        return;
    }
    let scratch = tempfile::tempdir().unwrap();
    let mut opts = SessionOptions::new(None);
    opts.root = scratch.path().join("sessions");
    opts.allow_build_context = true;
    let err = Session::begin(&opts).err().unwrap();
    assert!(matches!(err, SessionError::NoTerminal));
}
