//! The `fid-monitoring` pipeline: what a monitoring and control product
//! measures, drives and schedules, declared once.
//!
//! `monitoring.toml` names the points (a measured or switched quantity with a
//! unit, a range and a binding), the rules that read and drive them, the
//! schedules a person edits, and which parameters draw limit lines. It reads
//! `topology.toml` for the nodes and parameters it refers to. Point tables, web
//! types and cards and the readings schema are derived from it. Products that
//! are not monitoring and control (a game controller, a flight controller) do
//! not install it: `topology` alone keeps their nodes, buses, pins and settings
//! consistent.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{bail, Context, Result};
use serde::Deserialize;

use crate::topology::{self, opt_str, Node, Table, Topology, Value};

pub const DECLARATION: &str = "monitoring.toml";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Monitoring {
    #[serde(default)]
    pub point: Vec<Point>,
    #[serde(default)]
    pub rule: Vec<Rule>,
    #[serde(default)]
    pub schedule: Vec<Schedule>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Point {
    pub id: String,
    pub node: String,
    pub kind: PointKind,
    #[serde(default)]
    pub quantity: Option<String>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub range: Option<[f64; 2]>,
    #[serde(default)]
    pub tolerance: Option<String>,
    #[serde(default)]
    pub bus: Option<String>,
    #[serde(default)]
    pub address: Option<u32>,
    #[serde(default)]
    pub adc: Option<String>,
    #[serde(default)]
    pub pin: Option<String>,
    #[serde(default)]
    pub calibration: Option<BTreeMap<String, toml::Value>>,
    #[serde(default)]
    pub net: Option<String>,
    #[serde(default)]
    pub interlock: Option<String>,
    #[serde(default)]
    pub display: bool,
    /// Parameters drawn as limit lines on this point's card.
    #[serde(default)]
    pub limits: Vec<String>,
    /// A derived point: the points it is computed from, on the same node.
    #[serde(default)]
    pub from: Vec<String>,
    /// A derived point: the topology parameters its formula reads.
    #[serde(default)]
    pub parameters: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PointKind {
    Sensor,
    Actuator,
    Contact,
    /// Computed on the node from other points; the formula stays in code.
    Derived,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub id: String,
    pub scope: String,
    pub reads: Vec<String>,
    pub drives: Vec<String>,
    /// The topology parameters this rule reads.
    #[serde(default)]
    pub parameters: Vec<String>,
    #[serde(default)]
    pub doc: String,
    /// The reason codes this rule can give for a decision. Each needs a text
    /// in every locale: `reason.<rule>.<code>`.
    #[serde(default)]
    pub reasons: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Schedule {
    pub id: String,
    pub scope: String,
    pub granularity: String,
    pub default_when_missing: String,
    /// An IANA zone name. Firmware gets the zone's UTC offset rules as a
    /// table, so a node computes local time with no network.
    #[serde(default)]
    pub timezone: Option<String>,
}

impl Monitoring {
    pub fn role<'a>(&self, t: &'a Topology, node: &str) -> Option<&'a str> {
        t.node
            .iter()
            .find(|n| n.id == node)
            .and_then(|n| n.firmware.as_deref())
    }

    pub fn points_of_role(&self, t: &Topology, role: &str) -> Vec<&Point> {
        let Some(node) = t.first_node_of(role) else {
            return Vec::new();
        };
        self.point.iter().filter(|p| p.node == node.id).collect()
    }

    pub fn decides(&self, t: &Topology, point: &str, role: &str) -> Vec<&str> {
        let _ = t;
        self.rule
            .iter()
            .filter(|r| r.scope == role && r.reads.iter().any(|x| x == point))
            .map(|r| r.id.as_str())
            .collect()
    }
}

pub fn load(root: &Path, decl: &str, t: &Topology) -> Result<Monitoring> {
    let raw = std::fs::read_to_string(root.join(decl)).with_context(|| {
        format!("fid-monitoring: cannot read `{decl}` — it is the declaration (`fid add capability monitoring`)")
    })?;
    let m: Monitoring =
        toml::from_str(&raw).with_context(|| format!("fid-monitoring: `{decl}` does not parse"))?;
    let problems = validate(&m, t);
    if !problems.is_empty() {
        bail!(
            "fid-monitoring: `{decl}` does not hold together:\n  {}",
            problems.join("\n  ")
        );
    }
    Ok(m)
}

pub fn validate(m: &Monitoring, t: &Topology) -> Vec<String> {
    let mut out = Vec::new();
    let nodes: BTreeMap<&str, &Node> = t.node.iter().map(|n| (n.id.as_str(), n)).collect();
    let buses: BTreeMap<&str, &topology::Bus> = t.bus.iter().map(|b| (b.id.as_str(), b)).collect();
    let mut ids = BTreeSet::new();
    let mut addresses: BTreeMap<(String, String, u32), String> = BTreeMap::new();
    for p in &m.point {
        if !ids.insert((p.node.as_str(), p.id.as_str())) {
            out.push(format!(
                "point `{}` is declared twice on node `{}`",
                p.id, p.node
            ));
        }
        if !nodes.contains_key(p.node.as_str()) {
            out.push(format!(
                "point `{}`: node `{}` is not declared",
                p.id, p.node
            ));
        }
        if p.kind == PointKind::Derived {
            validate_derived(m, t, p, &mut out);
        } else if !p.from.is_empty() || !p.parameters.is_empty() {
            out.push(format!(
                "point `{}`: `from` and `parameters` belong to a derived point, not a {}",
                p.id,
                kind_name(p.kind)
            ));
        }
        if matches!(p.kind, PointKind::Sensor | PointKind::Derived) {
            let what = kind_name(p.kind);
            match &p.unit {
                None => out.push(format!(
                    "point `{}`: a {what} has a unit — a physical fact is never a bare number",
                    p.id
                )),
                Some(u) if !t.knows_unit(u) => out.push(format!(
                    "point `{}`: unit `{u}` is not one this platform knows ({}) — declare it with [[unit]]",
                    p.id,
                    t.known_units().join(", ")
                )),
                _ => {}
            }
            match p.range {
                None => out.push(format!("point `{}`: a {what} has a range", p.id)),
                Some([lo, hi]) if lo >= hi => {
                    out.push(format!("point `{}`: range [{lo}, {hi}] is empty", p.id))
                }
                _ => {}
            }
            if let (Some(tol), Some(unit)) = (&p.tolerance, &p.unit) {
                let ok = tol
                    .split_once(' ')
                    .is_some_and(|(n, u)| n.parse::<f64>().is_ok_and(|v| v > 0.0) && u == unit);
                if !ok {
                    out.push(format!(
                        "point `{}`: tolerance `{tol}` is not `<positive number> {unit}`",
                        p.id
                    ));
                }
            }
            if p.kind == PointKind::Sensor
                && p.bus.is_none()
                && p.adc.is_none()
                && p.pin.is_none()
                && p.net.is_none()
            {
                out.push(format!(
                    "point `{}`: a sensor is bound to a bus, an ADC channel, a pin or an analog net",
                    p.id
                ));
            }
        }
        if matches!(p.kind, PointKind::Actuator | PointKind::Contact)
            && p.net.is_none()
            && p.pin.is_none()
        {
            out.push(format!(
                "point `{}`: an {} is bound to a net or a pin",
                p.id,
                kind_name(p.kind)
            ));
        }
        if let Some(bus) = &p.bus {
            match buses.get(bus.as_str()) {
                None => out.push(format!("point `{}`: bus `{bus}` is not declared", p.id)),
                Some(b) => {
                    if !b
                        .connect
                        .iter()
                        .any(|e| e.split('.').next() == Some(p.node.as_str()))
                    {
                        out.push(format!(
                            "point `{}`: bus `{bus}` does not connect node `{}`",
                            p.id, p.node
                        ));
                    }
                    if let Some(a) = p.address {
                        let key = (p.node.clone(), bus.clone(), a);
                        let quantity = p.quantity.clone().unwrap_or_default();
                        if let Some(other) = addresses.get(&key) {
                            if !shares_device(other, &p.id, m) {
                                out.push(format!(
                                    "point `{}`: address 0x{a:02X} on bus `{bus}` is already `{other}`'s",
                                    p.id
                                ));
                            }
                        } else {
                            addresses.insert(key, p.id.clone());
                        }
                        let _ = quantity;
                    }
                }
            }
        }
        if let Some(il) = &p.interlock {
            if !m.point.iter().any(|q| q.node == p.node && &q.id == il) {
                out.push(format!(
                    "point `{}`: interlock `{il}` is not a point on `{}`",
                    p.id, p.node
                ));
            }
        }
    }

    let roles = t.roles();
    for role in &roles {
        let members: Vec<&Node> = t
            .node
            .iter()
            .filter(|n| n.firmware.as_deref() == Some(role))
            .collect();
        let shape = |n: &Node| -> Vec<String> {
            let mut v: Vec<String> = m
                .point
                .iter()
                .filter(|p| p.node == n.id)
                .map(|p| p.id.clone())
                .collect();
            v.sort();
            v
        };
        if let Some(first) = members.first() {
            for other in &members[1..] {
                if shape(first) != shape(other) {
                    out.push(format!(
                        "nodes `{}` and `{}` share firmware `{role}` but declare different points — one \
                         firmware reads one set of points",
                        first.id, other.id
                    ));
                }
            }
        }
    }

    let rules: BTreeMap<&str, &Rule> = m.rule.iter().map(|r| (r.id.as_str(), r)).collect();
    for r in &m.rule {
        if !roles.contains(&r.scope) {
            out.push(format!(
                "rule `{}`: scope `{}` is no node's firmware",
                r.id, r.scope
            ));
            continue;
        }
        let pts: Vec<&Point> = m.points_of_role(t, &r.scope);
        for input in &r.reads {
            match pts.iter().find(|p| &p.id == input) {
                None => out.push(format!(
                    "rule `{}` reads `{input}`, which is not a point of `{}`",
                    r.id, r.scope
                )),
                Some(p) if p.kind == PointKind::Actuator => out.push(format!(
                    "rule `{}` reads `{input}`, an actuator — a rule reads sensors and contacts",
                    r.id
                )),
                _ => {}
            }
        }
        for output in &r.drives {
            match pts.iter().find(|p| &p.id == output) {
                None => out.push(format!(
                    "rule `{}` drives `{output}`, which is not a point of `{}`",
                    r.id, r.scope
                )),
                Some(p) if p.kind != PointKind::Actuator => out.push(format!(
                    "rule `{}` drives `{output}`, which is not an actuator",
                    r.id
                )),
                _ => {}
            }
        }
        let mut seen_reasons = BTreeSet::new();
        for code in &r.reasons {
            if !crate::protocol::is_snake(code) {
                out.push(format!(
                    "rule `{}`: reason `{code}` must be snake_case",
                    r.id
                ));
            }
            if !seen_reasons.insert(code.as_str()) {
                out.push(format!(
                    "rule `{}`: reason `{code}` is declared twice",
                    r.id
                ));
            }
        }
        for prm in &r.parameters {
            match t.parameter.iter().find(|x| &x.id == prm) {
                None => out.push(format!(
                    "rule `{}` reads parameter `{prm}`, which topology.toml does not declare",
                    r.id
                )),
                Some(x) if x.scope != r.scope => out.push(format!(
                    "rule `{}` runs on `{}` but parameter `{prm}` is scoped `{}`",
                    r.id, r.scope, x.scope
                )),
                _ => {}
            }
        }
    }
    for prm in &t.parameter {
        let by_rule = m.rule.iter().any(|r| r.parameters.contains(&prm.id));
        let by_point = m.point.iter().any(|p| p.parameters.contains(&prm.id));
        if !by_rule && !by_point {
            out.push(format!(
                "parameter `{}` is read by no rule or derived point",
                prm.id
            ));
        }
    }
    for p in &m.point {
        if matches!(p.kind, PointKind::Sensor | PointKind::Derived) {
            let role = m.role(t, &p.node).unwrap_or_default();
            let read = !m.decides(t, &p.id, role).is_empty()
                || m.point
                    .iter()
                    .any(|q| q.node == p.node && q.from.contains(&p.id));
            if !read && !p.display {
                out.push(format!(
                    "point `{}` is read by no rule and not `display = true` — an orphan reading",
                    p.id
                ));
            }
            if read && p.display {
                out.push(format!(
                    "point `{}` is read by a rule and also `display = true` — a reading a rule \
                     uses is always shown; drop `display`",
                    p.id
                ));
            }
        }
        for l in &p.limits {
            let ok = rules
                .values()
                .any(|r| r.reads.contains(&p.id) && r.parameters.contains(l));
            if !ok {
                out.push(format!(
                    "point `{}` draws limit `{l}`, which no rule that reads it uses",
                    p.id
                ));
            }
        }
    }
    for s in &m.schedule {
        if !roles.contains(&s.scope) {
            out.push(format!(
                "schedule `{}`: scope `{}` is no node's firmware",
                s.id, s.scope
            ));
        }
        if !["occupied", "empty"].contains(&s.default_when_missing.as_str()) {
            out.push(format!(
                "schedule `{}`: default_when_missing is `occupied` or `empty`, not `{}`",
                s.id, s.default_when_missing
            ));
        }
        if granularity_min(&s.granularity).is_none() {
            out.push(format!(
                "schedule `{}`: granularity `{}` is not `<n> min` dividing an hour",
                s.id, s.granularity
            ));
        }
        if let Some(zone) = &s.timezone {
            if zone.parse::<chrono_tz::Tz>().is_err() {
                out.push(format!(
                    "schedule `{}`: timezone `{zone}` is not an IANA zone name (for example `Europe/Belgrade`)",
                    s.id
                ));
            }
        }
    }
    out
}

fn validate_derived(m: &Monitoring, t: &Topology, p: &Point, out: &mut Vec<String>) {
    for (key, set) in [
        ("bus", p.bus.is_some()),
        ("address", p.address.is_some()),
        ("adc", p.adc.is_some()),
        ("pin", p.pin.is_some()),
        ("net", p.net.is_some()),
        ("interlock", p.interlock.is_some()),
        ("calibration", p.calibration.is_some()),
    ] {
        if set {
            out.push(format!(
                "point `{}`: a derived point is computed on the node and has no `{key}`",
                p.id
            ));
        }
    }
    if p.from.is_empty() {
        out.push(format!(
            "point `{}`: a derived point names the points it is computed `from`",
            p.id
        ));
    }
    for src in &p.from {
        match m.point.iter().find(|q| q.node == p.node && &q.id == src) {
            None => out.push(format!(
                "point `{}` is derived from `{src}`, which is not a point of `{}`",
                p.id, p.node
            )),
            Some(q) if q.id == p.id => out.push(format!("point `{}` is derived from itself", p.id)),
            Some(q) if q.kind == PointKind::Actuator => out.push(format!(
                "point `{}` is derived from `{src}`, an actuator — a derived point reads sensors, contacts and other derived points",
                p.id
            )),
            _ => {}
        }
    }
    let role = m.role(t, &p.node).unwrap_or_default();
    for prm in &p.parameters {
        match t.parameter.iter().find(|x| &x.id == prm) {
            None => out.push(format!(
                "point `{}` reads parameter `{prm}`, which topology.toml does not declare",
                p.id
            )),
            Some(x) if x.scope != role => out.push(format!(
                "point `{}` runs on `{role}` but parameter `{prm}` is scoped `{}`",
                p.id, x.scope
            )),
            _ => {}
        }
    }
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut stack: Vec<&str> = p
        .from
        .iter()
        .map(String::as_str)
        .filter(|s| *s != p.id)
        .collect();
    while let Some(cur) = stack.pop() {
        if cur == p.id {
            out.push(format!(
                "point `{}` is derived from itself through other derived points — a cycle",
                p.id
            ));
            return;
        }
        if !seen.insert(cur) {
            continue;
        }
        if let Some(q) = m
            .point
            .iter()
            .find(|q| q.node == p.node && q.id == cur && q.kind == PointKind::Derived)
        {
            stack.extend(q.from.iter().map(String::as_str));
        }
    }
}

fn shares_device(a: &str, b: &str, m: &Monitoring) -> bool {
    let q = |id: &str| {
        m.point
            .iter()
            .find(|p| p.id == id)
            .and_then(|p| p.quantity.clone())
    };
    q(a) != q(b)
}

fn kind_name(k: PointKind) -> &'static str {
    match k {
        PointKind::Sensor => "sensor",
        PointKind::Actuator => "actuator",
        PointKind::Contact => "contact",
        PointKind::Derived => "derived",
    }
}

