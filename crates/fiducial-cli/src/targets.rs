//! Targets: one MCU part, as data.
//!
//! A target row (`targets/<id>.toml`) says what is true of a chip: its
//! architecture, the toolchain that builds for it, its memory and the facts
//! checks read (ADC range, radios, pin current, native USB). Nothing in the
//! platform's code names a chip: a new one is a row, and a product adds or
//! replaces one in `firmware/targets/<id>.toml`.
//!
//! A board (a module of `kind = "mcu"`) names its target by id. See
//! `docs/specs/2026-12-07-one-program-many-targets.md`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::modules::ModuleDef;

const LIBRARY: &[&str] = &[
    include_str!("../targets/esp32c6.toml"),
    include_str!("../targets/esp32s3.toml"),
    include_str!("../targets/rp2040.toml"),
    include_str!("../targets/stm32f401.toml"),
];

/// Where a product keeps targets of its own.
pub const PRODUCT_TARGETS: &str = "firmware/targets";

const INSTALLERS: &[&str] = &["rustup", "espup"];

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub id: String,
    pub family: String,
    pub arch: String,
    pub source: String,
    pub toolchain: Toolchain,
    /// Per runtime, the crates that talk to this chip.
    #[serde(default)]
    pub hal: BTreeMap<String, Hal>,
    pub memory: Memory,
    pub facts: Facts,
    /// How a board of this target is flashed and read, per way it connects.
    #[serde(default)]
    pub flasher: BTreeMap<String, Flasher>,
    /// Where `fid provision` writes a node's identity.
    #[serde(default)]
    pub config: Option<ConfigRegion>,
    /// Flash a program's `Storage` may use: whole erase sectors, at least two.
    #[serde(default)]
    pub storage: Option<StorageRegion>,
}

impl Target {
    /// The toolchain a unit of `runtime` is built with: the runtime's own when
    /// its `[hal.<runtime>]` row names one, otherwise the target's.
    pub fn toolchain_for(&self, runtime: &str) -> &Toolchain {
        self.hal
            .get(runtime)
            .and_then(|h| h.toolchain.as_ref())
            .unwrap_or(&self.toolchain)
    }
}

/// The flash region a board's `Storage` keeps values in.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StorageRegion {
    /// Bytes from the start of flash, on an erase-sector boundary.
    pub offset: u32,
    pub size: u32,
}

/// The flasher a connection uses, and the arguments it is given.
///
/// An argument is a template. The placeholders are `{port}` (the serial port),
/// `{binary}` (the linked image), `{file}` (the config region to write),
/// `{offset}` and `{address}` (where the region is: from the start of flash, and
/// absolute) and `{chip}`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Flasher {
    /// The program on the developer's machine: one of [`FLASH_TOOLS`].
    pub tool: String,
    /// The chip name the tool knows this part by, where it needs one.
    #[serde(default)]
    pub chip: Option<String>,
    pub flash: Vec<String>,
    /// Absent when this connection carries no log.
    #[serde(default)]
    pub monitor: Option<Vec<String>>,
    pub provision: Vec<String>,
}

/// The flash region provisioning writes, which a runtime reserves.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConfigRegion {
    /// Bytes from the start of flash.
    pub offset: u32,
    pub size: u32,
    /// Where flash starts in the address map (0 where a tool wants an offset).
    #[serde(default)]
    pub flash_base: u32,
}

/// The programs `fid flash`, `monitor` and `provision` may run.
pub const FLASH_TOOLS: &[&str] = &["espflash", "probe-rs", "picotool"];

const PLACEHOLDERS: &[&str] = &[
    "port",
    "binary",
    "file",
    "offset",
    "address",
    "chip",
    "partitions",
];

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Toolchain {
    /// The compiler's target triple.
    pub triple: String,
    /// A pinned version, `stable`, or the installer's own channel (`esp`).
    pub channel: String,
    /// What installs it: `rustup` or `espup`.
    pub installer: String,
    #[serde(default)]
    pub build_std: Vec<String>,
    #[serde(default)]
    pub components: Vec<String>,
}

