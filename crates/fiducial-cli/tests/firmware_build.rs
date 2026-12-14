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
    // The runners of one group share a workspace, so every build resolves all of
    // them: the platform's crates come from this checkout for all of them.
    build_against_this_checkout(&root);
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

/// A serial or I²C bus of the topology reaches the controller's pins and is
/// listed with the unit; a chip build says plainly that no runtime drives it yet.
#[test]
fn a_topology_bus_is_listed_on_the_pins_its_module_is_wired_to() {
    let tmp = tempfile::tempdir().unwrap();
    let root = product(tmp.path());
    std::fs::write(
        root.join("hardware/c6.toml"),
        "[board]\nkind = \"modules\"\nmcu = \"mcu\"\n\n[[module]]\nid = \"mcu\"\npart = \"seeed-xiao-esp32c6\"\n\n\
         [[module]]\nid = \"lux\"\npart = \"rohm-bh1750\"\n\n\
         [[wire]]\nnet = \"sda\"\nends = [\"mcu.D4\", \"lux.SDA\"]\n\n\
         [[wire]]\nnet = \"scl\"\nends = [\"mcu.D5\", \"lux.SCL\"]\n",
    )
    .unwrap();
    let t = std::fs::read_to_string(root.join("topology.toml")).unwrap();
    let t = t.replacen(
        "id = \"d\"\nkind = \"mcu\"\nruntime = \"embassy\"\nfirmware = \"example\"\nhardware = \"hardware/c6.toml\"\ninterfaces = []",
        "id = \"d\"\nkind = \"mcu\"\nruntime = \"embassy\"\nfirmware = \"example\"\nhardware = \"hardware/c6.toml\"\ninterfaces = [\"i2c0\"]",
        1,
    );
    std::fs::write(
        root.join("topology.toml"),
        format!("{t}\n[[bus]]\nid = \"light\"\ntype = \"i2c\"\nconnect = [\"d.i2c0\"]\n"),
    )
    .unwrap();
    let list = run(&root, &["build", "--list"]);
    let l = text(&list);
    assert!(list.status.success(), "{l}");
    assert!(
        l.contains("bus light (i2c): i2c-sda on D4, i2c-scl on D5"),
        "{l}"
    );
    let m = run(&root, &["build", "--matrix"]);
    let j: serde_json::Value = serde_json::from_slice(&m.stdout).unwrap();
    let unit = j
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["units"].as_array().unwrap().clone())
        .find(|u| u["board"] == "seeed-xiao-esp32c6")
        .unwrap();
    assert_eq!(unit["buses"][0]["name"], "light");
    assert_eq!(unit["buses"][0]["pins"][0]["gpio"], 22);
}

/// The workflow that builds the firmware is derived from the same groups
/// `fid build` runs, and `fid derive --check` fails when a node's target moves.
#[test]
fn the_firmware_workflow_is_derived_from_the_build_groups() {
    let tmp = tempfile::tempdir().unwrap();
    let root = product(tmp.path());
    // The pipeline comes with the topology capability; only it is wanted here.
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("capabilities/topology/pipelines/firmware-ci.toml"),
        root.join("pipelines/firmware-ci.toml"),
    )
    .unwrap();
    let d = run(&root, &["derive"]);
    assert!(d.status.success(), "{}", text(&d));
    let wf = std::fs::read_to_string(root.join(".github/workflows/firmware.yml")).unwrap();
    assert!(
        wf.contains("  rustup-stable:\n") && wf.contains("  espup-esp-std-alloc-core:\n"),
        "{wf}"
    );
    assert!(
        wf.contains("fid build --setup a\n") && wf.contains("fid build --setup c\n"),
        "{wf}"
    );
    assert_eq!(wf.matches("espup install").count(), 1, "{wf}");
    assert!(!wf.contains("cmake"), "{wf}");
    let ok = run(&root, &["derive", "--check"]);
    assert!(ok.status.success(), "{}", text(&ok));

    // Node `c` leaves the Xtensa group: the committed workflow is now stale.
    let t = std::fs::read_to_string(root.join("topology.toml")).unwrap();
    let t = t.replacen("hardware/s3.toml", "hardware/pico.toml", 1);
    std::fs::write(root.join("topology.toml"), t).unwrap();
    let stale = run(&root, &["derive", "--check"]);
    assert!(!stale.status.success(), "{}", text(&stale));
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
    // The program really was linked for the chip's triple, as a binary.
    let elf = ws.join("target/thumbv6m-none-eabi/release/example-rp2040-raspberry-pi-pico");
    assert!(elf.exists(), "no {}", elf.display());
    // The linker script is the target row's: the image may take up to where the
    // storage sectors begin, less the second-stage boot loader.
    let unit = ws.join("example-rp2040-raspberry-pi-pico");
    let memory = std::fs::read_to_string(unit.join("memory.x")).unwrap();
    assert!(
        memory.contains("LENGTH = 0x1FD000 - 0x100") && memory.contains("LENGTH = 264K"),
        "{memory}"
    );

    // A second build keeps the compiled output: only sources are rewritten.
    std::fs::write(ws.join("target/marker"), "kept").unwrap();
    let again = run(&root, &["build", "a"]);
    assert!(again.status.success(), "{}", text(&again));
    assert!(
        ws.join("target/marker").exists(),
        "the build cache was wiped"
    );
    let main = std::fs::read_to_string(unit.join("src/main.rs")).unwrap();
    assert!(main.contains("program_example::run(board)"), "{main}");
}

