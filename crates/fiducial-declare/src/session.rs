use std::fs;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub const SESSION_PREFIX: &str = "fiducial-workbench-";
pub const SESSION_FILE: &str = "session.json";
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(4 * 60 * 60);

#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    #[error("a session cannot start inside a build, CI job or package script")]
    NotInteractive,
    #[error("a session needs an interactive terminal")]
    NoTerminal,
    #[error("the session root is inside the repository")]
    InsideRepository,
    #[error("the session root is not private to this user")]
    NotPrivate,
    #[error("the session workspace could not be removed completely")]
    WipeIncomplete,
    #[error("io: {0}")]
    Io(#[from] io::Error),
}

#[derive(Debug, Clone)]
pub struct SessionOptions {
    pub root: PathBuf,
    pub repository: Option<PathBuf>,
    pub timeout: Duration,
    pub require_interactive: bool,
    pub allow_build_context: bool,
}

impl SessionOptions {
    pub fn default_root() -> PathBuf {
        if let Some(dir) = std::env::var_os("FIDUCIAL_WORKBENCH_DIR") {
            return PathBuf::from(dir);
        }
        std::env::temp_dir().join(format!("{SESSION_PREFIX}{}", owner_tag()))
    }

    pub fn new(repository: Option<PathBuf>) -> Self {
        Self {
            root: Self::default_root(),
            repository,
            timeout: DEFAULT_TIMEOUT,
            require_interactive: true,
            allow_build_context: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StepState {
    Pending,
    Running,
    NeedsReview,
    Done,
    Failed,
    External,
}

#[derive(Debug, Serialize, Deserialize)]
struct SessionRecord {
    id: String,
    pid: u32,
    deadline: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionSummary {
    pub id: String,
    pub live: bool,
    pub expired: bool,
}

pub struct Session {
    id: String,
    dir: PathBuf,
    root: PathBuf,
    finished: bool,
}

pub fn build_context() -> Option<&'static str> {
    for key in ["CI", "GITHUB_ACTIONS", "TURBO_HASH", "npm_lifecycle_event"] {
        if std::env::var_os(key).is_some_and(|v| !v.is_empty() && v != "false" && v != "0") {
            return Some(match key {
                "CI" | "GITHUB_ACTIONS" => "ci",
                "TURBO_HASH" => "build",
                _ => "package-script",
            });
        }
    }
    None
}

impl Session {
    pub fn begin(options: &SessionOptions) -> Result<Session, SessionError> {
        if !options.allow_build_context && build_context().is_some() {
            return Err(SessionError::NotInteractive);
        }
        if options.require_interactive && !io::stdin().is_terminal() {
            return Err(SessionError::NoTerminal);
        }
        ensure_root(options)?;
        sweep(&options.root)?;
        let id = fresh_id();
        let dir = options.root.join(format!("{SESSION_PREFIX}{id}"));
        create_private_dir(&dir)?;
        let record = SessionRecord {
            id: id.clone(),
            pid: std::process::id(),
            deadline: now() + options.timeout.as_secs(),
        };
        let mut file = fs::File::create(dir.join(SESSION_FILE))?;
        file.write_all(&serde_json::to_vec(&record).map_err(io::Error::other)?)?;
        file.sync_all()?;
        Ok(Session {
            id,
            dir,
            root: options.root.clone(),
            finished: false,
        })
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn workspace(&self) -> &Path {
        &self.dir
    }

    pub fn path(&self, name: &str) -> Result<PathBuf, SessionError> {
        if name.is_empty()
            || name.contains("..")
            || name.starts_with('/')
            || name.starts_with('\\')
            || name.contains(':')
        {
            return Err(SessionError::Io(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid workspace path",
            )));
        }
        Ok(self.dir.join(name))
    }

    pub fn finish(mut self) -> Result<(), SessionError> {
        self.finished = true;
        wipe_dir(&self.dir)?;
        remove_root_if_empty(&self.root);
        Ok(())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if !self.finished {
            let _ = wipe_dir(&self.dir);
            remove_root_if_empty(&self.root);
        }
    }
}

pub fn list(root: &Path) -> Vec<SessionSummary> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(root) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some(id) = name.strip_prefix(SESSION_PREFIX) else {
            continue;
        };
        let record = read_record(&path);
        let live = record.as_ref().is_some_and(|r| process_alive(r.pid));
        let expired = record.as_ref().is_none_or(|r| r.deadline <= now());
        out.push(SessionSummary {
            id: id.to_string(),
            live,
            expired,
        });
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

pub fn sweep(root: &Path) -> Result<usize, SessionError> {
    let mut wiped = 0;
    for summary in list(root) {
        if !summary.live || summary.expired {
            wipe_dir(&root.join(format!("{SESSION_PREFIX}{}", summary.id)))?;
            wiped += 1;
        }
    }
    remove_root_if_empty(root);
    Ok(wiped)
}

pub fn wipe_dir(dir: &Path) -> Result<(), SessionError> {
    if !dir.exists() {
        return Ok(());
    }
    overwrite_files(dir);
    fs::remove_dir_all(dir)?;
    if dir.exists() {
        return Err(SessionError::WipeIncomplete);
    }
    Ok(())
}

fn overwrite_files(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            overwrite_files(&path);
        } else if meta.is_file() && !shared_inode(&meta) {
            if let Ok(mut file) = fs::OpenOptions::new().write(true).open(&path) {
                let zeros = [0u8; 8192];
                let mut left = meta.len();
                while left > 0 {
                    let n = left.min(zeros.len() as u64) as usize;
                    if file.write_all(&zeros[..n]).is_err() {
                        break;
                    }
                    left -= n as u64;
                }
                let _ = file.sync_all();
            }
        }
    }
}

#[cfg(unix)]
fn shared_inode(meta: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    meta.nlink() > 1
}

#[cfg(not(unix))]
fn shared_inode(_meta: &fs::Metadata) -> bool {
    false
}

fn remove_root_if_empty(root: &Path) {
    let _ = fs::remove_dir(root);
}

fn read_record(dir: &Path) -> Option<SessionRecord> {
    let bytes = fs::read(dir.join(SESSION_FILE)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn ensure_root(options: &SessionOptions) -> Result<(), SessionError> {
    if let Some(repo) = &options.repository {
        let repo = fs::canonicalize(repo).unwrap_or_else(|_| repo.clone());
        let root = absolute(&options.root);
        if root.starts_with(&repo) {
            return Err(SessionError::InsideRepository);
        }
    }
    if !options.root.exists() {
        create_private_dir(&options.root)?;
    }
    if let Some(repo) = &options.repository {
        let repo = fs::canonicalize(repo).unwrap_or_else(|_| repo.clone());
        let root = fs::canonicalize(&options.root)?;
        if root.starts_with(&repo) {
            return Err(SessionError::InsideRepository);
        }
    }
    check_private(&options.root)
}

fn absolute(path: &Path) -> PathBuf {
    if let Ok(real) = fs::canonicalize(path) {
        return real;
    }
    let mut missing = Vec::new();
    let mut cursor = path.to_path_buf();
    while !cursor.exists() {
        match cursor.file_name() {
            Some(name) => missing.push(name.to_os_string()),
            None => break,
        }
        if !cursor.pop() {
            break;
        }
    }
    let mut base = fs::canonicalize(&cursor).unwrap_or(cursor);
    for part in missing.into_iter().rev() {
        base.push(part);
    }
    base
}

#[cfg(unix)]
fn create_private_dir(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
}

#[cfg(not(unix))]
fn create_private_dir(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)
}

#[cfg(unix)]
fn check_private(path: &Path) -> Result<(), SessionError> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_dir() {
        return Err(SessionError::NotPrivate);
    }
    let mode = meta.permissions().mode() & 0o777;
    let owner = unsafe { libc::geteuid() };
    if meta.uid() != owner || mode & 0o077 != 0 {
        return Err(SessionError::NotPrivate);
    }
    Ok(())
}

#[cfg(not(unix))]
fn check_private(_path: &Path) -> Result<(), SessionError> {
    Ok(())
}

#[cfg(unix)]
fn process_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    let rc = unsafe { libc::kill(pid as libc::pid_t, 0) };
    rc == 0 || io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

#[cfg(not(unix))]
fn process_alive(pid: u32) -> bool {
    pid == std::process::id()
}

#[cfg(unix)]
fn owner_tag() -> String {
    unsafe { libc::geteuid() }.to_string()
}

#[cfg(not(unix))]
fn owner_tag() -> String {
    std::env::var("USERNAME").unwrap_or_else(|_| "user".into())
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn fresh_id() -> String {
    use rand_core::{OsRng, RngCore};
    let mut bytes = [0u8; 8];
    OsRng.fill_bytes(&mut bytes);
    hex::encode(bytes)
}
