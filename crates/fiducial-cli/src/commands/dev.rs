use anyhow::{bail, Context, Result};
use std::path::Path;
use std::process::Command;

use crate::address::Space;
use crate::config::Config;

const DIR: &str = ".wrangler/fid-dev/dispatch";

pub fn run(print: bool) -> Result<()> {
    let cwd = std::env::current_dir()?;
    let root = Config::find_root(&cwd)?;
    let config = Config::load(&root.join(crate::config::CONFIG_FILE))?;
    if !Space::is_declared(&config) {
        bail!(
            "fid dev runs several apps together, and this product declares one. Declare [hosts] and \
             [[mounts]] in fiducial.toml, or run the app's own dev server."
        );
    }
    let (space, problems) = Space::load(&root, &config);
    if !problems.is_empty() {
        bail!(
            "the address space is inconsistent:\n  {}",
            problems.join("\n  ")
        );
    }
    let local = crate::commands::derive::local_dispatch(&root, &config)?;
    for (rel, body) in [
        (format!("{DIR}/wrangler.jsonc"), &local.config),
        (format!("{DIR}/src/index.ts"), &local.source),
    ] {
        let abs = root.join(&rel);
        std::fs::create_dir_all(abs.parent().unwrap_or(Path::new(".")))?;
        std::fs::write(&abs, body).with_context(|| format!("writing {rel}"))?;
    }

    let mut args = vec![
        "dev".to_string(),
        "-c".into(),
        format!("{DIR}/wrangler.jsonc"),
    ];
    for c in &local.unit_configs {
        if !root.join(c).exists() {
            bail!("{c} does not exist. Run `fid derive` first.");
        }
        args.push("-c".into());
        args.push(c.clone());
    }

    println!(
        "✦ fid dev — {} app(s) behind one local dispatcher",
        space.units.len()
    );
    println!(
        "  Every declared host is <host>.localhost; paths and precedence are the deployed ones.\n"
    );
    for h in space.hosts.values() {
        let shown = if h.wildcard {
            format!("http://example.{}.localhost:8787/", h.base)
        } else {
            format!("http://{}.localhost:8787/", h.name)
        };
        println!("  {:<24} {shown}", h.name);
    }
    if space.provisioner().is_some() {
        println!(
            "  (any other host)         http://<domain>.localhost:8787/  → the provisioning app"
        );
    }
    println!("\n  wrangler {}", args.join(" "));
    if print {
        return Ok(());
    }
    let status = Command::new("wrangler")
        .args(&args)
        .current_dir(&root)
        .status()
        .context("running `wrangler` — install it first (it is a declared tool of the deploy capability)")?;
    if !status.success() {
        bail!("wrangler exited with {status}");
    }
    Ok(())
}
