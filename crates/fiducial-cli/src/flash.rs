//! Flash, monitor and provision: what a node needs on a real board, as data.
//!
//! A board connects one way (`native-usb`, `uart-bridge`, `swd`); the target's
//! row says which tool serves that connection and with which arguments. Nothing
//! here names a chip or a tool: it expands the row's templates, and derives what
//! a node must be given from its interfaces and buses.
//!
//! See `docs/specs/2026-12-07-one-program-many-targets.md`.

use std::collections::BTreeMap;

use anyhow::{bail, Result};

use crate::targets::{self, Flasher, Target};
use crate::topology::{Node, Topology};

/// What a template's placeholders become.
#[derive(Debug, Default, Clone)]
pub struct Vars {
    pub port: Option<String>,
    pub binary: Option<String>,
    pub file: Option<String>,
    /// The unit's partition table, when its build wrote one.
    pub partitions: Option<String>,
}

/// Which of the three commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Flash,
    Monitor,
    Provision,
}

/// The program and arguments for `action` on a board that connects by
/// `connection`.
pub fn command(
    target: &Target,
    connection: &str,
    action: Action,
    vars: &Vars,
) -> Result<(String, Vec<String>)> {
    let Some(f) = target.flasher.get(connection) else {
        bail!(
            "target `{}` lists no way to flash a board connected by `{connection}` (it has: {})",
            target.id,
            if target.flasher.is_empty() {
                "none".to_string()
            } else {
                target
                    .flasher
                    .keys()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        );
    };
    let template = match action {
        Action::Flash => &f.flash,
        Action::Provision => &f.provision,
        Action::Monitor => f.monitor.as_ref().ok_or_else(|| {
            anyhow::anyhow!(
                "target `{}` carries no log over `{connection}`: connect a probe (`swd`) to read it",
                target.id
            )
        })?,
    };
    let region = target.config.as_ref();
    let mut out = Vec::new();
    for a in template {
        out.push(expand(a, f, region, vars)?);
    }
    Ok((f.tool.clone(), out))
}

fn expand(
    arg: &str,
    f: &Flasher,
    region: Option<&targets::ConfigRegion>,
    v: &Vars,
) -> Result<String> {
    let mut s = arg.to_string();
    for p in targets::placeholders(arg) {
        let value = match p {
            "port" => v
                .port
                .clone()
                .ok_or_else(|| anyhow::anyhow!("this needs a serial port: pass --port"))?,
            "binary" => v
                .binary
                .clone()
                .ok_or_else(|| anyhow::anyhow!("this needs the linked image: pass --binary"))?,
            "file" => v
                .file
                .clone()
                .ok_or_else(|| anyhow::anyhow!("no config file to write"))?,
            "partitions" => v.partitions.clone().ok_or_else(|| {
                anyhow::anyhow!("this target flashes with a partition table derived from its row, and this one has none")
            })?,
            "chip" => f.chip.clone().unwrap_or_default(),
            "offset" => format!("0x{:X}", region.map(|r| r.offset).unwrap_or(0)),
            "address" => format!(
                "0x{:X}",
                region.map(|r| r.flash_base + r.offset).unwrap_or(0)
            ),
            other => bail!("unknown placeholder {{{other}}}"),
        };
        s = s.replace(&format!("{{{p}}}"), &value);
    }
    Ok(s)
}

/// One value a node must be given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Need {
    pub key: String,
    pub what: &'static str,
    /// Read from a file (a certificate) rather than typed.
    pub file: bool,
}

