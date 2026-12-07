//! `no-chip-in-program`: a firmware program is target-independent.
//!
//! A program under `firmware/programs/<role>/` takes a `fiducial_board::Board`
//! and runs. It must not depend on, name or branch on a chip. Nothing here names
//! one: the crates to refuse are the ones every target row lists under `[hal]`,
//! so a new chip's row forbids its own crates the day it is added.
//!
//! What is refused in a program:
//!
//! - a dependency on a crate any target lists as talking to a chip;
//! - a path through such a crate in source (`esp_hal::…`);
//! - `cfg(target_…)`, which selects code by chip or architecture;
//! - `cfg(feature = "…")` naming a target or a target family;
//! - a GPIO number (`GPIO4`, `gpio_4`), which is the board's business.
//!
//! The same scan runs from the guard hook on a write into the programs
//! directory, and from `fid test firmware` over everything already there.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;

use crate::targets::{self, Target};

/// Where programs live.
pub const PROGRAMS_DIR: &str = "firmware/programs";

/// One refusal: where, and why.
#[derive(Debug, PartialEq, Eq)]
pub struct Violation {
    pub file: String,
    pub line: usize,
    pub message: String,
}

impl std::fmt::Display for Violation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}: {}", self.file, self.line, self.message)
    }
}

fn snake(crate_name: &str) -> String {
    crate_name.replace('-', "_")
}

fn is_ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Scan the text of one file. `name` decides how it is read: `Cargo.toml` as a
/// manifest, anything else as Rust.
pub fn scan_text(name: &str, text: &str, lib: &BTreeMap<String, Target>) -> Vec<Violation> {
    let chip_crates = targets::chip_crates(lib);
    let ids: Vec<&str> = lib
        .values()
        .flat_map(|t| [t.id.as_str(), t.family.as_str()])
        .collect();
    let mut out = Vec::new();
    let mut push = |line: usize, message: String| {
        out.push(Violation {
            file: name.to_string(),
            line,
            message,
        })
    };
    let is_manifest = name.ends_with("Cargo.toml");
    let mut in_deps = false;
    for (i, raw) in text.lines().enumerate() {
        let n = i + 1;
        // A comment says what the code does not; it is not code.
        let line = raw.split("//").next().unwrap_or("");
        if is_manifest {
            let t = line.trim();
            if t.starts_with('[') {
                in_deps = t.contains("dependencies");
                // `[dependencies.esp-hal]` names the crate in the header.
                if let Some(dep) = t
                    .trim_matches(|c| c == '[' || c == ']')
                    .rsplit_once("dependencies.")
                    .map(|(_, d)| d.trim())
                {
                    if chip_crates.contains(dep) {
                        push(n, format!("depends on `{dep}`, a crate that talks to a chip — the runner depends on it, a program asks the Board"));
                    }
                }
            } else if in_deps {
                if let Some((key, _)) = t.split_once('=') {
                    let key = key.trim().trim_matches('"');
                    if chip_crates.contains(key) {
                        push(n, format!("depends on `{key}`, a crate that talks to a chip — the runner depends on it, a program asks the Board"));
                    }
                }
            }
            continue;
        }
        for c in &chip_crates {
            let s = snake(c);
            let mut from = 0;
            while let Some(at) = line[from..].find(&s) {
                let start = from + at;
                let end = start + s.len();
                let before_ok = !line[..start].chars().next_back().is_some_and(is_ident);
                let after_ok =
                    line[end..].starts_with("::") || line[end..].trim_start().starts_with("::");
                if before_ok && after_ok {
                    push(n, format!("names `{s}`, a crate that talks to a chip — take a `Board` and ask it for the net or bus by name"));
                }
                from = end;
            }
        }
        let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
        if compact.contains("cfg(target_")
            || compact.contains("cfg!(target_")
            || compact.contains("cfg_attr(target_")
            || compact.contains(",target_")
        {
            push(n, "selects code by `cfg(target_…)` — a program is the same code on every target; read `board.facts()` instead".into());
        }
        if compact.contains("cfg(") || compact.contains("cfg!(") || compact.contains("cfg_attr(") {
            for id in &ids {
                if compact.contains(&format!("feature=\"{id}\"")) {
                    push(n, format!("a `cfg(feature = \"{id}\")` names a chip — read `board.facts()` instead"));
                }
            }
        }
        // GPIO numbers: `GPIO4`, `Gpio12`, `gpio_5`.
        let lower = line.to_ascii_lowercase();
        let bytes = lower.as_bytes();
        let mut k = 0;
        while let Some(at) = lower[k..].find("gpio") {
            let start = k + at;
            let mut end = start + 4;
            if bytes.get(end) == Some(&b'_') {
                end += 1;
            }
            let digits = lower[end..]
                .chars()
                .take_while(char::is_ascii_digit)
                .count();
            let before_ok = !lower[..start].chars().next_back().is_some_and(is_ident);
            if digits > 0 && before_ok {
                push(n, format!("names pin `{}` — a program asks the Board for a net by name; which pin it is is the board's table", &line[start..end + digits]));
            }
            k = end.max(start + 4);
        }
    }
    out
}

/// Scan every program under `root`.
pub fn scan(root: &Path) -> Result<Vec<Violation>> {
    let lib = targets::library(root)?;
    let mut out = Vec::new();
    let mut stack = vec![root.join(PROGRAMS_DIR)];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                if p.file_name().is_some_and(|n| n != "target") {
                    stack.push(p);
                }
                continue;
            }
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let is_rs = p.extension().is_some_and(|x| x == "rs");
            if !is_rs && name != "Cargo.toml" {
                continue;
            }
            let rel = p.strip_prefix(root).unwrap_or(&p).display().to_string();
            let text = std::fs::read_to_string(&p)?;
            out.extend(scan_text(&rel, &text, &lib));
        }
    }
    Ok(out)
}