impl Toolchain {
    fn problems(&self, at: &str, out: &mut Vec<String>) {
        for (k, v) in [("triple", &self.triple), ("channel", &self.channel)] {
            if v.trim().is_empty() {
                out.push(format!("`{at}.{k}` is empty"));
            }
        }
        if !INSTALLERS.contains(&self.installer.as_str()) {
            out.push(format!(
                "{at}.installer `{}` is not one of {}",
                self.installer,
                INSTALLERS.join(", ")
            ));
        }
        for b in &self.build_std {
            if !["core", "alloc", "std", "panic_abort"].contains(&b.as_str()) {
                out.push(format!(
                    "{at}.build_std `{b}` is not core, alloc, std or panic_abort"
                ));
            }
        }
        if self.components.iter().any(|c| c.trim().is_empty()) {
            out.push(format!("{at}.components holds an empty name"));
        }
    }
}

/// One extra component of a runtime's C SDK, as the line `esp-idf-sys` takes
/// (`{ remote_component = { name = "...", version = "..." } }`).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Component {
    pub line: String,
    /// The way it is for (`mdns`); the component is left out when no bus lists it.
    #[serde(default)]
    pub when_way: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hal {
    pub crates: Vec<String>,
    /// The runner's dependencies on those crates, as `Cargo.toml` lines. The
    /// versions are pinned here: crates for one chip move together.
    #[serde(default)]
    pub deps: Vec<String>,
    /// Compiler flags for linking a binary for this chip.
    #[serde(default)]
    pub rustflags: Vec<String>,
    /// The statement that starts the runtime's executor and timer on this chip.
    #[serde(default)]
    pub start: String,
    /// The GPIOs the chip's first ADC reads. The second ADC is not used: on these
    /// chips it cannot be read while Wi-Fi is on, so an analog net on it is not built.
    #[serde(default)]
    pub adc1: Vec<u8>,
    /// The toolchain this runtime builds with, when it is not the target's: a
    /// `std` runtime has its own triple and builds the standard library.
    #[serde(default)]
    pub toolchain: Option<Toolchain>,
    /// Extra components the runtime's C SDK is built with, each only when a way
    /// the unit's buses list needs it (`when_way`), else always.
    #[serde(default)]
    pub components: Vec<Component>,
    /// Dependencies of the runtime's network, as `Cargo.toml` lines: added only to
    /// a unit whose buses declare `discovery`, so a unit with no link does not
    /// carry a radio.
    #[serde(default)]
    pub net_deps: Vec<String>,
    /// The runner's build dependencies, as `Cargo.toml` lines (`embuild`, for a
    /// runtime whose build script has to pass on what the C SDK produced).
    #[serde(default)]
    pub build_deps: Vec<String>,
    /// The linker the runtime's triple needs, when it is not the default one.
    #[serde(default)]
    pub linker: Option<String>,
    /// Environment variables `fid build` sets for this runtime's compile.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Memory {
    pub ram_kib: u32,
    /// The most a linked image may take, when the part's layout limits it below
    /// where the config region begins (the default).
    #[serde(default)]
    pub image_kib: Option<u32>,
    /// Where the application partition starts, when `fid build` writes the
    /// partition table (`partitions.csv`) instead of the flasher's default.
    #[serde(default)]
    pub image_offset: Option<u32>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Facts {
    pub adc_bits: u8,
    /// The highest voltage an analog pin takes, in volts.
    pub adc_input_max_v: f64,
    /// Radios the chip carries: `wifi`, `ble`, `ieee802154`.
    #[serde(default)]
    pub radios: Vec<String>,
    /// The most current one GPIO may source, in milliamps. Absent when the
    /// row's source does not state it.
    #[serde(default)]
    pub gpio_max_ma: Option<f64>,
    #[serde(default)]
    pub native_usb: bool,
}

/// The platform's targets, then the product's own, which add rows and replace
/// a platform row of the same id.
pub fn library(root: &Path) -> Result<BTreeMap<String, Target>> {
    let mut lib = BTreeMap::new();
    for s in LIBRARY {
        let t: Target = toml::from_str(s).context("target library entry")?;
        lib.insert(t.id.clone(), t);
    }
    let dir = root.join(PRODUCT_TARGETS);
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "toml"))
        .collect();
    files.sort();
    for f in files {
        let name = f
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let raw = std::fs::read_to_string(&f)?;
        let t: Target = toml::from_str(&raw)
            .with_context(|| format!("{PRODUCT_TARGETS}/{name} does not parse"))?;
        let problems = t.problems();
        if !problems.is_empty() {
            anyhow::bail!("{PRODUCT_TARGETS}/{name}: {}", problems.join("; "));
        }
        lib.insert(t.id.clone(), t);
    }
    Ok(lib)
}

