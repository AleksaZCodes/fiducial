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
use crate::runtimes;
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
    /// The nets the program may ask for by name, each on the board's pin.
    pub nets: Vec<Net>,
    /// The ways its nodes find a broker, from the buses they connect to (the union
    /// over the unit's nodes). A way can need something built in: `mdns` needs the
    /// ESP-IDF mDNS component, which a node that never uses it does not carry.
    pub ways: Vec<String>,
    /// The serial and I²C buses its nodes declare, which the program asks for by
    /// the topology bus's id (`board.i2c("light")`), each on the controller's pins.
    pub buses: Vec<BusUse>,
}

/// A serial or I²C bus of the topology, as it reaches one node's controller.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BusUse {
    /// The topology bus's id: the name a program asks for.
    pub name: String,
    /// `i2c` or `serial` (`rs485`, `rs232` and `uart` buses are all serial).
    pub kind: String,
    /// The controller pin wired to each signal, named by the role the module's
    /// pin has (`i2c-sda`, `i2c-scl`, `uart-tx`, `uart-rx`: the module's own
    /// view, so a serial line is crossed between the two).
    pub pins: Vec<BusPin>,
    /// The line rate of a serial bus, when the topology gives one.
    pub baud: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BusPin {
    pub role: String,
    /// The board's label for the pin.
    pub pin: String,
    pub gpio: Option<u8>,
}

/// The buses a node's hardware carries to its controller: for each `i2c`,
/// `rs485`, `rs232` or `uart` bus of the topology the node joins, the controller
/// pin on the wire to the module that speaks its protocol, per signal. A bus whose wires
/// are not all drawn is left out here; `fid validate` reports it.
pub fn buses(
    t: &Topology,
    node: &topology::Node,
    h: &modules::Hardware,
    lib: &BTreeMap<String, ModuleDef>,
) -> Vec<BusUse> {
    let Some(mcu) = h
        .module
        .iter()
        .find(|m| m.id == h.board.mcu)
        .and_then(|m| lib.get(&m.part))
    else {
        return Vec::new();
    };
    let mut out: Vec<BusUse> = Vec::new();
    for b in modules::wired_buses(t, node) {
        let (kind, roles): (&str, [&str; 2]) = match b.kind.as_str() {
            "i2c" => ("i2c", ["i2c-sda", "i2c-scl"]),
            "rs485" | "rs232" | "uart" => ("serial", ["uart-tx", "uart-rx"]),
            _ => continue,
        };
        let mut pins = Vec::new();
        for role in roles {
            let found = h.wire.iter().find_map(|w| {
                let on_module = w.ends.iter().any(|e| {
                    e.split_once('.').is_some_and(|(mid, pin)| {
                        mid != h.board.mcu
                            && h.module
                                .iter()
                                .find(|m| m.id == mid)
                                .and_then(|m| lib.get(&m.part))
                                .filter(|d| d.protocol.as_deref() == Some(b.kind.as_str()))
                                .and_then(|d| d.pins.get(pin))
                                .is_some_and(|p| p.roles.iter().any(|r| r == role))
                    })
                });
                on_module
                    .then(|| {
                        w.ends
                            .iter()
                            .find_map(|e| e.strip_prefix(&format!("{}.", h.board.mcu)))
                    })
                    .flatten()
            });
            if let Some(pin) = found {
                pins.push(BusPin {
                    role: role.to_string(),
                    pin: pin.to_string(),
                    gpio: mcu.pins.get(pin).and_then(|p| p.gpio),
                });
            }
        }
        if pins.len() == roles.len() && !out.iter().any(|u| u.name == b.id) {
            out.push(BusUse {
                name: b.id.clone(),
                kind: kind.to_string(),
                pins,
                baud: b.baud,
            });
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// The ways the buses a node connects to give it for finding a broker.
fn ways_of(t: &Topology, node: &topology::Node) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for b in &t.bus {
        let joins = b.connect.iter().any(|e| {
            e.split_once('.')
                .is_some_and(|(n, i)| n == node.id && node.interfaces.iter().any(|x| x == i))
        });
        if joins {
            for d in &b.discovery {
                if !v.contains(d) {
                    v.push(d.clone());
                }
            }
        }
    }
    v
}

/// A net the controller drives or reads: its name, what it is for and the pin
/// of the board's controller it is wired to. The pin is the module library's
/// own name for it; the runtime's bring-up knows how that names a peripheral.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Net {
    pub name: String,
    /// `analog-in`, `output`, `contact`, `switched-supply` or `single-wire`.
    pub usage: String,
    /// The board's label for the pin.
    pub pin: String,
    /// The controller's own number for it, when the part gives one.
    pub gpio: Option<u8>,
}

/// The nets of a node's hardware that reach its controller and say what they are
/// for. A wire with no `use` is drawn and listed only, so it is not a net here.
pub fn nets(h: &modules::Hardware, mcu: &ModuleDef) -> Vec<Net> {
    let mut v: Vec<Net> = Vec::new();
    for w in &h.wire {
        let Some(usage) = w.usage.as_deref() else {
            continue;
        };
        let pin = w.ends.iter().find_map(|e| {
            let (m, p) = e.split_once('.')?;
            (m == h.board.mcu).then(|| p.to_string())
        });
        if let Some(pin) = pin {
            if !v.iter().any(|n| n.name == w.net) {
                v.push(Net {
                    name: w.net.clone(),
                    usage: usage.to_string(),
                    gpio: mcu.pins.get(&pin).and_then(|p| p.gpio),
                    pin,
                });
            }
        }
    }
    v.sort_by(|a, b| a.name.cmp(&b.name));
    v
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
        let known = runtimes::library();
        let Some(rt) = known.get(&runtime) else {
            bail!(
                "node `{}`: runtime `{runtime}` is not one of: {}",
                n.id,
                known
                    .values()
                    .map(|r| format!("{} ({})", r.id, r.description))
                    .collect::<Vec<_>>()
                    .join("; ")
            );
        };
        if !rt.families.iter().any(|f| f == &tgt.family) {
            bail!(
                "node `{}`: board `{board}` is on target `{}` (family `{}`), which runtime \
                 `{runtime}` does not support. It runs on: {}.",
                n.id,
                tgt.id,
                tgt.family,
                rt.families.join(", ")
            );
        }
        let key = (
            program.clone(),
            runtime.clone(),
            tgt.id.clone(),
            board.clone(),
        );
        let node_nets = nets(&h, def);
        let node_buses = buses(t, n, &h, mods);
        if let Some(u) = by_key.get(&key) {
            if u.buses != node_buses {
                bail!(
                    "nodes `{}` and `{}` run program `{program}` on the same board `{board}` but \
                     reach different serial or I²C buses, so they cannot be one build. Give them \
                     different programs, or wire them the same.",
                    u.nodes[0],
                    n.id
                );
            }
            if u.nets != node_nets {
                bail!(
                    "nodes `{}` and `{}` run program `{program}` on the same board `{board}` but \
                     wire different nets, so they cannot be one build. Give them different \
                     programs, or wire them the same.",
                    u.nodes[0],
                    n.id
                );
            }
        }
        by_key
            .entry(key.clone())
            .or_insert_with(|| Unit {
                name: format!("{program}-{}-{board}", tgt.id).replace('_', "-"),
                program: program.clone(),
                runtime,
                target: tgt.id.clone(),
                board: board.clone(),
                nodes: Vec::new(),
                nets: node_nets,
                ways: Vec::new(),
                buses: node_buses,
            })
            .nodes
            .push(n.id.clone());
        if let Some(u) = by_key.get_mut(&key) {
            for w in ways_of(t, n) {
                if !u.ways.contains(&w) {
                    u.ways.push(w);
                }
            }
            u.ways.sort();
        }
    }
    Ok(by_key.into_values().collect())
}

