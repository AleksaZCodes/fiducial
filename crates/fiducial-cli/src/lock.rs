//! `fiducial.lock` — template version tracking.
//!
//! Each scaffolded file is recorded here with the platform version it came from
//! and a SHA-256 of its content at scaffold time. `fid upgrade` uses this to
//! perform a 3-way merge: diff platform@lock_version..platform@new_version,
//! apply to local, surface conflicts.
//!
//! **Never edit this file by hand.** It is updated exclusively by `fid new` and
//! `fid upgrade`. Guard rules enforce this.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

pub const LOCK_FILE: &str = "fiducial.lock";

/// The on-disk format of `fiducial.lock`.
#[derive(Debug, Serialize, Deserialize)]
pub struct Lock {
    /// Schema version — bumped when the format changes.
    pub version: u32,
    /// Template file records, keyed by repo-relative path.
    #[serde(default)]
    pub templates: BTreeMap<String, TemplateRecord>,
    /// Codemod migrations that have already been applied to this product.
    #[serde(default)]
    pub applied_migrations: Vec<String>,
    /// Derived artifact records, keyed by repo-relative path.
    #[serde(default)]
    pub artifacts: BTreeMap<String, ArtifactRecord>,
    /// Installed capabilities, keyed by id.
    ///
    /// Written by `fid add`. Before capabilities could be resolved from
    /// outside the binary, every consumer looked one up in the built-in
    /// registry — which silently stopped being the whole truth the moment a
    /// product could install one from a git repository. The lock is where a
    /// product records what it actually has.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub capabilities: BTreeMap<String, CapabilityRecord>,
    /// Files a pipeline read, as they were when it last ran, keyed by
    /// repo-relative path. `fid derive --check` compares them, so an upstream
    /// file that moved without a re-derive fails the gate instead of shipping.
    ///
    /// Omitted when empty, so a product with no tracked inputs gets a lock
    /// byte-identical to the one it had before this existed.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub inputs: BTreeMap<String, InputRecord>,
}

/// A file a pipeline read, as it was when the pipeline last ran.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InputRecord {
    /// Lowercase hex SHA-256 of the file when it was read.
    pub hash: String,
    /// Pipelines that read it.
    pub pipelines: Vec<String>,
}

/// What a product installed, and from where.
///
/// Enough to report the capability without re-resolving it: `fid dash` must
/// not reach the network, and `fid doctor` must work offline on a plane.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilityRecord {
    /// How it was resolved — `built-in`, `path:…`, or `git:…#<commit>`.
    ///
    /// A git source is pinned at the **commit**, never the branch: `#main` is
    /// a question whose answer changes, and a lock that records the question
    /// pins nothing.
    pub source: String,
    /// Platform version that installed it.
    pub source_version: String,
    /// SHA-256 over the capability's files, so tampering is visible.
    pub hash: String,
    /// One-line description, for `fid capability list` without re-resolving.
    pub description: String,
    /// Declaration names, in install order.
    #[serde(default)]
    pub declarations: Vec<String>,
    /// Installed pipeline paths.
    #[serde(default)]
    pub pipelines: Vec<String>,
    /// Adapter contracts it needs a vendor for.
    #[serde(default)]
    pub requires_adapters: Vec<String>,
    /// Templates of other capabilities it replaces.
    ///
    /// Recorded because a capability resolved from outside the binary is not
    /// in the built-in registry: without this, `fid doctor` compared its
    /// replacement against the template it replaced and called it outdated,
    /// and `fid upgrade` would have merged the replaced template back in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub supersedes: Vec<String>,
}

/// A record of a derived artifact produced by a pipeline.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtifactRecord {
    /// Pipeline that produced this artifact.
    pub pipeline: String,
    /// Platform version when the artifact was last regenerated.
    pub source_version: String,
    /// Lowercase hex SHA-256 of the file content after last generation.
    pub hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemplateRecord {
    /// Platform release that produced this template (e.g. "0.1.0").
    pub source_version: String,
    /// Lowercase hex SHA-256 of the file content at scaffold time.
    pub hash: String,
    /// Expanded template content at scaffold/upgrade time.
    /// Used as the merge base by `fid upgrade` for 3-way template merge.
    /// `None` for records written by pre-Phase-4 versions of `fid`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_content: Option<String>,
}

/// The first eight characters of a hash, for a human-readable drift line.
///
/// `chars().take(8)`, not `&h[..8]`. `fiducial.lock` is a text file a person
/// can open, and the slice panics on any hash shorter than eight bytes or
/// whose eighth byte lands inside a multi-byte character — crashing `fid
/// doctor` with exit 101 and no diagnostic, in precisely the branch that
/// exists to explain what went wrong.
pub fn short_hash(h: &str) -> String {
    h.chars().take(8).collect()
}

impl Lock {
    /// Whether a capability that is not built in replaces `rel`.
    ///
    /// Its content then has no template in this binary to compare or merge
    /// against, so doctor and upgrade leave it alone.
    pub fn superseded_externally(&self, rel: &str) -> bool {
        self.capabilities
            .values()
            .any(|c| c.source != "built-in" && c.supersedes.iter().any(|p| p == rel))
    }