/// What `fid provision` must be given for `node`, derived from its interfaces
/// and the buses it connects to. `device`, `product` and `deployment` are always
/// written; the rest follow from the topology.
pub fn needs(t: &Topology, node: &Node, radios: &std::collections::BTreeSet<&str>) -> Vec<Need> {
    let mut v = Vec::new();
    for i in &node.interfaces {
        if i == "wifi" && radios.contains("wifi") {
            v.push(Need {
                key: "wifi.ssid".into(),
                what: "the Wi-Fi network name",
                file: false,
            });
            v.push(Need {
                key: "wifi.password".into(),
                what: "the Wi-Fi password",
                file: false,
            });
        }
    }
    for b in &t.bus {
        let mine = b.connect.iter().any(|e| {
            e.split_once('.')
                .is_some_and(|(n, i)| n == node.id && node.interfaces.iter().any(|x| x == i))
        });
        if b.kind == "ip" && b.protocol.as_deref() == Some("mqtt") && mine {
            // A bus that declares `discovery` derives the names; one that does
            // not is told the broker's, by hand.
            if b.discovery.is_empty() {
                v.push(Need {
                    key: format!("mqtt.{}.broker", b.id),
                    what: "the broker's name (never an address)",
                    file: false,
                });
            }
            v.push(Need {
                key: format!("mqtt.{}.username", b.id),
                what: "this node's broker user",
                file: false,
            });
            v.push(Need {
                key: format!("mqtt.{}.password", b.id),
                what: "this node's broker password",
                file: false,
            });
            if b.tls {
                v.push(Need {
                    key: format!("mqtt.{}.ca", b.id),
                    what: "the CA certificate (a PEM file)",
                    file: true,
                });
            }
        }
    }
    v
}

/// The environment variable that supplies `key`.
pub fn env_name(key: &str) -> String {
    let k: String = key
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    format!("FID_PROVISION_{k}")
}

/// A device id both sides can recompute: the first 8 bytes of a hash of the
/// deployment and the node.
pub fn device_id(deployment: &str, node: &str) -> [u8; 8] {
    let hex = crate::lock::sha256_hex(format!("{deployment}/{node}").as_bytes());
    let mut id = [0u8; 8];
    for (i, b) in id.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap_or(0);
    }
    id
}

/// The config region, padded with erased flash (`0xFF`) to its full size.
pub fn region_bytes(entries: &[(String, Vec<u8>)], size: u32) -> Result<Vec<u8>> {
    let refs: Vec<(&str, &[u8])> = entries
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_slice()))
        .collect();
    let mut buf = vec![0xFFu8; size as usize];
    fiducial_board::config::encode(&refs, &mut buf)
        .map_err(|e| anyhow::anyhow!("the config region ({size} bytes) cannot hold this: {e:?}"))?;
    Ok(buf)
}

/// `wifi.<n>.ssid` or `wifi.<n>.password` for n 2 to 4: a further network.
fn extra_wifi(k: &str) -> Option<u8> {
    let rest = k.strip_prefix("wifi.")?;
    let (n, field) = rest.split_once('.')?;
    let n: u8 = n.parse().ok()?;
    ((2..=4).contains(&n) && matches!(field, "ssid" | "password")).then_some(n)
}