/// The units grouped by toolchain.
pub fn groups(units: Vec<Unit>, targets: &BTreeMap<String, Target>) -> Vec<Group> {
    let mut out: BTreeMap<String, Group> = BTreeMap::new();
    for u in units {
        let tc = targets[&u.target].toolchain_for(&u.runtime);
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
    // A triple the standard library is built for on a rustup channel is not a
    // target rustup can install, so the file does not ask for it.
    let targets = if g.installer == "rustup" && !g.build_std.is_empty() {
        String::new()
    } else {
        format!("targets = [{}]\n", list(&g.triples))
    };
    format!(
        "# Derived by fid build — do not edit.\n[toolchain]\nchannel = \"{}\"\ncomponents = [{}]\n{targets}",
        g.channel,
        list(&g.components),
    )
}

/// The group's workspace `Cargo.toml`.
pub fn render_workspace(g: &Group) -> String {
    let members: Vec<String> = g
        .units
        .iter()
        .map(|u| format!("  \"{}\",", u.name))
        .collect();
    // Resolver 3 picks the newest release of each crate that the installed compiler
    // can build, so a chip crate that has moved on to a newer compiler than the
    // toolchain a family installs (the Xtensa one lags the stable channel) resolves
    // to the release before it, not to a build error.
    // A std image with Wi-Fi, TLS and MQTT is large at the default optimisation
    // level, so the ESP-IDF runtime builds for size.
    let profile = if g.units.iter().any(|u| u.runtime == "esp-idf") {
        "\n[profile.release]\nopt-level = \"s\"\nlto = \"fat\"\ncodegen-units = 1\n"
    } else {
        ""
    };
    format!(
        "# Derived by fid build — do not edit.\n[workspace]\nresolver = \"3\"\nmembers = [\n{}\n]\n{profile}",
        members.join("\n")
    )
}

/// What a runner is written from: its unit, the target row, and the program's
/// package and feature names.
pub struct Runner<'a> {
    pub unit: &'a Unit,
    pub target: &'a Target,
    pub package: &'a str,
    pub features: &'a [String],
}

impl Runner<'_> {
    fn bringup(&self) -> Option<runtimes::Bringup> {
        let hal = self.target.hal.get(&self.unit.runtime)?;
        if hal.deps.is_empty() {
            return None;
        }
        runtimes::bringup(&self.unit.runtime, &self.target.family)
    }
}

/// A runner's `Cargo.toml`.
///
/// With a bring-up for the unit's runtime and family it is a binary: the
/// program, the HAL crates pinned in the target row, and the program's features
/// forwarded under the same names. Otherwise it is a library that proves the
/// program compiles for the target.
pub fn render_runner_manifest(r: &Runner) -> String {
    let u = r.unit;
    let mut s = format!(
        "# Derived by fid build — do not edit.\n[package]\nname = \"{}\"\nversion = \"0.0.0\"\nedition = \"2021\"\npublish = false\n\n",
        u.name
    );
    if r.bringup().is_some() {
        s.push_str(&format!(
            "[[bin]]\nname = \"{}\"\npath = \"src/main.rs\"\n\n",
            u.name
        ));
    }
    if !r.features.is_empty() {
        s.push_str("[features]\n");
        for f in r.features {
            s.push_str(&format!("{f} = [\"{}/{f}\"]\n", r.package));
        }
        s.push('\n');
    }
    s.push_str(&format!(
        "[dependencies]\n{} = {{ path = \"../../../programs/{}\" }}\n",
        r.package, u.program
    ));
    if r.bringup().is_some() {
        // Flash-backed storage is for the runtimes that keep values in raw flash;
        // `esp-idf` keeps them in NVS and does not link that code.
        let features = if u.runtime == "esp-idf" {
            ""
        } else {
            ", features = [\"flash-storage\"]"
        };
        s.push_str(&format!(
            "fiducial-board = {{ version = \"{}\"{features} }}\n",
            crate::capability::PLATFORM_VERSION
        ));
        if let Some(h) = r.target.hal.get(&u.runtime) {
            // A network dependency that names a crate the runtime already has
            // replaces that line (the same crate with more features), never repeats it.
            let net: &[String] = if u.ways.is_empty() { &[] } else { &h.net_deps };
            let name = |d: &str| d.split(['=', ' ']).next().unwrap_or("").to_string();
            let swapped: Vec<String> = net.iter().map(|d| name(d)).collect();
            for d in h.deps.iter().filter(|d| !swapped.contains(&name(d))) {
                s.push_str(d);
                s.push('\n');
            }
            for d in net {
                s.push_str(d);
                s.push('\n');
            }
            // A runtime's extra components follow from what the unit's buses ask of it.
            let comps: Vec<&str> = h
                .components
                .iter()
                .filter(|c| c.when_way.as_ref().is_none_or(|w| u.ways.contains(w)))
                .map(|c| c.line.as_str())
                .collect();
            if !comps.is_empty() {
                s.push_str(&format!(
                    "\n[package.metadata.esp-idf-sys]\nextra_components = [\n{}]\n",
                    comps
                        .iter()
                        .map(|l| format!("  {l},\n"))
                        .collect::<String>()
                ));
            }
            if !h.build_deps.is_empty() {
                s.push_str("\n[build-dependencies]\n");
                for d in &h.build_deps {
                    s.push_str(d);
                    s.push('\n');
                }
            }
        }
    }
    s
}

