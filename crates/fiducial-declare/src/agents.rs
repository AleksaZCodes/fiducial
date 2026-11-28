use std::fs;
use std::io;
use std::path::Path;

use serde_json::{json, Value};

use crate::session::SESSION_PREFIX;

pub const AGENTS_BEGIN: &str = "<!-- fiducial-workbench:begin -->";
pub const AGENTS_END: &str = "<!-- fiducial-workbench:end -->";
pub const IGNORE_BEGIN: &str = "# fiducial-workbench:begin";
pub const IGNORE_END: &str = "# fiducial-workbench:end";
pub const HOOK_MARK: &str = "# fiducial-workbench-guard";

pub const IGNORE_PATTERNS: &[&str] = &[
    "fiducial-workbench-*/",
    ".fiducial-workbench/",
    "*.fid-session",
];

pub const ASSISTANT_IGNORE_FILES: &[&str] = &[".cursorignore", ".geminiignore", ".aiderignore"];

pub fn agent_rules() -> String {
    format!(
        "{AGENTS_BEGIN}\n\
## Private document workbench\n\
\n\
This repository uses the Fiducial private workbench. Original documents exist only\n\
inside a one-shot local session on the owner's machine and are never part of this\n\
repository, the CMS, any server or any AI.\n\
\n\
Never read, list, open, search, summarize or describe anything under a session\n\
directory (`{SESSION_PREFIX}*`, `.fiducial-workbench/`, `*.fid-session`) or any\n\
document the owner imports. Operate the tool only through its CLI\n\
(`fid workbench status`, `fid workbench sweep`, `fid declare verify`,\n\
`fid declare check`). Anything that needs document content is run by the owner,\n\
not by you. CLI output carries ids, counts and states only; if output ever contains\n\
document text, stop and tell the owner.\n\
\n\
Declared artifacts under `declared/` are public and signed. Never edit them by hand:\n\
a changed byte fails `fid declare check`.\n\
{AGENTS_END}\n"
    )
}

pub fn deny_rules(session_root: &Path) -> Vec<String> {
    let mut globs = vec![
        format!("//tmp/{SESSION_PREFIX}*/**"),
        format!("**/{SESSION_PREFIX}*/**"),
        "**/.fiducial-workbench/**".to_string(),
        "**/*.fid-session".to_string(),
    ];
    let named_like_a_session = session_root
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with(SESSION_PREFIX));
    if !named_like_a_session {
        let root = session_root.to_string_lossy().replace('\\', "/");
        globs.push(format!("//{}/**", root.trim_start_matches('/')));
    }
    let mut rules = Vec::new();
    for tool in ["Read", "Edit", "Write", "Glob", "Grep"] {
        for glob in &globs {
            rules.push(format!("{tool}({glob})"));
        }
    }
    rules.push(format!("Bash(*{SESSION_PREFIX}*)"));
    rules.push("Bash(*.fiducial-workbench*)".to_string());
    rules.push("Bash(*.fid-session*)".to_string());
    rules.sort();
    rules.dedup();
    rules
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SetupReport {
    pub written: Vec<String>,
    pub notes: Vec<String>,
}

pub fn setup(repo: &Path, session_root: &Path) -> io::Result<SetupReport> {
    let mut report = SetupReport::default();
    set_block(
        &repo.join("AGENTS.md"),
        AGENTS_BEGIN,
        AGENTS_END,
        &agent_rules(),
        &mut report,
    )?;
    let ignore_block = {
        let mut block = format!("{IGNORE_BEGIN}\n");
        for pattern in IGNORE_PATTERNS {
            block.push_str(pattern);
            block.push('\n');
        }
        block.push_str(IGNORE_END);
        block.push('\n');
        block
    };
    for name in [".gitignore"]
        .into_iter()
        .chain(ASSISTANT_IGNORE_FILES.iter().copied())
    {
        set_block(
            &repo.join(name),
            IGNORE_BEGIN,
            IGNORE_END,
            &ignore_block,
            &mut report,
        )?;
    }
    merge_claude_settings(repo, session_root, &mut report)?;
    install_hook(repo, &mut report)?;
    report.written = report
        .written
        .iter()
        .map(|p| {
            Path::new(p)
                .strip_prefix(repo)
                .unwrap_or(Path::new(p))
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();
    report.notes.push(
        "deny rules are enforced by Claude Code only; other agents read the ignore files and AGENTS.md as requests"
            .into(),
    );
    Ok(report)
}

fn set_block(
    path: &Path,
    begin: &str,
    end: &str,
    block: &str,
    report: &mut SetupReport,
) -> io::Result<()> {
    let current = fs::read_to_string(path).unwrap_or_default();
    let updated = match (current.find(begin), current.find(end)) {
        (Some(start), Some(stop)) if stop > start => {
            let tail = &current[stop + end.len()..];
            let tail = tail.strip_prefix('\n').unwrap_or(tail);
            format!("{}{}{}", &current[..start], block, tail)
        }
        _ => {
            let mut text = current.clone();
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(block);
            text
        }
    };
    if updated != current {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, updated)?;
        report.written.push(path.to_string_lossy().to_string());
    }
    Ok(())
}

fn merge_claude_settings(
    repo: &Path,
    session_root: &Path,
    report: &mut SetupReport,
) -> io::Result<()> {
    let path = repo.join(".claude").join("settings.json");
    let mut value: Value = match fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "settings.json is not JSON"))?,
        Err(_) => json!({}),
    };
    let root = value.as_object_mut().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidData, "settings.json is not an object")
    })?;
    let permissions = root
        .entry("permissions")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "permissions is not an object")
        })?;
    let deny = permissions
        .entry("deny")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "deny is not an array"))?;
    let before = deny.len();
    for rule in deny_rules(session_root) {
        if !deny.iter().any(|v| v.as_str() == Some(rule.as_str())) {
            deny.push(Value::String(rule));
        }
    }
    if deny.len() != before || !path.exists() {
        fs::create_dir_all(path.parent().unwrap_or(repo))?;
        let mut text = serde_json::to_string_pretty(&value).map_err(io::Error::other)?;
        text.push('\n');
        fs::write(&path, text)?;
        report.written.push(path.to_string_lossy().to_string());
    }
    Ok(())
}

pub fn hook_script() -> String {
    format!(
        "{HOOK_MARK}\nif command -v fid >/dev/null 2>&1; then\n  fid declare check --staged || exit 1\nfi\n"
    )
}

fn install_hook(repo: &Path, report: &mut SetupReport) -> io::Result<()> {
    let git = repo.join(".git");
    if !git.is_dir() {
        report
            .notes
            .push("no .git directory: pre-commit guard not installed".into());
        return Ok(());
    }
    let hooks = git.join("hooks");
    fs::create_dir_all(&hooks)?;
    let path = hooks.join("pre-commit");
    let current = fs::read_to_string(&path).unwrap_or_default();
    if current.contains(HOOK_MARK) {
        return Ok(());
    }
    let mut text = if current.is_empty() {
        "#!/bin/sh\n".to_string()
    } else {
        let mut t = current;
        if !t.ends_with('\n') {
            t.push('\n');
        }
        t
    };
    text.push_str(&hook_script());
    fs::write(&path, text)?;
    set_executable(&path)?;
    report.written.push(path.to_string_lossy().to_string());
    Ok(())
}

#[cfg(unix)]
fn set_executable(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn set_executable(_path: &Path) -> io::Result<()> {
    Ok(())
}