/// Every supplied value, by key: `--set`, then `--file`, then the environment.
pub fn gather(
    needs: &[Need],
    set: &[String],
    files: &[String],
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut given: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for kv in set {
        let (k, v) = kv
            .split_once('=')
            .ok_or_else(|| anyhow::anyhow!("--set {kv}: expected key=value"))?;
        given.insert(k.to_string(), v.as_bytes().to_vec());
    }
    for kv in files {
        let (k, p) = kv
            .split_once('=')
            .ok_or_else(|| anyhow::anyhow!("--file {kv}: expected key=path"))?;
        let bytes =
            std::fs::read(p).map_err(|e| anyhow::anyhow!("--file {k}: cannot read {p}: {e}"))?;
        given.insert(k.to_string(), bytes);
    }
    for n in needs {
        if !given.contains_key(&n.key) {
            if let Some(v) = env(&env_name(&n.key)) {
                given.insert(n.key.clone(), v.into_bytes());
            }
        }
    }
    // A node with Wi-Fi may know up to four networks: `wifi.ssid` and
    // `wifi.password` are the first, `wifi.<n>.ssid` and `.password` (n 2 to 4)
    // the next, tried in that order. Each is given as a pair.
    let wifi = needs.iter().any(|n| n.key == "wifi.ssid");
    let extra = |k: &str| wifi && extra_wifi(k).is_some();
    for n in 2..=4 {
        let (s, p) = (
            given.contains_key(&format!("wifi.{n}.ssid")),
            given.contains_key(&format!("wifi.{n}.password")),
        );
        if s != p {
            bail!("wifi.{n}.ssid and wifi.{n}.password go together: give both or neither");
        }
    }
    let unknown: Vec<&String> = given
        .keys()
        .filter(|k| !needs.iter().any(|n| &n.key == *k) && !extra(k))
        .collect();
    if !unknown.is_empty() {
        bail!(
            "this node takes no value for {} (it takes: {})",
            unknown
                .iter()
                .map(|k| format!("`{k}`"))
                .collect::<Vec<_>>()
                .join(", "),
            needs
                .iter()
                .map(|n| n.key.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    let missing: Vec<String> = needs
        .iter()
        .filter(|n| !given.contains_key(&n.key))
        .map(|n| {
            format!(
                "  {} — {} ({} {}=…, or ${})",
                n.key,
                n.what,
                if n.file { "--file" } else { "--set" },
                n.key,
                env_name(&n.key)
            )
        })
        .collect();
    if !missing.is_empty() {
        bail!("this node still needs:\n{}", missing.join("\n"));
    }
    Ok(given)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(id: &str) -> Target {
        targets::library(std::path::Path::new("/nonexistent"))
            .unwrap()
            .remove(id)
            .unwrap()
    }

    fn vars() -> Vars {
        Vars {
            port: Some("/dev/ttyACM0".into()),
            binary: Some("img.elf".into()),
            file: Some("cfg.bin".into()),
            partitions: Some("p.csv".into()),
        }
    }

    #[test]
    fn a_connection_picks_the_tool_and_the_templates_fill_in() {
        let (tool, args) =
            command(&target("esp32s3"), "native-usb", Action::Flash, &vars()).unwrap();
        assert_eq!(tool, "espflash");
        assert_eq!(
            args,
            [
                "flash",
                "--port",
                "/dev/ttyACM0",
                "--partition-table",
                "p.csv",
                "img.elf"
            ]
        );
        let (tool, args) =
            command(&target("rp2040"), "native-usb", Action::Provision, &vars()).unwrap();
        assert_eq!(
            (tool.as_str(), args[2].as_str()),
            ("picotool", "0x101FF000")
        );
        let (tool, args) = command(&target("rp2040"), "swd", Action::Flash, &vars()).unwrap();
        assert_eq!(tool, "probe-rs");
        assert_eq!(args, ["download", "--chip", "RP2040", "img.elf"]);
    }

    #[test]
    fn a_table_the_caller_did_not_supply_is_refused_by_name() {
        let mut v = vars();
        v.partitions = None;
        let e = command(&target("esp32s3"), "native-usb", Action::Flash, &v).unwrap_err();
        assert!(e.to_string().contains("derived from its row"), "{e}");
        // A target that does not lay out its flash needs no table.
        assert!(command(&target("rp2040"), "swd", Action::Flash, &v).is_ok());
    }

    #[test]
    fn a_connection_the_target_cannot_use_is_refused_by_name() {
        let e = command(&target("stm32f401"), "native-usb", Action::Flash, &vars())
            .unwrap_err()
            .to_string();
        assert!(e.contains("native-usb") && e.contains("swd"), "{e}");
        let e = command(&target("rp2040"), "native-usb", Action::Monitor, &vars())
            .unwrap_err()
            .to_string();
        assert!(e.contains("no log"), "{e}");
    }

    #[test]
    fn a_missing_value_says_which_flag_gives_it() {
        let e = command(
            &target("esp32s3"),
            "native-usb",
            Action::Flash,
            &Vars::default(),
        )
        .unwrap_err()
        .to_string();
        assert!(e.contains("--port"), "{e}");
    }

    #[test]
    fn every_library_row_is_well_formed() {
        for (id, t) in targets::library(std::path::Path::new("/nonexistent")).unwrap() {
            assert!(t.problems().is_empty(), "{id}: {:?}", t.problems());
        }
    }

    #[test]
    fn a_row_with_a_bad_template_is_named() {
        let mut t = target("rp2040");
        t.flasher.get_mut("swd").unwrap().flash = vec!["download".into(), "{nope}".into()];
        let p = t.problems().join("; ");
        assert!(
            p.contains("unknown placeholder {nope}") && p.contains("{binary}"),
            "{p}"
        );
    }

    #[test]
    fn the_device_id_is_stable_and_differs_by_deployment_and_node() {
        assert_eq!(device_id("a", "n"), device_id("a", "n"));
        assert_ne!(device_id("a", "n"), device_id("b", "n"));
        assert_ne!(device_id("a", "n"), device_id("a", "m"));
    }

    #[test]
    fn values_come_from_flags_files_or_the_environment_and_a_typo_is_refused() {
        let needs = vec![
            Need {
                key: "wifi.ssid".into(),
                what: "x",
                file: false,
            },
            Need {
                key: "wifi.password".into(),
                what: "x",
                file: false,
            },
        ];
        let env = |k: &str| (k == "FID_PROVISION_WIFI_PASSWORD").then(|| "pw".to_string());
        let g = gather(&needs, &["wifi.ssid=net".into()], &[], &env).unwrap();
        assert_eq!(g["wifi.password"], b"pw");
        let e = gather(&needs, &["wifi.ssid=net".into()], &[], &|_| None)
            .unwrap_err()
            .to_string();
        assert!(
            e.contains("wifi.password") && e.contains("FID_PROVISION_WIFI_PASSWORD"),
            "{e}"
        );
        let e = gather(&needs, &["wifi.ssd=net".into()], &[], &env)
            .unwrap_err()
            .to_string();
        assert!(e.contains("`wifi.ssd`"), "{e}");
    }

    #[test]
    fn a_node_takes_up_to_four_wi_fi_networks_in_pairs() {
        let needs = vec![
            Need {
                key: "wifi.ssid".into(),
                what: "x",
                file: false,
            },
            Need {
                key: "wifi.password".into(),
                what: "x",
                file: false,
            },
        ];
        let set = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let g = gather(
            &needs,
            &set(&[
                "wifi.ssid=a",
                "wifi.password=p",
                "wifi.2.ssid=b",
                "wifi.2.password=q",
            ]),
            &[],
            &|_| None,
        )
        .unwrap();
        assert_eq!(g["wifi.2.ssid"], b"b");
        let e = gather(
            &needs,
            &set(&["wifi.ssid=a", "wifi.password=p", "wifi.2.ssid=b"]),
            &[],
            &|_| None,
        )
        .unwrap_err()
        .to_string();
        assert!(e.contains("go together"), "{e}");
        for k in ["wifi.5.ssid=b", "wifi.1.ssid=b", "wifi.2.name=b"] {
            let e = gather(
                &needs,
                &set(&["wifi.ssid=a", "wifi.password=p", k]),
                &[],
                &|_| None,
            )
            .unwrap_err()
            .to_string();
            assert!(e.contains("takes no value"), "{k}: {e}");
        }
        // A node with no Wi-Fi takes none of them.
        let e = gather(
            &[],
            &set(&["wifi.2.ssid=b", "wifi.2.password=q"]),
            &[],
            &|_| None,
        )
        .unwrap_err()
        .to_string();
        assert!(e.contains("takes no value"), "{e}");
    }
}