/// A runner's `src/lib.rs`: the program, compiled for this unit's target.
pub fn render_runner_source(r: &Runner) -> String {
    let u = r.unit;
    // A `std` runtime's program is not `no_std`, so the runner is not either.
    let std = runtimes::library().get(&u.runtime).is_some_and(|x| x.std);
    format!(
        "//! Derived by fid build — do not edit.\n//! Unit `{}`: program `{}` on `{}` ({}), runtime `{}`.\n{}\npub use {}::run;\n",
        u.name,
        u.program,
        u.board,
        u.target,
        u.runtime,
        if std { "" } else { "#![no_std]\n" },
        r.package.replace('-', "_")
    )
}

/// A runner's `src/unit.rs`: what the unit's board is, as constants.
pub fn render_unit_source(r: &Runner) -> String {
    let (u, t) = (r.unit, r.target);
    let mut s = String::from(
        "//! Derived by fid build — do not edit.\n#![allow(dead_code)]\n\nuse fiducial_board::{Facts, Radios};\n\n#[derive(Clone, Copy, PartialEq, Eq)]\npub enum Usage {\n    AnalogIn,\n    Output,\n    Contact,\n    SwitchedSupply,\n    SingleWire,\n}\n\npub struct Net {\n    pub name: &'static str,\n    pub usage: Usage,\n    pub pin: &'static str,\n    pub gpio: Option<u8>,\n}\n\npub const NETS: &[Net] = &[\n",
    );
    for n in &u.nets {
        let usage = match n.usage.as_str() {
            "analog-in" => "AnalogIn",
            "contact" => "Contact",
            "switched-supply" => "SwitchedSupply",
            "single-wire" => "SingleWire",
            _ => "Output",
        };
        s.push_str(&format!(
            "    Net {{ name: {:?}, usage: Usage::{usage}, pin: {:?}, gpio: {} }},\n",
            n.name,
            n.pin,
            match n.gpio {
                Some(g) => format!("Some({g})"),
                None => "None".into(),
            }
        ));
    }
    s.push_str("];\n\n");
    let has = |r: &str| t.facts.radios.iter().any(|x| x == r);
    s.push_str(&format!(
        "pub const FACTS: Facts = Facts {{\n    adc_bits: {},\n    adc_input_max_mv: {},\n    radios: Radios {{ wifi: {}, ble: {}, ieee802154: {} }},\n    gpio_max_ma: {},\n    native_usb: {},\n    ram_kib: {},\n}};\n\n",
        t.facts.adc_bits,
        (t.facts.adc_input_max_v * 1000.0).round() as u32,
        has("wifi"),
        has("ble"),
        has("ieee802154"),
        match t.facts.gpio_max_ma {
            Some(m) => format!("Some({})", m.round() as u16),
            None => "None".into(),
        },
        t.facts.native_usb,
        t.memory.ram_kib
    ));
    let (offset, size) = t
        .config
        .as_ref()
        .map(|c| (c.offset, c.size))
        .unwrap_or((0, 0));
    s.push_str(&format!(
        "pub const CONFIG_OFFSET: u32 = {offset:#X};\npub const CONFIG_SIZE: usize = {size:#X};\n"
    ));
    let (base, bytes) = t
        .config
        .as_ref()
        .map(|c| (c.flash_base, c.offset + c.size))
        .unwrap_or((0, 0));
    s.push_str(&format!(
        "pub const FLASH_BASE: u32 = {base:#X};\npub const FLASH_BYTES: usize = {bytes:#X};\n"
    ));
    let (so, ss) = t
        .storage
        .as_ref()
        .map(|c| (c.offset, c.size))
        .unwrap_or((0, 0));
    s.push_str(&format!(
        "pub const STORAGE_OFFSET: u32 = {so:#X};\npub const STORAGE_SIZE: u32 = {ss:#X};\n"
    ));
    s
}

/// Whether the `embassy` runner for this unit carries a network: its buses declare
/// ways of finding a broker, and the chip has a Wi-Fi radio.
fn networked(r: &Runner) -> bool {
    r.unit.runtime == "embassy"
        && !r.unit.ways.is_empty()
        && r.target.facts.radios.iter().any(|x| x == "wifi")
        && r.target
            .hal
            .get("embassy")
            .is_some_and(|h| !h.net_deps.is_empty())
}

/// A runner's `src/main.rs`, from the runtime's bring-up for the unit's family.
pub fn render_runner_main(r: &Runner) -> Option<(String, String)> {
    let b = r.bringup()?;
    let hal = r.target.hal.get(&r.unit.runtime)?;
    let main = b
        .main
        .replace("@@UNIT@@", &r.unit.name)
        .replace("@@PROGRAM@@", &r.unit.program)
        .replace("@@BOARD@@", &r.unit.board)
        .replace("@@PACKAGE@@", &r.package.replace('-', "_"))
        .replace("@@START@@", &hal.start);
    let net = networked(r);
    let main = main
        .replace("// @@NETMOD@@", if net { "mod network;" } else { "" })
        .replace(
            "// @@HEAP@@",
            if net {
                "esp_alloc::heap_allocator!(size: 160 * 1024);"
            } else {
                ""
            },
        )
        .replace(
            "@@NETPARTS@@",
            if net {
                "Some(network::Parts { wifi: p.WIFI, rng: esp_hal::rng::Rng::new(), spawner })"
            } else {
                "{ let _ = spawner; None }"
            },
        );
    let adc = match (r.unit.runtime.as_str(), r.target.family.as_str()) {
        ("esp-idf", _) => render_adc_idf(&r.unit.nets, &hal.adc1),
        (_, "rp2") => render_adc_rp2(&r.unit.nets, &hal.adc1),
        (_, "stm32") => render_adc_stm32(&r.unit.nets, &hal.adc1),
        _ => render_adc(&r.unit.nets, &hal.adc1),
    };
    let board = b.board.replace("// @@ADC@@", &adc).replace(
        "// @@NETWORK@@",
        if net {
            "use crate::network::{EspNetwork, Parts as NetParts};\ntype NetworkImpl = EspNetwork;\nfn make_network(p: Option<NetParts>, region: &[u8]) -> NetworkImpl {\n    match p {\n        Some(p) => EspNetwork::new(p, region),\n        None => EspNetwork::unavailable(),\n    }\n}"
        } else {
            "type NetworkImpl = fiducial_board::net::NoNetwork;\ntype NetParts = ();\nfn make_network(_: Option<NetParts>, _: &[u8]) -> NetworkImpl {\n    fiducial_board::net::NoNetwork\n}"
        },
    );
    Some((main, board))
}

