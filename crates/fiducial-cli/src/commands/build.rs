//! `fid build` — build the firmware units a topology needs.
//!
//! Units and toolchain groups are derived (`crate::firmware`); this writes the
//! group workspaces under `firmware/.build/` and runs Cargo in each with the
//! group's toolchain. Nothing here names a chip.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

use anyhow::{bail, Context, Result};

use crate::config::Config;
use crate::firmware::{self, Group};
use crate::targets::Target;

pub struct Options<'a> {
    pub what: Option<&'a str>,
    pub list: bool,
    pub matrix: bool,
    pub check: bool,
    pub setup: bool,
    /// Cargo features of the program, forwarded by the runner.
    pub features: Vec<String>,
}

pub fn run(o: Options) -> Result<()> {
    let cwd = std::env::current_dir().context("getting current directory")?;
    let root = Config::find_root(&cwd)?;
    let (groups, targets) = firmware::plan(&root)?;

    if o.matrix {
        println!("{}", firmware::matrix(&groups));
        return Ok(());
    }
    if groups.is_empty() {
        println!("✦ fid build — no node runs a firmware program on a board; nothing to build");
        return Ok(());
    }
    if o.list {
        for g in &groups {
            println!("{} ({} {})", g.name, g.installer, g.channel);
            for u in &g.units {
                println!(
                    "  {}  [{} on {}, {}] nodes: {}",
                    u.name,
                    u.program,
                    u.board,
                    u.runtime,
                    u.nodes.join(", ")
                );
                for b in &u.buses {
                    let pins: Vec<String> = b
                        .pins
                        .iter()
                        .map(|p| format!("{} on {}", p.role, p.pin))
                        .collect();
                    println!("    bus {} ({}): {}", b.name, b.kind, pins.join(", "));
                }
            }
        }
        return Ok(());
    }

    let all: Vec<_> = groups.iter().flat_map(|g| g.units.clone()).collect();
    let chosen = firmware::select(&all, o.what)?;
    let wanted: BTreeSet<&str> = chosen.iter().map(|u| u.name.as_str()).collect();

    for u in chosen.iter().filter(|u| !u.buses.is_empty()) {
        println!(
            "  note: {} declares {} on node {}; no runtime drives serial or I²C on a chip yet, \
             so a program asking for one gets `NotDeclared` there (it works in the host sim)",
            u.name,
            u.buses
                .iter()
                .map(|b| format!("`{}`", b.name))
                .collect::<Vec<_>>()
                .join(", "),
            u.nodes.join(", ")
        );
    }
    let missing = missing_everywhere(&groups, &wanted, &targets);
    if !missing.is_empty() {
        if o.setup {
            for cmd in &missing {
                println!("  $ {cmd}");
                let mut parts = cmd.split_whitespace();
                let prog = parts.next().unwrap_or_default();
                let ok = Command::new(prog).args(parts).status()?.success();
                if !ok {
                    bail!("`{cmd}` failed");
                }
            }
        } else {
            bail!(
                "toolchain missing — `fid build --setup` runs:\n  {}",
                missing.join("\n  ")
            );
        }
    }

    firmware::write(&root, &groups, &targets)?;
    println!("✦ fid build — {}", root.join(firmware::BUILD_DIR).display());
    let mut failed = Vec::new();
    for g in &groups {
        for u in g.units.iter().filter(|u| wanted.contains(u.name.as_str())) {
            let t = &targets[&u.target];
            let tc = t.toolchain_for(&u.runtime);
            let mut cmd = Command::new("cargo");
            cmd.current_dir(root.join(firmware::BUILD_DIR).join(&g.name));
            cmd.arg(format!("+{}", g.channel));
            cmd.arg(if o.check { "check" } else { "build" });
            cmd.args(["--release", "--quiet", "-p", &u.name, "--target"]);
            cmd.arg(&tc.triple);
            if let Some(h) = t.hal.get(&u.runtime) {
                cmd.envs(&h.env);
            }
            if !o.features.is_empty() {
                cmd.arg("--features").arg(o.features.join(","));
            }
            if !g.build_std.is_empty() {
                cmd.arg(format!("-Zbuild-std={}", g.build_std.join(",")));
            }
            let ok = cmd
                .status()
                .with_context(|| format!("running cargo for {}", u.name))?;
            println!(
                "  {} {} ({})",
                if ok.success() { "✓" } else { "✗" },
                u.name,
                tc.triple
            );
            if !ok.success() {
                failed.push(u.name.clone());
            } else if !o.check {
                let elf = root
                    .join(firmware::BUILD_DIR)
                    .join(&g.name)
                    .join("target")
                    .join(&tc.triple)
                    .join("release")
                    .join(&u.name);
                if let Some(problem) = size_problem(u, t, &elf) {
                    println!("    ✗ {problem}");
                    failed.push(u.name.clone());
                }
            }
        }
    }
    if !failed.is_empty() {
        bail!("build failed: {}", failed.join(", "));
    }
    println!(
        "✦ {} unit(s) {}",
        wanted.len(),
        if o.check { "check" } else { "build" }
    );
    Ok(())
}