    /// Create a fresh, empty lock at schema version 1.
    pub fn new() -> Self {
        Self {
            version: 1,
            templates: BTreeMap::new(),
            applied_migrations: Vec::new(),
            artifacts: BTreeMap::new(),
            capabilities: BTreeMap::new(),
            inputs: BTreeMap::new(),
        }
    }

    /// Record a template file. `path` is repo-relative (forward slashes).
    /// `content` is the expanded file content (placeholders already substituted).
    pub fn record(&mut self, path: impl Into<String>, content: &[u8], source_version: &str) {
        let hash = sha256_hex(content);
        let base_content = String::from_utf8(content.to_vec()).ok();
        self.templates.insert(
            path.into(),
            TemplateRecord {
                source_version: source_version.into(),
                hash,
                base_content,
            },
        );
    }

    /// The file changed after the platform wrote it, by a step that is the
    /// product's (a seeded key, a patched block): keep the merge base as the
    /// template shipped, and record only the new hash. Recording the edited
    /// file as the base makes the template look changed upstream, and `fid
    /// doctor` tells a product a second old to run `fid upgrade`.
    pub fn rehash(&mut self, path: impl Into<String>, content: &[u8], source_version: &str) {
        let path = path.into();
        match self.templates.get_mut(&path) {
            Some(record) => record.hash = sha256_hex(content),
            None => self.record(path, content, source_version),
        }
    }

    /// Load from a path.
    pub fn load(path: &Path) -> Result<Self> {
        let raw =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        toml::from_str(&raw).with_context(|| format!("parsing {}", path.display()))
    }

    /// Write to a path.
    pub fn save(&self, path: &Path) -> Result<()> {
        let raw = toml::to_string_pretty(self).context("serialising fiducial.lock")?;
        let header = "# fiducial.lock — template version tracking.\n\
                      # Do not edit by hand. Updated by `fid upgrade`.\n\n";
        std::fs::write(path, format!("{header}{raw}"))
            .with_context(|| format!("writing {}", path.display()))
    }

    /// Record a derived artifact produced by a pipeline.
    /// `path` is repo-relative (forward slashes). `content` is the artifact bytes.
    /// Record that `pipeline` read `path` with this content.
    pub fn record_input(&mut self, path: impl Into<String>, content: &[u8], pipeline: &str) {
        let hash = sha256_hex(content);
        let rec = self
            .inputs
            .entry(path.into())
            .or_insert_with(|| InputRecord {
                hash: hash.clone(),
                pipelines: Vec::new(),
            });
        rec.hash = hash;
        if !rec.pipelines.iter().any(|p| p == pipeline) {
            rec.pipelines.push(pipeline.into());
            rec.pipelines.sort();
        }
    }

    /// Drop `pipeline` from every input record, and the records no pipeline
    /// reads any more.
    pub fn forget_inputs_of(&mut self, pipeline: &str) {
        for rec in self.inputs.values_mut() {
            rec.pipelines.retain(|p| p != pipeline);
        }
        self.inputs.retain(|_, rec| !rec.pipelines.is_empty());
    }

    pub fn record_artifact(
        &mut self,
        path: impl Into<String>,
        content: &[u8],
        pipeline: &str,
        source_version: &str,
    ) {
        let hash = sha256_hex(content);
        self.artifacts.insert(
            path.into(),
            ArtifactRecord {
                pipeline: pipeline.into(),
                source_version: source_version.into(),
                hash,
            },
        );
    }

    /// Verify all recorded artifact files against their stored hashes.
    /// Returns a list of (path, problem) for any that are stale or missing.
    #[allow(dead_code)]
    pub fn verify_artifacts(&self, root: &Path) -> Vec<(PathBuf, String)> {
        let mut issues = Vec::new();
        for (rel, record) in &self.artifacts {
            let abs = root.join(rel);
            match std::fs::read(&abs) {
                Err(e) => {
                    issues.push((abs, format!("missing: {e}")));
                }
                Ok(content) => {
                    let actual = sha256_hex(&content);
                    if actual != record.hash {
                        issues.push((
                            abs,
                            format!(
                                "stale (lock: {}, file: {}) — run `fid derive`",
                                short_hash(&record.hash),
                                short_hash(&actual),
                            ),
                        ));
                    }
                }
            }
        }
        issues
    }

    /// Verify all recorded template files against their stored hashes.
    /// Returns a list of (path, problem) for any that differ.
    pub fn verify(&self, root: &Path) -> Vec<(PathBuf, String)> {
        let mut issues = Vec::new();
        for (rel, record) in &self.templates {
            // A template the product's configuration has no use for is neither
            // required nor checked: deleting it is how a product opts out.
            if crate::config::template_unused(root, rel) {
                continue;
            }
            let abs = root.join(rel);
            match std::fs::read(&abs) {
                Err(e) => {
                    issues.push((abs, format!("missing: {e}")));
                }
                Ok(content) => {
                    let actual = sha256_hex(&content);
                    if actual != record.hash {
                        issues.push((
                            abs,
                            format!(
                                "modified since scaffold (lock: {}, file: {})",
                                short_hash(&record.hash),
                                short_hash(&actual),
                            ),
                        ));
                    }
                }
            }
        }
        issues
    }
}

