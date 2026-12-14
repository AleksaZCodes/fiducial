//! `fid flash`, `fid monitor`, `fid provision` — a node on a real board.
//!
//! The target's row says which tool serves the board's connection; this builds
//! the command from it and runs it. `--dry-run` prints the command instead.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};

use crate::config::Config;
use crate::firmware::{self, Unit};
use crate::flash::{self, Action, Vars};
use crate::targets::Target;

pub struct Common<'a> {
    pub node: &'a str,
    pub port: Option<String>,
    pub binary: Option<String>,
    pub dry_run: bool,
    /// Program features, for the build that `flash` runs first.
    pub features: Vec<String>,
}

pub struct ProvisionOptions<'a> {
    pub common: Common<'a>,
    pub deployment: Option<String>,
    pub set: Vec<String>,
    pub file: Vec<String>,
    pub out: Option<String>,
}

/// What a node runs on: its unit, its target row and how the board connects.
struct Resolved {
    root: PathBuf,
    unit: Unit,
    group: String,
    target: Target,
    connection: String,
    topology: crate::topology::Topology,
}

fn resolve(node: &str) -> Result<Resolved> {
    let cwd = std::env::current_dir().context("getting current directory")?;
    let root = Config::find_root(&cwd)?;
    let (groups, targets) = firmware::plan(&root)?;
    let Some((g, u)) = groups
        .iter()
        .flat_map(|g| g.units.iter().map(move |u| (g, u)))
        .find(|(_, u)| u.nodes.iter().any(|n| n == node))
    else {
        bail!("`{node}` is not a node that runs a firmware program on a board (`fid build --list` shows them)");
    };
    let mods = crate::modules::library(&root)?;
    let connection = mods
        .get(&u.board)
        .and_then(|m| m.connection.clone())
        .with_context(|| {
            format!(
                "board `{}` says no `connection`: it must, to be flashed",
                u.board
            )
        })?;
    let topology = crate::topology::load(&root, crate::topology::DECLARATION)?;
    Ok(Resolved {
        group: g.name.clone(),
        unit: u.clone(),
        target: targets[&u.target].clone(),
        root,
        connection,
        topology,
    })
}

/// The linked image: where `fid build` leaves it, unless one is given.
fn binary_of(r: &Resolved, given: &Option<String>) -> Option<String> {
    given.clone().or_else(|| {
        let p = r
            .root
            .join(firmware::BUILD_DIR)
            .join(&r.group)
            .join("target")
            .join(&r.target.toolchain_for(&r.unit.runtime).triple)
            .join("release")
            .join(&r.unit.name);
        p.exists().then(|| p.display().to_string())
    })
}

/// The partition table the target lays its flash out with, written to a file the
/// flasher can read; the same text `fid build` writes next to the unit, because
/// both are a function of the target's row.
fn partitions_of(r: &Resolved) -> Option<(String, std::path::PathBuf)> {
    let csv = firmware::render_partitions(&r.target)?;
    let dir = tempfile_dir().ok()?;
    let path = dir.join(firmware::PARTITIONS_FILE);
    std::fs::write(&path, csv).ok()?;
    Some((path.display().to_string(), dir))
}

fn run_tool(tool: &str, args: &[String], dry: bool) -> Result<()> {
    println!("  $ {tool} {}", args.join(" "));
    if dry {
        return Ok(());
    }
    let status = Command::new(tool).args(args).status().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            anyhow::anyhow!(
                "`{tool}` is not installed on this machine (see its project's install page)"
            )
        } else {
            anyhow::anyhow!("running {tool}: {e}")
        }
    })?;
    if !status.success() {
        bail!("{tool} failed ({status})");
    }
    Ok(())
}

pub fn flash(c: Common) -> Result<()> {
    let r = resolve(c.node)?;
    println!(
        "✦ fid flash {} — unit {} on {} via {}",
        c.node, r.unit.name, r.unit.board, r.connection
    );
    let binary = match &c.binary {
        Some(b) => Some(b.clone()),
        None => {
            // Build first, as the unit says: then look for the image.
            crate::commands::build::run(crate::commands::build::Options {
                what: Some(c.node),
                list: false,
                matrix: false,
                check: false,
                setup: false,
                features: c.features.clone(),
            })?;
            binary_of(&r, &None)
        }
    };
    let Some(binary) = binary else {
        bail!(
            "`fid build` left no linked image for unit {}: its runtime has no bring-up for this chip yet, so the runner is a library. Pass an image with --binary",
            r.unit.name
        );
    };
    let table = partitions_of(&r);
    let vars = Vars {
        port: c.port,
        binary: Some(binary),
        file: None,
        partitions: table.as_ref().map(|(p, _)| p.clone()),
    };
    let result = flash::command(&r.target, &r.connection, Action::Flash, &vars)
        .and_then(|(tool, args)| run_tool(&tool, &args, c.dry_run));
    if let Some((_, dir)) = table {
        let _ = std::fs::remove_dir_all(dir);
    }
    result
}