/// A linked image that does not fit its target, said in words. `None` when it
/// fits, when there is no image (a library unit) or when the target states no limit.
fn size_problem(u: &firmware::Unit, t: &Target, elf: &Path) -> Option<String> {
    let bytes = std::fs::read(elf).ok()?;
    let size = firmware::image_bytes(&bytes)?;
    let limit = t.image_limit()?;
    (size > limit).then(|| {
        format!(
            "{} is {size} bytes in the image; {} allows {limit}. Shrink the program, or choose a part with more flash",
            u.name, t.id
        )
    })
}

/// The commands that would install what the chosen units' groups lack.
fn missing_everywhere(
    groups: &[Group],
    wanted: &BTreeSet<&str>,
    all_targets: &BTreeMap<String, Target>,
) -> Vec<String> {
    let mut out = Vec::new();
    for g in groups
        .iter()
        .filter(|g| g.units.iter().any(|u| wanted.contains(u.name.as_str())))
    {
        let (toolchains, targets) = installed(g);
        let triples = triples_of(g, wanted, all_targets);
        for c in firmware::missing_toolchain(g, &triples, &toolchains, &targets) {
            if !out.contains(&c) {
                out.push(c);
            }
        }
    }
    out
}

/// The compiler triples of a group's units that are wanted.
fn triples_of(g: &Group, wanted: &BTreeSet<&str>, ts: &BTreeMap<String, Target>) -> Vec<String> {
    let mut v: Vec<String> = g
        .units
        .iter()
        .filter(|u| wanted.contains(u.name.as_str()))
        .map(|u| ts[&u.target].toolchain_for(&u.runtime).triple.clone())
        .collect();
    v.sort();
    v.dedup();
    v
}

/// `rustup toolchain list` and the installed targets of the group's channel.
pub fn installed(g: &Group) -> (String, BTreeSet<String>) {
    let list = |args: &[&str]| {
        Command::new("rustup")
            .args(args)
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default()
    };
    let toolchains = list(&["toolchain", "list"]);
    let chan = format!("+{}", g.channel);
    let targets = list(&[&chan, "target", "list", "--installed"])
        .lines()
        .map(|l| l.trim().to_string())
        .collect();
    (toolchains, targets)
}

/// What `fid doctor` says about toolchains: one line per group that lacks any.
pub fn doctor(root: &Path) -> Option<(Vec<String>, Vec<String>)> {
    let (groups, _) = firmware::plan(root).ok()?;
    if groups.is_empty() {
        return None;
    }
    let mut ok = Vec::new();
    let mut warn = Vec::new();
    for g in &groups {
        let (tc, tg) = installed(g);
        let m = firmware::missing_toolchain(g, &g.triples, &tc, &tg);
        if m.is_empty() {
            ok.push(format!(
                "firmware toolchain `{}` ready ({} unit(s))",
                g.name,
                g.units.len()
            ));
        } else {
            warn.push(format!(
                "firmware toolchain `{}` incomplete — run: {}",
                g.name,
                m.join(" && ")
            ));
        }
    }
    Some((ok, warn))
}