/// Cargo's target directory for a unit. An `esp-idf` unit has its own: the ESP-IDF
/// build and the link arguments the build script leaves in it belong to one
/// program's configuration, and a second unit built into the same directory
/// links against files that are not there (found in CI: `ldproxy` failing with
/// "No such file or directory" on the second of two units).
pub fn target_dir(root: &std::path::Path, group: &str, unit: &Unit) -> std::path::PathBuf {
    let base = root.join(BUILD_DIR).join(group).join("target");
    if unit.runtime == "esp-idf" {
        base.join(&unit.name)
    } else {
        base
    }
}

/// The file name of the partition table a unit's build writes.
pub const PARTITIONS_FILE: &str = "partitions.csv";

/// The partition table for a target that lays out its own flash: NVS and PHY data
/// where the chip's default table puts them, then the application from
/// `image_offset` for `image_kib`. The config and storage regions lie above it.
pub fn render_partitions(t: &Target) -> Option<String> {
    let off = t.memory.image_offset?;
    let size = u64::from(t.memory.image_kib?) * 1024;
    Some(format!(
        "# Derived by fid build — do not edit.\n# Name, Type, SubType, Offset, Size\nnvs,      data, nvs,     0x9000,  0x6000\nphy_init, data, phy,     0xf000,  0x1000\nfactory,  app,  factory, {off:#x}, {size:#x}\n"
    ))
}

/// A runner's further files (a linker script, its build script), from the bring-up.
pub fn render_runner_extras(r: &Runner) -> Vec<(&'static str, String)> {
    let Some(b) = r.bringup() else {
        return Vec::new();
    };
    let t = r.target;
    let (base, flash_len) = (
        t.config.as_ref().map_or(0, |c| c.flash_base),
        t.image_limit().unwrap_or(0),
    );
    // The `embassy` network is written only for a unit that has one to run.
    let net = networked(r);
    let table = render_partitions(t).map(|csv| (PARTITIONS_FILE, csv));
    b.extras
        .iter()
        .filter(|(path, _)| net || !(*path == "src/network.rs" && r.unit.runtime == "embassy"))
        .map(|(path, text)| {
            (
                *path,
                text.replace("@@UNIT@@", &r.unit.name)
                    .replace("@@FLASH_BASE@@", &format!("{base:#X}"))
                    .replace("@@FLASH_LEN@@", &format!("{flash_len:#X}"))
                    .replace("@@RAM_KIB@@", &t.memory.ram_kib.to_string()),
            )
        })
        .chain(table)
        .collect()
}

/// The analog inputs of a unit under the `esp-idf` runtime: each net is a typed
/// pin of the HAL's `Pins`, read through one shared oneshot ADC driver with the
/// chip's calibration, behind a closure so the board names no pin type.
fn render_adc_idf(nets: &[Net], adc1: &[u8]) -> String {
    let chans: Vec<(&str, u8)> = nets
        .iter()
        .filter(|n| n.usage == "analog-in")
        .filter_map(|n| {
            n.gpio
                .filter(|g| adc1.contains(g))
                .map(|g| (n.name.as_str(), g))
        })
        .collect();
    let mut s = String::from(
        "#[allow(unused_variables, unused_mut)]\nfn build_adc(adc1: ADC1<'static>, pins: Pins) -> Vec<(&'static str, Reader)> {\n    let mut out: Vec<(&'static str, Reader)> = Vec::new();\n",
    );
    if chans.is_empty() {
        s.push_str("    out\n}\n");
        return s;
    }
    s.push_str(
        "    let Ok(adc) = AdcDriver::new(adc1) else {\n        return out;\n    };\n    let adc = Arc::new(adc);\n    let config = AdcChannelConfig {\n        attenuation: attenuation::DB_12,\n        calibration: Calibration::Curve,\n        ..Default::default()\n    };\n",
    );
    for (name, g) in &chans {
        s.push_str(&format!(
            "    if let Ok(mut ch) = AdcChannelDriver::new(adc.clone(), pins.gpio{g}, &config) {{\n        out.push((\"{name}\", Box::new(move || ch.read().unwrap_or(0))));\n    }}\n"
        ));
    }
    s.push_str("    out\n}\n");
    s
}

/// The analog inputs of a unit on an STM32 chip: each net is a pin's peripheral
/// (`PA0` is gpio 0, `PB0` is 16) degraded to a channel of the first ADC.
fn render_adc_stm32(nets: &[Net], adc_gpios: &[u8]) -> String {
    let chans: Vec<(&str, u8)> = nets
        .iter()
        .filter(|n| n.usage == "analog-in")
        .filter_map(|n| {
            n.gpio
                .filter(|g| adc_gpios.contains(g))
                .map(|g| (n.name.as_str(), g))
        })
        .collect();
    let mut s = format!("pub const CHANNELS: usize = {};\n\n", chans.len());
    s.push_str(
        "#[allow(unused_imports)]\nuse embassy_stm32::adc::AdcChannel as _;\n\nfn build_channels() -> [Option<(&'static str, AnyAdcChannel<'static, ADC1>)>; CHANNELS] {\n    [\n",
    );
    for (name, g) in &chans {
        let pin = format!("P{}{}", char::from(b'A' + g / 16), g % 16);
        s.push_str(&format!(
            "        // SAFETY: the board's table uses this pin once.\n        Some((\"{name}\", unsafe {{ embassy_stm32::peripherals::{pin}::steal() }}.degrade_adc())),\n"
        ));
    }
    s.push_str("    ]\n}\n");
    s
}

