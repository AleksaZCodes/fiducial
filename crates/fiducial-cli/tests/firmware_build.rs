//! `fid build`: units derived from the topology, grouped by toolchain, and one
//! sample program compiled for a chip target.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn run(cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fid"))
        .args(args)
        .current_dir(cwd)
        .env("NO_COLOR", "1")
        .output()
        .expect("running fid")
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

/// A product whose one program is built for three boards on three chips.
fn product(tmp: &Path) -> PathBuf {
    assert!(run(tmp, &["new", "p"]).status.success());
    let root = tmp.join("p");
    let out = run(&root, &["add", "capability", "firmware-programs"]);
    assert!(out.status.success(), "{}", text(&out));
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    // The runners are their own workspaces, so a `[patch]` in the program's
    // manifest would not reach them: depend on this checkout by path.
    let manifest = root.join("firmware/programs/example/Cargo.toml");
    let m = std::fs::read_to_string(&manifest).unwrap();
    let m = m
        .lines()
        .map(|l| {
            if l.starts_with("fiducial-board") {
                format!("fiducial-board = {{ path = \"{}/crates/fiducial-board\" }}", repo.display())
            } else if l.starts_with("fiducial-sim") {
                format!(
                    "fiducial-sim = {{ path = \"{}/crates/fiducial-sim\", default-features = false, features = [\"std\", \"board\"] }}",
                    repo.display()
                )
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(&manifest, m).unwrap();

    std::fs::create_dir_all(root.join("hardware")).unwrap();
    for (file, mcu) in [
        ("pico", "raspberry-pi-pico"),
        ("s3", "esp32-s3-devkitc-1"),
        ("c6", "seeed-xiao-esp32c6"),
    ] {
        std::fs::write(
            root.join(format!("hardware/{file}.toml")),
            format!("[board]\nkind = \"modules\"\nmcu = \"mcu\"\n\n[[module]]\nid = \"mcu\"\npart = \"{mcu}\"\n"),
        )
        .unwrap();
    }
    let node = |id: &str, hw: &str| {
        format!(
            "[[node]]\nid = \"{id}\"\nkind = \"mcu\"\nruntime = \"embassy\"\nfirmware = \"example\"\nhardware = \"hardware/{hw}.toml\"\ninterfaces = []\n\n"
        )
    };
    std::fs::write(
        root.join("topology.toml"),
        format!(
            "[[system]]\nid = \"site\"\nnodes = [\"a\", \"b\", \"c\", \"d\"]\n\n{}{}{}{}",
            node("a", "pico"),
            node("b", "pico"),
            node("c", "s3"),
            node("d", "c6"),
        ),
    )
    .unwrap();
    root
}

#[test]
fn units_are_derived_once_per_board_and_grouped_by_toolchain() {
    let tmp = tempfile::tempdir().unwrap();
    let root = product(tmp.path());

    let list = run(&root, &["build", "--list"]);
    let t = text(&list);
    assert!(list.status.success(), "{t}");
    // Two nodes on one board are one unit.
    assert!(
        t.contains("example-rp2040-raspberry-pi-pico") && t.contains("nodes: a, b"),
        "{t}"
    );
    assert_eq!(t.matches("example-rp2040").count(), 1, "{t}");
    // Xtensa needs the esp toolchain; riscv and arm share stable.
    assert!(t.contains("espup-esp-std-alloc-core (espup esp)"), "{t}");
    assert!(t.contains("rustup-stable (rustup stable)"), "{t}");

    let m = run(&root, &["build", "--matrix"]);
    let j: serde_json::Value = serde_json::from_slice(&m.stdout).unwrap();
    let groups = j.as_array().unwrap();
    assert_eq!(groups.len(), 2, "{j}");
    let stable = groups.iter().find(|g| g["channel"] == "stable").unwrap();
    assert_eq!(stable["units"].as_array().unwrap().len(), 2);
    assert_eq!(
        stable["triples"],
        serde_json::json!(["riscv32imac-unknown-none-elf", "thumbv6m-none-eabi"])
    );

    let bad = run(&root, &["build", "nobody"]);
    assert!(!bad.status.success());
    assert!(
        text(&bad).contains("neither a node nor a program"),
        "{}",
        text(&bad)
    );
}

#[test]
fn the_sample_program_compiles_for_a_chip_target() {
    let tmp = tempfile::tempdir().unwrap();
    let root = product(tmp.path());
    // `a` is on the RP2040, whose triple this machine can build for.
    let out = run(&root, &["build", "a"]);
    let t = text(&out);
    assert!(out.status.success(), "{t}");
    assert!(t.contains("✓ example-rp2040-raspberry-pi-pico"), "{t}");

    let ws = root.join("firmware/.build/rustup-stable");
    let tc = std::fs::read_to_string(ws.join("rust-toolchain.toml")).unwrap();
    assert!(
        tc.contains("channel = \"stable\"") && tc.contains("thumbv6m-none-eabi"),
        "{tc}"
    );
    assert!(root.join("firmware/.build/.gitignore").exists());
    // The program really was compiled for the chip's triple.
    let rlib =
        ws.join("target/thumbv6m-none-eabi/release/libexample_rp2040_raspberry_pi_pico.rlib");
    assert!(rlib.exists(), "no {}", rlib.display());

    // A second build keeps the compiled output: only sources are rewritten.
    std::fs::write(ws.join("target/marker"), "kept").unwrap();
    let again = run(&root, &["build", "a"]);
    assert!(again.status.success(), "{}", text(&again));
    assert!(
        ws.join("target/marker").exists(),
        "the build cache was wiped"
    );
    let runner =
        std::fs::read_to_string(ws.join("example-rp2040-raspberry-pi-pico/src/lib.rs")).unwrap();
    assert!(runner.contains("pub use program_example::run;"), "{runner}");
}