/// A fake `espflash`/`picotool` that records its arguments, and the last
/// argument's contents when it is a file.
fn harness(tmp: &Path) -> (PathBuf, PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let bin = tmp.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let rec = tmp.join("rec");
    for tool in ["espflash", "picotool", "probe-rs"] {
        let p = bin.join(tool);
        std::fs::write(
            &p,
            format!(
                "#!/bin/sh\necho \"{tool} $*\" > {rec}.args\nfor a; do last=$a; done\n[ -f \"$last\" ] && cp \"$last\" {rec}.file\nexit 0\n",
                rec = rec.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    (bin, rec)
}

fn run_with_path(cwd: &Path, bin: &Path, args: &[&str]) -> Output {
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    Command::new(env!("CARGO_BIN_EXE_fid"))
        .args(args)
        .current_dir(cwd)
        .env("NO_COLOR", "1")
        .env("PATH", path)
        .output()
        .unwrap()
}

#[test]
fn flash_runs_the_tool_the_board_connection_picks() {
    let tmp = tempfile::tempdir().unwrap();
    let root = product(tmp.path());
    let (bin, rec) = harness(tmp.path());
    let image = tmp.path().join("img.elf");
    std::fs::write(&image, "elf").unwrap();
    let image = image.to_str().unwrap();

    // `c` is an S3 DevKit on native USB: espflash, with the port.
    let o = run_with_path(
        &root,
        &bin,
        &["flash", "c", "--port", "/dev/ttyACM0", "--binary", image],
    );
    assert!(o.status.success(), "{}", text(&o));
    let args = std::fs::read_to_string(format!("{}.args", rec.display())).unwrap();
    // The table is written to a temporary file; what matters is its name and that
    // the flasher is told to use it.
    let args = args.replace(
        args.split_whitespace().nth(5).unwrap_or_default(),
        "PARTITIONS",
    );
    assert_eq!(
        args.trim(),
        format!("espflash flash --port /dev/ttyACM0 --partition-table PARTITIONS {image}")
    );

    // `a` is a Pico on native USB: its boot ROM's tool, no port.
    let o = run_with_path(&root, &bin, &["flash", "a", "--binary", image]);
    assert!(o.status.success(), "{}", text(&o));
    let args = std::fs::read_to_string(format!("{}.args", rec.display())).unwrap();
    assert_eq!(args.trim(), format!("picotool load -x {image}"));

    // The Pico carries no log on that cable, and a port is asked for when needed.
    let o = run_with_path(&root, &bin, &["monitor", "a"]);
    assert!(
        !o.status.success() && text(&o).contains("no log"),
        "{}",
        text(&o)
    );
    let o = run_with_path(&root, &bin, &["flash", "c", "--binary", image]);
    assert!(
        !o.status.success() && text(&o).contains("--port"),
        "{}",
        text(&o)
    );
    let o = run_with_path(&root, &bin, &["flash", "nobody", "--binary", image]);
    assert!(
        !o.status.success() && text(&o).contains("not a node"),
        "{}",
        text(&o)
    );

    // Without --binary the unit is built first and its linked image is what the
    // tool is given.
    let o = run_with_path(&root, &bin, &["flash", "a"]);
    assert!(o.status.success(), "{}", text(&o));
    assert!(
        text(&o).contains("picotool load -x ")
            && text(&o).contains("release/example-rp2040-raspberry-pi-pico"),
        "{}",
        text(&o)
    );

    let o = run_with_path(
        &root,
        &bin,
        &["monitor", "c", "--port", "/dev/ttyACM0", "--dry-run"],
    );
    assert!(
        text(&o).contains("espflash monitor --port /dev/ttyACM0"),
        "{}",
        text(&o)
    );
}

#[test]
fn provision_derives_what_a_node_needs_and_writes_the_region() {
    let tmp = tempfile::tempdir().unwrap();
    let root = product(tmp.path());
    let (bin, rec) = harness(tmp.path());
    // Give node `c` a Wi-Fi interface.
    let topo = std::fs::read_to_string(root.join("topology.toml")).unwrap();
    let i = topo.find("id = \"c\"").unwrap();
    let (head, tail) = topo.split_at(i);
    std::fs::write(
        root.join("topology.toml"),
        format!(
            "{head}{}",
            tail.replacen("interfaces = []", "interfaces = [\"wifi\"]", 1)
        ),
    )
    .unwrap();

    // What it needs is named, with the flag and variable that supply it.
    let o = run_with_path(
        &root,
        &bin,
        &["provision", "c", "--deployment", "d1", "--port", "p"],
    );
    let t = text(&o);
    assert!(!o.status.success(), "{t}");
    assert!(
        t.contains("wifi.ssid")
            && t.contains("wifi.password")
            && t.contains("FID_PROVISION_WIFI_SSID"),
        "{t}"
    );
    // A key the node does not take is a typo, not silently ignored.
    let o = run_with_path(
        &root,
        &bin,
        &[
            "provision",
            "c",
            "--deployment",
            "d1",
            "--set",
            "wifi.ssd=x",
            "--set",
            "wifi.password=p",
        ],
    );
    assert!(text(&o).contains("`wifi.ssd`"), "{}", text(&o));

    // Written through the tool at the target's config address.
    let o = run_with_path(
        &root,
        &bin,
        &[
            "provision",
            "c",
            "--deployment",
            "d1",
            "--port",
            "/dev/ttyACM0",
            "--set",
            "wifi.ssid=skola",
            "--set",
            "wifi.password=hunter2",
        ],
    );
    assert!(o.status.success(), "{}", text(&o));
    assert!(
        !text(&o).contains("hunter2"),
        "a password was printed: {}",
        text(&o)
    );
    let args = std::fs::read_to_string(format!("{}.args", rec.display())).unwrap();
    assert!(
        args.starts_with("espflash write-bin --port /dev/ttyACM0 0x3FF000 "),
        "{args}"
    );

    // The bytes the tool was handed read back by name, padded to the region.
    let bytes = std::fs::read(format!("{}.file", rec.display())).unwrap();
    assert_eq!(bytes.len(), 0x1000);
    let c = fiducial_board::config::Config::parse(&bytes).unwrap();
    assert_eq!(c.text("wifi.ssid"), Some("skola"));
    assert_eq!(c.text("wifi.password"), Some("hunter2"));
    assert_eq!(c.text("deployment"), Some("d1"));
    assert_eq!(c.text("product"), Some("p"));
    assert_eq!(c.get("device").map(<[u8]>::len), Some(8));
    // The credentials file did not outlive the command.
    let left = std::fs::read_dir(std::env::temp_dir())
        .unwrap()
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("fid-provision-")
        })
        .count();
    assert_eq!(left, 0, "a provision directory was left in the temp dir");

    // `--out` writes the region and runs no tool.
    let out = tmp.path().join("region.bin");
    let _ = std::fs::remove_file(format!("{}.args", rec.display()));
    let o = run_with_path(
        &root,
        &bin,
        &[
            "provision",
            "c",
            "--deployment",
            "d1",
            "--out",
            out.to_str().unwrap(),
            "--set",
            "wifi.ssid=skola",
            "--set",
            "wifi.password=x",
        ],
    );
    assert!(o.status.success(), "{}", text(&o));
    assert!(out.exists() && !Path::new(&format!("{}.args", rec.display())).exists());
}

/// The runner depends on the platform's own version, which is not published until
/// this one is: build against this checkout.
fn build_against_this_checkout(root: &Path) {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    std::fs::create_dir_all(root.join(".cargo")).unwrap();
    std::fs::write(
        root.join(".cargo/config.toml"),
        format!(
            "[patch.crates-io]\nfiducial-board = {{ path = \"{0}/crates/fiducial-board\" }}\nfiducial-core = {{ path = \"{0}/crates/fiducial-core\" }}\nfiducial-protocol = {{ path = \"{0}/crates/fiducial-protocol\" }}\n",
            repo.display()
        ),
    )
    .unwrap();
}

fn has_target(triple: &str) -> bool {
    Command::new("rustup")
        .args(["+stable", "target", "list", "--installed"])
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .any(|l| l.trim() == triple)
        })
        .unwrap_or(false)
}