/// The analog inputs of a unit on an RP2 chip: its ADC channels are not typed by
/// pin, so each net is one `Channel` built from the pin's peripheral.
fn render_adc_rp2(nets: &[Net], adc_gpios: &[u8]) -> String {
    let chans: Vec<(&str, u8)> = nets
        .iter()
        .filter(|n| n.usage == "analog-in")
        .filter_map(|n| {
            n.gpio
                .filter(|g| adc_gpios.contains(g))
                .map(|g| (n.name.as_str(), g))
        })
        .collect();
    let mut s = format!("pub const CHANNELS: usize = {};\n\n", chans.len());
    s.push_str(
        "fn build_channels() -> [Option<(&'static str, AdcPin<'static>)>; CHANNELS] {\n    [\n",
    );
    for (name, g) in &chans {
        s.push_str(&format!(
            "        // SAFETY: the board's table uses this pin once.\n        Some((\"{name}\", AdcPin::new_pin(\n            unsafe {{ embassy_rp::peripherals::PIN_{g}::steal() }},\n            Pull::None,\n        ))),\n"
        ));
    }
    s.push_str("    ]\n}\n");
    s
}

/// The analog inputs of a unit on the chip's first ADC: a typed pin for each net
/// (the HAL types a pin by its number), the enum that holds them, and the function
/// that enables them on one ADC with the chip's calibration curve.
fn render_adc(nets: &[Net], adc1: &[u8]) -> String {
    let chans: Vec<(&str, u8)> = nets
        .iter()
        .filter(|n| n.usage == "analog-in")
        .filter_map(|n| {
            n.gpio
                .filter(|g| adc1.contains(g))
                .map(|g| (n.name.as_str(), g))
        })
        .collect();
    let mut s = String::new();
    s.push_str("type Cal = AdcCalCurve<ADC1<'static>>;\n\npub enum Channel {\n");
    for (_, g) in &chans {
        s.push_str(&format!(
            "    G{g}(AdcPin<GPIO{g}<'static>, ADC1<'static>, Cal>),\n"
        ));
    }
    s.push_str("}\n\nimpl Channel {\n");
    s.push_str("    async fn read(&mut self, adc: &mut AdcDriver) -> u16 {\n");
    if chans.is_empty() {
        s.push_str("        let _ = adc;\n        match *self {}\n");
    } else {
        s.push_str("        match self {\n");
        for (_, g) in &chans {
            s.push_str(&format!(
                "            Channel::G{g}(p) => adc.read_oneshot(p).await.unwrap_or(0),\n"
            ));
        }
        s.push_str("        }\n");
    }
    s.push_str("    }\n}\n\n");
    s.push_str(&format!("pub const CHANNELS: usize = {};\n\n", chans.len()));
    s.push_str("#[allow(unused_variables, unused_mut)]\nfn build_adc(\n    adc1: ADC1<'static>,\n) -> (Option<AdcDriver>, [Option<(&'static str, Channel)>; CHANNELS]) {\n");
    if chans.is_empty() {
        s.push_str("    (None, [])\n}\n");
    } else {
        s.push_str("    let mut config = AdcConfig::new();\n    let channels = [\n");
        for (name, g) in &chans {
            // SAFETY: each net names one pin of the board's table, used once.
            s.push_str(&format!(
                "        // SAFETY: the board's table uses this pin once.\n        config\n            .enable_pin_with_cal::<_, Cal>(unsafe {{ GPIO{g}::steal() }}, Attenuation::_11dB)\n            .ok()\n            .map(|p| (\"{name}\", Channel::G{g}(p))),\n"
            ));
        }
        s.push_str(
            "    ];\n    (Adc::new(adc1, config).ok().map(|a| a.into_async()), channels)\n}\n",
        );
    }
    s
}

/// The feature names a program's `Cargo.toml` declares, but for `default`.
pub fn program_features(root: &Path, program: &str) -> Vec<String> {
    let path = root
        .join(crate::programs::PROGRAMS_DIR)
        .join(program)
        .join("Cargo.toml");
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(v) = toml::from_str::<toml::Value>(&raw) else {
        return Vec::new();
    };
    v.get("features")
        .and_then(|f| f.as_table())
        .map(|t| t.keys().filter(|k| *k != "default").cloned().collect())
        .unwrap_or_default()
}

/// The group's `.cargo/config.toml`: the link flags of each target in it that has
/// a bring-up. Two targets sharing a triple must agree on them.
pub fn render_cargo_config(
    g: &Group,
    targets: &BTreeMap<String, Target>,
) -> Result<Option<String>> {
    // Per triple: the link flags and the linker, which units sharing a triple
    // must agree on.
    let mut by_triple: BTreeMap<String, (Vec<String>, Option<String>)> = BTreeMap::new();
    for u in &g.units {
        let t = &targets[&u.target];
        let Some(h) = t.hal.get(&u.runtime) else {
            continue;
        };
        if h.rustflags.is_empty() && h.linker.is_none() {
            continue;
        }
        let triple = &t.toolchain_for(&u.runtime).triple;
        let this = (h.rustflags.clone(), h.linker.clone());
        if let Some(prev) = by_triple.get(triple) {
            if prev != &this {
                bail!(
                    "targets in group `{}` share the triple `{triple}` and disagree on their \
                     link flags or linker",
                    g.name
                );
            }
        }
        by_triple.insert(triple.clone(), this);
    }
    if by_triple.is_empty() {
        return Ok(None);
    }
    let mut s = String::from("# Derived by fid build — do not edit.\n");
    for (triple, (flags, linker)) in by_triple {
        s.push_str(&format!("[target.{triple}]\n"));
        if let Some(l) = linker {
            s.push_str(&format!("linker = {l:?}\n"));
        }
        if !flags.is_empty() {
            let list = flags
                .iter()
                .map(|f| format!("{f:?}"))
                .collect::<Vec<_>>()
                .join(", ");
            s.push_str(&format!("rustflags = [{list}]\n"));
        }
    }
    Ok(Some(s))
}