pub fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    hex::encode(digest)
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_stores_base_content() {
        let mut lock = Lock::new();
        let content = b"Hello, world!\n";
        lock.record("some/file.txt", content, "0.1.0");

        let record = lock.templates.get("some/file.txt").unwrap();
        assert_eq!(record.source_version, "0.1.0");
        assert_eq!(record.hash, sha256_hex(content));
        assert_eq!(record.base_content.as_deref(), Some("Hello, world!\n"));
    }

    #[test]
    fn round_trip_serialise_with_base_content() {
        let mut lock = Lock::new();
        lock.record("AGENTS.md", b"# Product\nPlatform 0.1.0\n", "0.1.0");

        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("fiducial.lock");
        lock.save(&path).unwrap();

        let loaded = Lock::load(&path).unwrap();
        let record = loaded.templates.get("AGENTS.md").unwrap();
        assert_eq!(
            record.base_content.as_deref(),
            Some("# Product\nPlatform 0.1.0\n")
        );
    }

    #[test]
    fn applied_migrations_round_trip() {
        let mut lock = Lock::new();
        lock.applied_migrations
            .push("web-next/0.2.0/font-inter-to-geist".to_string());

        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("fiducial.lock");
        lock.save(&path).unwrap();

        let loaded = Lock::load(&path).unwrap();
        assert_eq!(loaded.applied_migrations.len(), 1);
        assert_eq!(
            loaded.applied_migrations[0],
            "web-next/0.2.0/font-inter-to-geist"
        );
    }

    /// Verify that the 3-way merge primitive (diffy) surfaces conflicts correctly.
    /// This is the core mechanism behind `fid upgrade` template merging.
    #[test]
    fn three_way_merge_conflict_is_surfaced() {
        let base = "Line A\nLine B\nLine C\n";
        let ours = "Line A\nLine B — local edit\nLine C\n"; // local changed B
        let theirs = "Line A\nLine B — upstream change\nLine C\n"; // upstream also changed B

        // Both sides changed the same line → conflict.
        let result = diffy::merge(base, ours, theirs);
        assert!(
            result.is_err(),
            "conflicting edits on the same line must produce a conflict"
        );
        let conflict_text = result.unwrap_err();
        assert!(
            conflict_text.contains("<<<<<<<"),
            "conflict markers must be present"
        );
    }

    #[test]
    fn three_way_merge_non_overlapping_changes_succeed() {
        let base = "Line A\nLine B\nLine C\n";
        let ours = "Line A — local\nLine B\nLine C\n"; // local changed A
        let theirs = "Line A\nLine B\nLine C — upstream\n"; // upstream changed C

        // Different lines changed on each side → clean merge.
        let merged = diffy::merge(base, ours, theirs).expect("non-overlapping merge must succeed");
        assert!(merged.contains("Line A — local"), "local edit preserved");
        assert!(
            merged.contains("Line C — upstream"),
            "upstream change applied"
        );
    }

    #[test]
    fn three_way_merge_local_unmodified_takes_upstream() {
        let base = "Hello {{name}}, version {{version}}\n";
        let ours = base; // user did not touch this file
        let theirs = "Hello {{name}}, platform version {{version}} (updated)\n";

        let merged =
            diffy::merge(base, ours, theirs).expect("unmodified local must auto-take upstream");
        assert_eq!(merged, theirs);
    }

    /// `fiducial.lock` is a text file a person can open, so its hashes are not
    /// guaranteed to be 64 hex characters just because we wrote them that way.
    ///
    /// The old `&record.hash[..8]` panicked with exit 101 and no diagnostic on
    /// a truncated hash — and only on the mismatch branch, which is the one
    /// that exists to say what went wrong.
    #[test]
    fn short_hash_survives_a_hand_edited_lock() {
        assert_eq!(short_hash("81b79ea8c6c795fa"), "81b79ea8");
        assert_eq!(short_hash("81b7"), "81b7");
        assert_eq!(short_hash(""), "");
        // Multi-byte: `&h[..8]` splits the fifth character and panics. Taking
        // *characters* takes eight of them, whatever they cost in bytes.
        let multibyte = short_hash("ééééééééé");
        assert_eq!(multibyte.chars().count(), 8);
    }

    #[test]
    fn verify_reports_drift_instead_of_panicking_on_a_short_hash() {
        let tmp = tempfile::TempDir::new().unwrap();
        let file = tmp.path().join("t.txt");
        std::fs::write(&file, b"real contents").unwrap();

        let mut lock = Lock::new();
        lock.templates.insert(
            "t.txt".to_string(),
            TemplateRecord {
                source_version: "0.1.0".into(),
                hash: "81b7".into(),
                base_content: None,
            },
        );

        let issues = lock.verify(tmp.path());
        assert_eq!(issues.len(), 1, "a mismatched hash must be reported");
        assert!(
            issues[0].1.contains("81b7"),
            "the truncated hash should still appear in the message: {}",
            issues[0].1
        );
    }
}