impl Target {
    /// The most bytes a linked image may take on this target: the row's own
    /// limit, else up to where the config region begins.
    pub fn image_limit(&self) -> Option<u64> {
        self.memory
            .image_kib
            .map(|k| u64::from(k) * 1024)
            .or_else(|| self.config.as_ref().map(|c| u64::from(c.offset)))
    }

    /// What is wrong with the row itself.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let snake = |s: &str| {
            !s.is_empty()
                && s.starts_with(|c: char| c.is_ascii_lowercase())
                && s.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        };
        if !snake(&self.id) {
            out.push(format!("id `{}` is not lowercase snake_case", self.id));
        }
        for (k, v) in [
            ("family", &self.family),
            ("arch", &self.arch),
            ("source", &self.source),
        ] {
            if v.trim().is_empty() {
                out.push(format!("`{k}` is empty"));
            }
        }
        self.toolchain.problems("toolchain", &mut out);
        for (rt, h) in &self.hal {
            if let Some(t) = &h.toolchain {
                t.problems(&format!("hal.{rt}.toolchain"), &mut out);
            }
        }
        for (rt, h) in &self.hal {
            if h.crates.is_empty()
                || h.crates
                    .iter()
                    .any(|c| c.trim().is_empty() || c.contains(char::is_whitespace))
            {
                out.push(format!(
                    "hal.{rt}.crates holds an empty or malformed crate name"
                ));
            }
            // A chip crate a program must not use is in `crates`; the runner's
            // other dependencies (the executor, the timer, a logger) are not, and
            // a program may use those.
            for c in &h.crates {
                let listed = h
                    .deps
                    .iter()
                    .any(|d| d.split_once('=').is_some_and(|(n, _)| n.trim() == c));
                if !h.deps.is_empty() && !listed {
                    out.push(format!(
                        "hal.{rt}.crates lists `{c}`, and hal.{rt}.deps has no line for it"
                    ));
                }
            }
            for d in &h.deps {
                if !d.contains('=') {
                    out.push(format!("hal.{rt}.deps line `{d}` is not `name = …`"));
                }
            }
        }
        if self.memory.ram_kib == 0 {
            out.push("memory.ram_kib is 0".into());
        }
        if !(6..=24).contains(&self.facts.adc_bits) {
            out.push(format!(
                "facts.adc_bits {} is not 6 to 24",
                self.facts.adc_bits
            ));
        }
        if !(self.facts.adc_input_max_v > 0.0 && self.facts.adc_input_max_v <= 12.0) {
            out.push("facts.adc_input_max_v is not a voltage above 0 and up to 12".into());
        }
        if self.facts.gpio_max_ma.is_some_and(|m| m <= 0.0) {
            out.push("facts.gpio_max_ma is not above 0".into());
        }
        out.extend(self.flasher_problems());
        out
    }
}