pub fn monitor(c: Common) -> Result<()> {
    let r = resolve(c.node)?;
    println!(
        "✦ fid monitor {} — {} via {}",
        c.node, r.unit.board, r.connection
    );
    let vars = Vars {
        port: c.port,
        binary: binary_of(&r, &c.binary),
        file: None,
        partitions: None,
    };
    let (tool, args) = flash::command(&r.target, &r.connection, Action::Monitor, &vars)?;
    run_tool(&tool, &args, c.dry_run)
}

pub fn provision(o: ProvisionOptions) -> Result<()> {
    let c = &o.common;
    let r = resolve(c.node)?;
    let node = r
        .topology
        .node
        .iter()
        .find(|n| n.id == c.node)
        .context("node vanished from the topology")?;
    let region = r
        .target
        .config
        .as_ref()
        .with_context(|| format!("target `{}` has no config region", r.target.id))?;
    let radios = r.target.facts.radios.iter().map(String::as_str).collect();
    let needs = flash::needs(&r.topology, node, &radios);
    let given = flash::gather(&needs, &o.set, &o.file, &|k| std::env::var(k).ok())?;

    let cfg = Config::load(&r.root.join(crate::config::CONFIG_FILE))?;
    let deployment = o
        .deployment
        .clone()
        .unwrap_or_else(|| crate::compose::deployment_of(&cfg));
    let mut entries: Vec<(String, Vec<u8>)> = vec![
        (
            fiducial_board::config::KEY_DEVICE.into(),
            flash::device_id(&deployment, c.node).to_vec(),
        ),
        (
            fiducial_board::config::KEY_PRODUCT.into(),
            cfg.product.name.clone().into_bytes(),
        ),
        (
            fiducial_board::config::KEY_DEPLOYMENT.into(),
            deployment.clone().into_bytes(),
        ),
        (
            fiducial_board::config::KEY_NODE.into(),
            c.node.as_bytes().to_vec(),
        ),
    ];
    for n in &needs {
        entries.push((n.key.clone(), given[&n.key].clone()));
    }
    entries.extend(discovery_entries(&cfg, &r.topology, node)?);
    let bytes = flash::region_bytes(&entries, region.size)?;
    println!(
        "✦ fid provision {} — {} value(s), {} byte region at 0x{:X}",
        c.node,
        entries.len(),
        bytes.len(),
        region.flash_base + region.offset
    );
    if let Some(out) = &o.out {
        std::fs::write(out, &bytes)?;
        println!("  wrote {out} (it holds credentials: keep it out of the repository)");
        return Ok(());
    }

    // The region holds credentials, so it lives in a private file only as long
    // as the tool needs it.
    let dir = tempfile_dir()?;
    let path = dir.join("config.bin");
    write_private(&path, &bytes)?;
    let vars = Vars {
        port: c.port.clone(),
        binary: None,
        file: Some(path.display().to_string()),
        partitions: None,
    };
    let result = flash::command(&r.target, &r.connection, Action::Provision, &vars)
        .and_then(|(tool, args)| run_tool(&tool, &args, c.dry_run));
    let _ = std::fs::remove_dir_all(&dir);
    result
}

/// What a node needs to find its broker by name: the ways, in order, and the
/// names they use. Derived from the declaration, so nothing is typed twice;
/// an address only when the declaration states one for the `address` way.
fn discovery_entries(
    cfg: &Config,
    t: &crate::topology::Topology,
    node: &crate::topology::Node,
) -> Result<Vec<(String, Vec<u8>)>> {
    let mut v = Vec::new();
    if cfg.adapters.get("deploy") != Some("compose") {
        return Ok(v);
    }
    let plan = crate::compose::plan(cfg, Some(t))?;
    let Some(d) = plan.discovery.as_ref() else {
        return Ok(v);
    };
    let joins = t.bus.iter().any(|b| {
        b.id == d.bus
            && b.connect.iter().any(|e| {
                e.split_once('.')
                    .is_some_and(|(n, i)| n == node.id && node.interfaces.iter().any(|x| x == i))
            })
    });
    if joins {
        v.push((
            format!("mqtt.{}.discovery", d.bus),
            d.order.join(",").into_bytes(),
        ));
        if let Some(m) = &d.mdns {
            v.push((format!("mqtt.{}.mdns", d.bus), m.clone().into_bytes()));
        }
        if !d.dns.is_empty() {
            v.push((format!("mqtt.{}.dns", d.bus), d.dns.join(",").into_bytes()));
        }
        v.push((
            format!("mqtt.{}.port", d.bus),
            d.broker_port.to_string().into_bytes(),
        ));
        if let Some(a) = &d.address {
            v.push((format!("mqtt.{}.address", d.bus), a.clone().into_bytes()));
        }
        if let Some(u) = &d.public {
            v.push((format!("mqtt.{}.public", d.bus), u.clone().into_bytes()));
        }
    }
    Ok(v)
}

