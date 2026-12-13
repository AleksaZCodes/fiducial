//! The firmware CI workflow, derived from the build matrix.
//!
//! `fid build --matrix` says which toolchains a product's firmware needs and
//! which units each builds. A workflow someone wrote by hand to install those
//! toolchains goes stale the day a node changes target or runtime, and nobody
//! sees it until a build fails in CI on a machine that has none of them. So
//! the workflow is derived from the same groups `fid build` runs, and
//! `fid derive --check` fails when it is out of date.
//!
//! One job per toolchain group, because a group is what shares an installed
//! toolchain. A job installs `fid` the way the product's own CI does, installs
//! what the group's runtimes need on the host, and builds each unit by the
//! node that runs it. `fid build --setup` installs the Rust toolchain itself.

use std::path::Path;

use anyhow::Result;

use crate::firmware::{self, Group};
use crate::topology;

pub const OUTPUT: &str = ".github/workflows/firmware.yml";

/// The linker for the `esp-idf` runtime's triples. Pinned: it is a binary that
/// is compiled in the job, and a new release must not change a build.
const LDPROXY: &str = "0.3.5";
/// The tool that installs the Xtensa toolchain. Pinned for the same reason.
const ESPUP: &str = "0.15.0";

/// The groups the workflow builds; none when the product declares no topology
/// or no node runs a firmware program on a board.
pub fn groups(root: &Path) -> Result<Vec<Group>> {
    if !root.join(topology::DECLARATION).exists() {
        return Ok(Vec::new());
    }
    Ok(firmware::plan(root)?.0)
}

fn needs_idf(g: &Group) -> bool {
    g.units.iter().any(|u| u.runtime == "esp-idf")
}