impl Target {
    fn flasher_problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (conn, f) in &self.flasher {
            if !crate::modules::CONNECTIONS.contains(&conn.as_str()) {
                out.push(format!(
                    "flasher.{conn}: not a connection ({})",
                    crate::modules::CONNECTIONS.join(", ")
                ));
            }
            if !FLASH_TOOLS.contains(&f.tool.as_str()) {
                out.push(format!(
                    "flasher.{conn}: tool `{}` is not one of {}",
                    f.tool,
                    FLASH_TOOLS.join(", ")
                ));
            }
            let mut lists = vec![
                ("flash", &f.flash, "{binary}"),
                ("provision", &f.provision, "{file}"),
            ];
            if let Some(m) = &f.monitor {
                lists.push(("monitor", m, ""));
            }
            for (what, args, must) in lists {
                if !must.is_empty() && !args.iter().any(|a| a.contains(must)) {
                    out.push(format!("flasher.{conn}.{what}: no argument uses {must}"));
                }
                for a in args {
                    for p in placeholders(a) {
                        if !PLACEHOLDERS.contains(&p) {
                            out.push(format!(
                                "flasher.{conn}.{what}: unknown placeholder {{{p}}}"
                            ));
                        }
                        if p == "chip" && f.chip.is_none() {
                            out.push(format!(
                                "flasher.{conn}.{what}: uses {{chip}} but names no `chip`"
                            ));
                        }
                    }
                }
            }
        }
        match &self.config {
            None if !self.flasher.is_empty() => {
                out.push("a flasher needs a [config] region for `fid provision`".into())
            }
            Some(c) if c.size < 64 => out.push("config.size is under 64 bytes".into()),
            Some(c) if c.offset.checked_add(c.size).is_none() => {
                out.push("config.offset + size overflows".into())
            }
            _ => {}
        }
        if let Some(off) = self.memory.image_offset {
            let size = u64::from(self.memory.image_kib.unwrap_or(0)) * 1024;
            let ceiling = [
                self.config.as_ref().map(|c| u64::from(c.offset)),
                self.storage.as_ref().map(|s| u64::from(s.offset)),
            ]
            .into_iter()
            .flatten()
            .min();
            if off % 0x10000 != 0 || size == 0 || size % 0x10000 != 0 {
                out.push(
                    "memory.image_offset and image_kib must be whole 64 KiB blocks (image_kib set)"
                        .into(),
                );
            } else if ceiling.is_some_and(|c| u64::from(off) + size > c) {
                out.push("the application partition runs into the storage or config region".into());
            }
        }
        if let Some(st) = &self.storage {
            let end = st.offset.checked_add(st.size);
            if st.offset % 4096 != 0 || st.size % 4096 != 0 || st.size < 8192 {
                out.push("storage must be whole 4 KiB sectors, at least two".into());
            } else if end.is_none() {
                out.push("storage.offset + size overflows".into());
            } else if self.image_limit().is_some_and(|l| u64::from(st.offset) < l) {
                out.push("storage starts inside the space the image may take".into());
            } else if let (Some(c), Some(end)) = (&self.config, end) {
                if st.offset < c.offset + c.size && c.offset < end {
                    out.push("storage overlaps the config region".into());
                }
            }
        }
        out
    }
}

/// The `{name}` placeholders in a template argument.
pub fn placeholders(arg: &str) -> Vec<&str> {
    let mut v = Vec::new();
    let mut rest = arg;
    while let Some(i) = rest.find('{') {
        let Some(j) = rest[i..].find('}') else { break };
        v.push(&rest[i + 1..i + j]);
        rest = &rest[i + j + 1..];
    }
    v
}

/// Every radio any target in the library carries: the interface names that
/// mean "this chip has this radio".
pub fn radio_names(lib: &BTreeMap<String, Target>) -> BTreeSet<&str> {
    lib.values()
        .flat_map(|t| t.facts.radios.iter().map(String::as_str))
        .collect()
}

/// Every crate any target in the library lists as talking to a chip.
pub fn chip_crates(lib: &BTreeMap<String, Target>) -> BTreeSet<&str> {
    lib.values()
        .flat_map(|t| t.hal.values())
        .flat_map(|h| h.crates.iter().map(String::as_str))
        .collect()
}

/// A board's target row, if it names one that exists.
pub fn of_board<'a>(board: &ModuleDef, lib: &'a BTreeMap<String, Target>) -> Option<&'a Target> {
    board.target.as_deref().and_then(|id| lib.get(id))
}