fn tempfile_dir() -> Result<PathBuf> {
    let d = std::env::temp_dir().join(format!("fid-provision-{}", std::process::id()));
    std::fs::create_dir_all(&d)?;
    Ok(d)
}

fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        f.write_all(bytes)?;
        Ok(())
    }
    #[cfg(not(unix))]
    {
        std::fs::write(path, bytes)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOPO: &str = r#"
[[system]]
id = "s"
nodes = ["c", "srv"]

[[node]]
id = "c"
kind = "mcu"
interfaces = ["wifi"]

[[node]]
id = "srv"
kind = "host"
interfaces = ["eth0"]

[[bus]]
id = "lan"
type = "ip"
protocol = "mqtt"
tls = true
broker = "srv"
discovery = ["mdns", "last-known"]
connect = ["c.wifi", "srv.eth0"]
"#;

    fn cfg() -> Config {
        toml::from_str(
            "[product]\nname = \"noark\"\nversion = \"0.1.0\"\n\n[adapters]\ndeploy = \"compose\"\n",
        )
        .unwrap()
    }

    #[test]
    fn a_node_is_given_the_address_and_public_targets_a_declaration_states() {
        let topo = TOPO.replace(
            "discovery = [\"mdns\", \"last-known\"]",
            "discovery = [\"address\", \"mdns\", \"public\"]\naddress = \"10.42.0.1:8883\"\npublic = \"main\"",
        );
        let t: crate::topology::Topology = toml::from_str(&topo).unwrap();
        let node = t.node.iter().find(|n| n.id == "c").unwrap();
        let c: Config = toml::from_str(
            "[product]\nname = \"noark\"\nversion = \"0.1.0\"\n\n[adapters]\ndeploy = \"compose\"\ntunnel = \"cloudflare\"\n\n[hosts.main]\nname = \"pi.example.org\"\nreach = \"public\"\n\n[apps.web]\nframework = \"astro\"\n\n[apps.web.deploy]\nstatic_dir = \"dist\"\n\n[[mounts]]\nhost = \"main\"\npath = \"/\"\napp = \"web\"\n",
        )
        .unwrap();
        let e = discovery_entries(&c, &t, node).unwrap();
        let get = |k: &str| {
            e.iter()
                .find(|(key, _)| key == k)
                .map(|(_, v)| String::from_utf8(v.clone()).unwrap())
        };
        assert_eq!(
            get("mqtt.lan.discovery").as_deref(),
            Some("address,mdns,public")
        );
        assert_eq!(get("mqtt.lan.address").as_deref(), Some("10.42.0.1:8883"));
        assert_eq!(
            get("mqtt.lan.public").as_deref(),
            Some("wss://pi.example.org/mqtt")
        );
    }

    #[test]
    fn a_node_is_given_the_ways_and_the_names_never_an_address() {
        let t: crate::topology::Topology = toml::from_str(TOPO).unwrap();
        let node = t.node.iter().find(|n| n.id == "c").unwrap();
        let e = discovery_entries(&cfg(), &t, node).unwrap();
        let get = |k: &str| {
            e.iter()
                .find(|(key, _)| key == k)
                .map(|(_, v)| String::from_utf8(v.clone()).unwrap())
        };
        assert_eq!(
            get("mqtt.lan.discovery").as_deref(),
            Some("mdns,last-known")
        );
        assert_eq!(get("mqtt.lan.mdns").as_deref(), Some("noark.local"));
        assert!(get("mqtt.lan.dns").is_none());
        // The broker's name is derived, so it is not asked for.
        let needs = flash::needs(&t, node, &["wifi"].into_iter().collect());
        assert!(!needs.iter().any(|n| n.key == "mqtt.lan.broker"));
        assert!(needs.iter().any(|n| n.key == "mqtt.lan.ca"));
    }
}