#[test]
fn an_esp32_unit_links_a_binary_with_the_boards_nets() {
    if !has_target("riscv32imac-unknown-none-elf") {
        eprintln!("skipped: riscv32imac-unknown-none-elf is not installed");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = product(tmp.path());
    // The node's board wires a net to a pin: D4 is GPIO22 on the XIAO.
    std::fs::write(
        root.join("hardware/c6.toml"),
        "[board]\nkind = \"modules\"\nmcu = \"mcu\"\n\n[[module]]\nid = \"mcu\"\npart = \"seeed-xiao-esp32c6\"\n\n\
         [[wire]]\nnet = \"valve\"\nuse = \"output\"\nends = [\"mcu.D4\", \"mcu.GND\"]\n\n\
         [[wire]]\nnet = \"light\"\nuse = \"analog-in\"\nends = [\"mcu.D0\", \"mcu.GND\"]\n",
    )
    .unwrap();

    let out = run(&root, &["build", "d"]);
    let t = text(&out);
    assert!(out.status.success(), "{t}");
    assert!(t.contains("✓ example-esp32c6-seeed-xiao-esp32c6"), "{t}");

    let ws = root.join("firmware/.build/rustup-stable");
    let unit = ws.join("example-esp32c6-seeed-xiao-esp32c6");
    let board_rs = std::fs::read_to_string(unit.join("src/board.rs")).unwrap();
    // The analog net is a typed pin on the first ADC, enabled once with calibration.
    assert!(
        board_rs.contains("config\n            .enable_pin_with_cal::<_, Cal>(")
            && board_rs.contains("Channel::G0(p)"),
        "{board_rs}"
    );
    assert!(
        board_rs.contains("pub const CHANNELS: usize = 1;"),
        "{board_rs}"
    );
    let unit_rs = std::fs::read_to_string(unit.join("src/unit.rs")).unwrap();
    assert!(
        unit_rs
            .contains("Net { name: \"valve\", usage: Usage::Output, pin: \"D4\", gpio: Some(22) }"),
        "{unit_rs}"
    );
    let cfg = std::fs::read_to_string(ws.join(".cargo/config.toml")).unwrap();
    assert!(cfg.contains("riscv32imac-unknown-none-elf"), "{cfg}");
    // A binary, not a library: it is an ELF, and the build said whether it fits.
    let elf =
        ws.join("target/riscv32imac-unknown-none-elf/release/example-esp32c6-seeed-xiao-esp32c6");
    let bytes = std::fs::read(&elf).unwrap_or_else(|_| panic!("no {}", elf.display()));
    assert_eq!(&bytes[..4], b"\x7FELF");
}

/// A node on a bus with `discovery` carries the radio, the IP stack and TLS; one
/// with no link does not. Built here for the C6, where the toolchain is a target.
#[test]
fn an_esp32_unit_on_a_bus_links_the_radio_and_the_tls_stack() {
    if !has_target("riscv32imac-unknown-none-elf") {
        eprintln!("skipped: riscv32imac-unknown-none-elf is not installed");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = product(tmp.path());
    std::fs::write(
        root.join("hardware/c6.toml"),
        "[board]\nkind = \"modules\"\nmcu = \"mcu\"\n\n[[module]]\nid = \"mcu\"\npart = \"seeed-xiao-esp32c6\"\n\n\
         [[wire]]\nnet = \"valve\"\nuse = \"output\"\nends = [\"mcu.D4\", \"mcu.GND\"]\n\n\
         [[wire]]\nnet = \"light\"\nuse = \"analog-in\"\nends = [\"mcu.D0\", \"mcu.GND\"]\n",
    )
    .unwrap();
    std::fs::write(
        root.join("topology.toml"),
        "[[system]]\nid = \"site\"\nnodes = [\"d\", \"srv\"]\n\n\
         [[node]]\nid = \"d\"\nkind = \"mcu\"\nfirmware = \"example\"\nhardware = \"hardware/c6.toml\"\ninterfaces = [\"wifi\"]\n\n\
         [[node]]\nid = \"srv\"\nkind = \"host\"\ntarget = \"aarch64-unknown-linux-gnu\"\napps = [\"server\"]\ninterfaces = [\"eth0\"]\n\n\
         [[bus]]\nid = \"lan\"\ntype = \"ip\"\nprotocol = \"mqtt\"\ntls = true\nbroker = \"srv\"\n\
         discovery = [\"address\", \"mdns\", \"last-known\"]\naddress = \"10.42.0.1:8883\"\nconnect = [\"d.wifi\", \"srv.eth0\"]\n",
    )
    .unwrap();

    let out = run(&root, &["build", "d"]);
    let t = text(&out);
    assert!(out.status.success(), "{t}");
    let unit = root.join("firmware/.build/rustup-stable/example-esp32c6-seeed-xiao-esp32c6");
    assert!(unit.join("src/network.rs").exists(), "{t}");
    let m = std::fs::read_to_string(unit.join("Cargo.toml")).unwrap();
    assert!(m.contains("esp-radio") && m.contains("embedded-tls"), "{m}");
    let main = std::fs::read_to_string(unit.join("src/main.rs")).unwrap();
    assert!(
        main.contains("mod network;") && main.contains("heap_allocator"),
        "{main}"
    );
}

/// The `esp-idf` runtime builds ESP-IDF itself, which is a download of a gigabyte
/// and a pinned toolchain, so it runs only where `FIDUCIAL_IDF` is set (the CI job
/// that has them, or a machine that does). `IDF_PATH` may point at an unpacked
/// release; without it the build fetches one.
#[test]
fn an_esp_idf_unit_links_a_std_binary_with_the_boards_nets() {
    if std::env::var_os("FIDUCIAL_IDF").is_none() {
        eprintln!("skipped: FIDUCIAL_IDF is not set");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = product(tmp.path());
    std::fs::write(
        root.join("hardware/c6.toml"),
        "[board]\nkind = \"modules\"\nmcu = \"mcu\"\n\n[[module]]\nid = \"mcu\"\npart = \"seeed-xiao-esp32c6\"\n\n\
         [[wire]]\nnet = \"valve\"\nuse = \"output\"\nends = [\"mcu.D4\", \"mcu.GND\"]\n\n\
         [[wire]]\nnet = \"light\"\nuse = \"analog-in\"\nends = [\"mcu.D0\", \"mcu.GND\"]\n",
    )
    .unwrap();
    std::fs::write(
        root.join("topology.toml"),
        "[[system]]\nid = \"site\"\nnodes = [\"d\"]\n\n[[node]]\nid = \"d\"\nkind = \"mcu\"\nruntime = \"esp-idf\"\nfirmware = \"example\"\nhardware = \"hardware/c6.toml\"\ninterfaces = []\n",
    )
    .unwrap();

    let out = run(&root, &["build", "d"]);
    let t = text(&out);
    assert!(out.status.success(), "{t}");
    assert!(
        t.contains("✓ example-esp32c6-seeed-xiao-esp32c6 (riscv32imac-esp-espidf)"),
        "{t}"
    );

    let ws = root.join("firmware/.build/rustup-1.100.1-std-panic_abort-std");
    let unit = ws.join("example-esp32c6-seeed-xiao-esp32c6");
    let board_rs = std::fs::read_to_string(unit.join("src/board.rs")).unwrap();
    assert!(board_rs.contains("pins.gpio0"), "{board_rs}");
    let cfg = std::fs::read_to_string(ws.join(".cargo/config.toml")).unwrap();
    assert!(cfg.contains("linker = \"ldproxy\""), "{cfg}");
    let elf = ws.join("target/example-esp32c6-seeed-xiao-esp32c6/riscv32imac-esp-espidf/release/example-esp32c6-seeed-xiao-esp32c6");
    let bytes = std::fs::read(&elf).unwrap_or_else(|_| panic!("no {}", elf.display()));
    assert_eq!(&bytes[..4], b"\x7FELF");
}

/// The ESP32-S3 is Xtensa, which only `espup` installs: this runs where it is,
/// and is skipped where it is not (the CI job that installs it runs it).
#[test]
fn an_esp32s3_unit_links_when_the_xtensa_toolchain_is_installed() {
    let have = Command::new("rustup")
        .args(["toolchain", "list"])
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .any(|l| l.starts_with("esp"))
        })
        .unwrap_or(false);
    if !have {
        eprintln!("skipped: no `esp` toolchain (espup install)");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = product(tmp.path());
    std::fs::write(
        root.join("hardware/s3.toml"),
        "[board]\nkind = \"modules\"\nmcu = \"mcu\"\n\n[[module]]\nid = \"mcu\"\npart = \"esp32-s3-devkitc-1\"\n\n\
         [[wire]]\nnet = \"valve\"\nuse = \"output\"\nends = [\"mcu.GPIO5\", \"mcu.GND\"]\n",
    )
    .unwrap();
    let out = run(&root, &["build", "c"]);
    let t = text(&out);
    assert!(out.status.success(), "{t}");
    assert!(t.contains("✓ example-esp32s3-esp32-s3-devkitc-1"), "{t}");
}

#[test]
fn an_stm32_unit_links_a_binary_with_its_analog_and_digital_nets() {
    if !has_target("thumbv7em-none-eabihf") {
        eprintln!("skipped: thumbv7em-none-eabihf is not installed");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = product(tmp.path());
    std::fs::write(
        root.join("hardware/f4.toml"),
        "[board]\nkind = \"modules\"\nmcu = \"mcu\"\n\n[[module]]\nid = \"mcu\"\npart = \"nucleo-f401re\"\n\n\
         [[wire]]\nnet = \"led\"\nuse = \"output\"\nends = [\"mcu.D13\", \"mcu.GND\"]\n\n\
         [[wire]]\nnet = \"light\"\nuse = \"analog-in\"\nends = [\"mcu.A3\", \"mcu.GND\"]\n",
    )
    .unwrap();
    std::fs::write(
        root.join("topology.toml"),
        "[[system]]\nid = \"site\"\nnodes = [\"e\"]\n\n[[node]]\nid = \"e\"\nkind = \"mcu\"\nruntime = \"embassy\"\nfirmware = \"example\"\nhardware = \"hardware/f4.toml\"\ninterfaces = []\n",
    )
    .unwrap();

    let out = run(&root, &["build", "e"]);
    let t = text(&out);
    assert!(out.status.success(), "{t}");
    assert!(t.contains("✓ example-stm32f401-nucleo-f401re"), "{t}");

    let ws = root.join("firmware/.build/rustup-stable");
    let unit = ws.join("example-stm32f401-nucleo-f401re");
    // PB0 is gpio 16, the ADC1 channel the board's A3 reaches.
    let board_rs = std::fs::read_to_string(unit.join("src/board.rs")).unwrap();
    assert!(board_rs.contains("peripherals::PB0::steal()"), "{board_rs}");
    assert!(
        board_rs.contains("pub const CHANNELS: usize = 1;"),
        "{board_rs}"
    );
    // The image may take the first 128 KiB: the next two sectors are the storage.
    let memory = std::fs::read_to_string(unit.join("memory.x")).unwrap();
    assert!(
        memory.contains("LENGTH = 0x20000") && memory.contains("LENGTH = 96K"),
        "{memory}"
    );
    let elf = ws.join("target/thumbv7em-none-eabihf/release/example-stm32f401-nucleo-f401re");
    assert!(elf.exists(), "no {}", elf.display());
}