/// The highest analog input voltage and the GPIO source current that apply to
/// a board: its own declaration where it makes one, else its target's.
pub fn board_limits(
    board: &ModuleDef,
    lib: &BTreeMap<String, Target>,
) -> (Option<f64>, Option<f64>) {
    let t = of_board(board, lib);
    (
        board.adc_max_v.or(t.map(|t| t.facts.adc_input_max_v)),
        board.gpio_max_ma.or(t.and_then(|t| t.facts.gpio_max_ma)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_library_parses_and_every_row_is_sound() {
        let lib = library(Path::new("/nonexistent")).unwrap();
        for id in ["esp32s3", "esp32c6", "rp2040", "stm32f401"] {
            let t = &lib[id];
            assert!(t.problems().is_empty(), "{id}: {:?}", t.problems());
        }
        assert_eq!(lib["esp32s3"].toolchain.installer, "espup");
        assert_eq!(
            lib["esp32c6"].toolchain.triple,
            "riscv32imac-unknown-none-elf"
        );
        assert!(lib["rp2040"].facts.radios.is_empty());
    }

    #[test]
    fn every_library_board_names_a_target_that_exists() {
        let targets = library(Path::new("/nonexistent")).unwrap();
        let modules = crate::modules::library(Path::new("/nonexistent")).unwrap();
        for (id, m) in modules.iter().filter(|(_, m)| m.kind == "mcu") {
            let t = m
                .target
                .as_deref()
                .unwrap_or_else(|| panic!("{id} names no target"));
            assert!(targets.contains_key(t), "{id}: target `{t}` is not a row");
            assert!(m.connection.is_some(), "{id} names no connection");
        }
    }

    #[test]
    fn a_product_adds_a_target_and_replaces_one_without_a_release() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join(PRODUCT_TARGETS);
        std::fs::create_dir_all(&p).unwrap();
        let rp = include_str!("../targets/rp2040.toml");
        std::fs::write(
            p.join("rp2350.toml"),
            rp.replace("\"rp2040\"", "\"rp2350\""),
        )
        .unwrap();
        std::fs::write(
            p.join("esp32c6.toml"),
            include_str!("../targets/esp32c6.toml").replace("ram_kib = 512", "ram_kib = 400"),
        )
        .unwrap();
        let lib = library(dir.path()).unwrap();
        assert!(lib.contains_key("rp2350"));
        assert_eq!(lib["esp32c6"].memory.ram_kib, 400);
    }

    #[test]
    fn a_row_with_an_unknown_installer_or_no_ram_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join(PRODUCT_TARGETS);
        std::fs::create_dir_all(&p).unwrap();
        let bad = include_str!("../targets/rp2040.toml")
            .replace("\"rustup\"", "\"curl-bash\"")
            .replace("ram_kib = 264", "ram_kib = 0");
        std::fs::write(p.join("rp2040.toml"), bad).unwrap();
        let e = library(dir.path()).unwrap_err().to_string();
        assert!(e.contains("curl-bash") && e.contains("ram_kib"), "{e}");
    }

    #[test]
    fn a_storage_region_must_be_whole_sectors_clear_of_the_image_and_the_config() {
        let row = include_str!("../targets/esp32c6.toml");
        let with = |o: &str, z: &str| {
            let t: Target = toml::from_str(
                &row.replace("offset = 0x3FD000", &format!("offset = {o}"))
                    .replace("size   = 0x2000", &format!("size   = {z}")),
            )
            .unwrap();
            t.problems()
        };
        assert!(with("0x3FD000", "0x2000").is_empty());
        assert!(with("0x3FD800", "0x2000")[0].contains("whole 4 KiB sectors"));
        assert!(with("0x3FD000", "0x1000")[0].contains("whole 4 KiB sectors"));
        assert!(with("0xFE000", "0x2000")
            .iter()
            .any(|p| p.contains("inside the space the image")));
        assert!(with("0x3FE000", "0x2000")[0].contains("overlaps the config"));
    }
}