/// What a linked ELF takes in the image: the bytes of its loadable segments.
/// A lower bound of the flashed image (a flasher adds headers and padding), and
/// exactly what a size check against the part's flash can honestly use.
pub fn image_bytes(elf: &[u8]) -> Option<u64> {
    if elf.len() < 64 || &elf[..4] != b"\x7FELF" || elf[5] != 1 {
        return None;
    }
    let is64 = elf[4] == 2;
    let u16at = |o: usize| u16::from_le_bytes([elf[o], elf[o + 1]]) as usize;
    let u32at = |o: usize| u32::from_le_bytes([elf[o], elf[o + 1], elf[o + 2], elf[o + 3]]) as u64;
    let u64at = |o: usize| {
        let mut b = [0u8; 8];
        b.copy_from_slice(&elf[o..o + 8]);
        u64::from_le_bytes(b)
    };
    let (phoff, phentsize, phnum) = if is64 {
        (u64at(32) as usize, u16at(54), u16at(56))
    } else {
        (u32at(28) as usize, u16at(42), u16at(44))
    };
    let mut total = 0u64;
    for i in 0..phnum {
        let h = phoff.checked_add(i.checked_mul(phentsize)?)?;
        if h + phentsize > elf.len() {
            return None;
        }
        if u32at(h) != 1 {
            continue; // PT_LOAD only
        }
        total += if is64 { u64at(h + 32) } else { u32at(h + 16) };
    }
    Some(total)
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
pub fn write(root: &Path, groups: &[Group], targets: &BTreeMap<String, Target>) -> Result<()> {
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
        match render_cargo_config(g, targets)? {
            Some(c) => {
                std::fs::create_dir_all(dir.join(".cargo"))?;
                std::fs::write(dir.join(".cargo/config.toml"), c)?;
            }
            None => {
                let _ = std::fs::remove_file(dir.join(".cargo/config.toml"));
            }
        }
        for u in &g.units {
            let pkg = program_package(root, &u.program)?;
            let features = program_features(root, &u.program);
            let r = Runner {
                unit: u,
                target: &targets[&u.target],
                package: &pkg,
                features: &features,
            };
            let ud = dir.join(&u.name);
            let src = ud.join("src");
            std::fs::create_dir_all(&src)?;
            // A unit has one entry: a bring-up writes `main.rs`, anything else a
            // library; the other is removed so a runtime change leaves no stale file.
            std::fs::write(ud.join("Cargo.toml"), render_runner_manifest(&r))?;
            match render_runner_main(&r) {
                Some((main, board)) => {
                    let _ = std::fs::remove_file(src.join("lib.rs"));
                    std::fs::write(src.join("main.rs"), main)?;
                    std::fs::write(src.join("board.rs"), board)?;
                    std::fs::write(src.join("unit.rs"), render_unit_source(&r))?;
                    for (path, text) in render_runner_extras(&r) {
                        std::fs::write(ud.join(path), text)?;
                    }
                }
                None => {
                    for f in ["main.rs", "board.rs", "unit.rs", "network.rs"] {
                        let _ = std::fs::remove_file(src.join(f));
                    }
                    std::fs::write(src.join("lib.rs"), render_runner_source(&r))?;
                }
            }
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
    // A line of `rustup toolchain list` is the channel, then `-<host triple>`, a
    // space or nothing (`esp`); a pinned release (`1.100.1`) or a dated channel (`nightly-2026-12-01`) has dots and dashes of its own.
    let have = installed_toolchains.lines().any(|l| {
        l.strip_prefix(g.channel.as_str())
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(['-', ' ']))
    });
    if !have {
        return vec![match g.installer.as_str() {
            "espup" => "espup install".to_string(),
            _ => format!("rustup toolchain install {}", g.channel),
        }];
    }
    // A triple `std` is built for has no prebuilt target to add: the standard
    // library is compiled for it (`-Zbuild-std`).
    if g.installer == "espup" || !g.build_std.is_empty() {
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
    #[test]
    fn an_idf_unit_builds_in_its_own_target_directory_and_others_share_one() {
        let u = |name: &str, runtime: &str| super::Unit {
            name: name.into(),
            program: "p".into(),
            runtime: runtime.into(),
            target: "t".into(),
            board: "b".into(),
            nodes: vec![],
            nets: vec![],
            ways: vec![],
            buses: vec![],
        };
        let root = std::path::Path::new("/r");
        assert_eq!(
            super::target_dir(root, "g", &u("a", "esp-idf")),
            root.join(super::BUILD_DIR).join("g/target/a")
        );
        assert_eq!(
            super::target_dir(root, "g", &u("a", "embassy")),
            root.join(super::BUILD_DIR).join("g/target")
        );
    }

    #[test]
    fn a_target_that_lays_out_its_flash_gets_a_table_that_clears_its_regions() {
        let lib = crate::targets::library(std::path::Path::new("/nonexistent")).unwrap();
        for id in ["esp32s3", "esp32c6"] {
            let t = &lib[id];
            let csv = super::render_partitions(t).expect(id);
            let (off, size) = (
                t.memory.image_offset.unwrap(),
                t.memory.image_kib.unwrap() * 1024,
            );
            assert!(
                csv.contains(&format!("factory,  app,  factory, {off:#x}, {size:#x}")),
                "{csv}"
            );
            // More than the old 1 MiB, and clear of storage and config.
            assert!(size > 1024 * 1024);
            assert!(
                u64::from(off) + u64::from(size) <= u64::from(t.storage.as_ref().unwrap().offset)
            );
            assert!(t.problems().is_empty(), "{:?}", t.problems());
        }
        assert!(super::render_partitions(&lib["rp2040"]).is_none());
    }

    use super::*;

    fn unit(program: &str, target: &str, board: &str, nodes: &[&str]) -> Unit {
        Unit {
            name: format!("{program}-{target}-{board}"),
            program: program.into(),
            runtime: "embassy".into(),
            target: target.into(),
            board: board.into(),
            nodes: nodes.iter().map(|s| s.to_string()).collect(),
            nets: Vec::new(),
            ways: Vec::new(),
            buses: Vec::new(),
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
        let mut u = unit("room", "esp32c6", "xiao", &["a"]);
        u.runtime = "esp-idf".into();
        let mut t = lib();
        let r = Runner {
            unit: &u,
            target: &t["esp32c6"],
            package: "program-room",
            features: &[],
        };
        // With a bring-up the runner is a std binary: the program, `esp-idf-svc`,
        // and `embuild` for the build script; no flash-backed storage.
        let m = render_runner_manifest(&r);
        assert!(m.contains("program-room = { path = \"../../../programs/room\" }"));
        assert!(
            m.contains("esp-idf-svc") && m.contains("[build-dependencies]"),
            "{m}"
        );
        assert!(!m.contains("flash-storage"), "{m}");
        // The mDNS component is fetched only for a unit whose buses list the way.
        assert!(!m.contains("espressif/mdns"), "{m}");
        let mut with = u.clone();
        with.ways = vec!["mdns".into()];
        let r2 = Runner {
            unit: &with,
            target: &t["esp32c6"],
            package: "program-room",
            features: &[],
        };
        assert!(render_runner_manifest(&r2).contains("espressif/mdns"));
        let (main, board) = render_runner_main(&r).unwrap();
        assert!(main.contains("program_room::run(board)") && !main.contains("no_std"));
        assert!(board.contains("AdcDriver"), "{board}");
        // A row with no `[hal.esp-idf]` has no bring-up: a library that proves the
        // program compiles for the target.
        t.get_mut("esp32c6").unwrap().hal.remove("esp-idf");
        let r = Runner {
            unit: &u,
            target: &t["esp32c6"],
            package: "program-room",
            features: &[],
        };
        assert!(render_runner_main(&r).is_none());
        assert!(render_runner_source(&r).contains("pub use program_room::run;"));
    }

    fn net(name: &str, usage: &str, pin: &str, gpio: u8) -> Net {
        Net {
            name: name.into(),
            usage: usage.into(),
            pin: pin.into(),
            gpio: Some(gpio),
        }
    }

    #[test]
    fn the_embassy_network_is_built_only_for_a_unit_whose_buses_declare_ways() {
        let t = lib();
        let mut u = unit("room", "esp32c6", "xiao", &["a"]);
        let plain = |u: &Unit| {
            let r = Runner {
                unit: u,
                target: &t["esp32c6"],
                package: "program-room",
                features: &[],
            };
            (
                render_runner_manifest(&r),
                render_runner_main(&r).unwrap(),
                render_runner_extras(&r),
            )
        };
        // No ways: no radio, no heap, no network file, and the board has none.
        let (m, (main, board), extras) = plain(&u);
        assert!(
            !m.contains("esp-radio") && !m.contains("embassy-net"),
            "{m}"
        );
        assert!(
            !main.contains("network") && !main.contains("heap_allocator"),
            "{main}"
        );
        assert!(
            board.contains("type NetworkImpl = fiducial_board::net::NoNetwork;"),
            "{board}"
        );
        assert!(extras.iter().all(|(p, _)| *p != "src/network.rs"));
        assert!(!main.contains("@@") && !board.contains("@@"));
        // With ways: the crates, one `esp-rtos` line (with the radio feature), the
        // heap and the network the board hands out.
        u.ways = vec!["mdns".into()];
        let (m, (main, board), extras) = plain(&u);
        assert!(m.contains("esp-radio") && m.contains("embedded-tls"), "{m}");
        assert_eq!(m.matches("esp-rtos = ").count(), 1, "{m}");
        assert!(m.contains("\"esp-radio\", \"esp-alloc\""), "{m}");
        assert!(
            main.contains("mod network;") && main.contains("heap_allocator!"),
            "{main}"
        );
        assert!(main.contains("network::Parts { wifi: p.WIFI"), "{main}");
        assert!(board.contains("type NetworkImpl = EspNetwork;"), "{board}");
        assert!(extras.iter().any(|(p, _)| *p == "src/network.rs"));
        assert!(!main.contains("@@") && !board.contains("@@"));
    }

    #[test]
    fn a_bringup_makes_a_binary_with_the_rows_crates_the_nets_and_the_features() {
        let mut u = unit("room", "esp32c6", "xiao", &["a"]);
        u.nets = vec![
            net("valve", "output", "GPIO5", 5),
            net("stop", "contact", "GPIO6", 6),
        ];
        let t = lib();
        let feats = vec!["sim".to_string()];
        let r = Runner {
            unit: &u,
            target: &t["esp32c6"],
            package: "program-room",
            features: &feats,
        };
        let m = render_runner_manifest(&r);
        assert!(m.contains("[[bin]]\nname = \"room-esp32c6-xiao\""), "{m}");
        assert!(m.contains("esp-hal = { version = \"1.3\""), "{m}");
        assert!(m.contains("sim = [\"program-room/sim\"]"), "{m}");
        let (main, board) = render_runner_main(&r).unwrap();
        assert!(main.contains("program_room::run(board)"), "{main}");
        assert!(main.contains("esp_rtos::start(timg0.timer0);"), "{main}");
        assert!(!main.contains("@@"), "{main}");
        assert!(board.contains("impl Board for EspBoard"));
        let unit_rs = render_unit_source(&r);
        assert!(
            unit_rs.contains(
                "Net { name: \"stop\", usage: Usage::Contact, pin: \"GPIO6\", gpio: Some(6) }"
            ),
            "{unit_rs}"
        );
        assert!(
            unit_rs.contains("CONFIG_OFFSET: u32 = 0x3FF000")
                && unit_rs.contains("STORAGE_OFFSET: u32 = 0x3FD000"),
            "{unit_rs}"
        );
        assert!(unit_rs.contains("adc_input_max_mv: 3300"), "{unit_rs}");
        // The runtime starts the same way on both architectures.
        let u3 = unit("room", "esp32s3", "devkit", &["b"]);
        let r3 = Runner {
            unit: &u3,
            target: &t["esp32s3"],
            package: "program-room",
            features: &[],
        };
        assert!(render_runner_main(&r3)
            .unwrap()
            .0
            .contains("esp_rtos::start(timg0.timer0);"));
    }

    #[test]
    fn an_elf_image_is_its_loadable_segments() {
        // A 32-bit little-endian ELF header with two program headers, one
        // PT_LOAD of 0x100 bytes and one PT_NOTE that is not counted.
        let mut e = vec![0u8; 52 + 2 * 32];
        e[..4].copy_from_slice(b"\x7FELF");
        e[4] = 1;
        e[5] = 1;
        e[28..32].copy_from_slice(&52u32.to_le_bytes());
        e[42..44].copy_from_slice(&32u16.to_le_bytes());
        e[44..46].copy_from_slice(&2u16.to_le_bytes());
        e[52..56].copy_from_slice(&1u32.to_le_bytes());
        e[52 + 16..52 + 20].copy_from_slice(&0x100u32.to_le_bytes());
        e[84..88].copy_from_slice(&4u32.to_le_bytes());
        e[84 + 16..84 + 20].copy_from_slice(&0x999u32.to_le_bytes());
        assert_eq!(image_bytes(&e), Some(0x100));
        assert_eq!(image_bytes(b"not an elf"), None);
    }

    #[test]
    fn link_flags_come_from_the_rows_and_a_triple_has_one_set() {
        let t = lib();
        let g = &groups(vec![unit("room", "esp32c6", "xiao", &["a"])], &t)[0];
        let c = render_cargo_config(g, &t).unwrap().unwrap();
        assert!(c.contains("[target.riscv32imac-unknown-none-elf]"), "{c}");
        assert!(c.contains("link-arg=-Tlinkall.x"), "{c}");
        let g = &groups(vec![unit("room", "rp2040", "pico", &["b"])], &t)[0];
        let c = render_cargo_config(g, &t).unwrap().unwrap();
        assert!(
            c.contains("[target.thumbv6m-none-eabi]") && c.contains("-Tlink-rp.x"),
            "{c}"
        );
        // The `std` runtime links through `ldproxy` and, with its own triple, is a
        // group of its own with its own build of the standard library.
        let mut idf = unit("room", "esp32c6", "xiao", &["c"]);
        idf.runtime = "esp-idf".into();
        let g = &groups(vec![idf], &t)[0];
        assert!(
            g.name.contains("1.100.1") && g.name.contains("std"),
            "{}",
            g.name
        );
        assert_eq!(g.triples, ["riscv32imac-esp-espidf"]);
        let c = render_cargo_config(g, &t).unwrap().unwrap();
        assert!(
            c.contains("[target.riscv32imac-esp-espidf]") && c.contains("linker = \"ldproxy\""),
            "{c}"
        );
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
    fn a_pinned_release_is_found_and_a_std_triple_has_no_target_to_add() {
        let mut idf = unit("room", "esp32c6", "xiao", &["a"]);
        idf.runtime = "esp-idf".into();
        let g = &groups(vec![idf], &lib())[0];
        let none = BTreeSet::new();
        let have =
            "stable-x86_64-unknown-linux-gnu (active, default)\n1.100.1-x86_64-unknown-linux-gnu\n";
        // Present: nothing to install, and no `target add` for a tier-3 triple.
        assert!(missing_toolchain(g, &g.triples, have, &none).is_empty());
        // `espup` installs a toolchain called `esp`, which `rustup toolchain list` prints bare.
        let mut xt = unit("room", "esp32s3", "xiao", &["a"]);
        xt.runtime = "embassy".into();
        let xg = &groups(vec![xt], &lib())[0];
        assert_eq!(xg.installer, "espup");
        {
            assert!(missing_toolchain(
                xg,
                &xg.triples,
                "stable-x86_64-unknown-linux-gnu\nesp\n",
                &none
            )
            .is_empty());
        }
        // Absent: only the toolchain, by its full channel name.
        assert_eq!(
            missing_toolchain(g, &g.triples, "stable-x86_64-unknown-linux-gnu\n", &none),
            ["rustup toolchain install 1.100.1"]
        );
        // The file does not ask rustup for a target it cannot install.
        let f = render_toolchain(g);
        assert!(
            f.contains("channel = \"1.100.1\"") && !f.contains("targets"),
            "{f}"
        );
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

    #[test]
    fn rp2_analog_nets_become_channels_on_the_adc_pins_only() {
        let nets = [
            net("light", "analog-in", "GP26", 26),
            net("far", "analog-in", "GP4", 4),
            net("valve", "output", "GP5", 5),
        ];
        let s = render_adc_rp2(&nets, &[26, 27, 28, 29]);
        assert!(s.contains("pub const CHANNELS: usize = 1;"), "{s}");
        assert!(
            s.contains("PIN_26::steal()") && s.contains("\"light\""),
            "{s}"
        );
        // A net off the ADC's pins, and one that is not analog, are not built.
        assert!(!s.contains("\"far\"") && !s.contains("valve"), "{s}");
        let none = render_adc_rp2(&[], &[26]);
        assert!(
            none.contains("CHANNELS: usize = 0;") && none.contains("[\n    ]"),
            "{none}"
        );
    }

    #[test]
    fn a_bus_reaches_the_controller_pins_its_module_is_wired_to() {
        let t: Topology = toml::from_str(
            r#"
[[system]]
id = "s"
nodes = ["n"]

[[node]]
id = "n"
kind = "mcu"
firmware = "p"
hardware = "h.toml"
interfaces = ["i2c0", "uart1"]

[[bus]]
id = "light"
type = "i2c"
connect = ["n.i2c0"]

[[bus]]
id = "field"
type = "rs485"
baud = 19200
connect = ["n.uart1"]

[[bus]]
id = "unwired"
type = "uart"
baud = 9600
connect = ["n.uart1"]
"#,
        )
        .unwrap();
        let h: modules::Hardware = toml::from_str(
            r#"
[board]
kind = "modules"
mcu = "mcu"

[[module]]
id = "mcu"
part = "seeed-xiao-esp32c6"
[[module]]
id = "lux"
part = "rohm-bh1750"
[[module]]
id = "xcvr"
part = "seeed-rs485-breakout-xiao"

[[wire]]
net = "sda"
ends = ["mcu.D4", "lux.SDA"]
[[wire]]
net = "scl"
ends = ["mcu.D5", "lux.SCL"]
[[wire]]
net = "tx"
ends = ["mcu.D6", "xcvr.TX"]
[[wire]]
net = "rx"
ends = ["mcu.D7", "xcvr.RX"]
"#,
        )
        .unwrap();
        let lib = modules::library(Path::new("/nonexistent")).unwrap();
        let v = buses(&t, &t.node[0], &h, &lib);
        let by = |n: &str| v.iter().find(|b| b.name == n).unwrap();
        assert_eq!(by("light").kind, "i2c");
        assert_eq!(
            by("light")
                .pins
                .iter()
                .map(|p| (p.role.as_str(), p.pin.as_str(), p.gpio))
                .collect::<Vec<_>>(),
            [("i2c-sda", "D4", Some(22)), ("i2c-scl", "D5", Some(23))]
        );
        assert_eq!(by("field").kind, "serial");
        assert_eq!(by("field").baud, Some(19200));
        assert_eq!(by("field").pins[0].pin, "D6");
        // `unwired` has no module that speaks `uart` wired to the controller.
        assert_eq!(v.len(), 2);
        let none = buses(
            &t,
            &t.node[0],
            &toml::from_str::<modules::Hardware>(
                "[board]\nkind = \"modules\"\nmcu = \"mcu\"\n[[module]]\nid = \"mcu\"\npart = \"seeed-xiao-esp32c6\"\n",
            )
            .unwrap(),
            &lib,
        );
        assert!(none.is_empty());
    }
}