pub fn granularity_min(g: &str) -> Option<u16> {
    let n: u16 = g.trim().strip_suffix("min")?.trim().parse().ok()?;
    (n > 0 && 60 % n == 0).then_some(n)
}

pub fn schedules_table(m: &Monitoring, role: &str) -> Table {
    let zoned = m
        .schedule
        .iter()
        .any(|x| x.scope == role && x.timezone.is_some());
    let entries = m
        .schedule
        .iter()
        .filter(|x| x.scope == role)
        .enumerate()
        .map(|(i, x)| {
            let mut fields = vec![
                ("id", Value::Int(i as i64 + 1)),
                (
                    "granularity_min",
                    Value::Int(granularity_min(&x.granularity).unwrap_or(5) as i64),
                ),
                (
                    "occupied_when_missing",
                    Value::Bool(x.default_when_missing == "occupied"),
                ),
            ];
            if zoned {
                fields.push(("timezone", opt_str(&x.timezone)));
            }
            (x.id.clone(), fields)
        })
        .collect();
    Table {
        name: "Schedule",
        entries,
        constants: Vec::new(),
    }
}

pub fn points_table(m: &Monitoring, t: &Topology, role: &str) -> Table {
    // One column per calibration key any of the role's points gives, so firmware
    // reads `Point::Soil1.calibration_dry_mv()` and never types the number.
    let keys: std::collections::BTreeSet<String> = m
        .points_of_role(t, role)
        .iter()
        .flat_map(|p| p.calibration.iter().flat_map(|c| c.keys().cloned()))
        .collect();
    let keys: Vec<&'static str> = keys
        .into_iter()
        .map(|k| &*Box::leak(format!("calibration_{k}").into_boxed_str()))
        .collect();
    let entries = m
        .points_of_role(t, role)
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let cal = |k: &str| {
                let key = k.strip_prefix("calibration_").unwrap_or(k);
                match p.calibration.as_ref().and_then(|c| c.get(key)) {
                    Some(toml::Value::Float(f)) => Value::Float(*f),
                    Some(toml::Value::Integer(n)) => Value::Float(*n as f64),
                    _ => Value::None,
                }
            };
            let (lo, hi) = match p.range {
                Some([a, b]) => (Value::Float(a), Value::Float(b)),
                None => (Value::None, Value::None),
            };
            let mut fields = vec![
                ("id", Value::Int(i as i64 + 1)),
                ("kind", Value::Str(kind_name(p.kind).into())),
                ("unit", opt_str(&p.unit)),
                ("min", lo),
                ("max", hi),
                ("bus", opt_str(&p.bus)),
                (
                    "address",
                    p.address
                        .map(|a| Value::Int(a as i64))
                        .unwrap_or(Value::None),
                ),
                ("net", opt_str(&p.net)),
                ("pin", opt_str(&p.pin.clone().or_else(|| p.adc.clone()))),
                ("calibrated", Value::Bool(p.calibration.is_some())),
                ("interlock", opt_str(&p.interlock)),
            ];
            for k in &keys {
                fields.push((*k, cal(k)));
            }
            (p.id.clone(), fields)
        })
        .collect();
    Table {
        name: "Point",
        entries,
        constants: Vec::new(),
    }
}

