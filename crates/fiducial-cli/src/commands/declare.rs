use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use clap::{Subcommand, ValueEnum};
use fiducial_declare::gate::{declare, Artifact, Candidate, Confirmation};
use fiducial_declare::keys::{account_for, generate, KeyStore, KeychainKeyStore};
use fiducial_declare::manifest::{
    public_key_file, read_public_key, verify_dir, Disposition, PublicKeyFile,
};
use fiducial_declare::repo::{check, check_paths, RepoCheck};
use fiducial_declare::{DECLARED_DIR, PUBLIC_KEY_PATH, TOOL_VERSION};

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum DispositionArg {
    Public,
    Preview,
}

#[derive(Subcommand, Debug)]
pub enum DeclareCmd {
    /// Create the signing key in the OS keychain and write the public key
    Keygen {
        /// Replace an existing key (every earlier declaration stops verifying)
        #[arg(long)]
        rotate: bool,
    },
    /// Declare public files: check, scan, confirm, sign
    Add {
        #[arg(long)]
        id: String,
        #[arg(long)]
        title: String,
        /// The asset descriptor (asset.json), signed along with the files
        #[arg(long)]
        descriptor: PathBuf,
        /// A file to declare; repeat for each variant
        #[arg(long = "file", required = true)]
        files: Vec<PathBuf>,
        /// Type the title again to confirm
        #[arg(long)]
        confirm: String,
        /// The second confirmation the public disposition needs
        #[arg(long)]
        confirm_public: bool,
        #[arg(long, value_enum, default_value = "public")]
        disposition: DispositionArg,
    },
    /// Verify every declared asset against the committed public key
    Verify {
        #[arg(long, default_value = DECLARED_DIR)]
        dir: PathBuf,
        #[arg(long, default_value = PUBLIC_KEY_PATH)]
        key: PathBuf,
    },
    /// The CI and pre-commit guard: session paths, unsigned or tampered assets
    Check {
        /// Check only the staged paths, plus every declared asset
        #[arg(long)]
        staged: bool,
    },
}

pub fn run(cmd: DeclareCmd) -> Result<()> {
    let repo = std::env::current_dir().context("reading the working directory")?;
    match cmd {
        DeclareCmd::Keygen { rotate } => keygen(&repo, rotate),
        DeclareCmd::Add {
            id,
            title,
            descriptor,
            files,
            confirm,
            confirm_public,
            disposition,
        } => add(
            &repo,
            id,
            title,
            &descriptor,
            &files,
            confirm,
            confirm_public,
            disposition,
        ),
        DeclareCmd::Verify { dir, key } => verify(&repo.join(dir), &repo.join(key)),
        DeclareCmd::Check { staged } => guard(&repo, staged),
    }
}

fn store(repo: &Path) -> KeychainKeyStore<fiducial_declare::keys::SystemRunner> {
    KeychainKeyStore::system(&account_for(repo))
}

