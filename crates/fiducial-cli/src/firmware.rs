//! Build units: what a topology needs built, derived, never declared.
//!
//! Every node with a `firmware` role and `hardware` runs a program on a board;
//! the board names a target and the target names a toolchain. A distinct
//! (program, runtime, target, board) is one **build unit**; nodes are
//! instances of a unit, so two classrooms on the same board share one build.
//!
//! Cargo cannot mix toolchains in one workspace, so units are grouped by
//! toolchain — exactly (installer, channel, build_std). Each group becomes a
//! workspace under `firmware/.build/<group>/` with a derived
//! `rust-toolchain.toml` and one derived runner crate per unit.
//!
//! `firmware/.build/` is a build cache, like `target/`: it is regenerated from
//! the declarations on every `fid build` and holds its own `.gitignore`. It is
//! not recorded in `fiducial.lock`.
//!
//! See `docs/specs/2026-12-07-one-program-many-targets.md`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{bail, Context, Result};
use serde::Serialize;

use crate::modules::{self, ModuleDef};
use crate::targets::{self, Target};
use crate::topology::{self, Topology};

/// Where derived build workspaces go.
pub const BUILD_DIR: &str = "firmware/.build";

/// The runtime a node runs when it names none.
pub const DEFAULT_RUNTIME: &str = "embassy";

/// One thing to build.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Unit {
    /// `<program>-<target>-<board>`: the runner crate and its directory.
    pub name: String,
    /// The firmware role, which is the directory under `firmware/programs/`.
    pub program: String,
    pub runtime: String,
    pub target: String,
    pub board: String,
    /// The nodes that are instances of this unit.
    pub nodes: Vec<String>,
}

/// Units sharing one toolchain, so one Cargo workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Group {
    /// Directory name under [`BUILD_DIR`].
    pub name: String,
    pub installer: String,
    pub channel: String,
    pub build_std: Vec<String>,
    pub components: Vec<String>,
    /// Compiler triples of the units' targets.
    pub triples: Vec<String>,
    pub units: Vec<Unit>,
}

/// Every unit the topology needs, sorted by name.
pub fn units(
    t: &Topology,
    root: &Path,
    mods: &BTreeMap<String, ModuleDef>,
    targets: &BTreeMap<String, Target>,
) -> Result<Vec<Unit>> {
    let mut by_key: BTreeMap<(String, String, String, String), Unit> = BTreeMap::new();
    for n in &t.node {
        let (Some(program), Some(hw)) = (&n.firmware, &n.hardware) else {
            continue;
        };
        let h = modules::load(root, hw)?;
        // `[board] mcu` names a module instance; the unit is of its part.
        let board = &h
            .module
            .iter()
            .find(|m| m.id == h.board.mcu)
            .with_context(|| {
                format!(
                    "node `{}`: `{hw}` declares no module `{}`",
                    n.id, h.board.mcu
                )
            })?
            .part;
        let def = mods
            .get(board)
            .with_context(|| format!("node `{}`: board `{board}` is not a module", n.id))?;
        let Some(tgt) = targets::of_board(def, targets) else {
            bail!("node `{}`: board `{board}` names no target row", n.id);
        };
        let runtime = n
            .runtime
            .clone()
            .unwrap_or_else(|| DEFAULT_RUNTIME.to_string());
        let key = (
            program.clone(),
            runtime.clone(),
            tgt.id.clone(),
            board.clone(),
        );
        by_key
            .entry(key)
            .or_insert_with(|| Unit {
                name: format!("{program}-{}-{board}", tgt.id).replace('_', "-"),
                program: program.clone(),
                runtime,
                target: tgt.id.clone(),
                board: board.clone(),
                nodes: Vec::new(),
            })
            .nodes
            .push(n.id.clone());
    }
    Ok(by_key.into_values().collect())
}