/// A name GitHub accepts as a job id.
fn job_id(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

pub fn render(groups: &[Group], version: &str) -> String {
    let mut s = String::new();
    s.push_str(HEADER);
    s.push_str("jobs:\n");
    for g in groups {
        s.push_str(&job(g, version));
    }
    s
}

fn job(g: &Group, version: &str) -> String {
    let id = job_id(&g.name);
    let mut s = format!(
        "  {id}:\n    name: firmware ({})\n    runs-on: ubuntu-latest\n    timeout-minutes: 90\n    env:\n      FID_VERSION: \"{version}\"\n    steps:\n      - uses: actions/checkout@v4\n\n",
        g.name
    );
    s.push_str(INSTALL_FID);
    let mut apt: Vec<&str> = vec!["libudev-dev"];
    if needs_idf(g) {
        // ESP-IDF builds itself with CMake and Ninja, and flashes through libusb.
        apt.extend(["cmake", "ninja-build", "python3-venv", "libusb-1.0-0"]);
    }
    s.push_str(&format!(
        "      - name: Install host tools\n        run: sudo apt-get update && sudo apt-get install -y {}\n\n",
        apt.join(" ")
    ));
    if needs_idf(g) {
        s.push_str(&format!(
            "      - name: Install the linker the esp-idf runtime names\n        run: cargo install ldproxy --locked --version {LDPROXY}\n\n"
        ));
    }
    let xtensa = g.installer == "espup";
    if xtensa {
        s.push_str(&format!(
            "      - name: Install the Xtensa toolchain\n        run: |\n          cargo install espup --locked --version {ESPUP}\n          espup install --export-file \"$HOME/export-esp.sh\"\n\n"
        ));
    }
    s.push_str("      - name: Build the units\n        run: |\n");
    if xtensa {
        s.push_str("          . \"$HOME/export-esp.sh\"\n");
    }
    for u in &g.units {
        // A unit is built by the node that runs it: `fid build <node>`.
        let by = u.nodes.first().map(String::as_str).unwrap_or(&u.program);
        s.push_str(&format!("          fid build --setup {by}\n"));
    }
    s.push('\n');
    s
}

const HEADER: &str = "\
# Derived by `fid derive` from topology.toml and the target rows — do not edit.
#
# One job per toolchain group `fid build --matrix` reports, so a node that
# changes target or runtime changes this file and `fid derive --check` says so.
# The Rust toolchain is installed by `fid build --setup`; what is installed
# here is what Rust cannot install for itself.

name: Firmware

on:
  pull_request:
    paths:
      - \"firmware/**\"
      - \"topology.toml\"
      - \"hardware/**\"
  workflow_dispatch:

concurrency:
  group: firmware-${{ github.ref }}
  cancel-in-progress: true

permissions:
  contents: read

";

// A `\` at the end of a line also skips the next line's indentation, so the
// first line's first space is escaped to keep the step inside its list.
const INSTALL_FID: &str = "\
\x20     - name: Install fid
        run: |
          asset=\"fid-${FID_VERSION}-x86_64-unknown-linux-gnu.tar.gz\"
          url=\"https://github.com/AleksaZCodes/fiducial/releases/download/v${FID_VERSION}/${asset}\"
          if curl -fsSL \"$url\" -o \"$asset\" && curl -fsSL \"$url.sha256\" -o \"$asset.sha256\" \\
            && [ \"$(cut -d' ' -f1 \"$asset.sha256\")\" = \"$(sha256sum \"$asset\" | cut -d' ' -f1)\" ]; then
            mkdir -p \"$HOME/.local/bin\"
            tar -xzf \"$asset\" -C \"$HOME/.local/bin\" fid
            rm -f \"$asset\" \"$asset.sha256\"
            echo \"$HOME/.local/bin\" >> \"$GITHUB_PATH\"
          else
            cargo install fiducial-cli --version \"${FID_VERSION}\" --locked
          fi

";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::firmware::Unit;

    fn unit(runtime: &str, node: &str) -> Unit {
        Unit {
            name: format!("p-t-b-{node}"),
            program: "p".into(),
            runtime: runtime.into(),
            target: "t".into(),
            board: "b".into(),
            nodes: vec![node.into()],
            nets: vec![],
            ways: vec![],
            buses: vec![],
        }
    }

    fn group(installer: &str, units: Vec<Unit>) -> Group {
        Group {
            name: format!("{installer}-g"),
            installer: installer.into(),
            channel: "stable".into(),
            build_std: vec![],
            components: vec![],
            triples: vec![],
            units,
        }
    }

    #[test]
    fn a_job_per_group_builds_each_unit_by_its_node() {
        let y = render(
            &[
                group("rustup", vec![unit("embassy", "a"), unit("embassy", "b")]),
                group("espup", vec![unit("embassy", "c")]),
            ],
            "1.2.3",
        );
        assert!(y.contains("  rustup-g:\n"));
        assert!(y.contains("  espup-g:\n"));
        assert!(y.contains("fid build --setup a\n"));
        assert!(y.contains("fid build --setup b\n"));
        assert!(y.contains("FID_VERSION: \"1.2.3\""));
        // Only the Xtensa group installs espup and sources its environment.
        assert_eq!(y.matches("espup install").count(), 1);
        assert_eq!(y.matches("export-esp.sh\"\n          fid").count(), 1);
    }

    #[test]
    fn every_step_is_indented_under_its_job() {
        // A list item at column 0 ends the job's `steps` and the file no longer
        // parses as a workflow (GitHub then shows a failed run with no jobs).
        for y in [
            render(&[group("rustup", vec![unit("embassy", "a")])], "1"),
            render(&[group("espup", vec![unit("esp-idf", "a")])], "1"),
        ] {
            for line in y.lines() {
                assert!(!line.starts_with("- "), "unindented list item: {line}");
            }
            assert!(y.contains("\n      - name: Install fid\n"));
        }
    }

    #[test]
    fn only_the_std_runtime_pulls_in_the_idf_host_tools() {
        let embassy = render(&[group("rustup", vec![unit("embassy", "a")])], "1");
        assert!(!embassy.contains("cmake") && !embassy.contains("ldproxy"));
        let idf = render(&[group("rustup", vec![unit("esp-idf", "a")])], "1");
        assert!(idf.contains("cmake ninja-build") && idf.contains("ldproxy"));
    }
}