fn keygen(repo: &Path, rotate: bool) -> Result<()> {
    let store = store(repo);
    let existing = store.load().context("reading the key store")?;
    if existing.is_some() && !rotate {
        bail!("a signing key already exists for this repository; pass --rotate to replace it");
    }
    let key = generate();
    store
        .store(&key)
        .context("saving the key to the keychain")?;
    let public = public_key_file(&key);
    let path = repo.join(PUBLIC_KEY_PATH);
    std::fs::create_dir_all(path.parent().context("key path has no parent")?)?;
    let mut text = serde_json::to_string_pretty(&public)?;
    text.push('\n');
    std::fs::write(&path, text)?;
    println!("key: {}", public.key_id);
    println!("public key written to {PUBLIC_KEY_PATH}; commit it");
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn add(
    repo: &Path,
    id: String,
    title: String,
    descriptor: &Path,
    files: &[PathBuf],
    confirm: String,
    confirm_public: bool,
    disposition: DispositionArg,
) -> Result<()> {
    let key = store(repo)
        .load()
        .context("reading the key store")?
        .context("no signing key: run `fid declare keygen`")?;
    let public = read_public_key(&repo.join(PUBLIC_KEY_PATH))
        .map_err(|e| anyhow::anyhow!("public key file: {e}"))?;
    if public.public_key != public_key_file(&key).public_key {
        bail!("the keychain key does not match the committed public key");
    }

    let descriptor_bytes = std::fs::read(descriptor).context("reading the descriptor")?;
    let described: serde_json::Value =
        serde_json::from_slice(&descriptor_bytes).context("the descriptor is not JSON")?;
    if described.get("id").and_then(|v| v.as_str()) != Some(id.as_str()) {
        bail!("the descriptor's id does not match --id");
    }

    let mut artifacts = vec![artifact("asset.json", descriptor_bytes)];
    for path in files {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .context("a file has no usable name")?
            .to_string();
        let bytes = std::fs::read(path).with_context(|| format!("reading `{name}`"))?;
        artifacts.push(artifact(&name, bytes));
    }

    let names: Vec<&str> = artifacts.iter().map(|a| a.name.as_str()).collect();
    for referenced in referenced_files(&described) {
        if !names.contains(&referenced.as_str()) {
            bail!("the descriptor references `{referenced}`, which is not among the files");
        }
    }

    let candidate = Candidate {
        id: id.clone(),
        title,
        disposition: match disposition {
            DispositionArg::Public => Disposition::Public,
            DispositionArg::Preview => Disposition::Preview,
        },
        blocks: Vec::new(),
        artifacts,
    };
    let confirmation = Confirmation {
        typed_title: confirm,
        public_confirmed: confirm_public,
    };
    let manifest = declare(
        &candidate,
        &confirmation,
        &repo.join(DECLARED_DIR),
        &key,
        TOOL_VERSION,
    )
    .map_err(|e| anyhow::anyhow!("declaration refused: {e}"))?;
    println!("declared: {} ({} files)", manifest.id, manifest.files.len());
    Ok(())
}

fn artifact(name: &str, bytes: Vec<u8>) -> Artifact {
    let textual = matches!(
        Path::new(name).extension().and_then(|e| e.to_str()),
        Some(
            "json"
                | "vtt"
                | "txt"
                | "svg"
                | "md"
                | "html"
                | "csv"
                | "xml"
                | "toml"
                | "yaml"
                | "yml"
        )
    );
    let text_layers = if textual || std::str::from_utf8(&bytes).is_ok() {
        vec![String::from_utf8_lossy(&bytes).into_owned()]
    } else {
        Vec::new()
    };
    Artifact {
        name: name.to_string(),
        bytes,
        text_layers,
        metadata: BTreeMap::new(),
    }
}

fn referenced_files(value: &serde_json::Value) -> Vec<String> {
    let mut out = Vec::new();
    fn walk(value: &serde_json::Value, out: &mut Vec<String>) {
        match value {
            serde_json::Value::Object(map) => {
                for (k, v) in map {
                    if k == "file" {
                        if let Some(s) = v.as_str() {
                            out.push(s.to_string());
                        }
                    }
                    walk(v, out);
                }
            }
            serde_json::Value::Array(items) => items.iter().for_each(|v| walk(v, out)),
            _ => {}
        }
    }
    walk(value, &mut out);
    out
}

fn verify(dir: &Path, key_path: &Path) -> Result<()> {
    let key: PublicKeyFile =
        read_public_key(key_path).map_err(|e| anyhow::anyhow!("public key file: {e}"))?;
    let mut ok = 0;
    let mut failed = 0;
    let Ok(entries) = std::fs::read_dir(dir) else {
        println!("verified: 0, failed: 0");
        return Ok(());
    };
    let mut items: Vec<_> = entries.flatten().filter(|e| e.path().is_dir()).collect();
    items.sort_by_key(|e| e.file_name());
    for item in items {
        let name = item.file_name().to_string_lossy().to_string();
        match verify_dir(&item.path(), &key) {
            Ok(_) => ok += 1,
            Err(err) => {
                failed += 1;
                println!("failed: {name}: {err}");
            }
        }
    }
    println!("verified: {ok}, failed: {failed}");
    if failed > 0 {
        bail!("{failed} declared asset(s) do not verify");
    }
    Ok(())
}

fn guard(repo: &Path, staged: bool) -> Result<()> {
    let opts = RepoCheck::standard(repo);
    let violations = if staged {
        let out = std::process::Command::new("git")
            .args(["diff", "--cached", "--name-only", "--diff-filter=ACMR"])
            .current_dir(repo)
            .output()
            .context("running git")?;
        let names: Vec<String> = String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(str::to_string)
            .collect();
        check_paths(&opts, &names)
    } else {
        check(&opts)
    };
    for v in &violations {
        println!("{}: {}", v.code, v.path);
    }
    if violations.is_empty() {
        println!("declare check: clean");
        Ok(())
    } else {
        bail!("{} violation(s)", violations.len())
    }
}