/// The units grouped by toolchain.
pub fn groups(units: Vec<Unit>, targets: &BTreeMap<String, Target>) -> Vec<Group> {
    let mut out: BTreeMap<String, Group> = BTreeMap::new();
    for u in units {
        let tc = &targets[&u.target].toolchain;
        let mut std = tc.build_std.clone();
        std.sort();
        let mut name = format!("{}-{}", tc.installer, tc.channel);
        if !std.is_empty() {
            name.push_str(&format!("-std-{}", std.join("-")));
        }
        let g = out.entry(name.clone()).or_insert_with(|| Group {
            name,
            installer: tc.installer.clone(),
            channel: tc.channel.clone(),
            build_std: std,
            components: Vec::new(),
            triples: Vec::new(),
            units: Vec::new(),
        });
        for c in &tc.components {
            if !g.components.contains(c) {
                g.components.push(c.clone());
            }
        }
        if !g.triples.contains(&tc.triple) {
            g.triples.push(tc.triple.clone());
        }
        g.units.push(u);
    }
    let mut v: Vec<Group> = out.into_values().collect();
    for g in &mut v {
        g.components.sort();
        g.triples.sort();
    }
    v
}

/// `rust-toolchain.toml` for a group.
pub fn render_toolchain(g: &Group) -> String {
    let list = |v: &[String]| {
        v.iter()
            .map(|s| format!("\"{s}\""))
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!(
        "# Derived by fid build — do not edit.\n[toolchain]\nchannel = \"{}\"\ncomponents = [{}]\ntargets = [{}]\n",
        g.channel,
        list(&g.components),
        list(&g.triples)
    )
}

/// The group's workspace `Cargo.toml`.
pub fn render_workspace(g: &Group) -> String {
    let members: Vec<String> = g
        .units
        .iter()
        .map(|u| format!("  \"{}\",", u.name))
        .collect();
    format!(
        "# Derived by fid build — do not edit.\n[workspace]\nresolver = \"2\"\nmembers = [\n{}\n]\n",
        members.join("\n")
    )
}

/// A runner's `Cargo.toml`. `program_package` is the program's own package name.
pub fn render_runner_manifest(u: &Unit, program_package: &str) -> String {
    format!(
        "# Derived by fid build — do not edit.\n[package]\nname = \"{}\"\nversion = \"0.0.0\"\nedition = \"2021\"\npublish = false\n\n\
         [dependencies]\n{} = {{ path = \"../../../programs/{}\" }}\n",
        u.name, program_package, u.program
    )
}

/// A runner's `src/lib.rs`: the program, compiled for this unit's target.
///
/// Bring-up (clocks, executor, the `Board` built from the board table) is the
/// runtime capability's; until one supplies it the runner proves the program
/// compiles for the target.
pub fn render_runner_source(u: &Unit, program_package: &str) -> String {
    format!(
        "//! Derived by fid build — do not edit.\n//! Unit `{}`: program `{}` on `{}` ({}), runtime `{}`.\n#![no_std]\n\npub use {}::run;\n",
        u.name,
        u.program,
        u.board,
        u.target,
        u.runtime,
        program_package.replace('-', "_")
    )
}

/// The package name a program declares.
pub fn program_package(root: &Path, program: &str) -> Result<String> {
    let path = root
        .join(crate::programs::PROGRAMS_DIR)
        .join(program)
        .join("Cargo.toml");
    let raw = std::fs::read_to_string(&path).with_context(|| {
        format!(
            "program `{program}` has no {} (`fid add capability firmware-programs`)",
            path.display()
        )
    })?;
    let v: toml::Value = toml::from_str(&raw)?;
    v.get("package")
        .and_then(|p| p.get("name"))
        .and_then(|n| n.as_str())
        .map(str::to_string)
        .with_context(|| format!("{} has no [package] name", path.display()))
}

/// Write every group's workspace.
pub fn write(root: &Path, groups: &[Group]) -> Result<()> {
    let base = root.join(BUILD_DIR);
    std::fs::create_dir_all(&base)?;
    // Sources are rewritten, but a group's `target/` and `Cargo.lock` stay, so a
    // second build does not compile everything again. Only what the topology no
    // longer asks for is removed.
    let groups_now: BTreeSet<&str> = groups.iter().map(|g| g.name.as_str()).collect();
    for e in std::fs::read_dir(&base)?.flatten() {
        let keep = e.file_name().to_string_lossy().starts_with('.')
            || groups_now.contains(e.file_name().to_string_lossy().as_ref());
        if !keep && e.path().is_dir() {
            std::fs::remove_dir_all(e.path())?;
        }
    }
    std::fs::write(base.join(".gitignore"), "*\n")?;
    for g in groups {
        let dir = base.join(&g.name);
        std::fs::create_dir_all(&dir)?;
        let units_now: BTreeSet<&str> = g.units.iter().map(|u| u.name.as_str()).collect();
        for e in std::fs::read_dir(&dir)?.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if e.path().is_dir() && name != "target" && !units_now.contains(name.as_str()) {
                std::fs::remove_dir_all(e.path())?;
            }
        }
        std::fs::write(dir.join("rust-toolchain.toml"), render_toolchain(g))?;
        std::fs::write(dir.join("Cargo.toml"), render_workspace(g))?;
        for u in &g.units {
            let pkg = program_package(root, &u.program)?;
            let ud = dir.join(&u.name);
            std::fs::create_dir_all(ud.join("src"))?;
            std::fs::write(ud.join("Cargo.toml"), render_runner_manifest(u, &pkg))?;
            std::fs::write(ud.join("src/lib.rs"), render_runner_source(u, &pkg))?;
        }
    }
    Ok(())
}