pub fn reason_key(rule: &str, code: &str) -> String {
    format!("reason.{rule}.{code}")
}

pub fn reasons_of_role(m: &Monitoring, role: &str) -> Vec<(String, String)> {
    m.rule
        .iter()
        .filter(|r| r.scope == role)
        .flat_map(|r| r.reasons.iter().map(|c| (r.id.clone(), c.clone())))
        .collect()
}

pub fn reasons_table(m: &Monitoring, role: &str) -> Table {
    let entries = reasons_of_role(m, role)
        .into_iter()
        .enumerate()
        .map(|(i, (rule, code))| {
            (
                format!("{rule}_{code}"),
                vec![
                    ("id", Value::Int(i as i64 + 1)),
                    ("rule", Value::Str(rule.clone())),
                    ("code", Value::Str(code.clone())),
                    ("key", Value::Str(reason_key(&rule, &code))),
                ],
            )
        })
        .collect();
    Table {
        name: "Reason",
        entries,
        constants: Vec::new(),
    }
}

pub fn render_reasons(m: &Monitoring, role: &str, decl: &str, ext: &str) -> Result<String> {
    topology::render(
        &reasons_table(m, role),
        ext,
        &format!("Derived by fid-monitoring from {decl} for firmware `{role}`"),
    )
}

