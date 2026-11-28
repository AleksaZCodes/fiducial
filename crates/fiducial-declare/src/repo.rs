use std::fs;
use std::path::{Path, PathBuf};

use crate::manifest::{read_public_key, verify_dir};
use crate::session::SESSION_PREFIX;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    pub code: String,
    pub path: String,
}

#[derive(Debug, Clone)]
pub struct RepoCheck {
    pub root: PathBuf,
    pub declared_dir: PathBuf,
    pub public_key: PathBuf,
}

impl RepoCheck {
    pub fn standard(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            declared_dir: root.join(crate::DECLARED_DIR),
            public_key: root.join(crate::PUBLIC_KEY_PATH),
        }
    }
}

pub fn forbidden_path(path: &str) -> bool {
    path.split(['/', '\\']).any(|part| {
        part.starts_with(SESSION_PREFIX)
            || part == ".fiducial-workbench"
            || part.ends_with(".fid-session")
    })
}

pub fn check(opts: &RepoCheck) -> Vec<Violation> {
    let mut out = Vec::new();
    let mut files = Vec::new();
    collect(&opts.root, &opts.root, &mut files);
    for rel in &files {
        if forbidden_path(rel) {
            out.push(Violation {
                code: "session-path".into(),
                path: rel.clone(),
            });
        }
    }
    out.extend(check_declared(opts));
    out
}

pub fn check_paths(opts: &RepoCheck, paths: &[String]) -> Vec<Violation> {
    let mut out: Vec<Violation> = paths
        .iter()
        .filter(|p| forbidden_path(p))
        .map(|p| Violation {
            code: "session-path".into(),
            path: p.clone(),
        })
        .collect();
    out.extend(check_declared(opts));
    out
}

fn check_declared(opts: &RepoCheck) -> Vec<Violation> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(&opts.declared_dir) else {
        return out;
    };
    let rel_dir = opts
        .declared_dir
        .strip_prefix(&opts.root)
        .unwrap_or(&opts.declared_dir)
        .to_string_lossy()
        .replace('\\', "/");
    let mut items: Vec<_> = entries.flatten().collect();
    items.sort_by_key(|e| e.file_name());
    let key = read_public_key(&opts.public_key);
    for item in items {
        let name = item.file_name().to_string_lossy().to_string();
        if name == ".gitkeep" {
            continue;
        }
        let rel = format!("{rel_dir}/{name}");
        let path = item.path();
        if !path.is_dir() {
            out.push(Violation {
                code: "unsigned-asset".into(),
                path: rel,
            });
            continue;
        }
        match &key {
            Err(_) => out.push(Violation {
                code: "public-key-missing".into(),
                path: rel,
            }),
            Ok(key) => {
                if let Err(err) = verify_dir(&path, key) {
                    let code = match err {
                        crate::manifest::VerifyError::ManifestMissing
                        | crate::manifest::VerifyError::SignatureMissing => "unsigned-asset",
                        _ => "manifest-invalid",
                    };
                    out.push(Violation {
                        code: format!("{code}:{err}"),
                        path: rel,
                    });
                }
            }
        }
    }
    out
}

fn collect(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if matches!(name.as_str(), ".git" | "node_modules" | "target") {
            continue;
        }
        let path = entry.path();
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        out.push(rel);
        let is_dir = fs::symlink_metadata(&path)
            .map(|m| m.is_dir())
            .unwrap_or(false);
        if is_dir {
            collect(root, &path, out);
        }
    }
}