/// What a node must have for a unit: the HAL crates the runtime needs exist.
pub fn missing_hal(u: &Unit, targets: &BTreeMap<String, Target>) -> Option<String> {
    let t = &targets[&u.target];
    if t.hal.contains_key(&u.runtime) {
        None
    } else {
        Some(format!(
            "unit `{}`: target `{}` lists no `[hal.{}]` crates, so runtime `{}` cannot run on it",
            u.name, t.id, u.runtime, u.runtime
        ))
    }
}

/// The CI matrix: one entry per toolchain group.
pub fn matrix(groups: &[Group]) -> String {
    serde_json::to_string(groups).expect("groups serialize")
}

/// Everything installed that a group needs, as the commands that would install
/// what is missing for `triples` (the targets about to be built).
/// `installed_toolchains` is `rustup toolchain list`;
/// `installed_targets` is `rustup +<channel> target list --installed`.
pub fn missing_toolchain(
    g: &Group,
    triples: &[String],
    installed_toolchains: &str,
    installed_targets: &BTreeSet<String>,
) -> Vec<String> {
    let have = installed_toolchains
        .lines()
        .any(|l| l.split(['-', ' ']).next() == Some(g.channel.as_str()));
    if !have {
        return vec![match g.installer.as_str() {
            "espup" => "espup install".to_string(),
            _ => format!("rustup toolchain install {}", g.channel),
        }];
    }
    if g.installer == "espup" {
        return Vec::new();
    }
    triples
        .iter()
        .filter(|t| !installed_targets.contains(*t))
        .map(|t| format!("rustup +{} target add {t}", g.channel))
        .collect()
}