pub fn render_reasons_ts(m: &Monitoring, decl: &str) -> String {
    let mut s = format!("// Derived by fid-monitoring from {decl} — do not edit.\n\n");
    let rules: Vec<&Rule> = m.rule.iter().filter(|r| !r.reasons.is_empty()).collect();
    s.push_str("/** The reason codes each rule can give, by rule. */\nexport const REASONS = {\n");
    for r in &rules {
        let codes: Vec<String> = r.reasons.iter().map(|c| format!("{c:?}")).collect();
        s.push_str(&format!("  {:?}: [{}],\n", r.id, codes.join(", ")));
    }
    s.push_str("} as const\n\n/** Every reason a decision can carry: `<rule>.<code>`. */\nexport type Reason =");
    let all: Vec<String> = rules
        .iter()
        .flat_map(|r| {
            r.reasons
                .iter()
                .map(|c| format!("{:?}", format!("{}.{c}", r.id)))
        })
        .collect();
    if all.is_empty() {
        s.push_str(" never\n");
    } else {
        for a in &all {
            s.push_str(&format!("\n  | {a}"));
        }
        s.push('\n');
    }
    s.push_str("\n/** The catalog key of a reason's text, in every locale. */\nexport const reasonKey = (r: Reason) => `reason.${r}` as const\n");
    s
}

/// The first and last instant (UTC, Unix seconds) a derived zone table covers.
pub const ZONE_FROM_UTC: i64 = 1_704_067_200;
pub const ZONE_UNTIL_UTC: i64 = 2_840_140_800;

