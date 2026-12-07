//! `fid test firmware` — run every firmware program on the host.
//!
//! First the `no-chip-in-program` scan over `firmware/programs/`, then each
//! program's own tests with `cargo test` on the host, against `fiducial-sim`.

use std::path::Path;
use std::process::Command;

use anyhow::{bail, Context, Result};

use crate::config::Config;
use crate::programs;

pub fn firmware(program: Option<&str>) -> Result<()> {
    let cwd = std::env::current_dir().context("getting current directory")?;
    let root = Config::find_root(&cwd)?;
    println!("✦ fid test firmware — {}", root.display());

    let found = programs::scan(&root)?;
    if !found.is_empty() {
        for v in &found {
            println!("  ✗ {v}");
        }
        bail!(
            "no-chip-in-program: {} refusal(s) under {}",
            found.len(),
            programs::PROGRAMS_DIR
        );
    }

    let roles = roles(&root)?;
    let chosen: Vec<&String> = match program {
        Some(p) => {
            if !roles.contains(&p.to_string()) {
                bail!(
                    "no program `{p}` under {} (there is: {})",
                    programs::PROGRAMS_DIR,
                    if roles.is_empty() {
                        "none".into()
                    } else {
                        roles.join(", ")
                    }
                );
            }
            roles.iter().filter(|r| *r == p).collect()
        }
        None => roles.iter().collect(),
    };
    if chosen.is_empty() {
        println!("  no firmware programs — `fid add capability firmware-programs` adds one");
        return Ok(());
    }

    let mut failed = Vec::new();
    for role in chosen {
        println!("── program {role} ──");
        let manifest = root
            .join(programs::PROGRAMS_DIR)
            .join(role)
            .join("Cargo.toml");
        let ok = Command::new("cargo")
            .args(["test", "--quiet", "--manifest-path"])
            .arg(&manifest)
            .status()
            .with_context(|| format!("running cargo test for `{role}`"))?
            .success();
        println!("  {} {role}", if ok { "✓" } else { "✗" });
        if !ok {
            failed.push(role.clone());
        }
    }
    if !failed.is_empty() {
        bail!("firmware program tests failed: {}", failed.join(", "));
    }
    println!("✦ every program passes on the host");
    Ok(())
}

/// The roles with a program: each `firmware/programs/<role>/Cargo.toml`.
fn roles(root: &Path) -> Result<Vec<String>> {
    let dir = root.join(programs::PROGRAMS_DIR);
    let mut out: Vec<String> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().join("Cargo.toml").is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    out.sort();
    Ok(out)
}
