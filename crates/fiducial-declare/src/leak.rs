use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leak {
    pub path: PathBuf,
    pub canary: usize,
}

pub fn scan(roots: &[PathBuf], canaries: &[&[u8]]) -> Vec<Leak> {
    let mut hits = Vec::new();
    for root in roots {
        walk(root, canaries, &mut hits);
    }
    hits
}

fn walk(path: &Path, canaries: &[&[u8]], hits: &mut Vec<Leak>) {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return;
    };
    if meta.is_dir() {
        if let Ok(entries) = fs::read_dir(path) {
            for entry in entries.flatten() {
                walk(&entry.path(), canaries, hits);
            }
        }
        return;
    }
    if !meta.is_file() {
        return;
    }
    if let Some(name) = path.to_str() {
        for (idx, canary) in canaries.iter().enumerate() {
            if !canary.is_empty() && name.as_bytes().windows(canary.len()).any(|w| w == *canary) {
                hits.push(Leak {
                    path: path.to_path_buf(),
                    canary: idx,
                });
            }
        }
    }
    let Ok(bytes) = fs::read(path) else {
        return;
    };
    for (idx, canary) in canaries.iter().enumerate() {
        if !canary.is_empty() && bytes.windows(canary.len()).any(|w| w == *canary) {
            hits.push(Leak {
                path: path.to_path_buf(),
                canary: idx,
            });
        }
    }
}