/// The UTC offset in force at every change of a zone from `from` to `until`,
/// the first entry being the offset in force at `from`.
pub fn zone_transitions(zone: chrono_tz::Tz, from: i64, until: i64) -> Vec<(i64, i32)> {
    use chrono::{Offset, TimeZone};
    let at = |t: i64| -> i32 {
        zone.timestamp_opt(t, 0)
            .single()
            .map_or(0, |d| d.offset().fix().local_minus_utc())
    };
    let mut out = vec![(from, at(from))];
    let step = 86_400;
    let mut t = from;
    while t < until {
        let next = (t + step).min(until);
        if at(next) != at(t) {
            let (mut lo, mut hi) = (t, next);
            while hi - lo > 1 {
                let mid = lo + (hi - lo) / 2;
                if at(mid) == at(t) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            out.push((hi, at(hi)));
        }
        t = next;
    }
    out
}

pub fn zones_table(m: &Monitoring, role: &str) -> Table {
    let mut entries = Vec::new();
    let mut constants = vec![
        ("ZONE_TABLE_FROM_UTC".to_string(), Value::Int(ZONE_FROM_UTC)),
        (
            "ZONE_TABLE_UNTIL_UTC".to_string(),
            Value::Int(ZONE_UNTIL_UTC),
        ),
    ];
    for s in m.schedule.iter().filter(|x| x.scope == role) {
        let Some(zone) = s.timezone.as_deref().and_then(|z| z.parse().ok()) else {
            continue;
        };
        let rows = zone_transitions(zone, ZONE_FROM_UTC, ZONE_UNTIL_UTC);
        constants.push((
            format!("ZONE_{}_ENTRIES", s.id.to_ascii_uppercase()),
            Value::Int(rows.len() as i64),
        ));
        for (n, (at, off)) in rows.into_iter().enumerate() {
            entries.push((
                format!("{}_{:03}", s.id, n),
                vec![
                    ("id", Value::Int(entries.len() as i64 + 1)),
                    ("schedule", Value::Str(s.id.clone())),
                    ("from_utc", Value::Int(at)),
                    ("utc_offset_s", Value::Int(off as i64)),
                ],
            ));
        }
    }
    Table {
        name: "ZoneOffset",
        entries,
        constants,
    }
}

pub fn render_zones(m: &Monitoring, role: &str, decl: &str, ext: &str) -> Result<String> {
    topology::render(
        &zones_table(m, role),
        ext,
        &format!("Derived by fid-monitoring from {decl} for firmware `{role}`"),
    )
}

pub fn render_points(
    m: &Monitoring,
    t: &Topology,
    role: &str,
    decl: &str,
    ext: &str,
) -> Result<String> {
    topology::render(
        &points_table(m, t, role),
        ext,
        &format!("Derived by fid-monitoring from {decl} for firmware `{role}`"),
    )
}

pub fn render_schedules(m: &Monitoring, role: &str, decl: &str, ext: &str) -> Result<String> {
    topology::render(
        &schedules_table(m, role),
        ext,
        &format!("Derived by fid-monitoring from {decl} for firmware `{role}`"),
    )
}

pub fn render_points_ts(m: &Monitoring, t: &Topology, decl: &str) -> String {
    let mut s = format!("// Derived by fid-monitoring from {decl} — do not edit.\n\n");
    s.push_str("export type PointKind = \"sensor\" | \"actuator\" | \"contact\" | \"derived\"\n\n");
    s.push_str("export interface PointInfo {\n  readonly id: number\n  readonly name: string\n  readonly kind: PointKind\n  readonly quantity: string | null\n  readonly unit: string | null\n  readonly range: readonly [number, number] | null\n  readonly decides: readonly string[]\n  readonly from?: readonly string[]\n}\n\n");
    s.push_str("export interface ParameterInfo {\n  readonly id: number\n  readonly name: string\n  readonly unit: string\n  readonly min: number\n  readonly max: number\n  readonly default: number\n}\n\n");
    s.push_str("export const POINTS = {\n");
    for role in t.roles() {
        s.push_str(&format!("  {role:?}: [\n"));
        for (i, p) in m.points_of_role(t, &role).iter().enumerate() {
            let range = p
                .range
                .map(|[a, b]| format!("[{a}, {b}]"))
                .unwrap_or_else(|| "null".into());
            let dec: Vec<String> = m
                .decides(t, &p.id, &role)
                .iter()
                .map(|d| format!("{d:?}"))
                .collect();
            let from = if p.kind == PointKind::Derived {
                let l: Vec<String> = p.from.iter().map(|x| format!("{x:?}")).collect();
                format!(", from: [{}]", l.join(", "))
            } else {
                String::new()
            };
            s.push_str(&format!(
                "    {{ id: {}, name: {:?}, kind: {:?}, quantity: {}, unit: {}, range: {range}, decides: [{}]{from} }},\n",
                i + 1,
                p.id,
                kind_name(p.kind),
                p.quantity.as_ref().map(|q| format!("{q:?}")).unwrap_or_else(|| "null".into()),
                p.unit.as_ref().map(|u| format!("{u:?}")).unwrap_or_else(|| "null".into()),
                dec.join(", ")
            ));
        }
        s.push_str("  ],\n");
    }
    s.push_str("} as const satisfies Record<string, readonly PointInfo[]>\n\nexport const PARAMETERS = {\n");
    for role in t.roles() {
        s.push_str(&format!("  {role:?}: [\n"));
        for (i, p) in t.parameter.iter().filter(|p| p.scope == role).enumerate() {
            s.push_str(&format!(
                "    {{ id: {}, name: {:?}, unit: {:?}, min: {}, max: {}, default: {} }},\n",
                i + 1,
                p.id,
                p.unit,
                p.range[0],
                p.range[1],
                p.default
            ));
        }
        s.push_str("  ],\n");
    }
    s.push_str(
        "} as const satisfies Record<string, readonly ParameterInfo[]>\n\nexport const NODES = [\n",
    );
    for n in &t.node {
        s.push_str(&format!(
            "  {{ id: {:?}, system: {:?}, firmware: {} }},\n",
            n.id,
            t.system_of(&n.id).unwrap_or_default(),
            n.firmware
                .as_ref()
                .map(|f| format!("{f:?}"))
                .unwrap_or_else(|| "null".into())
        ));
    }
    s.push_str("] as const\n\nexport const RULES = [\n");
    for r in &m.rule {
        let list = |v: &[String]| {
            v.iter()
                .map(|x| format!("{x:?}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let reasons = if r.reasons.is_empty() {
            String::new()
        } else {
            format!(", reasons: [{}]", list(&r.reasons))
        };
        s.push_str(&format!(
            "  {{ id: {:?}, scope: {:?}, reads: [{}], drives: [{}], doc: {:?}{reasons} }},\n",
            r.id,
            r.scope,
            list(&r.reads),
            list(&r.drives),
            r.doc
        ));
    }
    s.push_str("] as const\n\nexport type Role = keyof typeof POINTS\n");
    s
}

pub fn render_cards_ts(m: &Monitoring, t: &Topology, decl: &str) -> String {
    let mut s = format!(
        "// Derived by fid-monitoring from {decl} — do not edit.\n\n\
         export interface Card {{\n  readonly point: string\n  readonly unit: string\n  readonly limits: readonly string[]\n}}\n\n\
         export const CARDS = {{\n"
    );
    for role in t.roles() {
        s.push_str(&format!("  {role:?}: [\n"));
        for p in m
            .points_of_role(t, &role)
            .iter()
            .filter(|p| matches!(p.kind, PointKind::Sensor | PointKind::Derived))
        {
            let limits: Vec<String> = p.limits.iter().map(|l| format!("{l:?}")).collect();
            s.push_str(&format!(
                "    {{ point: {:?}, unit: {:?}, limits: [{}] }},\n",
                p.id,
                p.unit.clone().unwrap_or_default(),
                limits.join(", ")
            ));
        }
        s.push_str("  ],\n");
    }
    s.push_str("} as const satisfies Record<string, readonly Card[]>\n");
    s
}

pub fn render_migration(m: &Monitoring, t: &Topology, decl: &str, dialect: &str) -> Result<String> {
    if dialect != "sqlite" {
        bail!(
            "fid-monitoring: migrations for `[adapters] database = \"{dialect}\"` are not derived yet — \
             `sqlite` and `d1` are"
        );
    }
    let roles = t.roles();
    let mut s = format!(
        "-- Derived by fid-monitoring from {decl} — do not edit.\n\
         -- Readings, hourly roll-ups, parameter values and schedule slots\n\
         -- for {} point(s) on {} node(s) across {} firmware role(s).\n\n",
        m.point.len(),
        t.node.len(),
        roles.len()
    );
    s.push_str(
        "CREATE TABLE IF NOT EXISTS reading (\n  node TEXT NOT NULL,\n  point INTEGER NOT NULL,\n  at INTEGER NOT NULL,\n  value REAL,\n  PRIMARY KEY (node, point, at)\n) WITHOUT ROWID;\n\n\
         CREATE TABLE IF NOT EXISTS reading_hourly (\n  node TEXT NOT NULL,\n  point INTEGER NOT NULL,\n  hour INTEGER NOT NULL,\n  mean REAL,\n  min REAL,\n  max REAL,\n  samples INTEGER NOT NULL,\n  PRIMARY KEY (node, point, hour)\n) WITHOUT ROWID;\n\n\
         CREATE TABLE IF NOT EXISTS parameter_value (\n  scope_node TEXT NOT NULL,\n  parameter INTEGER NOT NULL,\n  value REAL NOT NULL,\n  changed_at INTEGER NOT NULL,\n  PRIMARY KEY (scope_node, parameter)\n) WITHOUT ROWID;\n\n\
         CREATE TABLE IF NOT EXISTS schedule_slot (\n  node TEXT NOT NULL,\n  schedule TEXT NOT NULL,\n  weekday INTEGER NOT NULL CHECK (weekday BETWEEN 1 AND 7),\n  from_min INTEGER NOT NULL,\n  to_min INTEGER NOT NULL CHECK (to_min > from_min),\n  PRIMARY KEY (node, schedule, weekday, from_min)\n) WITHOUT ROWID;\n",

    );
    Ok(s)
}

/// `rules.md`: what each rule reads and drives, then the tables readings and
/// settings are stored in.
pub fn render_rules_md(m: &Monitoring, decl: &str) -> String {
    use topology::mid;
    let mut s = format!(
        "<!-- Derived by fid-monitoring from {decl} — do not edit. -->\n\n# Rules\n\n```mermaid\nflowchart LR\n"
    );
    let mut seen = BTreeSet::new();
    for r in &m.rule {
        let rid = format!("rule_{}_{}", mid(&r.scope), mid(&r.id));
        s.push_str(&format!("  {rid}{{{{\"{} ({})\"}}}}\n", r.id, r.scope));
        for x in r.reads.iter().chain(r.drives.iter()) {
            if seen.insert(x.clone()) {
                s.push_str(&format!("  p_{}([\"{x}\"])\n", mid(x)));
            }
        }
        for x in &r.parameters {
            if seen.insert(format!("param:{x}")) {
                s.push_str(&format!("  q_{}[/\"{x}\"/]\n", mid(x)));
            }
            s.push_str(&format!("  q_{} -.-> {rid}\n", mid(x)));
        }
        for x in &r.reads {
            s.push_str(&format!("  p_{} --> {rid}\n", mid(x)));
        }
        for x in &r.drives {
            s.push_str(&format!("  {rid} --> p_{}\n", mid(x)));
        }
    }
    for p in m.point.iter().filter(|p| p.kind == PointKind::Derived) {
        for x in std::iter::once(&p.id).chain(p.from.iter()) {
            if seen.insert(x.clone()) {
                s.push_str(&format!("  p_{}([\"{x}\"])\n", mid(x)));
            }
        }
        for x in &p.parameters {
            if seen.insert(format!("param:{x}")) {
                s.push_str(&format!("  q_{}[/\"{x}\"/]\n", mid(x)));
            }
            s.push_str(&format!("  q_{} -.-> p_{}\n", mid(x), mid(&p.id)));
        }
        for x in &p.from {
            s.push_str(&format!("  p_{} ==> p_{}\n", mid(x), mid(&p.id)));
        }
    }
    s.push_str(
        "```\n\n# Storage\n\n```mermaid\nerDiagram\n  reading { text node PK\n integer point PK\n integer at PK\n real value }\n  reading_hourly { text node PK\n integer point PK\n integer hour PK\n real mean\n real min\n real max\n integer samples }\n  parameter_value { text scope_node PK\n integer parameter PK\n real value\n integer changed_at }\n  schedule_slot { text node PK\n text schedule PK\n integer weekday PK\n integer from_min PK\n integer to_min }\n  reading ||--o{ reading_hourly : \"rolled up into\"\n```\n",
    );
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOPO: &str = r#"
[[system]]
id = "site"
nodes = ["room_1", "room_2", "server"]

[[node]]
id = "room_1"
kind = "mcu"
firmware = "room"

[[node]]
id = "room_2"
kind = "mcu"
firmware = "room"

[[node]]
id = "server"
kind = "host"
runtime = "linux-compose"
apps = ["server"]

[[bus]]
id = "i2c"
type = "i2c"
connect = ["room_1.i2c0", "room_2.i2c0"]

[[parameter]]
id = "co2_on"
scope = "room"
unit = "ppm"
range = [600, 2000]
default = 1000
"#;

    const MON: &str = r#"
[[point]]
id = "co2"
node = "room_1"
kind = "sensor"
unit = "ppm"
range = [400, 5000]
bus = "i2c"
address = 0x62
limits = ["co2_on"]

[[point]]
id = "fan"
node = "room_1"
kind = "actuator"
net = "RELAY_FAN"

[[point]]
id = "co2"
node = "room_2"
kind = "sensor"
unit = "ppm"
range = [400, 5000]
bus = "i2c"
address = 0x62
limits = ["co2_on"]

[[point]]
id = "fan"
node = "room_2"
kind = "actuator"
net = "RELAY_FAN"

[[rule]]
id = "ventilation"
scope = "room"
reads = ["co2"]
drives = ["fan"]
parameters = ["co2_on"]
"#;

    fn check(mon: &str) -> String {
        let t: Topology = toml::from_str(TOPO).unwrap();
        let m: Monitoring = toml::from_str(mon).unwrap();
        validate(&m, &t).join("\n")
    }

    #[test]
    fn a_closed_declaration_holds() {
        assert_eq!(check(MON), "");
    }

    #[test]
    fn a_rule_a_limit_and_a_unit_must_all_resolve() {
        let e = check(&MON.replace("parameters = [\"co2_on\"]", "parameters = []"));
        assert!(
            e.contains("parameter `co2_on` is read by no rule")
                && e.contains("draws limit `co2_on`"),
            "{e}"
        );
        let e = check(&MON.replace("unit = \"ppm\"\nrange = [400, 5000]\nbus = \"i2c\"\naddress = 0x62\nlimits = [\"co2_on\"]\n\n[[point]]\nid = \"fan\"\nnode = \"room_1\"", "unit = \"parts\"\nrange = [400, 5000]\nbus = \"i2c\"\naddress = 0x62\nlimits = [\"co2_on\"]\n\n[[point]]\nid = \"fan\"\nnode = \"room_1\""));
        assert!(e.contains("unit `parts`"), "{e}");
    }

    #[test]
    fn nodes_of_one_firmware_declare_the_same_points() {
        let e = check(&MON.replace("[[point]]\nid = \"fan\"\nnode = \"room_2\"\nkind = \"actuator\"\nnet = \"RELAY_FAN\"\n", ""));
        assert!(
            e.contains("share firmware `room` but declare different points"),
            "{e}"
        );
    }

    #[test]
    fn a_calibration_reaches_the_firmware_table_as_numbers() {
        let t: Topology = toml::from_str(TOPO).unwrap();
        let m: Monitoring = toml::from_str(&MON.replacen(
            "limits = [\"co2_on\"]\n",
            "limits = [\"co2_on\"]\ncalibration = { dry_mv = 2600, wet_mv = 1100.5 }\n",
            1,
        ))
        .unwrap();
        let rs = render_points(&m, &t, "room", DECLARATION, "rs").unwrap();
        assert!(
            rs.contains("pub const fn calibration_dry_mv(self) -> Option<f32>"),
            "{rs}"
        );
        assert!(rs.contains("Point::Co2 => Some(2600.0)"), "{rs}");
        assert!(rs.contains("Point::Co2 => Some(1100.5)"), "{rs}");
        assert!(rs.contains("Point::Fan => None"), "{rs}");
    }

    #[test]
    fn point_tables_and_cards_carry_every_point() {
        let t: Topology = toml::from_str(TOPO).unwrap();
        let m: Monitoring = toml::from_str(MON).unwrap();
        let rs = render_points(&m, &t, "room", DECLARATION, "rs").unwrap();
        assert!(
            rs.contains("Co2 = 1,") && rs.contains("Point::Co2 => Some(\"i2c\")"),
            "{rs}"
        );
        let h = render_points(&m, &t, "room", DECLARATION, "h").unwrap();
        assert!(h.contains("#define POINT_CO2_ADDRESS 98"), "{h}");
        let cards = render_cards_ts(&m, &t, DECLARATION);
        assert!(
            cards.contains("{ point: \"co2\", unit: \"ppm\", limits: [\"co2_on\"] }"),
            "{cards}"
        );
    }

    #[test]
    fn the_rules_diagram_joins_points_to_rules() {
        let t: Topology = toml::from_str(TOPO).unwrap();
        let m: Monitoring = toml::from_str(MON).unwrap();
        assert!(validate(&m, &t).is_empty());
        let d = render_rules_md(&m, "monitoring.toml");
        assert!(d.contains("flowchart LR") && d.contains("erDiagram"));
        assert!(d.contains("reading_hourly"));
    }
    const DERIVED_TOPO: &str = r#"
[[system]]
id = "site"
nodes = ["room_1", "server"]

[[node]]
id = "room_1"
kind = "mcu"
firmware = "room"

[[node]]
id = "server"
kind = "host"
runtime = "linux-compose"
apps = ["server"]

[[parameter]]
id = "r0"
scope = "room"
unit = "ppm"
range = [1, 100000]
default = 1000

[[parameter]]
id = "fan_on"
scope = "room"
unit = "ppm"
range = [600, 2000]
default = 1000
"#;

    const DERIVED_MON: &str = r#"
[[point]]
id = "rs"
node = "room_1"
kind = "sensor"
unit = "ppm"
range = [1, 100000]
adc = "ADC1_CH0"

[[point]]
id = "co2"
node = "room_1"
kind = "derived"
unit = "ppm"
range = [400, 5000]
from = ["rs"]
parameters = ["r0"]
limits = ["fan_on"]

[[point]]
id = "fan"
node = "room_1"
kind = "actuator"
net = "RELAY_FAN"

[[rule]]
id = "ventilation"
scope = "room"
reads = ["co2"]
drives = ["fan"]
parameters = ["fan_on"]
reasons = ["air_stale", "air_fresh"]
"#;

    fn check_derived(mon: &str) -> String {
        let t: Topology = toml::from_str(DERIVED_TOPO).unwrap();
        let m: Monitoring = toml::from_str(mon).unwrap();
        validate(&m, &t).join("\n")
    }

    #[test]
    fn a_derived_point_holds_and_reaches_every_output() {
        assert_eq!(check_derived(DERIVED_MON), "");
        let t: Topology = toml::from_str(DERIVED_TOPO).unwrap();
        let m: Monitoring = toml::from_str(DERIVED_MON).unwrap();
        let rs = render_points(&m, &t, "room", DECLARATION, "rs").unwrap();
        assert!(rs.contains("Point::Co2 => \"derived\""), "{rs}");
        let ts = render_points_ts(&m, &t, DECLARATION);
        assert!(ts.contains("kind: \"derived\""), "{ts}");
        assert!(ts.contains("from: [\"rs\"]"), "{ts}");
        assert!(
            ts.contains("reasons: [\"air_stale\", \"air_fresh\"]"),
            "{ts}"
        );
        let cards = render_cards_ts(&m, &t, DECLARATION);
        assert!(
            cards.contains("{ point: \"co2\", unit: \"ppm\", limits: [\"fan_on\"] }"),
            "{cards}"
        );
        assert!(
            cards.contains("point: \"rs\""),
            "a sensor still has its card: {cards}"
        );
        let d = render_rules_md(&m, DECLARATION);
        assert!(
            d.contains("p_rs ==> p_co2") && d.contains("q_r0 -.-> p_co2"),
            "{d}"
        );
    }

    #[test]
    fn a_derived_point_that_does_not_resolve_is_named() {
        let e = check_derived(&DERIVED_MON.replace("from = [\"rs\"]", "from = [\"ghost\"]"));
        assert!(
            e.contains("derived from `ghost`, which is not a point of `room_1`"),
            "{e}"
        );
        let e = check_derived(&DERIVED_MON.replace("from = [\"rs\"]", "from = [\"fan\"]"));
        assert!(e.contains("`fan`, an actuator"), "{e}");
        let e = check_derived(&DERIVED_MON.replace("from = [\"rs\"]", "from = []"));
        assert!(e.contains("names the points it is computed `from`"), "{e}");
        let e =
            check_derived(&DERIVED_MON.replace("parameters = [\"r0\"]", "parameters = [\"nope\"]"));
        assert!(
            e.contains("parameter `nope`, which topology.toml does not declare"),
            "{e}"
        );
        let e = check_derived(&DERIVED_MON.replace(
            "range = [400, 5000]\nfrom",
            "range = [400, 5000]\nadc = \"X\"\nfrom",
        ));
        assert!(e.contains("has no `adc`"), "{e}");
        let e = check_derived(
            &DERIVED_MON.replace("kind = \"sensor\"", "kind = \"sensor\"\nfrom = [\"co2\"]"),
        );
        assert!(e.contains("belong to a derived point"), "{e}");
    }

    #[test]
    fn a_cycle_of_derived_points_is_named() {
        let cyc = format!(
            "{DERIVED_MON}\n[[point]]\nid = \"a\"\nnode = \"room_1\"\nkind = \"derived\"\nunit = \"ppm\"\nrange = [0, 1]\nfrom = [\"b\"]\ndisplay = true\n\n[[point]]\nid = \"b\"\nnode = \"room_1\"\nkind = \"derived\"\nunit = \"ppm\"\nrange = [0, 1]\nfrom = [\"a\"]\ndisplay = true\n"
        );
        let e = check_derived(&cyc);
        assert!(e.contains("through other derived points — a cycle"), "{e}");
    }

    #[test]
    fn a_parameter_only_a_derived_point_reads_counts_as_read_and_an_unused_one_does_not() {
        let e = check_derived(&DERIVED_MON.replace("parameters = [\"r0\"]", "parameters = []"));
        assert!(
            e.contains("parameter `r0` is read by no rule or derived point"),
            "{e}"
        );
        let e = check_derived(
            &DERIVED_MON.replace("from = [\"rs\"]", "from = [\"rs\"]\ndisplay = true"),
        );
        assert!(
            e.contains("read by a rule and also `display = true`"),
            "{e}"
        );
        let e = check_derived(&DERIVED_MON.replace("reads = [\"co2\"]", "reads = []"));
        assert!(
            e.contains("point `co2` is read by no rule and not `display = true`"),
            "{e}"
        );
    }

    #[test]
    fn reasons_become_a_table_and_a_union_with_one_catalog_key_each() {
        let t: Topology = toml::from_str(DERIVED_TOPO).unwrap();
        let m: Monitoring = toml::from_str(DERIVED_MON).unwrap();
        let rs = render_reasons(&m, "room", DECLARATION, "rs").unwrap();
        assert!(
            rs.contains("pub enum Reason") && rs.contains("VentilationAirStale = 1,"),
            "{rs}"
        );
        assert!(
            rs.contains("Reason::VentilationAirFresh => \"reason.ventilation.air_fresh\""),
            "{rs}"
        );
        let ts = render_reasons_ts(&m, DECLARATION);
        assert!(ts.contains("| \"ventilation.air_stale\""), "{ts}");
        assert!(
            ts.contains("export const reasonKey = (r: Reason) => `reason.${r}` as const"),
            "{ts}"
        );
        let _ = t;
        let e =
            check_derived(&DERIVED_MON.replace("\"air_fresh\"", "\"Air Fresh\", \"air_stale\""));
        assert!(
            e.contains("reason `Air Fresh` must be snake_case")
                && e.contains("`air_stale` is declared twice"),
            "{e}"
        );
    }

    #[test]
    fn a_zone_becomes_its_offset_changes_with_the_exact_instants() {
        let belgrade: chrono_tz::Tz = "Europe/Belgrade".parse().unwrap();
        let rows = zone_transitions(belgrade, 1_704_067_200, 1_735_689_600);
        assert_eq!(
            rows,
            vec![
                (1_704_067_200, 3600),
                (1_711_846_800, 7200),
                (1_729_990_800, 3600)
            ]
        );
        let kolkata: chrono_tz::Tz = "Asia/Kolkata".parse().unwrap();
        assert_eq!(
            zone_transitions(kolkata, ZONE_FROM_UTC, ZONE_UNTIL_UTC),
            vec![(ZONE_FROM_UTC, 19_800)]
        );
        let t: Topology = toml::from_str(DERIVED_TOPO).unwrap();
        let m: Monitoring = toml::from_str(
            r#"
[[schedule]]
id = "plan"
scope = "room"
granularity = "5 min"
default_when_missing = "occupied"
timezone = "America/New_York"
"#,
        )
        .unwrap();
        assert!(validate(&m, &t).iter().all(|e| !e.contains("timezone")));
        let rs = render_zones(&m, "room", DECLARATION, "rs").unwrap();
        assert!(
            rs.contains("pub const fn utc_offset_s(self) -> i32"),
            "{rs}"
        );
        assert!(rs.contains("-18000") && rs.contains("-14400"), "{rs}");
        assert!(
            rs.contains("pub const ZONE_TABLE_FROM_UTC: u32 = 1704067200;"),
            "{rs}"
        );
        let sched = render_schedules(&m, "room", DECLARATION, "rs").unwrap();
        assert!(sched.contains("\"America/New_York\""), "{sched}");
        let bad: Monitoring = toml::from_str(
            "[[schedule]]\nid = \"p\"\nscope = \"room\"\ngranularity = \"5 min\"\ndefault_when_missing = \"empty\"\ntimezone = \"Mars/Olympus\"\n",
        )
        .unwrap();
        assert!(validate(&bad, &t)
            .join("\n")
            .contains("timezone `Mars/Olympus` is not an IANA zone name"));
    }
}