/// Which units a selector means: a node id, a program name, or all.
pub fn select<'a>(units: &'a [Unit], what: Option<&str>) -> Result<Vec<&'a Unit>> {
    let Some(w) = what else {
        return Ok(units.iter().collect());
    };
    let v: Vec<&Unit> = units
        .iter()
        .filter(|u| u.program == w || u.nodes.iter().any(|n| n == w))
        .collect();
    if v.is_empty() {
        bail!(
            "`{w}` is neither a node nor a program with a build unit (units: {})",
            units
                .iter()
                .map(|u| u.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    Ok(v)
}

/// Load everything and derive the groups for a project.
pub fn plan(root: &Path) -> Result<(Vec<Group>, BTreeMap<String, Target>)> {
    let t = topology::load(root, topology::DECLARATION)?;
    let mods = modules::library(root)?;
    let tg = targets::library(root)?;
    let us = units(&t, root, &mods, &tg)?;
    for u in &us {
        if let Some(p) = missing_hal(u, &tg) {
            bail!("{p}");
        }
    }
    Ok((groups(us, &tg), tg))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(program: &str, target: &str, board: &str, nodes: &[&str]) -> Unit {
        Unit {
            name: format!("{program}-{target}-{board}"),
            program: program.into(),
            runtime: "embassy".into(),
            target: target.into(),
            board: board.into(),
            nodes: nodes.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn lib() -> BTreeMap<String, Target> {
        targets::library(Path::new("/nonexistent")).unwrap()
    }

    #[test]
    fn xtensa_is_its_own_group_and_riscv_and_arm_share_stable() {
        let g = groups(
            vec![
                unit("room", "esp32s3", "s3", &["a"]),
                unit("room", "esp32c6", "c6", &["b"]),
                unit("room", "rp2040", "pico", &["c"]),
            ],
            &lib(),
        );
        let names: Vec<_> = g.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["espup-esp-std-alloc-core", "rustup-stable"]);
        assert_eq!(g[1].units.len(), 2);
        assert_eq!(
            g[1].triples,
            ["riscv32imac-unknown-none-elf", "thumbv6m-none-eabi"]
        );
    }

    #[test]
    fn the_toolchain_file_pins_the_channel_and_every_triple() {
        let g = &groups(vec![unit("room", "rp2040", "pico", &["a"])], &lib())[0];
        let t = render_toolchain(g);
        assert!(t.contains("channel = \"stable\""), "{t}");
        assert!(t.contains("targets = [\"thumbv6m-none-eabi\"]"), "{t}");
        assert!(t.contains("\"clippy\""), "{t}");
    }

    #[test]
    fn a_runner_depends_on_its_program_and_re_exports_run() {
        let u = unit("room", "rp2040", "pico", &["a"]);
        assert!(render_runner_manifest(&u, "program-room")
            .contains("program-room = { path = \"../../../programs/room\" }"));
        assert!(render_runner_source(&u, "program-room").contains("pub use program_room::run;"));
    }

    #[test]
    fn missing_pieces_come_back_as_the_commands_that_install_them() {
        let g = &groups(vec![unit("room", "rp2040", "pico", &["a"])], &lib())[0];
        let none = BTreeSet::new();
        let have = "stable-x86_64-unknown-linux-gnu (active, default)\n";
        assert_eq!(
            missing_toolchain(g, &g.triples, have, &none),
            ["rustup +stable target add thumbv6m-none-eabi"]
        );
        assert_eq!(
            missing_toolchain(g, &g.triples, "", &none),
            ["rustup toolchain install stable"]
        );
        let done: BTreeSet<String> = ["thumbv6m-none-eabi".to_string()].into();
        assert!(missing_toolchain(g, &g.triples, have, &done).is_empty());
    }

    #[test]
    fn a_runtime_a_target_has_no_crates_for_is_refused() {
        let mut u = unit("room", "rp2040", "pico", &["a"]);
        assert!(missing_hal(&u, &lib()).is_none());
        u.runtime = "esp-idf".into();
        assert!(missing_hal(&u, &lib()).unwrap().contains("[hal.esp-idf]"));
    }

    #[test]
    fn a_selector_is_a_node_or_a_program() {
        let us = vec![unit("room", "rp2040", "pico", &["a", "b"])];
        assert_eq!(select(&us, Some("b")).unwrap().len(), 1);
        assert_eq!(select(&us, Some("room")).unwrap().len(), 1);
        assert_eq!(select(&us, None).unwrap().len(), 1);
        assert!(select(&us, Some("x")).is_err());
    }
}