/// Whether a path is inside a product's programs directory.
pub fn is_program_path(path: &str) -> bool {
    let p = path.replace('\\', "/");
    p.starts_with(&format!("{PROGRAMS_DIR}/")) || p.contains(&format!("/{PROGRAMS_DIR}/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lib() -> BTreeMap<String, Target> {
        targets::library(Path::new("/nonexistent")).unwrap()
    }

    fn rs(text: &str) -> Vec<String> {
        scan_text("lib.rs", text, &lib())
            .into_iter()
            .map(|v| v.message)
            .collect()
    }

    #[test]
    fn a_program_that_asks_the_board_is_clean() {
        assert!(rs("use fiducial_board::Board;\nasync fn run<B: Board>(mut b: B) { let _ = b.output(\"valve\"); }").is_empty());
        // Words that merely contain a chip name, or a comment, are not code.
        assert!(rs("// we used esp_hal::gpio here before\nlet cortex_mathing = 1;").is_empty());
    }

    #[test]
    fn a_chip_crate_in_source_is_refused_whichever_chip() {
        let lib = lib();
        let all = targets::chip_crates(&lib);
        assert!(all.len() > 4, "the library lists chip crates");
        for c in all {
            let c = snake(c);
            let v = rs(&format!("use {c}::peripherals::Peripherals;"));
            assert!(v.iter().any(|m| m.contains(&c)), "{c}: {v:?}");
        }
    }

    #[test]
    fn a_chip_crate_in_the_manifest_is_refused() {
        let lib = lib();
        let mut chips = targets::chip_crates(&lib).into_iter();
        let (a, b) = (chips.next().unwrap(), chips.next().unwrap());
        let m = format!("[package]\nname = \"p\"\n[dependencies]\nfiducial-board = \"0.53\"\n{a} = {{ version = \"1\" }}\n[dependencies.{b}]\nversion = \"0.10\"\n");
        let v = scan_text("Cargo.toml", &m, &lib);
        let msgs: Vec<_> = v.iter().map(|v| v.message.clone()).collect();
        assert!(
            msgs.iter().any(|m| m.contains(&format!("`{a}`"))),
            "{msgs:?}"
        );
        assert!(
            msgs.iter().any(|m| m.contains(&format!("`{b}`"))),
            "{msgs:?}"
        );
        assert!(!msgs.iter().any(|m| m.contains("fiducial-board")));
        assert_eq!(v[0].line, 5);
    }

    #[test]
    fn selecting_by_target_or_chip_name_is_refused() {
        assert!(rs("#[cfg(target_arch = \"riscv32\")]\nfn f() {}")
            .iter()
            .any(|m| m.contains("cfg(target_")));
        assert!(rs("if cfg!(target_os = \"none\") {}")
            .iter()
            .any(|m| m.contains("cfg(target_")));
        assert!(rs("#[cfg(feature = \"esp32s3\")]\nfn f() {}")
            .iter()
            .any(|m| m.contains("esp32s3")));
        assert!(
            rs("#[cfg(feature = \"rp2\")]\nfn f() {}")
                .iter()
                .any(|m| m.contains("rp2")),
            "a family too"
        );
        assert!(
            rs("#[cfg(feature = \"std\")]\nfn f() {}").is_empty(),
            "other features are fine"
        );
    }

    #[test]
    fn a_gpio_number_is_refused_and_a_word_is_not() {
        for t in ["let p = GPIO4;", "Gpio12::new()", "let gpio_5 = 5;"] {
            assert!(rs(t).iter().any(|m| m.contains("names pin")), "{t}");
        }
        assert!(rs("let gpio_valve = 1; let mygpio4 = 2;").is_empty());
    }

    #[test]
    fn a_new_chip_row_forbids_its_own_crates() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join(targets::PRODUCT_TARGETS);
        std::fs::create_dir_all(&p).unwrap();
        let row = include_str!("../targets/rp2040.toml")
            .replace("\"rp2040\"", "\"acme1\"")
            .replace("embassy-rp", "acme-hal");
        std::fs::write(p.join("acme1.toml"), row).unwrap();
        let lib = targets::library(dir.path()).unwrap();
        let v = scan_text("lib.rs", "use acme_hal::Pin;", &lib);
        assert!(v.iter().any(|v| v.message.contains("acme_hal")), "{v:?}");
    }

    #[test]
    fn scanning_a_product_reads_every_program() {
        let dir = tempfile::tempdir().unwrap();
        let prog = dir.path().join(PROGRAMS_DIR).join("room");
        std::fs::create_dir_all(prog.join("src")).unwrap();
        std::fs::write(
            prog.join("Cargo.toml"),
            "[dependencies]\nfiducial-board = \"1\"\n",
        )
        .unwrap();
        std::fs::write(prog.join("src/lib.rs"), "fn f() { let _ = GPIO7; }\n").unwrap();
        let v = scan(dir.path()).unwrap();
        assert_eq!(v.len(), 1);
        assert!(
            v[0].to_string()
                .starts_with("firmware/programs/room/src/lib.rs:1:"),
            "{}",
            v[0]
        );
    }

    #[test]
    fn program_paths_are_recognised() {
        assert!(is_program_path("firmware/programs/room/src/lib.rs"));
        assert!(is_program_path("/work/p/firmware/programs/room/Cargo.toml"));
        assert!(!is_program_path("firmware/esp32c6/src/main.rs"));
    }
}
