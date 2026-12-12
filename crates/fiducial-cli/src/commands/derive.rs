//! `fid derive [--check] [--pipeline <name>]` — run product pipelines.
//!
//! Discovers pipelines in `pipelines/*.toml` at the product root.
//! The built-in "types" pipeline runs `cargo test --features ts -p fiducial-wasm`
//! when `[spine] enabled = true` in `fiducial.toml`.
//!
//! `--check` mode: re-hashes outputs against `fiducial.lock [artifacts]` and
//! exits non-zero if any artifact is stale or missing. CI uses this.

use anyhow::{bail, Context, Result};
use std::{
    collections::BTreeMap,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

use fiducial_eda::validate as validate_board_interface;
use fiducial_geometry::{BoardOutline, Side, ToleranceClass};
use fiducial_mesh::{
    enclosure_for, extrude_board, to_glb, to_stl_binary, Case, CaseParams, Cutout,
};

use crate::{
    config::{Config, DeployShape, SqlDialect, CONFIG_FILE},
    lock::{sha256_hex, short_hash, Lock, LOCK_FILE},
    pipeline::{self, Pipeline},
};

// ── Entry point ───────────────────────────────────────────────────────────────

pub fn run(
    check: bool,
    pipeline_filter: Option<String>,
    ownership: bool,
    resolve: Option<String>,
) -> Result<()> {
    let cwd = std::env::current_dir()?;
    let root = Config::find_root(&cwd)?;
    if let Some(url) = resolve {
        return print_resolution(&root, &url);
    }
    run_with(&root, check, pipeline_filter, ownership)
}

fn print_resolution(root: &Path, url: &str) -> Result<()> {
    use crate::address::{Owner, Space};
    let config = Config::load(&root.join(CONFIG_FILE))?;
    let (space, problems) = Space::from_config(&config);
    if !problems.is_empty() {
        bail!(
            "the address space is inconsistent:\n  {}",
            problems.join("\n  ")
        );
    }
    let bare = url.split("://").last().unwrap_or(url);
    let (host, path) = match bare.split_once('/') {
        Some((h, p)) => (h, format!("/{p}")),
        None => (bare, "/".to_string()),
    };
    match space.owner(host, &path) {
        Owner::Mount(i) => {
            let m = &space.mounts[i];
            println!("{} ← {} {}", m.unit, m.host.name, m.pattern.render());
        }
        Owner::Provisioned(u) => println!("{u} — a provisioned host, every path"),
        Owner::Unowned(h) => println!("404 — no mount on {h} covers {path}"),
        Owner::UnknownHost => println!("404 — {host} is not a declared or provisioned host"),
    }
    Ok(())
}

/// Derive inside a known product root.
///
/// Split out so `fid new` can leave the scaffold in a derived state. It cannot
/// call `run`, which resolves the root from the working directory — and a fresh
/// product whose artifacts have never been derived fails the `fid derive
/// --check` its own scaffolded CI runs, on the first commit, before anyone has
/// changed anything.
pub fn run_in(root: &Path, check: bool, pipeline_filter: Option<String>) -> Result<()> {
    run_with(root, check, pipeline_filter, false)
}

fn run_with(
    root: &Path,
    check: bool,
    pipeline_filter: Option<String>,
    ownership: bool,
) -> Result<()> {
    // Absolute, always: the script sandbox grants paths, and a relative root
    // (`fid new site` derives `site/`) granted paths node then resolved against
    // its own working directory and refused every read.
    let root = &std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let config_path = root.join(CONFIG_FILE);
    let lock_path = root.join(LOCK_FILE);

    let config = Config::load(&config_path)?;
    let mut lock = if lock_path.exists() {
        Lock::load(&lock_path)?
    } else {
        Lock::new()
    };

    let (space, address_problems) = crate::address::Space::from_config(&config);
    if !address_problems.is_empty() {
        eprintln!(
            "✗ the address space is inconsistent:\n  {}",
            address_problems.join("\n  ")
        );
        bail!("address space invalid");
    }
    if ownership {
        print!("{}", space.table());
    }

    let pipelines = pipeline::discover(root, &config)?;

    let to_run: Vec<&Pipeline> = match &pipeline_filter {
        Some(name) => {
            let found: Vec<_> = pipelines.iter().filter(|p| &p.name == name).collect();
            if found.is_empty() {
                bail!("no pipeline named `{name}` found in {}", root.display());
            }
            found
        }
        None => pipelines.iter().collect(),
    };

    if to_run.is_empty() {
        println!("✦ fid derive — no pipelines declared");
        println!("  Declare pipelines in `pipelines/*.toml` or enable [spine] in fiducial.toml.");
        return Ok(());
    }

    if check {
        run_check(&to_run, &lock, root)
    } else {
        run_derive(&to_run, root, &mut lock, &lock_path)
    }
}

// ── Derive (write) mode ───────────────────────────────────────────────────────

fn run_derive(
    pipelines: &[&Pipeline],
    root: &Path,
    lock: &mut Lock,
    lock_path: &Path,
) -> Result<()> {
    let version = env!("CARGO_PKG_VERSION");
    let mut any_error = false;
    let (web_framework, mirrors) = named_apps(root);
    let started = Instant::now();

    for pipeline in pipelines {
        print!("  ▶ {} ({})", pipeline.name, pipeline.executor);

        let working_dir = match &pipeline.working_dir {
            Some(rel) => root.join(rel),
            None => root.to_path_buf(),
        };

        let pipeline_started = Instant::now();
        match run_pipeline_command(pipeline, &working_dir) {
            Ok(_) => {
                println!(" ✓ {}", format_duration(pipeline_started.elapsed()));
                // Re-recorded from scratch: an input this run no longer reads
                // (a deleted catalogue, a dropped favicon) must stop being one.
                lock.forget_inputs_of(&pipeline.name);
                for input in pipeline_inputs(pipeline, root) {
                    match read_input(root, &input) {
                        Ok(content) => lock.record_input(&input, &content, &pipeline.name),
                        Err(e) => {
                            eprintln!("  ⚠ could not read input `{input}`: {e}");
                            any_error = true;
                        }
                    }
                }
                let skip = outputs_not_applicable(pipeline, root);
                for out in &pipeline.outputs {
                    if skip.contains(out) {
                        // Stop tracking an artifact this configuration no
                        // longer derives, and say so if the old file is still
                        // sitting there. Removing it is not ours to do — it
                        // may have been applied to a real database — but
                        // leaving it unmentioned is how a product ships a
                        // migration nothing generates.
                        lock.artifacts.remove(out.as_str());
                        if root.join(out).exists() {
                            println!(
                                "      note: `{out}` is no longer derived ({}) but still exists",
                                not_applicable_reason(pipeline, out, root)
                            );
                        }
                        continue;
                    }
                    let abs = root.join(out);
                    match std::fs::read(&abs) {
                        Ok(content) => {
                            lock.record_artifact(out, &content, &pipeline.name, version);
                            for app in mirrors.iter().filter(|_| mirrors_apply(pipeline, root)) {
                                let Some(copy) = crate::apps::mirror_path(out, &web_framework, app)
                                else {
                                    continue;
                                };
                                if let Err(e) = write_mirror(root, &copy, &content) {
                                    eprintln!("  ⚠ could not write `{copy}`: {e}");
                                    any_error = true;
                                    continue;
                                }
                                lock.record_artifact(&copy, &content, &pipeline.name, version);
                            }
                        }
                        Err(e) => {
                            eprintln!("  ⚠ could not read output `{out}`: {e}");
                            any_error = true;
                        }
                    }
                }
            }
            Err(e) => {
                println!(" ✗");
                eprintln!("  error: {e}");
                any_error = true;
            }
        }
    }

    lock.save(lock_path)?;

    if any_error {
        bail!("one or more pipelines failed");
    }
    println!(
        "\n✦ fid derive complete in {} — fiducial.lock updated",
        format_duration(started.elapsed())
    );
    Ok(())
}

/// `12 ms` below a second, `0.3 s` from there up.
fn format_duration(d: Duration) -> String {
    if d < Duration::from_secs(1) {
        format!("{} ms", d.as_millis())
    } else {
        format!("{:.1} s", d.as_secs_f64())
    }
}

/// The primary web app's framework and the named apps the product's derived
/// facts are also written into (`docs/specs/2026-11-30-several-apps-of-one-kind.md`).
fn named_apps(root: &Path) -> (String, Vec<crate::apps::Mirror>) {
    match Config::load(&root.join(crate::config::CONFIG_FILE)) {
        Ok(cfg) => (
            crate::apps::framework_of(root, &cfg, "web"),
            crate::apps::mirrors(root, &cfg),
        ),
        Err(_) => (String::new(), Vec::new()),
    }
}

fn mirrors_apply(pipeline: &Pipeline, root: &Path) -> bool {
    match pipeline.executor.as_str() {
        "fid-address" => false,
        "fid-security" => !Config::load(&root.join(CONFIG_FILE))
            .is_ok_and(|c| crate::address::Space::is_declared(&c)),
        _ => true,
    }
}

fn address_route_issues(root: &Path) -> Vec<String> {
    let Ok(config) = Config::load(&root.join(CONFIG_FILE)) else {
        return Vec::new();
    };
    if !crate::address::Space::is_declared(&config) {
        return Vec::new();
    }
    let (space, _) = crate::address::Space::load(root, &config);
    let mut issues = Vec::new();
    if let Some(p) = space.provisioner() {
        if !crate::address::routes::calls_validator(root, &p.id) {
            issues.push(format!(
                "  `{0}` provisions hosts but nothing in apps/{0}/ calls `provisionable(` from its \
                 address module, so a customer could name a declared domain",
                p.id
            ));
        }
    }
    for (id, unit) in &space.units {
        match crate::address::routes::enumerate(root, id, &unit.framework) {
            Some(routes) => issues.extend(
                space
                    .route_conflicts(id, &routes)
                    .into_iter()
                    .map(|c| format!("  {c}")),
            ),
            None => println!(
                "  note: the routes of `{id}` ({}) cannot be enumerated here; only its runtime \
                 reserved patterns guard them",
                if unit.framework.is_empty() {
                    "unknown framework"
                } else {
                    &unit.framework
                }
            ),
        }
    }
    issues
}

fn write_mirror(root: &Path, rel: &str, content: &[u8]) -> std::io::Result<()> {
    let abs = root.join(rel);
    if let Some(parent) = abs.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if std::fs::read(&abs).is_ok_and(|old| old == content) {
        return Ok(());
    }
    std::fs::write(abs, content)
}

// ── Inputs ────────────────────────────────────────────────────────────────────

/// Every file a pipeline reads: what it declares in `inputs`, plus what a
/// built-in executor knows it reads.
///
/// The executor half is the one that matters for drift nobody sees: a
/// `fid-hardware` declaration names SVG files by path, and those SVGs belong to
/// the brand, not to the hardware. When the logo is redrawn the hardware
/// outputs still match their own hashes; only the input record notices.
pub(crate) fn pipeline_inputs(pipeline: &Pipeline, root: &Path) -> Vec<String> {
    let mut inputs = expand_inputs(root, &pipeline.inputs);
    inputs.extend(executor_inputs(pipeline, root));
    inputs.sort();
    inputs.dedup();
    inputs
}

/// What a built-in executor reads, which it knows and a template should not
/// have to restate.
///
/// Until 0.9.5 only `fid-hardware` reported its reads, so every other
/// executor's outputs were checked against the lock but its declarations were
/// not: a message catalogue or `[brand]` edited and never re-derived passed
/// `--check`, and the stale sitemap or message module could merge. The
/// drift-injection study for the paper found it (cases W2 and W7).
fn executor_inputs(pipeline: &Pipeline, root: &Path) -> Vec<String> {
    let cfg = |keys: &[&str]| -> Vec<String> {
        keys.iter()
            .map(|k| format!("{}#{k}", crate::config::CONFIG_FILE))
            .collect()
    };
    let arg = |default: &str| {
        pipeline
            .args
            .first()
            .cloned()
            .unwrap_or_else(|| default.to_string())
    };
    let config = || crate::config::Config::load(&root.join(crate::config::CONFIG_FILE)).ok();
    match pipeline.executor.as_str() {
        "fid-hardware" => crate::hardware::inputs(root, &arg(crate::hardware::DECLARATION)),
        "fid-i18n" => {
            let dir = pipeline.args.first().cloned().unwrap_or_else(|| {
                config()
                    .map(|c| c.i18n.messages_dir().to_string())
                    .unwrap_or_else(|| "messages".to_string())
            });
            let mut v = cfg(&["i18n"]);
            v.extend(expand_inputs(root, &[format!("{dir}/*.json")]));
            v
        }
        "fid-brand" => {
            let mut v = cfg(&["brand"]);
            v.extend(config().and_then(|c| c.brand.favicon));
            v
        }
        "fid-legal" => cfg(&["legal", "brand", "i18n"]),
        "fid-analytics" => cfg(&["analytics", "capabilities"]),
        "fid-consent" => cfg(&["legal", "capabilities"]),
        "fid-deploy" => {
            let mut v = cfg(&["deploy", "adapters", "product.name"]);
            if config().is_some_and(|c| crate::address::Space::is_declared(&c)) {
                v.extend(cfg(&["hosts", "mounts", "apps"]));
            }
            v
        }
        "fid-security" => {
            let mut v = cfg(&["security"]);
            if config().is_some_and(|c| crate::address::Space::is_declared(&c)) {
                v.extend(cfg(&["hosts", "mounts", "apps"]));
            }
            v
        }
        "fid-address" => cfg(&["hosts", "mounts", "apps"]),
        "fid-identity" => cfg(&["identity", "adapters"]),
        "fid-compose" => {
            let mut v = cfg(&["deploy", "adapters", "product.name"]);
            v.extend(expand_inputs(
                root,
                &[format!("{}?", crate::topology::DECLARATION)],
            ));
            v
        }
        "fid-adapters" => cfg(&["adapters"]),
        "fid-firmware-ci" => {
            let mut v = expand_inputs(
                root,
                &[
                    format!("{}?", crate::topology::DECLARATION),
                    format!("{}/*.toml", crate::targets::PRODUCT_TARGETS),
                    format!("{}/*.toml", crate::modules::PRODUCT_MODULES),
                ],
            );
            v.extend(cfg(&["product.name"]));
            v
        }
        "fid-thesis" => {
            let mut v = expand_inputs(root, &[format!("{}?", crate::thesis::THESIS_FILE)]);
            v.extend(cfg(&["product.name"]));
            v
        }
        "fid-design" => {
            // The registry publishes the product's components and stylesheets,
            // so editing one is a change the registry must be re-derived for.
            let mut v = vec![arg("design-system.md")];
            v.extend(cfg(&["product.name", "brand", "design"]));
            v.extend(crate::design::registry_items(root, "x", &Default::default(), None).inputs);
            v
        }
        "fid-protocol" => vec![arg(crate::protocol::DECLARATION)],
        "fid-topology" => vec![arg(crate::topology::DECLARATION)],
        "fid-monitoring" => vec![
            arg(crate::monitoring::DECLARATION),
            arg(crate::topology::DECLARATION),
        ],
        "fid-schema" => expand_inputs(root, &[format!("{}/*.sql", crate::schema::DIR)]),
        "fid-mesh" => vec![arg("board/board.interface.json")],
        _ => Vec::new(),
    }
}

/// The bytes an input stands for. `file#a.b` is the value at key `a.b` of a
/// TOML file — `fiducial.toml#brand` — so that a pipeline reading one section
/// is not made stale by an edit to another (`fid add` rewrites the
/// capability list on every install). A key that is absent reads as empty.
pub(crate) fn read_input(root: &Path, input: &str) -> std::io::Result<Vec<u8>> {
    let Some((file, key)) = input.split_once('#') else {
        return std::fs::read(root.join(input));
    };
    let raw = std::fs::read_to_string(root.join(file))?;
    let doc: toml::Value = toml::from_str(&raw)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let found = key.split('.').try_fold(&doc, |v, k| v.get(k));
    Ok(found
        .map(|v| v.to_string())
        .unwrap_or_default()
        .into_bytes())
}

/// `inputs` entries as files, relative to the product root.
///
/// A plain path is kept as written, so a missing one is an error where it is
/// read. A trailing `?` makes it optional. `*` matches within one path
/// segment and `**` any number of segments; a pattern may match nothing, and
/// a file added or removed under it is a changed input like an edited one.
pub(crate) fn expand_inputs(root: &Path, patterns: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for pattern in patterns {
        let (pattern, optional) = match pattern.strip_suffix('?') {
            Some(p) => (p, true),
            None => (pattern.as_str(), false),
        };
        if !pattern.contains('*') {
            if !optional || root.join(pattern).exists() {
                out.push(pattern.to_string());
            }
            continue;
        }
        let segs: Vec<&str> = pattern.split('/').collect();
        let fixed = segs.iter().take_while(|s| !s.contains('*')).count();
        let base = segs[..fixed].join("/");
        let mut files = Vec::new();
        collect_files(&root.join(&base), &base, &mut files);
        out.extend(
            files
                .into_iter()
                .filter(|f| glob_match(&segs, &f.split('/').collect::<Vec<_>>())),
        );
    }
    out.sort();
    out.dedup();
    out
}

fn collect_files(dir: &Path, rel: &str, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let child = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        match entry.file_type() {
            Ok(t) if t.is_dir() => collect_files(&entry.path(), &child, out),
            Ok(t) if t.is_file() => out.push(child),
            _ => {}
        }
    }
}

fn glob_match(pat: &[&str], path: &[&str]) -> bool {
    match (pat.first(), path.first()) {
        (None, None) => true,
        (Some(&"**"), _) => {
            glob_match(&pat[1..], path) || (!path.is_empty() && glob_match(pat, &path[1..]))
        }
        (Some(p), Some(s)) => segment_match(p, s) && glob_match(&pat[1..], &path[1..]),
        _ => false,
    }
}

fn segment_match(pat: &str, s: &str) -> bool {
    match pat.split_once('*') {
        None => pat == s,
        Some((head, tail)) => {
            let Some(rest) = s.strip_prefix(head) else {
                return false;
            };
            (0..=rest.len())
                .filter(|&i| rest.is_char_boundary(i))
                .any(|i| segment_match(tail, &rest[i..]))
        }
    }
}

// ── Check mode ────────────────────────────────────────────────────────────────

/// Outputs a pipeline declares that this product's configuration does not produce.
///
/// A pipeline's `outputs` list is written by the capability author, who cannot
/// know which of them a given product will want: `[identity] storage = "none"`
/// installs the authorization rule without deriving a table, so the migration
/// in that list is never written. Without this, `fid derive --check` demands an
/// artifact the declaration says should not exist — reporting a correctly
/// configured product as broken.
///
/// Kept as a lookup here rather than a field on `Pipeline` because it is a
/// question about *this product's config*, which a TOML file installed once
/// cannot answer.
pub(crate) fn outputs_not_applicable(pipeline: &Pipeline, root: &Path) -> Vec<String> {
    match pipeline.executor.as_str() {
        "fid-identity" => identity_outputs_not_applicable(pipeline, root),
        // Both wrangler configs are declared; the shape writes one of them.
        "fid-deploy"
            if Config::load(&root.join(CONFIG_FILE))
                .is_ok_and(|c| crate::address::Space::is_declared(&c)) =>
        {
            Vec::new()
        }
        "fid-deploy" => Config::load(&root.join(CONFIG_FILE))
            .ok()
            .and_then(|c| deploy_target(pipeline, &c).ok().cloned())
            .map(|t| {
                pipeline
                    .outputs
                    .iter()
                    .filter(|o| **o != t)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default(),
        // `seo` knows the routes, so it owns the sitemap; brand's one-line
        // sitemap is for a product without it. Both writing one was a race
        // a fresh product with every capability lost on its first derive.
        "fid-brand"
            if root.join("pipelines/seo.toml").exists()
                || crate::config::Config::load(&root.join(crate::config::CONFIG_FILE))
                    .is_ok_and(|c| c.brand.noindex) =>
        {
            pipeline
                .outputs
                .iter()
                .filter(|o| o.ends_with("sitemap.xml"))
                .cloned()
                .collect()
        }
        // The design capability is installed in every new product, because the
        // alternative to having a design system is having the default one. But
        // its output is a stylesheet, and a firmware-only product has nowhere
        // to put it: deriving there would create an orphan `apps/web/` tree
        // and then `--check` would demand it forever.
        //
        // So the output is not applicable until the app it belongs to exists.
        // Add one — `fid add app next` — and it starts deriving with no further
        // ceremony.
        // The thesis pipeline waits for two different things.
        //
        // Until a claim is declared, nothing is applicable at all. A scaffolded
        // `thesis.toml` is a page of questions with no `[[thesis]]` in it, and
        // that is a legitimate state — it is the state every product starts in.
        // Demanding a PITCH.md from a product that has not decided what it
        // claims would make the thesis a blocker, which is the one thing it
        // must never be.
        "fid-thesis" if !thesis_is_declared(root) => pipeline.outputs.clone(),

        // Once it is declared, the remaining question is the same one
        // `fid-design` asks. `PITCH.md` sits at the product root and is always
        // applicable — a product having a thesis and a pitch before it has an
        // app is the point. `thesis.ts` is for an app to import, so it waits
        // for one.
        "fid-design" | "fid-thesis" => pipeline
            .outputs
            .iter()
            .filter(|o| {
                // Only the stylesheet and `thesis.ts` wait for an app; the
                // portable exports live at the product root.
                let app_gated = o.ends_with(".css") || o.ends_with(".ts");
                app_gated && !app_root_exists(root, o)
            })
            .cloned()
            .collect(),
        // The firmware's pin map waits for a firmware: a board with no MCU
        // declared has nothing to name.
        // The firmware workflow has jobs only for a product whose nodes run
        // firmware on a board.
        "fid-firmware-ci" if crate::firmware_ci::groups(root).is_ok_and(|g| g.is_empty()) => {
            pipeline.outputs.clone()
        }
        "fid-hardware" if !hardware_declares_firmware(pipeline, root) => pipeline
            .outputs
            .iter()
            .filter(|o| o.ends_with("board.rs"))
            .cloned()
            .collect(),
        // Pages CMS is hosted and reads `.pages.yml`; the Keystatic and Tina
        // workspace the same pipeline derives has no reader. Only that file is
        // an output then.
        "shell"
            if pipeline.name == "cms"
                && crate::config::cms_editor(root).as_deref() == Some("pages") =>
        {
            pipeline
                .outputs
                .iter()
                .filter(|o| o.starts_with("apps/cms/"))
                .cloned()
                .collect()
        }
        // The Payload codegen pipeline calls the Payload CLI through
        // node_modules, so its outputs are not applicable until node_modules
        // exists. `fid derive --check` skips them when node_modules is absent.
        "shell"
            if pipeline.name == "payload-codegen"
                && !root.join("apps/web/node_modules").is_dir() =>
        {
            pipeline.outputs.clone()
        }
        _ => Vec::new(),
    }
}

/// Does the hardware declaration name the MCU the firmware drives? An
/// unreadable one counts as yes: `fid-hardware` reports the parse error.
fn hardware_declares_firmware(pipeline: &Pipeline, root: &Path) -> bool {
    let decl = pipeline
        .args
        .first()
        .cloned()
        .unwrap_or_else(|| crate::hardware::DECLARATION.to_string());
    std::fs::read_to_string(root.join(decl))
        .ok()
        .and_then(|raw| raw.parse::<toml::Table>().ok())
        .is_none_or(|t| t.contains_key("firmware"))
}

/// Is there a real app at the root the output lives under?
///
/// `apps/web/src/app/tokens.css` → is `apps/web` an app? Two segments, because
/// that is the depth every `fid add app` target scaffolds at.
///
/// The test is a manifest, not a directory. The `design` capability installs
/// its own `apps/web/src/app/marks.css`, so the *directory* exists from the
/// moment the capability does — checking for it would mean this guard never
/// fires and a firmware-only product carries a stylesheet it has no way to
/// load. A `package.json` or `Cargo.toml` is what actually says "an app lives
/// here".
/// Why is this output not applicable to this product?
///
/// The note used to state one hardcoded cause — `[identity] storage = "none"` —
/// for every executor that skipped an output. That was already wrong for
/// `fid-design`, whose outputs wait for an app and have nothing to do with
/// identity storage; nobody had noticed, because the note only prints when a
/// stale file is still sitting there, which for `fid-design` it never was.
///
/// A message that names the wrong cause is worse than one that names none: it
/// sends the reader to `fiducial.toml` to change a setting that is not the
/// reason.
fn not_applicable_reason(pipeline: &Pipeline, output: &str, root: &Path) -> String {
    match pipeline.executor.as_str() {
        "fid-identity" => "[identity] storage = \"none\"".to_string(),
        "fid-thesis" if !thesis_is_declared(root) => {
            format!("no thesis is declared in {}", crate::thesis::THESIS_FILE)
        }
        "fid-design" | "fid-thesis" if !app_root_exists(root, output) => {
            "there is no app at that path".to_string()
        }
        "fid-hardware" => "hardware/product.toml declares no `[firmware] mcu`".to_string(),
        "fid-firmware-ci" => "no node runs a firmware program on a board".to_string(),
        "shell" if pipeline.name == "cms" => {
            "[cms] editor = \"pages\" is hosted and needs no apps/cms workspace".to_string()
        }
        "shell" if pipeline.name == "payload-codegen" => {
            "apps/web/node_modules is absent (run pnpm install in apps/web first)".to_string()
        }
        other => format!("`{other}` does not derive it in this configuration"),
    }
}

/// Has this product declared a thesis yet?
///
/// A missing or unparseable `thesis.toml` counts as "not yet" rather than as an
/// error. This function only decides whether to *ask* for derived artifacts;
/// `run_fid_thesis` is where a malformed declaration is reported, with the
/// parse error the author needs. Reporting it from here would surface a TOML
/// syntax error as "your pipeline outputs are missing", which points at the
/// wrong file.
fn thesis_is_declared(root: &Path) -> bool {
    std::fs::read_to_string(root.join(crate::thesis::THESIS_FILE))
        .ok()
        .and_then(|raw| crate::thesis::parse(&raw).ok())
        .is_some_and(|f| !f.thesis.is_empty())
}

fn app_root_exists(root: &Path, output: &str) -> bool {
    let mut parts = Path::new(output).components();
    let (Some(a), Some(b)) = (parts.next(), parts.next()) else {
        // Not an app-shaped path at all — assume the author meant it.
        return true;
    };
    let app = root.join(a.as_os_str()).join(b.as_os_str());
    app.join("package.json").is_file() || app.join("Cargo.toml").is_file()
}

fn identity_outputs_not_applicable(pipeline: &Pipeline, root: &Path) -> Vec<String> {
    let Ok(config) = Config::load(&root.join(crate::config::CONFIG_FILE)) else {
        return Vec::new();
    };
    // `storage = "none"` derives no table at all, so every `.sql` output goes.
    if !config.identity.stores_grants() {
        return pipeline
            .outputs
            .iter()
            .filter(|o| {
                Path::new(o.as_str())
                    .extension()
                    .is_some_and(|e| e == "sql")
            })
            .cloned()
            .collect();
    }
    // The audit table is opt-in, so its migration is an output this product
    // does not produce unless it asked for one.
    if !config.identity.audit {
        return pipeline
            .outputs
            .iter()
            .filter(|o| o.ends_with("0002_audit.sql"))
            .cloned()
            .collect();
    }
    Vec::new()
}

/// What a deterministic executor would write for its first `.ts` output.
///
/// `None` for an executor that is not a pure function of committed
/// declarations — one that shells out to a tool, or reads something the lock
/// already tracks. Those cannot be re-run for free, and guessing at their
/// output would report noise as staleness.
///
/// The doc on [`outputs_with_moved_inputs`] explains why this exists at all.
/// It named generalizing beyond `fid-schema` as "a change worth making when a
/// second one needs it"; `fid-adapters` is that second one.
fn expected_output(pipeline: &Pipeline, root: &Path) -> Option<String> {
    match pipeline.executor.as_str() {
        "fid-schema" => {
            // A migration set that does not validate is reported by `fid
            // derive` with the reason. Repeating it here as "stale" would be
            // worse information, not more.
            let migrations = crate::schema::discover(root).ok()?;
            Some(crate::schema::render_manifest(&migrations))
        }
        // Same reasoning: a config that does not load, or an `[ai]` block that
        // does not validate, is `fid derive`'s error to report precisely.
        "fid-adapters" => {
            let config = Config::load(&root.join(crate::config::CONFIG_FILE)).ok()?;
            render_adapters_factory(&config).ok()
        }
        _ => None,
    }
}

/// Artifacts whose *inputs* moved, found by regenerating and comparing.
///
/// `fid derive --check` hashes declared outputs against `fiducial.lock`. That
/// catches a hand-edited artifact, and misses the opposite: adding
/// `migrations/0003_x.sql` and forgetting to re-run `fid derive` leaves a
/// manifest whose file is byte-identical to what the lock recorded, so the
/// check passes — and the migration silently never runs. That is precisely the
/// class of failure the migration system exists to prevent, so it cannot be
/// the one it ships with.
///
/// The same hole was open under `fid-adapters`, and nothing had noticed
/// because until `[ai] model` there was no declaration a product would edit
/// *often*: switching `database = "none"` to `"d1"` and forgetting to re-run
/// derive passed `--check` and shipped a Worker still constructing
/// `NoneDatabase`. A declaration nothing gates is documentation.
///
/// Both executors are pure functions of committed declarations, so the honest
/// check is to run them and compare — see [`expected_output`].
/// Untranslated values, less the keys declared identical on purpose.
fn untranslated_except_same(
    findings: &crate::i18n::Findings,
    same: &[String],
) -> BTreeMap<String, Vec<String>> {
    findings
        .untranslated
        .iter()
        .map(|(l, keys)| {
            (
                l.clone(),
                keys.iter()
                    .filter(|k| !same.contains(k))
                    .cloned()
                    .collect::<Vec<_>>(),
            )
        })
        .filter(|(_, keys)| !keys.is_empty())
        .collect()
}

/// For `--check`: values a locale left identical to the default locale.
///
/// A Serbian sentence that is still the English one is complete in every
/// structural sense, so nothing else notices it (the paper's study, case
/// W12). It is a missing translation all the same (MISSION.md 1c). A value
/// that really is the same everywhere is declared in `[i18n] same`.
fn untranslated_values(pipeline: &Pipeline, root: &Path) -> Vec<String> {
    let Ok(config) = Config::load(&root.join(crate::config::CONFIG_FILE)) else {
        return Vec::new();
    };
    let dir = pipeline
        .args
        .first()
        .cloned()
        .unwrap_or_else(|| config.i18n.messages_dir().to_string());
    let Ok(default_locale) = config.i18n.default_locale() else {
        return Vec::new();
    };
    let mut catalogs = BTreeMap::new();
    for f in expand_inputs(root, &[format!("{dir}/*.json")]) {
        let path = root.join(&f);
        let Some(locale) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Ok(c) = crate::i18n::load_catalog(&path) else {
            return Vec::new();
        };
        catalogs.insert(locale.to_string(), c);
    }
    let Ok(findings) = crate::i18n::compare(&catalogs, default_locale) else {
        return Vec::new();
    };
    untranslated_except_same(&findings, &config.i18n.same)
        .into_iter()
        .flat_map(|(locale, keys)| {
            let dir = dir.clone();
            keys.into_iter().map(move |k| {
                format!(
                    "  {dir}/{locale}.json: `{k}` is identical to {default_locale} — translate it, \
                     or declare it in `[i18n] same` if it is the same in every language"
                )
            })
        })
        .collect()
}

fn outputs_with_moved_inputs(pipeline: &Pipeline, root: &Path) -> Vec<String> {
    let Some(expected) = expected_output(pipeline, root) else {
        return Vec::new();
    };

    pipeline
        .outputs
        .iter()
        .filter(|out| {
            Path::new(out.as_str())
                .extension()
                .is_some_and(|e| e == "ts")
                && std::fs::read_to_string(root.join(out.as_str()))
                    .map(|actual| actual != expected)
                    .unwrap_or(false)
        })
        .cloned()
        .collect()
}

/// `fid-hardware` regenerated in memory and compared with what is committed.
///
/// Its outputs are a function of the committed declaration, its inputs and
/// the committed solver answers, so a hash against `fiducial.lock` is not
/// enough: a platform change to what the executor writes left a product's
/// `layout.json` stale while `--check` passed. The solver is never run here
/// (`place::check_only`); a model whose committed answer no longer fits is
/// reported instead.
fn hardware_drift(pipeline: &Pipeline, root: &Path) -> Vec<String> {
    let decl = pipeline
        .args
        .first()
        .map(|s| s.as_str())
        .unwrap_or(crate::hardware::DECLARATION);
    crate::place::check_only(true);
    let loaded = crate::hardware::load(root, decl);
    let skip = outputs_not_applicable(pipeline, root);
    let issues = match loaded {
        Err(e) => vec![format!(
            "  `{}`: does not derive from what is committed — {e:#}",
            pipeline.name
        )],
        Ok((product, solved)) => pipeline
            .outputs
            .iter()
            .filter(|out| !skip.contains(*out))
            .filter_map(|out| {
                let want = crate::hardware::render_output(out, &product, &solved, root);
                match (want, std::fs::read_to_string(root.join(out.as_str()))) {
                    (Ok(want), Ok(have)) if want == have => None,
                    (Err(e), _) => Some(format!("  {out}: cannot be derived — {e:#}")),
                    _ => Some(format!(
                        "  {out}: stale — not what this fid ({}) derives from its inputs: \
                         an input or the generator changed (run `fid derive`)",
                        crate::capability::PLATFORM_VERSION
                    )),
                }
            })
            .collect(),
    };
    crate::place::check_only(false);
    issues
}

fn run_check(pipelines: &[&Pipeline], lock: &Lock, root: &Path) -> Result<()> {
    let mut issues: Vec<String> = Vec::new();

    for pipeline in pipelines {
        let before = issues.len();
        let inputs = pipeline_inputs(pipeline, root);
        // A file matched by a pattern when the pipeline ran and gone now (a
        // deleted locale, a removed migration) is a changed input too.
        for (path, rec) in &lock.inputs {
            if rec.pipelines.contains(&pipeline.name)
                && !inputs.contains(path)
                && !root.join(path.split('#').next().unwrap_or(path)).exists()
            {
                issues.push(format!(
                    "  {path}: read by `{}` when it last ran, and gone now — \
                     its outputs may no longer follow (run `fid derive`)",
                    pipeline.name
                ));
            }
        }
        for input in inputs {
            match (lock.inputs.get(&input), read_input(root, &input)) {
                (_, Err(e)) => issues.push(format!(
                    "  {input}: input to `{}` is unreadable — {e}",
                    pipeline.name
                )),
                (None, Ok(_)) => issues.push(format!(
                    "  {input}: input to `{}` was never recorded (run `fid derive`)",
                    pipeline.name
                )),
                (Some(rec), Ok(content)) if sha256_hex(&content) != rec.hash => {
                    issues.push(format!(
                        "  {input}: changed since `{}` last ran (lock:{} file:{}) — \
                         its outputs may no longer follow from it (run `fid derive`)",
                        pipeline.name,
                        short_hash(&rec.hash),
                        short_hash(&sha256_hex(&content)),
                    ))
                }
                _ => {}
            }
        }
        // Regenerated by *this* fid: a difference is an input that moved or
        // a generator that did. A product last derived by an older fid gets
        // the second, with no input touched — reported as "inputs changed",
        // that was a mystery (0.2.1 passed the same product).
        for out in outputs_with_moved_inputs(pipeline, root) {
            issues.push(format!(
                "  {out}: stale — not what this fid ({}) derives from its inputs: \
                 an input or the generator changed (run `fid derive`)",
                crate::capability::PLATFORM_VERSION
            ));
        }
        // Regenerated only when no input moved: a moved input already says
        // the outputs may not follow, and re-derive is the answer either way.
        if pipeline.executor == "fid-hardware" && issues.len() == before {
            issues.extend(hardware_drift(pipeline, root));
        }
        if pipeline.executor == "fid-protocol" {
            let decl = pipeline
                .args
                .first()
                .map(String::as_str)
                .unwrap_or(crate::protocol::DECLARATION);
            if let Ok(file) = crate::protocol::load(root, decl) {
                issues.extend(crate::protocol::typed_literals(root, &file));
            }
        }
        if pipeline.executor == "fid-legal" || pipeline.executor == "fid-consent" {
            issues.extend(crate::legal::preticked_consent(root));
        }
        if pipeline.executor == "fid-analytics" {
            if let Ok(config) = Config::load(&root.join(crate::config::CONFIG_FILE)) {
                if let Some(problem) = crate::analytics::problem(
                    &config.analytics.providers,
                    &config.capabilities.enabled,
                ) {
                    issues.push(format!("  fid-analytics: {problem}"));
                }
            }
        }
        if pipeline.executor == "fid-i18n" {
            issues.extend(untranslated_values(pipeline, root));
            if let Ok(config) = Config::load(&root.join(crate::config::CONFIG_FILE)) {
                issues.extend(crate::i18n::locale_literals(root, &config.i18n.locales));
            }
        }
        if pipeline.executor == "fid-hardware" {
            let decl = pipeline
                .args
                .first()
                .map(|s| s.as_str())
                .unwrap_or(crate::hardware::DECLARATION);
            if let Ok(raw) = std::fs::read_to_string(root.join(decl)) {
                if let Ok(product) = toml::from_str::<crate::hardware::Product>(&raw) {
                    issues.extend(crate::hardware::firmware_pin_literals(root, &product));
                    issues.extend(crate::hardware::linker_regions(root, &product));
                }
            }
        }
        let skip = outputs_not_applicable(pipeline, root);
        let (web_framework, mirrors) = named_apps(root);
        let outputs: Vec<String> = pipeline
            .outputs
            .iter()
            .filter(|o| !skip.contains(o))
            .flat_map(|o| {
                std::iter::once(o.clone()).chain(
                    mirrors
                        .iter()
                        .filter(|_| mirrors_apply(pipeline, root))
                        .filter_map(|app| crate::apps::mirror_path(o, &web_framework, app))
                        .collect::<Vec<_>>(),
                )
            })
            .collect();
        for out in &outputs {
            let abs = root.join(out);
            match lock.artifacts.get(out.as_str()) {
                None => {
                    issues.push(format!(
                        "  {out}: not in fiducial.lock (run `fid derive` first)"
                    ));
                }
                Some(record) => match std::fs::read(&abs) {
                    Err(e) => {
                        issues.push(format!("  {out}: missing — {e}"));
                    }
                    Ok(content) => {
                        let actual = sha256_hex(&content);
                        if actual != record.hash {
                            issues.push(format!(
                                "  {out}: stale (lock:{} file:{}) — run `fid derive`",
                                short_hash(&record.hash),
                                short_hash(&actual),
                            ));
                        }
                    }
                },
            }
        }
    }

    let enabled = Config::load(&root.join(crate::config::CONFIG_FILE))
        .map(|c| c.capabilities.enabled)
        .unwrap_or_default();
    let (drift, _) = crate::commands::doctor::platform_drift(root, lock, &enabled);
    issues.extend(drift.into_iter().map(|d| format!("  {d}")));
    issues.extend(crate::gate::problems(
        root,
        lock.templates.contains_key(".github/workflows/ci.yml"),
    ));
    issues.extend(crate::shadow::copies(root, pipelines));
    issues.extend(address_route_issues(root));

    if issues.is_empty() {
        println!("✦ fid derive --check — all artifacts fresh");
        Ok(())
    } else {
        eprintln!("✗ fid derive --check failed:\n{}", issues.join("\n"));
        bail!("stale artifacts detected");
    }
}

// ── Built-in fid-validate executor ───────────────────────────────────────────

/// Validate each output listed in the pipeline against its declared schema.
///
/// Supported schema names (pipeline `args[0]`):
///   - `board-interface` — validates JSON against the `BoardInterface` schema
///
/// Does not run any external process; validates in-process using `fiducial-eda`.
fn run_fid_validate(pipeline: &Pipeline, working_dir: &Path) -> Result<()> {
    let schema = pipeline
        .args
        .first()
        .map(|s| s.as_str())
        .unwrap_or("board-interface");

    match schema {
        "board-interface" => {
            for out in &pipeline.outputs {
                let abs = working_dir.join(out);
                let json =
                    std::fs::read_to_string(&abs).with_context(|| format!("reading {out}"))?;
                validate_board_interface(&json).map_err(|e| anyhow::anyhow!("{out}: {e}"))?;
            }
            Ok(())
        }
        other => bail!("fid-validate: unknown schema `{other}` (supported: board-interface)"),
    }
}

// ── Built-in fid-hardware executor ───────────────────────────────────────────

/// Solve `hardware/product.toml` (or `args[0]`) and write each output by file
/// name — see `crate::hardware`. Nothing is written unless everything solves:
/// a part that does not fit fails the pipeline with the part and the fact to
/// change, before a single file moves.
fn run_fid_hardware(pipeline: &Pipeline, working_dir: &Path) -> Result<()> {
    let decl = pipeline
        .args
        .first()
        .map(|s| s.as_str())
        .unwrap_or(crate::hardware::DECLARATION);
    let (product, solved) = crate::hardware::load(working_dir, decl)?;
    let skip = outputs_not_applicable(pipeline, working_dir);
    let rendered = pipeline
        .outputs
        .iter()
        .filter(|out| !skip.contains(out))
        .map(|out| {
            Ok((
                out,
                crate::hardware::render_output(out, &product, &solved, working_dir)?,
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    for (out, text) in rendered {
        let abs = working_dir.join(out);
        if let Some(parent) = abs.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&abs, text).with_context(|| format!("writing {out}"))?;
    }
    if let Some(v) = solved.cost_violation {
        bail!("cost: {v}");
    }
    let literal = crate::hardware::firmware_pin_literals(working_dir, &product);
    if !literal.is_empty() {
        bail!("firmware types what the board already declares (a pin, an address, a command or a wait):\n{}", literal.join("\n"));
    }
    Ok(())
}

// ── Built-in fid-mesh executor ───────────────────────────────────────────────

/// Parts the `fid-mesh` executor can generate, selected by output file stem.
const MESH_PARTS: &[&str] = &["case-base", "case-lid", "gasket", "case", "board", "tray"];

/// Generate case geometry declared by a `board.interface.json` outline.
///
/// `args[0]` is the path to the board interface JSON (default
/// `board/board.interface.json`).
///
/// Each output is addressed by **stem** and **extension**, which are
/// orthogonal: the stem picks the part, the extension picks the format. So
/// `enclosure/case-base.stl` and `enclosure/case-base.glb` are the same
/// geometry in two encodings.
///
/// | Stem | Part |
/// |---|---|
/// | `case-base` | base tray with the gasket groove |
/// | `case-lid` | lid with the compression tongue (print orientation) |
/// | `gasket` | gasket ring — **print in TPU** |
/// | `case` | exploded assembly, for rendering |
/// | `board` | the bare PCB, extruded |
/// | `tray` | simple open tray, no seal |
///
/// Connectors that declare a `mount` are punched through the base walls, sized
/// from their `type`'s body envelope. The declaration is validated before any
/// geometry is written: an opening that reaches the gasket groove fails the
/// pipeline rather than shipping a case that slices cleanly and leaks.
///
/// Runs in-process — no CAD tool required in CI.
fn run_fid_mesh(pipeline: &Pipeline, working_dir: &Path) -> Result<()> {
    let source = pipeline
        .args
        .first()
        .map(|s| s.as_str())
        .unwrap_or("board/board.interface.json");

    let json = std::fs::read_to_string(working_dir.join(source))
        .with_context(|| format!("reading {source}"))?;
    let bi = validate_board_interface(&json).map_err(|e| anyhow::anyhow!("{source}: {e}"))?;

    let outline_decl = bi.outline.ok_or_else(|| {
        anyhow::anyhow!("{source} declares no `outline`; nothing for the mesh pipeline to derive")
    })?;

    // validate() already rejected unknown tolerance names and out-of-range
    // enclosure overrides, so this conversion cannot fail.
    let tolerance = match outline_decl.tolerance.as_str() {
        "resin" => ToleranceClass::Resin,
        "cnc" => ToleranceClass::Cnc,
        _ => ToleranceClass::Fdm,
    };
    let outline = BoardOutline::new(outline_decl.width_mm, outline_decl.height_mm)
        .with_thickness(outline_decl.thickness_mm)
        .with_tolerance(tolerance);

    let mut params = CaseParams::from_outline(&outline);
    if let Some(e) = &outline_decl.enclosure {
        if let Some(v) = e.headroom_mm {
            params.headroom_mm = v;
        }
        if let Some(v) = e.lid_thickness_mm {
            params.lid_thickness_mm = v;
        }
        if let Some(v) = e.gasket_width_mm {
            params.gasket_width_mm = v;
        }
        if let Some(v) = e.gasket_height_mm {
            params.gasket_height_mm = v;
        }
        if let Some(v) = e.gasket_compression {
            params.gasket_compression = v;
        }
        if let Some(v) = e.standoff_height_mm {
            params.standoff_height_mm = v;
        }
        if let Some(v) = e.standoff_size_mm {
            params.standoff_size_mm = v;
        }
        if let Some(v) = e.fastener_diameter_mm {
            params.fastener_diameter_mm = v;
        }
    }

    // Every connector that declares a mount becomes an opening. Size comes
    // from the connector's family unless the declaration overrides it —
    // validate() already rejected a mount whose family implies nothing, so
    // the envelope is present here.
    let mut cutouts: Vec<Cutout> = Vec::new();
    for c in &bi.connectors {
        let Some(m) = &c.mount else { continue };
        let (w, h) = m
            .envelope(&c.kind)
            .ok_or_else(|| anyhow::anyhow!("{source}: connector {} has no body envelope", c.id))?;
        let side = Side::from_name(&m.side)
            .ok_or_else(|| anyhow::anyhow!("{source}: connector {} has an unknown side", c.id))?;
        cutouts.push(
            Cutout::new(&c.id, side, m.offset_mm, w, h).with_z_offset(m.z_offset_mm.unwrap_or(0.0)),
        );
    }

    let case = Case::new(outline).with_params(params).with_cutouts(cutouts);

    // Validate before writing anything. A cutout that breaches the seal or
    // runs off its wall produces geometry a slicer accepts, so the only place
    // it can still be reported against the declaration is here.
    case.validate()
        .map_err(|e| anyhow::anyhow!("{source}: {e}"))?;

    for out in &pipeline.outputs {
        let path = Path::new(out);
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| anyhow::anyhow!("fid-mesh: output `{out}` has no file name"))?;

        let mesh = match stem {
            "case-base" => case.base(),
            "case-lid" => case.lid(),
            "gasket" => case.gasket(),
            "case" => case.exploded(),
            "board" => extrude_board(&outline),
            "tray" => enclosure_for(&outline),
            other => bail!(
                "fid-mesh: unknown part `{other}` in output `{out}` (expected one of: {})",
                MESH_PARTS.join(", ")
            ),
        };

        let bytes = match path.extension().and_then(|e| e.to_str()) {
            Some("stl") => to_stl_binary(&mesh),
            Some("glb") => to_glb(&mesh),
            _ => bail!("fid-mesh: unsupported output `{out}` (expected .stl or .glb)"),
        };

        let abs = working_dir.join(out);
        if let Some(parent) = abs.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
        std::fs::write(&abs, bytes).with_context(|| format!("writing {out}"))?;
    }

    Ok(())
}

// ── Built-in fid-i18n executor ───────────────────────────────────────────────

/// Compare every locale catalog against the default, then generate typed keys.
///
/// Principle 1c made mechanical: a missing translation is a missing artifact, so
/// it fails here rather than rendering a key to a reader.
///
/// `args[0]` is the messages directory (default `messages`). Outputs are the
/// TypeScript modules to write — usually one.
fn run_fid_i18n(pipeline: &Pipeline, working_dir: &Path) -> Result<()> {
    // The config owns two facts this executor needs: where the catalogs live,
    // and which locale is the fallback. Loaded once, up front.
    let config = Config::load(&working_dir.join(crate::config::CONFIG_FILE))
        .context("fid-i18n needs [i18n] in fiducial.toml")?;

    // `args[0]` overrides the declaration for an unusual layout; the
    // declaration is the default, so the directory is stated in one place.
    let dir_name = pipeline
        .args
        .first()
        .map(|s| s.as_str())
        .unwrap_or_else(|| config.i18n.messages_dir());
    let dir = working_dir.join(dir_name);

    if !dir.is_dir() {
        bail!(
            "fid-i18n: `{dir_name}/` does not exist.\n\
             Message catalogs live there, one JSON file per locale."
        );
    }

    // The catalogs on disk are the declaration; the locale set is read from
    // them rather than from config, so adding a file is all it takes.
    let mut catalogs: BTreeMap<String, crate::i18n::Catalog> = BTreeMap::new();
    for entry in std::fs::read_dir(&dir).with_context(|| format!("reading {dir_name}/"))? {
        let path = entry?.path();
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let Some(locale) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        catalogs.insert(locale.to_string(), crate::i18n::load_catalog(&path)?);
    }

    if catalogs.is_empty() {
        bail!("fid-i18n: no `{dir_name}/<locale>.json` catalogs found");
    }

    // The default locale is declared, not guessed from the directory listing.
    let default_locale = config.i18n.default_locale()?.to_string();

    if !catalogs.contains_key(&default_locale) {
        bail!(
            "fid-i18n: the default locale `{default_locale}` has no catalog.\n\
             Expected {dir_name}/{default_locale}.json"
        );
    }

    let tag_problems: Vec<String> = catalogs
        .iter()
        .flat_map(|(locale, c)| {
            crate::i18n::locale_tag_problems(locale, c)
                .into_iter()
                .map(move |m| format!("  {dir_name}/{locale}.json: {m}"))
        })
        .collect();
    let named = crate::i18n::locale_literals(working_dir, &config.i18n.locales);
    if !named.is_empty() {
        bail!(
            "fid-i18n: code names a locale directly, a second copy of `[i18n]`:\n{}",
            named.join("\n")
        );
    }
    if !tag_problems.is_empty() {
        bail!(
            "fid-i18n: a locale tag is wrong — dates, numbers and plurals would \
             format for another language or script:\n{}",
            tag_problems.join("\n")
        );
    }
    let findings = crate::i18n::compare(&catalogs, &default_locale)?;

    if findings.is_fatal() {
        let mut message = String::from("fid-i18n: the catalogs are not complete.\n");
        for (locale, keys) in &findings.missing {
            message.push_str(&format!(
                "\n  {dir_name}/{locale}.json is missing {} key(s):\n",
                keys.len()
            ));
            for key in keys.iter().take(10) {
                message.push_str(&format!("    {key}\n"));
            }
            if keys.len() > 10 {
                message.push_str(&format!("    … and {} more\n", keys.len() - 10));
            }
        }
        for (locale, keys) in &findings.placeholder_mismatch {
            message.push_str(&format!(
                "\n  {dir_name}/{locale}.json has {} key(s) whose placeholders \
                 differ from {default_locale}:\n",
                keys.len()
            ));
            for key in keys.iter().take(10) {
                message.push_str(&format!("    {key}\n"));
            }
            message.push_str(
                "    A placeholder in one locale and not the other means a reader\n\
                 \x20   sees a literal `{name}`, or loses the value entirely.\n",
            );
        }
        message.push_str(
            "\nA missing translation is a missing artifact, not a fallback \
             (MISSION.md 1c).\n",
        );
        bail!(message);
    }

    // Untranslated values are a warning here and a failure in `--check`: a
    // locale just seeded from the default is work in progress on a laptop,
    // and never something a reader sees. See `untranslated_values`.
    for (locale, keys) in &untranslated_except_same(&findings, &config.i18n.same) {
        println!(
            "\n    ⚠ {locale}: {} value(s) identical to {default_locale} — likely untranslated",
            keys.len()
        );
        for key in keys.iter().take(5) {
            println!("      {key}");
        }
    }

    let rendered = crate::i18n::render_typescript(&catalogs, &default_locale)?;
    for out in &pipeline.outputs {
        let abs = working_dir.join(out);
        if let Some(parent) = abs.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating parent for `{out}`"))?;
        }
        std::fs::write(&abs, &rendered).with_context(|| format!("writing {out}"))?;
    }

    Ok(())
}

// ── Built-in fid-brand executor ───────────────────────────────────────────────

/// One declaration in, a handful of static artifacts out.
///
/// `[brand]` in `fiducial.toml` is the declaration; each output is addressed by
/// **file name**, the same way `fid-mesh` addresses parts by stem — the name
/// says which artifact, the pipeline's `outputs` says where it lands.
///
/// | File name | Derives |
/// |---|---|
/// | `robots.txt` | crawler policy pointing at the sitemap |
/// | `sitemap.xml` | the domain root — a real route list is a router's declaration, not brand's |
/// | `site.webmanifest` | app name/colours, pointing at the generated favicon |
/// | `favicon.svg` | a vector mark from the trading name's initials — no rasterizer required |
/// | `organization.jsonld` | a `schema.org` `Organization` record |
///
/// Rendering itself is pure and lives in `crate::brand`; this function is only
/// I/O — reading the declaration, and writing what it renders.
fn run_fid_brand(pipeline: &Pipeline, working_dir: &Path) -> Result<()> {
    let config = Config::load(&working_dir.join(crate::config::CONFIG_FILE))
        .context("fid-brand needs [brand] in fiducial.toml")?;
    let brand = &config.brand;

    if brand.is_empty() {
        bail!(
            "fid-brand: [brand] is not declared in fiducial.toml.\n\
             Add [brand] with legal_name, trading_name, domain and contact_email \
             (the `brand` capability seeds a placeholder — `fid add brand`)."
        );
    }
    brand.validate()?;

    let skip = outputs_not_applicable(pipeline, working_dir);
    for out in pipeline.outputs.iter().filter(|o| !skip.contains(o)) {
        let path = Path::new(out);
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| anyhow::anyhow!("fid-brand: output `{out}` has no file name"))?;

        let content = match name {
            "robots.txt" => crate::brand::render_robots(&brand.domain, !brand.noindex),
            "sitemap.xml" => crate::brand::render_sitemap(&brand.domain),
            "site.webmanifest" => crate::brand::render_manifest(
                &brand.trading_name,
                brand.short_name.as_deref().unwrap_or(&brand.trading_name),
                brand.primary_color(),
                brand.background_color(),
            ),
            // The declared file wins over the generated initials, and the
            // output stays derived either way — so `fid derive --check` still
            // guards it and editing the copy in place still fails, which is the
            // property that makes the override safe rather than a hole.
            "favicon.svg" => match brand.favicon.as_deref() {
                Some(src) => {
                    let from = working_dir.join(src);
                    std::fs::read_to_string(&from).with_context(|| {
                        format!(
                            "fid-brand: [brand] favicon = \"{src}\" could not be read.\n\
                             The path is relative to the product root, and the file must exist \
                             before `fid derive` runs. Remove the key to fall back to the \
                             generated mark."
                        )
                    })?
                }
                None => crate::brand::render_favicon_svg(
                    &brand.trading_name,
                    brand.primary_color(),
                    brand.background_color(),
                ),
            },
            "organization.jsonld" => crate::brand::render_jsonld(
                &brand.legal_name,
                &brand.trading_name,
                &brand.domain,
                &brand.contact_email,
            ),
            "brand.ts" => crate::brand::render_brand_ts(brand),
            other => bail!(
                "fid-brand: unknown output `{other}` (supported: robots.txt, sitemap.xml, \
                 site.webmanifest, favicon.svg, organization.jsonld, brand.ts)"
            ),
        };

        let abs = working_dir.join(out);
        if let Some(parent) = abs.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating parent for `{out}`"))?;
        }
        std::fs::write(&abs, content).with_context(|| format!("writing {out}"))?;
    }

    Ok(())
}

// ── Built-in fid-thesis executor ─────────────────────────────────────────────

/// Derive the pitch and the importable claim from `thesis.toml`.
///
/// **The claim was being retyped, and the copies had already diverged.** The first product
/// states it three ways: once in `MISSION.md`, again in `messages/en.json`'s
/// description, and a third wording in `README.md`. Three hand-written restatements of one
/// claim, with no source among them — so no one could say which was canonical,
/// and nothing could notice when a fourth appeared.
///
/// This executor writes two files and neither is prose to be re-edited:
///
/// - `PITCH.md` — the arc assembled in the order you would say it out loud.
/// - `thesis.ts` — the claim and its parts as a typed constant, so a landing
///   page or a metadata export *imports* the sentence instead of retyping it.
///
/// Deliberately not derived here: `README.md`, the i18n catalogs, or the hero
/// copy. Those are hand-written and stay that way — a generated region inside a
/// translated catalog would mean deriving Serbian from an English claim through
/// a pipeline that has no translator. `fid advise` checks them against the
/// thesis instead and flags drift without rewriting, which is advice, not a
/// gate. `docs/specs/2026-09-21-the-thesis-is-a-fact.md` argues the boundary.
fn run_fid_thesis(pipeline: &Pipeline, working_dir: &Path) -> Result<()> {
    let path = working_dir.join(crate::thesis::THESIS_FILE);
    let raw = std::fs::read_to_string(&path).with_context(|| {
        format!(
            "fid-thesis needs {}. Declare one with `fid thesis set \"<claim>\"` — \
             a single sentence is enough.",
            crate::thesis::THESIS_FILE
        )
    })?;
    let file = crate::thesis::parse(&raw)?;

    // A scaffolded thesis.toml with no `[[thesis]]` in it is the state every
    // product starts in, so it derives nothing and says nothing. Declaring a
    // claim starts the derivation with no further ceremony.
    if file.thesis.is_empty() {
        return Ok(());
    }
    let current = crate::thesis::current(&file)?;

    // The product's own name, for the pitch heading. `[product] name` is the
    // declaration; falling back to the directory name keeps this working in a
    // product that has a thesis before it has a fiducial.toml, which is the
    // order this whole feature is arguing for.
    let product_name = Config::load(&working_dir.join(crate::config::CONFIG_FILE))
        .ok()
        .map(|c| c.product.name)
        .or_else(|| {
            working_dir
                .file_name()
                .and_then(|s| s.to_str())
                .map(str::to_string)
        })
        .unwrap_or_else(|| "This product".to_string());

    // Consult the same applicability rule `fid derive` and `fid dash` use.
    // Writing an output the pipeline has already declared inapplicable creates
    // the orphan it was meant to prevent — `apps/web/src/generated/thesis.ts`
    // in a product with no `apps/web`, conjuring three directories and then
    // reporting the file as one that "is no longer derived but still exists".
    let skip = outputs_not_applicable(pipeline, working_dir);

    for out in &pipeline.outputs {
        if skip.contains(out) {
            continue;
        }
        let name = Path::new(out)
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| anyhow::anyhow!("fid-thesis: output `{out}` has no file name"))?;

        let content = match name {
            "PITCH.md" => crate::thesis::render_pitch_md(current, &product_name, "fid-thesis"),
            "thesis.ts" => crate::thesis::render_ts(current, "fid-thesis"),
            other => bail!("fid-thesis: unknown output `{other}` (supported: PITCH.md, thesis.ts)"),
        };

        write_output(working_dir, out, &content)?;
    }

    Ok(())
}

// ── Built-in fid-deploy executor ─────────────────────────────────────────────

/// Generate `wrangler.toml` from `[adapters]` + `[deploy]`.
///
/// **Which bindings a Worker needs is derivable, and was being hand-copied.**
/// `[adapters] database = "d1"` already says the product wants D1, and
/// `D1Database` already reads a fixed `env.DB` — so the `[[d1_databases]]`
/// block with `binding = "DB"` is a *derivation* of facts already declared,
/// not a seventh place to state them.
///
/// It was being hand-copied, and it was already wrong: the `worker-cloudflare`
/// template shipped commented examples binding `MY_DB` and `MY_BUCKET`, while
/// every adapter reads `DB` and `BUCKET`. Following the template's own example
/// produced a Worker that threw at the first query — the exact class of defect
/// this platform exists to delete, sitting inside the platform.
///
/// What the account knows and nothing can derive — a D1 database id, a bucket
/// name, a route — stays declared in `[deploy]`, and the bindings are
/// generated around it.
fn run_fid_deploy(pipeline: &Pipeline, working_dir: &Path) -> Result<()> {
    let config = Config::load(&working_dir.join(crate::config::CONFIG_FILE))
        .context("fid-deploy needs [deploy] in fiducial.toml")?;

    // Installing this pipeline is choosing Cloudflare: a product that has not
    // named a deploy vendor gets it, rather than failing its first derive on
    // a setting the platform never wrote. An explicit other choice is refused.
    let vendor = config.adapters.get("deploy").unwrap_or("cloudflare");
    if vendor != "cloudflare" {
        bail!(
            "fid-deploy: [adapters] deploy = \"{vendor}\" — this executor \
             generates a Cloudflare Worker config. Set deploy = \"cloudflare\", \
             or remove pipelines/deploy.toml if this product ships elsewhere."
        );
    }
    config.deploy.validate(&config.adapters)?;

    if crate::address::Space::is_declared(&config) {
        return run_fid_deploy_units(pipeline, working_dir, &config);
    }

    let target = deploy_target(pipeline, &config)?;

    let plan = deploy_plan(&config)?;

    // The **output path decides the format**, the same way `pipelines/brand.toml`
    // lets a file name say which artifact it is. `wrangler` reads either, and
    // which one a product wants is not a second decision: an `apps/worker/`
    // Worker conventionally carries `wrangler.toml`, while a SvelteKit product
    // carries `wrangler.jsonc` at its root because that is the file
    // `@sveltejs/adapter-cloudflare` looks for.
    let out = if target.ends_with(".json") || target.ends_with(".jsonc") {
        render_wrangler_jsonc(&plan)
    } else {
        render_wrangler_toml(&plan)
    };

    let abs = working_dir.join(target);
    if let Some(parent) = abs.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating parent for `{target}`"))?;
    }
    std::fs::write(&abs, out).with_context(|| format!("writing {target}"))?;
    Ok(())
}

/// Which declared output this product's deploy shape writes.
///
/// The pipeline lists both: `apps/worker/wrangler.toml` for a standalone
/// Worker, `apps/web/wrangler.jsonc` for an app that is the Worker. A product
/// that declares only one (an older pipeline, or one it edited) gets that one.
fn deploy_target<'p>(pipeline: &'p Pipeline, config: &Config) -> Result<&'p String> {
    let first = pipeline
        .outputs
        .first()
        .ok_or_else(|| anyhow::anyhow!("fid-deploy: pipeline declares no outputs"))?;
    let worker = matches!(config.deploy.resolve_shape()?, DeployShape::Worker);
    Ok(pipeline
        .outputs
        .iter()
        .find(|o| o.starts_with(if worker { "apps/worker/" } else { "apps/web/" }))
        .unwrap_or(first))
}

/// Everything a `wrangler` config states, derived once.
///
/// Computed apart from rendering because there are now two output formats and
/// one set of facts. The alternative — a second function emitting JSONC from
/// the same declarations — is a second derivation of the bindings, and the two
/// would disagree the first time a contract was added to one of them.
struct DeployPlan {
    name: String,
    main: String,
    compatibility_date: String,
    compatibility_flags: Vec<String>,
    route: String,
    /// Whether `route` is a custom domain rather than a zone route. The two are
    /// different wrangler fields, not two spellings of one.
    custom_domain: bool,
    /// Whether to state `workers_dev` at all, and what to state. `None` leaves
    /// it out, which is not `Some(false)` — wrangler's default flips to off the
    /// moment a route is declared.
    workers_dev: Option<bool>,
    /// `(directory, binding)` for a SvelteKit product's static assets.
    assets: Option<(String, String)>,
    /// Paths that run the Worker before the assets are consulted.
    run_worker_first: Vec<String>,
    observability: bool,
    vars: Vec<(String, String)>,
    d1: Option<(String, String)>,
    r2: Option<String>,
    queue: Option<String>,
    kv: Vec<(String, String)>,
    /// `(binding, class)`.
    durable_objects: Vec<(String, String)>,
    secrets: Vec<String>,
    routes: Vec<(String, String)>,
    custom_domains: Vec<String>,
    services: Vec<(String, String)>,
    notes: Vec<String>,
    declared: bool,
    crons: Vec<String>,
}

fn deploy_plan(config: &Config) -> Result<DeployPlan> {
    let mut d = config.deploy.clone();
    with_analytics(config, &mut d);
    deploy_plan_with(config, &d, config.deploy.resolve_shape()?, true)
}

fn with_analytics(config: &Config, d: &mut crate::config::Deploy) {
    if config.analytics.is_empty() {
        return;
    }
    let add = |list: &mut Vec<String>, item: &str| {
        if !list.iter().any(|x| x == item) {
            list.push(item.to_string());
        }
    };
    add(&mut d.crons, crate::analytics::RETENTION_CRON);
    add(&mut d.secrets, crate::analytics::CRON_SECRET);
    for id in &config.analytics.providers {
        for secret in crate::analytics::find(id).map_or(&[][..], |p| p.secrets) {
            add(&mut d.secrets, secret);
        }
    }
}

fn deploy_plan_with(
    config: &Config,
    d: &crate::config::Deploy,
    shape: DeployShape,
    from_adapters: bool,
) -> Result<DeployPlan> {
    let product = &config.product.name;

    // The Worker's name is its identity on the account: change it and you have
    // not renamed a deployment, you have created a second one and orphaned the
    // first, along with whatever traffic and bindings pointed at it. So a
    // product that has ever deployed declares it, and the default only applies
    // to one that has not.
    let name = if d.name.is_empty() {
        match shape {
            // A SvelteKit product's Worker *is* the product, so `-worker`
            // would be noise in the one place a name is load-bearing.
            DeployShape::SvelteKit
            | DeployShape::NextJs
            | DeployShape::Astro
            | DeployShape::ReactRouter
            | DeployShape::TanStackStart => product.clone(),
            DeployShape::Worker => format!("{product}-worker"),
        }
    } else {
        d.name.clone()
    };

    // For a SvelteKit product the entrypoint is **build output**, not a source
    // file: the adapter writes it, and `src/index.ts` — the standalone
    // Worker's default — names a file that does not exist.
    let main = if d.main.is_empty() {
        match shape {
            DeployShape::SvelteKit => ".svelte-kit/cloudflare/_worker.js".to_string(),
            // `opennextjs-cloudflare build` writes the Worker here.
            DeployShape::NextJs => ".open-next/worker.js".to_string(),
            // A static site has no Worker: assets are all there is.
            DeployShape::Astro => String::new(),
            // The entry is a source file; the Vite plugin bundles it.
            DeployShape::ReactRouter => "workers/app.ts".to_string(),
            // The product's own server entry, which wraps Start's handler. Not
            // `@tanstack/react-start/server-entry`: that is the package's
            // default entry, which builds its own handler and never reads the
            // product's, so a custom entry named only in `src/` is silently
            // unused (its headers were never sent).
            DeployShape::TanStackStart => "src/server.ts".to_string(),
            DeployShape::Worker => "src/index.ts".to_string(),
        }
    } else {
        d.main.clone()
    };

    // A standalone Worker serves what its code returns. A SvelteKit one also
    // serves the adapter's static output, through a binding — omit it and
    // every asset 404s while the Worker itself looks healthy.
    let assets = match shape {
        DeployShape::SvelteKit | DeployShape::NextJs => Some((
            d.resolved_assets_directory(shape).to_string(),
            d.resolved_assets_binding().to_string(),
        )),
        // No Worker reads the assets, so there is no binding to name.
        DeployShape::Astro => Some((
            d.resolved_assets_directory(shape).to_string(),
            String::new(),
        )),
        // The Cloudflare Vite plugin adds the client assets to the deployed
        // config, so stating them here would be a second, competing declaration.
        DeployShape::ReactRouter | DeployShape::TanStackStart => None,
        DeployShape::Worker => None,
    };

    // A path that runs the Worker first needs a Worker. Under the Astro shape
    // there is none unless the product names one, and `wrangler` would accept
    // the config and route `/api/*` to nothing.
    if !d.run_worker_first.is_empty() && (main.is_empty() || assets.is_none()) {
        bail!(
            "[deploy] run_worker_first needs a Worker and static assets: set `main` to the \
             Worker's entry (the `{}` shape has none by default) so there is something to run",
            d.shape
        );
    }

    // `FIDUCIAL_PRODUCT` names the product a running Worker belongs to — and
    // only a standalone Worker needs telling. Under the SvelteKit shape the
    // Worker *is* the product's own web app: it already imports the generated
    // brand module, which carries the name and everything around it. Injecting
    // the var there restates in the environment what the bundle already holds,
    // and it does so as a live change to a deploy target that was otherwise
    // untouched — which is exactly the cost that stops a product adopting this
    // capability at all.
    let mut vars: Vec<(String, String)> = match shape {
        DeployShape::Worker => vec![("FIDUCIAL_PRODUCT".into(), product.clone())],
        DeployShape::SvelteKit
        | DeployShape::NextJs
        | DeployShape::Astro
        | DeployShape::ReactRouter
        | DeployShape::TanStackStart => Vec::new(),
    };
    for (k, v) in &d.vars {
        // A product's own var wins over the derived one rather than appearing
        // twice — `wrangler` takes the last of a duplicate key silently.
        if let Some(slot) = vars.iter_mut().find(|(name, _)| name == k) {
            slot.1 = v.clone();
        } else {
            vars.push((k.clone(), v.clone()));
        }
    }

    // ── Derived bindings ────────────────────────────────────────────────
    // Each appears exactly when [adapters] selected the vendor that reads it,
    // under the binding name that vendor's adapter class reads.
    let d1 = if (from_adapters && config.adapters.get("database") == Some("d1"))
        || (!from_adapters && !d.d1_database_id.is_empty())
    {
        let db_name = if d.d1_database_name.is_empty() {
            product.clone()
        } else {
            d.d1_database_name.clone()
        };
        Some((db_name, d.d1_database_id.clone()))
    } else {
        None
    };
    let r2 = if (from_adapters && config.adapters.get("storage") == Some("r2"))
        || (!from_adapters && !d.r2_bucket_name.is_empty())
    {
        Some(d.r2_bucket_name.clone())
    } else {
        None
    };
    let queue = if (from_adapters && config.adapters.get("queue") == Some("cloudflare-queues"))
        || (!from_adapters && !d.queue_name.is_empty())
    {
        Some(d.queue_name.clone())
    } else {
        None
    };

    // KV is declared, not derived: a product's own namespace is a fact about
    // its account rather than a vendor selection, and there is no contract to
    // infer it from.
    let kv: Vec<(String, String)> = d
        .kv_namespaces
        .iter()
        .map(|n| (n.binding.clone(), n.id.clone()))
        .collect();

    // Secrets are named, never written. `wrangler secret put` is the only
    // place a secret's value belongs; a generated file in the repository is
    // the one place it must never be.
    //
    // RESEND_API_KEY is required by both `email = "resend"` and
    // `newsletter = "resend"`, so this collects and deduplicates (preserving
    // first-occurrence order) — otherwise a product selecting both emits it
    // twice.
    let mut secrets: Vec<&str> = Vec::new();
    let adapters_for_secrets = if from_adapters {
        config.adapters.clone()
    } else {
        crate::config::Adapters::default()
    };
    let adapters = &adapters_for_secrets;
    if adapters.get("botProtection") == Some("turnstile") {
        secrets.push("TURNSTILE_SECRET_KEY");
    }
    if adapters.get("email") == Some("resend") {
        secrets.push("RESEND_API_KEY");
    }
    if adapters.get("newsletter") == Some("resend") {
        secrets.push("RESEND_API_KEY");
        secrets.push("RESEND_AUDIENCE_ID");
    }
    if adapters.get("ai") == Some("openrouter") {
        secrets.push("OPENROUTER_API_KEY");
    }
    if adapters.get("auth") == Some("supabase") {
        secrets.push("SUPABASE_URL");
        secrets.push("SUPABASE_ANON_KEY");
    }
    if adapters.get("database") == Some("supabase") {
        secrets.push("SUPABASE_DB_URL");
    }
    if adapters.get("storage") == Some("supabase-storage") {
        secrets.push("SUPABASE_URL");
        secrets.push("SUPABASE_SERVICE_ROLE_KEY");
    }
    let mut seen = std::collections::HashSet::new();
    secrets.retain(|s| seen.insert(*s));
    let mut all_secrets: Vec<String> = secrets.into_iter().map(str::to_string).collect();
    for s in &d.secrets {
        if !all_secrets.contains(s) {
            all_secrets.push(s.clone());
        }
    }

    Ok(DeployPlan {
        name,
        main,
        compatibility_date: d.compatibility_date.clone(),
        compatibility_flags: d.compatibility_flags.clone(),
        route: d.route.clone(),
        custom_domain: d.custom_domain,
        workers_dev: d.workers_dev,
        assets,
        run_worker_first: d.run_worker_first.clone(),
        observability: d.observability,
        vars,
        d1,
        r2,
        queue,
        kv,
        durable_objects: d
            .durable_objects
            .iter()
            .map(|o| (o.binding.clone(), o.class.clone()))
            .collect(),
        secrets: all_secrets,
        crons: d.crons.clone(),
        routes: Vec::new(),
        custom_domains: Vec::new(),
        services: Vec::new(),
        notes: Vec::new(),
        declared: false,
    })
}

fn overlay(base: &crate::config::Deploy, over: &crate::config::Deploy) -> crate::config::Deploy {
    let mut d = base.clone();
    let set = |dst: &mut String, src: &String| {
        if !src.is_empty() {
            *dst = src.clone();
        }
    };
    set(&mut d.name, &over.name);
    set(&mut d.main, &over.main);
    set(&mut d.compatibility_date, &over.compatibility_date);
    set(&mut d.d1_database_id, &over.d1_database_id);
    set(&mut d.d1_database_name, &over.d1_database_name);
    set(&mut d.r2_bucket_name, &over.r2_bucket_name);
    set(&mut d.queue_name, &over.queue_name);
    set(&mut d.assets_directory, &over.assets_directory);
    set(&mut d.assets_binding, &over.assets_binding);
    if !over.compatibility_flags.is_empty() {
        d.compatibility_flags = over.compatibility_flags.clone();
    }
    if over.workers_dev.is_some() {
        d.workers_dev = over.workers_dev;
    }
    d.observability |= over.observability;
    if !over.run_worker_first.is_empty() {
        d.run_worker_first = over.run_worker_first.clone();
    }
    d.kv_namespaces.extend(over.kv_namespaces.iter().cloned());
    d.durable_objects
        .extend(over.durable_objects.iter().cloned());
    d.vars
        .extend(over.vars.iter().map(|(k, v)| (k.clone(), v.clone())));
    d.crons.extend(over.crons.iter().cloned());
    d.secrets.extend(over.secrets.iter().cloned());
    d
}

struct UnitDeploy {
    name: String,
    d: crate::config::Deploy,
    from_adapters: bool,
    shape: DeployShape,
}

fn unit_deploy(config: &Config, space: &crate::address::Space, unit: &str) -> Result<UnitDeploy> {
    let u = &space.units[unit];
    let own = &config.apps[unit].deploy;
    let shared = u.trust == crate::address::Trust::Shared;
    let top = &config.deploy;
    let mut base = if shared {
        top.clone()
    } else {
        crate::config::Deploy {
            compatibility_date: top.compatibility_date.clone(),
            compatibility_flags: top.compatibility_flags.clone(),
            ..Default::default()
        }
    };
    base.route = String::new();
    base.custom_domain = false;
    base.zones = Vec::new();
    if unit != "web" {
        base.name = String::new();
        base.main = String::new();
        base.assets_directory = String::new();
        base.assets_binding = String::new();
        base.run_worker_first = Vec::new();
        base.crons = Vec::new();
    }
    let mut d = overlay(&base, own);
    if unit == "web" {
        with_analytics(config, &mut d);
    }
    if u.framework == "axum" {
        bail!(
            "unit `{unit}` is framework = \"axum\" and cannot deploy with [adapters] deploy = \
             \"cloudflare\": a Rust service runs in a container, and a Worker is not one. \
             Select deploy = \"compose\", or use framework = \"hono\" for this unit."
        );
    }
    d.shape = crate::apps::shape_of(&u.framework).to_string();
    let shape = d.resolve_shape()?;
    let name = if !own.name.is_empty() {
        own.name.clone()
    } else if unit == "web" {
        match deploy_plan_with(config, &d, shape, shared)?.name {
            n if top.name.is_empty() => n,
            _ => top.name.clone(),
        }
    } else {
        format!("{}-{unit}", config.product.name)
    };
    d.name = name.clone();
    Ok(UnitDeploy {
        name,
        d,
        from_adapters: shared,
        shape,
    })
}

pub(crate) fn unit_deploy_outputs(root: &Path, config: &Config) -> Vec<String> {
    let (space, problems) = crate::address::Space::load(root, config);
    if !problems.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<String> = space
        .units
        .keys()
        .map(|u| format!("apps/{u}/wrangler.jsonc"))
        .collect();
    if let Ok(plan) = crate::address::cloudflare::plan(&space, &config.deploy.zones) {
        for u in crate::address::cloudflare::bound_units(&space, &plan) {
            if space.units[&u].framework == "astro" {
                out.push(format!("apps/{u}/worker.generated.ts"));
            }
        }
        if plan.dispatcher.is_some() {
            out.push("deploy/dispatch/wrangler.jsonc".into());
            out.push("deploy/dispatch/src/index.ts".into());
        }
    }
    out.sort();
    out
}

pub(crate) struct LocalDispatch {
    pub config: String,
    pub source: String,
    pub unit_configs: Vec<String>,
}

pub(crate) fn local_dispatch(root: &Path, config: &Config) -> Result<LocalDispatch> {
    use crate::address::cloudflare as cf;
    let (space, problems) = crate::address::Space::load(root, config);
    if !problems.is_empty() {
        bail!("{}", problems.join("; "));
    }
    let mut names = BTreeMap::new();
    for unit in space.units.keys() {
        names.insert(unit.clone(), unit_deploy(config, &space, unit)?.name);
    }
    let mut p = deploy_plan_with(
        config,
        &crate::config::Deploy {
            compatibility_date: config.deploy.compatibility_date.clone(),
            compatibility_flags: config.deploy.compatibility_flags.clone(),
            shape: "worker".into(),
            main: "src/index.ts".into(),
            ..Default::default()
        },
        DeployShape::Worker,
        false,
    )?;
    p.declared = true;
    p.name = format!("{}-dev-dispatch", config.product.name);
    p.vars = Vec::new();
    p.services = names
        .iter()
        .map(|(u, n)| (cf::binding(u), n.clone()))
        .collect();
    let all: Vec<usize> = (0..space.mounts.len()).collect();
    Ok(LocalDispatch {
        config: render_wrangler_jsonc(&p),
        source: cf::dispatcher_ts(&space, &all, ".localhost"),
        unit_configs: space
            .units
            .keys()
            .map(|u| format!("apps/{u}/wrangler.jsonc"))
            .collect(),
    })
}

fn run_fid_deploy_units(pipeline: &Pipeline, root: &Path, config: &Config) -> Result<()> {
    use crate::address::cloudflare as cf;
    let (space, problems) = crate::address::Space::load(root, config);
    if !problems.is_empty() {
        bail!("fid-deploy: {}", problems.join("; "));
    }
    let plan = cf::plan(&space, &config.deploy.zones)
        .map_err(|e| anyhow::anyhow!("fid-deploy: {}", e.join("; ")))?;
    let bound = cf::bound_units(&space, &plan);
    let mut names = BTreeMap::new();
    let mut decls = BTreeMap::new();
    for unit in space.units.keys() {
        let ud = unit_deploy(config, &space, unit)?;
        names.insert(unit.clone(), ud.name.clone());
        decls.insert(unit.clone(), ud);
    }
    let write = |rel: &str, body: &str| -> Result<()> {
        if pipeline.outputs.iter().any(|o| o == rel) {
            write_output(root, rel, body)?;
        }
        Ok(())
    };
    for (unit, ud) in &decls {
        let mut p = deploy_plan_with(config, &ud.d, ud.shape, ud.from_adapters)?;
        p.declared = true;
        let edge = &plan.units[unit];
        p.custom_domains = edge.custom_domains.clone();
        p.routes = edge.routes.clone();
        p.notes = edge.notes.clone();
        for secret in &edge.secrets {
            if !p.secrets.contains(secret) {
                p.secrets.push(secret.clone());
            }
        }
        if p.workers_dev.is_none() {
            p.workers_dev = Some(false);
        }
        p.services = space.units[unit]
            .calls
            .iter()
            .map(|c| (cf::binding(c), names[c].clone()))
            .collect();
        if ud.shape == DeployShape::Astro && bound.contains(unit) {
            p.main = "worker.generated.ts".into();
            if let Some((dir, _)) = p.assets.clone() {
                p.assets = Some((dir, "ASSETS".into()));
            }
            write(
                &format!("apps/{unit}/worker.generated.ts"),
                &cf::passthrough_ts(),
            )?;
        }
        write(
            &format!("apps/{unit}/wrangler.jsonc"),
            &render_wrangler_jsonc(&p),
        )?;
    }
    if let Some(edge) = &plan.dispatcher {
        let mut p = deploy_plan_with(
            config,
            &crate::config::Deploy {
                compatibility_date: config.deploy.compatibility_date.clone(),
                compatibility_flags: config.deploy.compatibility_flags.clone(),
                shape: "worker".into(),
                main: "src/index.ts".into(),
                ..Default::default()
            },
            DeployShape::Worker,
            false,
        )?;
        p.declared = true;
        p.name = format!("{}-dispatch", config.product.name);
        p.vars = Vec::new();
        p.custom_domains = edge.custom_domains.clone();
        p.routes = edge.routes.clone();
        p.notes = edge.notes.clone();
        p.workers_dev = Some(false);
        let units: std::collections::BTreeSet<&String> =
            plan.table.iter().map(|i| &space.mounts[*i].unit).collect();
        p.services = units
            .iter()
            .map(|u| (cf::binding(u), names[*u].clone()))
            .collect();
        write("deploy/dispatch/wrangler.jsonc", &render_wrangler_jsonc(&p))?;
        write(
            "deploy/dispatch/src/index.ts",
            &cf::dispatcher_ts(&space, &plan.table, ""),
        )?;
    }
    Ok(())
}

const DEPLOY_HEADER: [&str; 5] = [
    "generated by `fid derive` — do not edit",
    "source of truth: [deploy] and [adapters] in fiducial.toml",
    "",
    "Bindings are DERIVED from [adapters]: selecting a vendor there is what",
    "puts its binding here, under the fixed name the adapter reads.",
];

fn render_wrangler_toml(p: &DeployPlan) -> String {
    let mut out = String::new();
    for line in DEPLOY_HEADER {
        out.push_str(&format!(
            "#{}{line}\n",
            if line.is_empty() { "" } else { " " }
        ));
    }
    out.push_str("# Editing this file by hand fails `fid derive --check`.\n\n");
    out.push_str(&format!("name = \"{}\"\n", p.name));
    if !p.main.is_empty() {
        out.push_str(&format!("main = \"{}\"\n", p.main));
    }
    out.push_str(&format!(
        "compatibility_date = \"{}\"\n",
        p.compatibility_date
    ));
    if !p.compatibility_flags.is_empty() {
        let flags: Vec<String> = p
            .compatibility_flags
            .iter()
            .map(|f| format!("\"{f}\""))
            .collect();
        out.push_str(&format!("compatibility_flags = [{}]\n", flags.join(", ")));
    }
    if !p.route.is_empty() {
        if p.custom_domain {
            // Cloudflare creates the DNS record and the certificate for a
            // custom domain. A bare `route` is a zone route and does neither.
            out.push_str(&format!(
                "\n# Cloudflare creates the DNS record and certificate for this.\n\
                 [[routes]]\npattern = \"{}\"\ncustom_domain = true\n",
                p.route
            ));
        } else {
            out.push_str(&format!("\nroute = \"{}\"\n", p.route));
        }
    }
    if let Some(on) = p.workers_dev {
        // Stated rather than left default: declaring any route flips wrangler's
        // default to off, silently.
        out.push_str(&format!("\nworkers_dev = {on}\n"));
    }
    if p.observability {
        out.push_str("\n[observability]\nenabled = true\n");
    }
    if let Some((directory, binding)) = &p.assets {
        out.push_str("\n# The adapter's build output, served through a binding.\n");
        out.push_str("[assets]\n");
        out.push_str(&format!("directory = \"{directory}\"\n"));
        if !binding.is_empty() {
            out.push_str(&format!("binding = \"{binding}\"\n"));
        }
        if !p.run_worker_first.is_empty() {
            let paths: Vec<String> = p
                .run_worker_first
                .iter()
                .map(|x| format!("\"{x}\""))
                .collect();
            out.push_str(&format!("run_worker_first = [{}]\n", paths.join(", ")));
        }
    }

    out.push_str("\n[vars]\n");
    for (k, v) in &p.vars {
        out.push_str(&format!("{k} = \"{v}\"\n"));
    }

    if let Some((db_name, db_id)) = &p.d1 {
        out.push_str("\n# [adapters] database = \"d1\" → D1Database reads env.DB\n");
        out.push_str("[[d1_databases]]\n");
        out.push_str("binding = \"DB\"\n");
        out.push_str(&format!("database_name = \"{db_name}\"\n"));
        out.push_str(&format!("database_id = \"{db_id}\"\n"));
    }
    if let Some(bucket) = &p.r2 {
        out.push_str("\n# [adapters] storage = \"r2\" → R2Storage reads env.BUCKET\n");
        out.push_str("[[r2_buckets]]\n");
        out.push_str("binding = \"BUCKET\"\n");
        out.push_str(&format!("bucket_name = \"{bucket}\"\n"));
    }
    if let Some(queue) = &p.queue {
        out.push_str(
            "\n# [adapters] queue = \"cloudflare-queues\" → CloudflareQueue reads env.QUEUE\n",
        );
        out.push_str("[[queues.producers]]\n");
        out.push_str("binding = \"QUEUE\"\n");
        out.push_str(&format!("queue = \"{queue}\"\n"));
    }
    for (binding, class) in &p.durable_objects {
        out.push_str("\n# [deploy.durable_objects] — a class this Worker exports.\n");
        out.push_str("[[durable_objects.bindings]]\n");
        out.push_str(&format!("name = \"{binding}\"\nclass_name = \"{class}\"\n"));
    }
    if !p.durable_objects.is_empty() {
        let classes: Vec<String> = p
            .durable_objects
            .iter()
            .map(|(_, c)| format!("\"{c}\""))
            .collect();
        out.push_str("\n[[migrations]]\ntag = \"v1\"\n");
        out.push_str(&format!("new_sqlite_classes = [{}]\n", classes.join(", ")));
    }
    for (binding, id) in &p.kv {
        out.push_str("\n# [deploy.kv_namespaces] — this product's own namespace.\n");
        out.push_str("[[kv_namespaces]]\n");
        out.push_str(&format!("binding = \"{binding}\"\n"));
        out.push_str(&format!("id = \"{id}\"\n"));
    }

    if !p.crons.is_empty() {
        let exprs: Vec<String> = p.crons.iter().map(|c| format!("\"{c}\"")).collect();
        out.push_str("\n[triggers]\n");
        out.push_str(&format!("crons = [{}]\n", exprs.join(", ")));
    }

    if !p.secrets.is_empty() {
        out.push_str("\n# Secrets this product's adapters read. Set each with:\n");
        for s in &p.secrets {
            out.push_str(&format!("#   wrangler secret put {s}\n"));
        }
        out.push_str("# Never written here — a generated file in the repository is the\n");
        out.push_str("# one place a secret's value must not be.\n");
    }
    out
}

/// The same facts as JSONC, for a product whose config is `wrangler.jsonc`.
///
/// JSON with comments rather than plain JSON, because the comments are load
/// bearing here: this file is generated, and a reader who does not know that
/// will hand-edit it and lose the edit on the next `fid derive`. `wrangler`
/// accepts JSONC, and so does `@sveltejs/adapter-cloudflare`.
fn render_wrangler_jsonc(p: &DeployPlan) -> String {
    let q = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
    let mut out = String::new();
    for line in DEPLOY_HEADER {
        out.push_str(&format!(
            "//{}{line}\n",
            if line.is_empty() { "" } else { " " }
        ));
    }
    if p.declared {
        out = out.replace(
            "// source of truth: [deploy] and [adapters] in fiducial.toml",
            "// source of truth: [deploy], [adapters], [hosts], [[mounts]] and [apps] in fiducial.toml",
        );
    }
    out.push_str("// Editing this file by hand fails `fid derive --check`.\n");
    for n in &p.notes {
        out.push_str(&format!("// note: {n}\n"));
    }
    out.push_str("{\n");

    let mut fields: Vec<String> = Vec::new();
    fields.push(format!("  \"name\": {}", q(&p.name)));
    if !p.main.is_empty() {
        fields.push(format!("  \"main\": {}", q(&p.main)));
    }
    fields.push(format!(
        "  \"compatibility_date\": {}",
        q(&p.compatibility_date)
    ));
    if !p.compatibility_flags.is_empty() {
        let flags: Vec<String> = p.compatibility_flags.iter().map(|f| q(f)).collect();
        fields.push(format!("  \"compatibility_flags\": [{}]", flags.join(", ")));
    }
    if !p.route.is_empty() {
        if p.custom_domain {
            fields.push(format!(
                "  // Cloudflare creates the DNS record and certificate for this.\n  \"routes\": [{{ \"pattern\": {}, \"custom_domain\": true }}]",
                q(&p.route)
            ));
        } else {
            fields.push(format!("  \"route\": {}", q(&p.route)));
        }
    }
    if !p.custom_domains.is_empty() || !p.routes.is_empty() {
        let mut entries: Vec<String> = p
            .custom_domains
            .iter()
            .map(|d| format!("    {{ \"pattern\": {}, \"custom_domain\": true }}", q(d)))
            .collect();
        for (pattern, zone) in &p.routes {
            entries.push(format!(
                "    {{ \"pattern\": {}, \"zone_name\": {} }}",
                q(pattern),
                q(zone)
            ));
        }
        fields.push(format!(
            "  // Derived from [hosts] and [[mounts]]. A custom domain makes Cloudflare create the\n  // DNS record and certificate; a route needs a proxied record that already exists.\n  \"routes\": [\n{}\n  ]",
            entries.join(",\n")
        ));
    }
    if !p.services.is_empty() {
        let entries: Vec<String> = p
            .services
            .iter()
            .map(|(b, svc)| format!("    {{ \"binding\": {}, \"service\": {} }}", q(b), q(svc)))
            .collect();
        fields.push(format!(
            "  // Service bindings: the apps this one calls (`calls`), or that the dispatcher forwards to.\n  // Deploy the target Workers before this one.\n  \"services\": [\n{}\n  ]",
            entries.join(",\n")
        ));
    }
    if let Some(on) = p.workers_dev {
        fields.push(format!(
            "  // Stated, not defaulted: declaring a route turns this off.\n  \"workers_dev\": {on}"
        ));
    }
    if p.observability {
        fields.push("  \"observability\": { \"enabled\": true }".to_string());
    }
    if let Some((directory, binding)) = &p.assets {
        if !p.run_worker_first.is_empty() {
            let paths: Vec<String> = p.run_worker_first.iter().map(|x| q(x)).collect();
            let binding_field = if binding.is_empty() {
                String::new()
            } else {
                format!(", \"binding\": {}", q(binding))
            };
            fields.push(format!(
                "  // Static files, with only these paths run by the Worker: every other\n  // request is a file, served without waking any code.\n  \"assets\": {{ \"directory\": {}{}, \"run_worker_first\": [{}] }}",
                q(directory),
                binding_field,
                paths.join(", ")
            ));
        } else if binding.is_empty() {
            fields.push(format!(
                "  // The static build output, served as files; no Worker reads it.\n  \"assets\": {{ \"directory\": {} }}",
                q(directory)
            ));
        } else {
            fields.push(format!(
                "  // The adapter's build output, served through a binding.\n  \"assets\": {{ \"directory\": {}, \"binding\": {} }}",
                q(directory),
                q(binding)
            ));
        }
    }
    let vars: Vec<String> = p
        .vars
        .iter()
        .map(|(k, v)| format!("{}: {}", q(k), q(v)))
        .collect();
    if !vars.is_empty() {
        fields.push(format!("  \"vars\": {{ {} }}", vars.join(", ")));
    }

    if let Some((db_name, db_id)) = &p.d1 {
        fields.push(format!(
            "  // [adapters] database = \"d1\" → D1Database reads env.DB\n  \"d1_databases\": [\n    {{ \"binding\": \"DB\", \"database_name\": {}, \"database_id\": {} }}\n  ]",
            q(db_name),
            q(db_id)
        ));
    }
    if let Some(bucket) = &p.r2 {
        fields.push(format!(
            "  // [adapters] storage = \"r2\" → R2Storage reads env.BUCKET\n  \"r2_buckets\": [\n    {{ \"binding\": \"BUCKET\", \"bucket_name\": {} }}\n  ]",
            q(bucket)
        ));
    }
    if let Some(queue) = &p.queue {
        fields.push(format!(
            "  // [adapters] queue = \"cloudflare-queues\" → CloudflareQueue reads env.QUEUE\n  \"queues\": {{ \"producers\": [{{ \"binding\": \"QUEUE\", \"queue\": {} }}] }}",
            q(queue)
        ));
    }
    if !p.kv.is_empty() {
        let entries: Vec<String> =
            p.kv.iter()
                .map(|(binding, id)| {
                    format!("    {{ \"binding\": {}, \"id\": {} }}", q(binding), q(id))
                })
                .collect();
        fields.push(format!(
            "  // [deploy.kv_namespaces] — this product's own namespaces. The id is\n  // load-bearing: point a deploy at a different one and the data is\n  // silently gone rather than missing.\n  \"kv_namespaces\": [\n{}\n  ]",
            entries.join(",\n")
        ));
    }

    if !p.durable_objects.is_empty() {
        let bindings: Vec<String> = p
            .durable_objects
            .iter()
            .map(|(b, c)| format!("    {{ \"name\": {}, \"class_name\": {} }}", q(b), q(c)))
            .collect();
        let classes: Vec<String> = p.durable_objects.iter().map(|(_, c)| q(c)).collect();
        fields.push(format!(
            "  // [deploy.durable_objects] — classes exported from `main`.\n  \"durable_objects\": {{ \"bindings\": [\n{}\n  ] }},\n  \"migrations\": [{{ \"tag\": \"v1\", \"new_sqlite_classes\": [{}] }}]",
            bindings.join(",\n"),
            classes.join(", ")
        ));
    }

    if !p.crons.is_empty() {
        let exprs: Vec<String> = p.crons.iter().map(|c| q(c)).collect();
        fields.push(format!(
            "  \"triggers\": {{ \"crons\": [{}] }}",
            exprs.join(", ")
        ));
    }

    out.push_str(&fields.join(",\n"));
    out.push('\n');

    if !p.secrets.is_empty() {
        out.push_str("\n  // Secrets this product's adapters read. Set each with:\n");
        for s in &p.secrets {
            out.push_str(&format!("  //   wrangler secret put {s}\n"));
        }
        out.push_str("  // Never written here — a generated file in the repository is\n");
        out.push_str("  // the one place a secret's value must not be.\n");
    }

    out.push_str("}\n");
    out
}

// ── Built-in fid-identity executor ───────────────────────────────────────────

/// Every principal kind a grant may be held by.
///
/// `anonymous` is deliberately absent: `can()` refuses an unidentified
/// principal, so a grant to anonymous could never be honoured. Leaving it out
/// of the `CHECK` means the database refuses to store a row that the rule
/// would ignore — the same decision, enforced twice, at the only two places
/// it can be made.
const GRANT_PRINCIPAL_KINDS: &[&str] = &["user", "device", "service"];

/// Every resource kind a grant may cover. Mirrors `Resource` in
/// `fiducial-identity`; `platform` stores an empty id.
const GRANT_RESOURCE_KINDS: &[&str] = &["user", "device", "platform"];

/// Every role, weakest first. Mirrors `Role` in `fiducial-identity`.
const GRANT_ROLES: &[&str] = &["viewer", "member", "admin", "owner"];

/// Generate the grants table from the identity model.
///
/// The schema is a **derivation of the types**: the `CHECK` lists are exactly
/// the variants `Principal`, `Resource` and `Role` define, so adding a role
/// and forgetting the migration is not a thing that can happen quietly —
/// `fid derive --check` fails instead.
///
/// ## Two dialects, because "SQL" is not one language
///
/// The first version of this generated SQLite only, and used `GLOB` for the
/// zero-sentinel check — which is SQLite syntax that Postgres rejects with a
/// plain syntax error. A product on Supabase or Neon could not run its own
/// generated migration. The dialect is now **derived from the database vendor
/// the product already selected** (`d1` → SQLite; `supabase`/`neon`/`postgres`
/// → Postgres), because that fact is already declared and asking for it twice
/// is how the two get out of step.
fn run_fid_identity(pipeline: &Pipeline, working_dir: &Path) -> Result<()> {
    let config = Config::load(&working_dir.join(crate::config::CONFIG_FILE))
        .context("fid-identity needs [identity] in fiducial.toml")?;
    config.identity.validate(&config.adapters)?;
    let public_read = config.access.public_read_names()?;

    // `[access] public_read`, once, for every level that reads it. Nothing is
    // emitted for a product that declares none, so a product without the
    // section derives byte-identically to before it existed.
    if !public_read.is_empty() {
        if let Some(rs_target) = output_with_extension(pipeline, "rs") {
            write_output(working_dir, rs_target, &render_access_rs(&public_read))?;
        }
    }

    // `storage = "none"` installs the rule without the table. `can()` still
    // works — it takes grants as an argument and does not care where they came
    // from — so the TypeScript module is still generated, saying so.
    if !config.identity.stores_grants() {
        if let Some(ts_target) = output_with_extension(pipeline, "ts") {
            let mut module = render_identity_module_none();
            module.push_str(&render_access_ts(&public_read));
            write_output(working_dir, ts_target, &module)?;
        }
        return Ok(());
    }

    let table = config.identity.table_name();
    let dialect = config.identity.resolve_dialect(&config.adapters)?;

    let quoted = |values: &[&str]| -> String {
        values
            .iter()
            .map(|v| format!("'{v}'"))
            .collect::<Vec<_>>()
            .join(", ")
    };

    // The one genuine dialect difference in the table itself: "this string
    // contains a character that is not '0'". SQLite spells it GLOB, Postgres
    // spells it with a POSIX regex, and neither understands the other.
    let not_all_zero = match dialect {
        SqlDialect::Sqlite => format!("{table}_nonzero CHECK (principal_id GLOB '*[^0]*')"),
        SqlDialect::Postgres => format!("{table}_nonzero CHECK (principal_id ~ '[^0]')"),
    };
    // Postgres has a real timestamp type; SQLite does not.
    let timestamp_type = match dialect {
        SqlDialect::Sqlite => "TEXT",
        SqlDialect::Postgres => "TIMESTAMPTZ",
    };
    // `expires_at` holds milliseconds since the epoch, which is ~1.79e12 and
    // does not fit Postgres's 4-byte INTEGER — it errors with "integer out of
    // range" on every insert. SQLite's INTEGER is up to 8 bytes, so the same
    // DDL worked there and the defect was invisible until a real Postgres
    // server ran it. The same shape as `GLOB`: SQL is not one language, and a
    // schema asserted as text is not a schema that has been tried.
    let epoch_millis_type = match dialect {
        SqlDialect::Sqlite => "INTEGER",
        SqlDialect::Postgres => "BIGINT",
    };

    let mut out = String::new();
    out.push_str("-- generated by `fid derive` — do not edit\n");
    out.push_str("-- source of truth: the identity model in `fiducial-identity`,\n");
    out.push_str("-- plus [identity] in fiducial.toml for the table name.\n");
    out.push_str(&format!(
        "--\n-- Dialect: {} (derived from [adapters] database).\n",
        dialect.as_str()
    ));
    out.push_str("--\n-- A grant is one row: who, over what, how much.\n");
    out.push_str("--\n-- The CHECK lists below are the `Principal`, `Resource` and `Role`\n");
    out.push_str("-- variants themselves. `anonymous` is absent on purpose: `can()`\n");
    out.push_str("-- refuses an unidentified principal, so the database refuses to\n");
    out.push_str("-- store a row the rule would ignore.\n\n");

    out.push_str(&format!("CREATE TABLE IF NOT EXISTS {table} (\n"));
    out.push_str(&format!(
        "  principal_kind TEXT NOT NULL CHECK (principal_kind IN ({})),\n",
        quoted(GRANT_PRINCIPAL_KINDS)
    ));
    out.push_str("  principal_id   TEXT NOT NULL,\n");
    out.push_str(&format!(
        "  resource_kind  TEXT NOT NULL CHECK (resource_kind IN ({})),\n",
        quoted(GRANT_RESOURCE_KINDS)
    ));
    out.push_str("  -- '' for a platform-scoped grant, which covers every resource.\n");
    out.push_str("  resource_id    TEXT NOT NULL,\n");
    out.push_str(&format!(
        "  role           TEXT NOT NULL CHECK (role IN ({})),\n",
        quoted(GRANT_ROLES)
    ));
    out.push_str(&format!("  granted_at     {timestamp_type} NOT NULL,\n"));
    out.push_str("  -- NULL is a permanent grant. A grant that has to be remembered to\n");
    out.push_str("  -- be revoked is one that is not revoked, so a support engineer's\n");
    out.push_str("  -- access carries its own end date. Milliseconds since the epoch,\n");
    out.push_str("  -- matching `Timestamp` in both languages.\n");
    out.push_str(&format!("  expires_at     {epoch_millis_type},\n"));
    out.push_str("  -- Who delegated this grant, if anyone. A delegated grant is worth\n");
    out.push_str("  -- exactly what the delegator's own authority is worth AT THE TIME\n");
    out.push_str("  -- IT IS EVALUATED — so revoking a manager revokes everything they\n");
    out.push_str("  -- handed out, without anyone having to go and find it. Stored, not\n");
    out.push_str("  -- flattened into the grant, for exactly that reason.\n");
    out.push_str(&format!(
        "  delegated_by_kind TEXT CHECK (delegated_by_kind IS NULL OR delegated_by_kind IN ({})),\n",
        quoted(GRANT_PRINCIPAL_KINDS)
    ));
    out.push_str("  delegated_by_id   TEXT,\n");
    out.push_str("  -- Both halves of a delegator, or neither. Half a principal is not\n");
    out.push_str("  -- one, and a row with an id and no kind would be silently ignored.\n");
    out.push_str(&format!(
        "  CONSTRAINT {table}_delegator_whole CHECK (\n    \
         (delegated_by_kind IS NULL AND delegated_by_id IS NULL)\n    \
         OR (delegated_by_kind IS NOT NULL AND delegated_by_id IS NOT NULL)\n  ),\n"
    ));
    out.push_str("  -- An all-zero id is the uninitialized sentinel at every level: an\n");
    out.push_str("  -- unprovisioned device must not hold a grant as \"device zero\".\n");
    out.push_str(&format!("  CONSTRAINT {not_all_zero},\n"));
    out.push_str("  -- One role per principal per resource: granting again replaces.\n");
    out.push_str(
        "  PRIMARY KEY (principal_kind, principal_id, resource_kind, resource_id)\n);\n\n",
    );

    out.push_str("-- `grantsFor(principal)` — the read on the authorization path.\n");
    out.push_str(&format!(
        "CREATE INDEX IF NOT EXISTS {table}_by_principal\n  ON {table} (principal_kind, principal_id);\n\n"
    ));
    out.push_str("-- `grantsOn(resource)` — the read a sharing UI makes.\n");
    out.push_str(&format!(
        "CREATE INDEX IF NOT EXISTS {table}_by_resource\n  ON {table} (resource_kind, resource_id);\n"
    ));

    if config.identity.rls {
        out.push_str(&render_grant_policies(
            table,
            config.identity.current_user_expr(),
        ));
    }

    // Two outputs, matched by extension rather than by position: the schema,
    // and the two facts a product would otherwise retype to construct a store
    // against it. Retyping them is exactly how a Postgres migration ends up
    // queried with SQLite placeholders.
    let sql_target = pipeline
        .outputs
        .iter()
        .find(|o| o.ends_with("0001_grants.sql"))
        .map(String::as_str)
        .or_else(|| output_with_extension(pipeline, "sql"))
        .ok_or_else(|| anyhow::anyhow!("fid-identity: no `.sql` output declared"))?;
    write_output(working_dir, sql_target, &out)?;

    // A SECOND migration, not an edit to the first. Editing an applied
    // migration is the one thing `Migrator.apply()` refuses outright, and a
    // generator that exempted itself from the rule it generates for would be
    // producing exactly the drift it warns about.
    if config.identity.audit {
        if let Some(target) = pipeline
            .outputs
            .iter()
            .find(|o| o.ends_with("0002_audit.sql"))
        {
            write_output(
                working_dir,
                target,
                &render_audit_migration(table, dialect, timestamp_type),
            )?;
        }
    }

    if let Some(ts_target) = output_with_extension(pipeline, "ts") {
        let mut module = render_identity_module(table, dialect);
        module.push_str(&render_access_ts(&public_read));
        write_output(working_dir, ts_target, &module)?;
    }
    Ok(())
}

/// `fid-schema` — the ordered migration manifest, from `migrations/*.sql`.
///
/// The SQL files are the declaration; this is the derivation that makes them
/// applicable somewhere with no filesystem. Validation (ordering, unique
/// numbers, names that are actually migrations) happens in `schema::discover`,
/// so a set that cannot be applied safely fails here rather than at deploy.
fn run_fid_schema(pipeline: &Pipeline, working_dir: &Path) -> Result<()> {
    let migrations = crate::schema::discover(working_dir)?;
    let config = Config::load(&working_dir.join(crate::config::CONFIG_FILE)).ok();
    let sqlite = config.as_ref().is_none_or(|c| {
        c.identity
            .resolve_dialect(&c.adapters)
            .is_ok_and(|d| d == crate::config::SqlDialect::Sqlite)
    });
    if sqlite {
        let problems = crate::schema::sqlite_problems(&migrations);
        if !problems.is_empty() {
            bail!(
                "fid-schema: the database is SQLite, and a migration is not:\n{}",
                problems.join("\n")
            );
        }
    }

    let target = output_with_extension(pipeline, "ts")
        .ok_or_else(|| anyhow::anyhow!("fid-schema: no `.ts` output declared for the manifest"))?;
    write_output(
        working_dir,
        target,
        &crate::schema::render_manifest(&migrations),
    )
}

/// The pipeline's output with this extension, if it declares one.
fn output_with_extension<'a>(pipeline: &'a Pipeline, ext: &str) -> Option<&'a str> {
    pipeline
        .outputs
        .iter()
        .map(String::as_str)
        .find(|o| Path::new(o).extension().is_some_and(|e| e == ext))
}

fn write_output(working_dir: &Path, target: &str, contents: &str) -> Result<()> {
    let abs = working_dir.join(target);
    if let Some(parent) = abs.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating parent for `{target}`"))?;
    }
    std::fs::write(&abs, contents).with_context(|| format!("writing {target}"))
}

/// The facts a product needs to construct `SqlGrantStore` against the schema
/// generated above — as TypeScript, so it imports them instead of typing them
/// again.
///
/// This exists because one of them is easy to get silently wrong. A product on
/// Supabase gets a Postgres migration, and a `SqlGrantStore` left at its
/// SQLite default sends `?` placeholders at it: a syntax error on every query,
/// found at runtime. Both facts are already declared — `[identity] table` and
/// `[adapters] database` — so this is them arriving in the language that uses
/// them, not a third declaration.
///
/// A marker template rather than `format!`: the output is full of braces, and
/// escaping every one of them makes the generated TypeScript unreadable in the
/// generator, which is where anyone edits it.
/// The append-only log of authorization decisions.
///
/// `explain()` produces the record and this is where it goes. The columns are
/// the `Decision` fields, so a reason the rule can return and the table cannot
/// store is a `CHECK` failure rather than a row that silently loses why.
///
/// Append-only by convention and by grant, not by trigger: SQLite and Postgres
/// disagree about how to forbid an UPDATE, and a log whose immutability is
/// enforced differently on each vendor is one whose guarantee nobody can state.
fn render_audit_migration(table: &str, dialect: SqlDialect, timestamp_type: &str) -> String {
    let reasons = AUDIT_REASONS
        .iter()
        .map(|r| format!("'{r}'"))
        .collect::<Vec<_>>()
        .join(", ");
    let bool_type = match dialect {
        SqlDialect::Sqlite => "INTEGER",
        SqlDialect::Postgres => "BOOLEAN",
    };
    let audit = format!("{table}_audit");

    format!(
        "-- generated by `fid derive` — do not edit\n\
         -- source of truth: `Decision` and `Reason` in `fiducial-identity`.\n\
         --\n\
         -- Every authorization decision, with WHY. The verdict alone is not an\n\
         -- audit trail: reconstructing the reason afterwards from the grants table\n\
         -- is guesswork, because the table has moved on by the time anyone reads\n\
         -- the log.\n\
         --\n\
         -- A SECOND migration rather than an edit to 0001. Editing an applied\n\
         -- migration is the one thing the runner refuses outright.\n\
         \n\
         CREATE TABLE IF NOT EXISTS {audit} (\n  \
           id             INTEGER PRIMARY KEY{autoinc},\n  \
           decided_at     {timestamp_type} NOT NULL,\n  \
           principal_kind TEXT NOT NULL,\n  \
           principal_id   TEXT NOT NULL,\n  \
           action         TEXT NOT NULL CHECK (action IN ('read', 'write', 'admin')),\n  \
           resource_kind  TEXT NOT NULL,\n  \
           resource_id    TEXT NOT NULL,\n  \
           allowed        {bool_type} NOT NULL,\n  \
           -- The `Reason` variants themselves. A reason the rule can return and\n  \
           -- this cannot store fails here rather than losing why.\n  \
           reason         TEXT NOT NULL CHECK (reason IN ({reasons}))\n\
         );\n\
         \n\
         -- The query an audit answers: what happened to this principal, latest first.\n\
         CREATE INDEX IF NOT EXISTS {audit}_principal_idx\n  \
           ON {audit} (principal_kind, principal_id, decided_at);\n\
         \n\
         -- And the other one: who was refused, and why.\n\
         CREATE INDEX IF NOT EXISTS {audit}_denied_idx\n  \
           ON {audit} (allowed, decided_at);\n",
        autoinc = match dialect {
            SqlDialect::Sqlite => "",
            SqlDialect::Postgres => " GENERATED BY DEFAULT AS IDENTITY",
        },
    )
}

/// Every `Reason` the rule can return. Mirrors `Reason` in `fiducial-identity`.
const AUDIT_REASONS: &[&str] = &[
    "granted",
    "device_reading_itself",
    "not_identified",
    "no_grant",
    "role_too_weak",
    "expired",
    "no_clock",
    "delegator_lacks_authority",
    "delegation_too_deep",
];

/// The module a product gets when it wants the rule and not the table.
///
/// It exports something rather than nothing on purpose: a product importing
/// `./identity.generated.js` should get a clear compile error pointing at the
/// declaration, not a module-not-found that says nothing about why.
/// The TypeScript half of `[access] public_read`: the list, shaped as the
/// `AccessPolicy` `authorize()` takes. Empty when nothing is declared.
fn render_access_ts(names: &[String]) -> String {
    if names.is_empty() {
        return String::new();
    }
    let list = names
        .iter()
        .map(|n| format!("  \"{n}\","))
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "\n/** `[access] public_read` — what anyone may read without signing in.\n \
         * Pass to `authorize()`; `can()` still refuses anonymous callers. */\n\
         export const publicRead = [\n{list}\n] as const;\n\n\
         export const accessPolicy = {{ publicRead }} as const;\n"
    )
}

/// The Rust half, for an `.rs` output the pipeline chooses to declare.
fn render_access_rs(names: &[String]) -> String {
    let list = names
        .iter()
        .map(|n| format!("    \"{n}\","))
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "// generated by `fid derive` — do not edit\n\
         //\n// `[access] public_read` — what anyone may read without signing in.\n\
         // Pass to `fiducial_identity::authorize`; `can()` still refuses anonymous.\n\n\
         pub const PUBLIC_READ: &[&str] = &[\n{list}\n];\n\n\
         pub const ACCESS_POLICY: fiducial_identity::AccessPolicy<'static> =\n    \
         fiducial_identity::AccessPolicy {{ public_read: PUBLIC_READ }};\n"
    )
}

fn render_identity_module_none() -> String {
    r#"// generated by `fid derive` — do not edit
//
// `[identity] storage = "none"` — this product installs the authorization
// RULE without deriving a table for it. No migration is generated.
//
// `can()` is unaffected. It takes grants as an argument and does not care
// where they came from, which is what makes `none` a real configuration
// rather than a disabled one:
//
//   import { can, MemoryGrantStore } from "@fiducial/identity";
//
//   const store = new MemoryGrantStore(grantsFromYourOwnSource);
//   if (can(principal, "read", resource, await store.grantsFor(principal))) …
//
// To derive a table instead, set `[identity] storage = "sql"` in
// fiducial.toml and re-run `fid derive`.

/** `[identity] storage`, carried into TypeScript so a consumer can branch. */
export const grantStorage = "none" as const;

/** Constructing a SQL store is a mistake this product's declaration forbids. */
export function grantStore(): never {
  throw new Error(
    '[identity] storage = "none": no grants table is derived for this product. ' +
      'Use MemoryGrantStore, or set storage = "sql" in fiducial.toml.',
  );
}
"#
    .to_string()
}

fn render_identity_module(table: &str, dialect: SqlDialect) -> String {
    const TEMPLATE: &str = r#"// generated by `fid derive` — do not edit
//
// What `migrations/0001_grants.sql` needs to be talked to. Both facts are
// declared once — `[identity] table` and `[adapters] database` — and the
// migration beside this file was generated from the same two.
//
// The dialect is here because getting it wrong is silent until runtime: a
// Postgres table queried with SQLite's `?` placeholders is a syntax error on
// every statement.
//
//   import { grantStore } from "./identity.generated.js";
//
//   const store = grantStore(env.DB);
//   const grants = await store.grantsFor(who);

import { SqlGrantStore } from "@fiducial/identity";
import type {
  GrantDatabase,
  SqlDialect,
  SqlGrantStoreOptions,
} from "@fiducial/identity";

/** `[identity] storage`, carried into TypeScript so a consumer can branch. */
export const grantStorage = "sql" as const;

/** `[identity] table`. */
export const grantsTable = "__TABLE__";

/** Resolved from `[adapters] database`: the dialect the schema was generated
 * for, and the one its placeholders have to match. */
export const sqlDialect: SqlDialect = "__DIALECT__";

export const grantStoreOptions: SqlGrantStoreOptions = {
  table: grantsTable,
  dialect: sqlDialect,
};

/** A `SqlGrantStore` over the schema this derivation generated. */
export function grantStore(db: GrantDatabase): SqlGrantStore {
  return new SqlGrantStore(db, grantStoreOptions);
}
"#;
    TEMPLATE
        .replace("__TABLE__", table)
        .replace("__DIALECT__", dialect.as_str())
}

/// Row-level security for the grants table — Postgres defence in depth.
///
/// `can()` remains *the* rule: it is the one both languages share, the one the
/// conformance vectors check, and the only one firmware can run. RLS cannot
/// replace it — a `no_std` device reaches no Postgres engine. What RLS adds is
/// that an application bug stops being a data breach: a missed check in a
/// handler cannot read or forge grant rows the database will not hand over.
///
/// These policies are **derived from the same model**, which is what makes a
/// second enforcement point safe rather than a second source of truth.
///
/// The rules:
/// - a principal may read its own grants;
/// - a principal may read grants over a resource it administers;
/// - only an admin or owner of a resource may write grants over it.
///
/// ## Why the check is a function and not an inlined `EXISTS`
///
/// The obvious spelling — `EXISTS (SELECT 1 FROM grants …)` inside a policy
/// *on* `grants` — re-enters the policy to evaluate itself. Postgres refuses
/// it at query time, not at `CREATE POLICY` time:
///
/// ```text
/// ERROR:  infinite recursion detected in policy for relation "grants"
/// ```
///
/// So the lookup goes in a `SECURITY DEFINER` function, which runs as the
/// table's owner. The owner is not subject to the table's policies, so the
/// inner read completes and the recursion never starts. That is also why this
/// does **not** emit `FORCE ROW LEVEL SECURITY`: forcing policies onto the
/// owner would put the helper back inside the loop it exists to break.
///
/// `SET search_path = ''` with fully-qualified names is mandatory rather than
/// tidy: a `SECURITY DEFINER` function with an inherited search path lets any
/// caller shadow the objects it names and run their own code as the owner.
///
/// `current_user_sql` is normalized to this platform's id form: `auth.uid()`
/// yields a hyphenated UUID, and `principal_id` holds 32 lowercase hex
/// characters (see `userIdFromUuid`).
fn render_grant_policies(table: &str, current_user_sql: &str) -> String {
    // The current user as a `principal_id`: hyphens dropped, lowercased.
    let me = format!("replace(lower(({current_user_sql})::text), '-', '')");
    let administers = format!("public.{table}_administers(resource_kind, resource_id)");

    format!(
        "\n\
         -- ── Row-level security ───────────────────────────────────────────\n\
         --\n\
         -- Defence in depth, not the rule itself. `can()` stays the rule: it\n\
         -- is the one both languages share, the one the conformance vectors\n\
         -- check, and the only one firmware can run — a no_std device reaches\n\
         -- no Postgres engine. What these add is that a missed check in a\n\
         -- handler cannot read or forge grant rows the database will not hand\n\
         -- over.\n\
         --\n\
         -- Derived from the same model as `can()`, which is what makes a\n\
         -- second enforcement point safe rather than a second source of truth.\n\
         --\n\
         -- Current user expression: {current_user_sql}\n\
         --\n\
         -- These bind for roles that are not the table's owner — Supabase's\n\
         -- `authenticated` and `anon`. A connection as the owner (or as\n\
         -- Supabase's `service_role`) bypasses them, which is what lets a\n\
         -- trusted server-side path administer grants.\n\
         \n\
         ALTER TABLE {table} ENABLE ROW LEVEL SECURITY;\n\
         \n\
         -- \"Does the current user administer this resource?\"\n\
         --\n\
         -- This has to be a SECURITY DEFINER function rather than an inlined\n\
         -- EXISTS: a policy on {table} that reads {table} re-enters itself,\n\
         -- and Postgres rejects the query with \"infinite recursion detected\n\
         -- in policy\". Running as the table's owner — who is not subject to\n\
         -- its policies — is what breaks the loop. That is also why FORCE ROW\n\
         -- LEVEL SECURITY is deliberately absent: forcing policies onto the\n\
         -- owner would put this function back inside the recursion.\n\
         --\n\
         -- `search_path = ''` with fully-qualified names is required, not\n\
         -- tidiness: a SECURITY DEFINER function that inherits the caller's\n\
         -- search path lets the caller shadow what it names and run code as\n\
         -- the owner.\n\
         --\n\
         -- A `platform`-scoped grant covers every resource, which is what the\n\
         -- second arm of the OR is for.\n\
         CREATE OR REPLACE FUNCTION public.{table}_administers(res_kind text, res_id text)\n\
         \u{20} RETURNS boolean\n\
         \u{20} LANGUAGE sql\n\
         \u{20} STABLE\n\
         \u{20} SECURITY DEFINER\n\
         \u{20} SET search_path = ''\n\
         AS $fn$\n\
         \u{20} SELECT EXISTS (\n\
         \u{20}   SELECT 1 FROM public.{table} AS g\n\
         \u{20}    WHERE g.principal_kind = 'user'\n\
         \u{20}      AND g.principal_id = {me}\n\
         \u{20}      AND g.role IN ('admin', 'owner')\n\
         \u{20}      AND (\n\
         \u{20}            (g.resource_kind = res_kind AND g.resource_id = res_id)\n\
         \u{20}         OR g.resource_kind = 'platform'\n\
         \u{20}          )\n\
         \u{20} )\n\
         $fn$;\n\
         \n\
         -- A principal reads its own grants; an administrator of a resource\n\
         -- reads every grant over it (the sharing UI's query).\n\
         DROP POLICY IF EXISTS {table}_select ON {table};\n\
         CREATE POLICY {table}_select ON {table}\n\
         \u{20} FOR SELECT USING (\n\
         \u{20}   (principal_kind = 'user' AND principal_id = {me})\n\
         \u{20}   OR {administers}\n\
         \u{20} );\n\
         \n\
         -- Only an admin or owner of a resource may grant over it. Note this\n\
         -- refuses self-promotion: the lookup asks for a role you already\n\
         -- hold, so writing yourself an `owner` row requires already being one.\n\
         DROP POLICY IF EXISTS {table}_insert ON {table};\n\
         CREATE POLICY {table}_insert ON {table}\n\
         \u{20} FOR INSERT WITH CHECK ({administers});\n\
         \n\
         DROP POLICY IF EXISTS {table}_update ON {table};\n\
         CREATE POLICY {table}_update ON {table}\n\
         \u{20} FOR UPDATE USING ({administers}) WITH CHECK ({administers});\n\
         \n\
         DROP POLICY IF EXISTS {table}_delete ON {table};\n\
         CREATE POLICY {table}_delete ON {table}\n\
         \u{20} FOR DELETE USING ({administers});\n"
    )
}

// ── Built-in fid-adapters executor ───────────────────────────────────────────

/// `([adapters] key, AdapterSet field name)` for every contract that has a
/// runtime factory slot. Almost always identical — `errors` is the one
/// exception, because the `[adapters]` key predates the `Diagnostics` trait
/// name and renaming a `fiducial.toml` key is a breaking change for no
/// benefit. Adding a contract with a runtime trait means adding one row here;
/// nothing else in this function changes.
const ADAPTER_SLOTS: &[(&str, &str)] = &[
    ("database", "database"),
    ("storage", "storage"),
    ("email", "email"),
    ("errors", "diagnostics"),
    ("botProtection", "botProtection"),
    ("queue", "queue"),
    ("newsletter", "newsletter"),
    ("ai", "ai"),
    ("systemOne", "systemOne"),
];

/// Generate adapter factory code from `[adapters]` in `fiducial.toml`.
///
/// Reads the declared vendor for each contract in `ADAPTER_SLOTS`, then
/// writes a TypeScript factory file at the single output path declared in the
/// pipeline (`outputs[0]`). The generated file imports the right class for
/// each slot and exports a `createAdapters(env)` function.
///
/// When a vendor's class is not yet implemented (i.e. still `none`), the
/// factory imports `None*` from `@fiducial/adapters`. When a real vendor lands
/// (e.g. `d1`), the factory imports `D1Database` instead — no callers change.
///
/// `auth` is **not** one of `ADAPTER_SLOTS` and does not join `AdapterSet` —
/// it gets a second, separate `createAuth(env, ctx)` export in the same
/// file instead. Every other contract's vendor is env-scoped (a binding or an
/// API key lives on `env` for the life of the Worker); a real `Auth`
/// implementation is request-scoped, needing a session store bound to that
/// request's cookies or `Authorization` header. Folding it into
/// `createAdapters(env)`'s uniform `new {Class}(env)` shape would either
/// silently drop that argument or corrupt the shape for the other five slots.
/// See `packages/adapters/src/auth.ts`'s module doc.
fn run_fid_adapters(pipeline: &Pipeline, working_dir: &Path) -> Result<()> {
    let config = Config::load(&working_dir.join(crate::config::CONFIG_FILE))
        .context("fid-adapters needs [adapters] in fiducial.toml")?;
    let content = render_adapters_factory(&config)?;

    let out = pipeline
        .outputs
        .first()
        .ok_or_else(|| anyhow::anyhow!("fid-adapters: pipeline declares no outputs"))?;

    let abs = working_dir.join(out);
    if let Some(parent) = abs.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("creating parent for `{out}`"))?;
    }
    std::fs::write(&abs, content).with_context(|| format!("writing {out}"))?;
    Ok(())
}

/// The factory file's text, as a pure function of `fiducial.toml`.
///
/// Separated from the write so `fid derive --check` can regenerate and compare
/// without touching the working tree — see [`expected_output`]. Two code paths
/// producing "what the factory should say" is exactly the second declaration
/// this platform exists to delete.
fn render_adapters_factory(config: &Config) -> Result<String> {
    config.ai.validate(&config.adapters)?;
    let adapters = &config.adapters;

    let mut imports = Vec::with_capacity(ADAPTER_SLOTS.len() + 1);
    let mut fields = Vec::with_capacity(ADAPTER_SLOTS.len());
    for (toml_key, field_name) in ADAPTER_SLOTS {
        let vendor = adapters.get(toml_key).unwrap_or("none");
        if rust_only(toml_key, vendor) {
            fields.push(format!(
                "    get {field_name}(): never {{\n      throw {};\n    }},",
                rust_only_error(toml_key, vendor)
            ));
            continue;
        }
        imports.push(vendor_ts_import(toml_key, vendor));
        let class = vendor_ts_class(toml_key, vendor);
        let extra = vendor_extra_args(toml_key, vendor, config);
        // A getter, constructed on first read and kept. A vendor class
        // throws from its constructor when its binding or secret is absent —
        // deliberately, so a misconfiguration is a deploy-time error — and a
        // factory that built all of them up front turned one missing secret
        // into the loss of every adapter: a product with `ai = "openrouter"`
        // and no key yet could not open its database.
        fields.push(format!(
            "    get {field_name}() {{\n      return (made.{field_name} ??= new {class}(env{extra}));\n    }},"
        ));
    }

    let auth_vendor = adapters.get("auth").unwrap_or("none");
    let auth_rust_only = rust_only("auth", auth_vendor);
    let auth_import = if auth_rust_only {
        String::new()
    } else {
        vendor_ts_import("auth", auth_vendor)
    };
    let auth_class = vendor_ts_class("auth", auth_vendor);
    let auth_body = if auth_rust_only {
        format!("throw {};", rust_only_error("auth", auth_vendor))
    } else {
        format!("return new {auth_class}(env, ctx);")
    };
    let (auth_env, auth_ctx) = if auth_rust_only {
        ("_env", "_ctx")
    } else {
        ("env", "ctx")
    };

    let content = format!(
        "// generated by `fid derive` — do not edit\n\
         // source of truth: [adapters] in fiducial.toml\n\
         //\n\
         // To change a vendor: edit fiducial.toml and re-run `fid derive`.\n\
         // CI gate: `fid derive --check` fails if this file is stale.\n\
         \n\
         {}\n\
         {auth_import}\n\
         import type {{ AdapterSet }} from \"@fiducial/adapters\";\n\
         import type {{ Auth, AuthSessionContext }} from \"@fiducial/adapters/auth\";\n\
         \n\
         // eslint-disable-next-line @typescript-eslint/no-explicit-any\n\
         export function createAdapters(env?: any): AdapterSet {{\n\
         \u{20}\u{20}// Each adapter is built the first time it is read, then reused.\n\
         \u{20}\u{20}const made: Partial<AdapterSet> = {{}};\n\
         \u{20}\u{20}return {{\n\
         {}\n\
         \u{20}\u{20}}};\n\
         }}\n\
         \n\
         // `auth` is request-scoped (a session store, not just `env`) — see\n\
         // this file's own generator doc comment in derive.rs for why it is\n\
         // not part of AdapterSet/createAdapters above. Construct one\n\
         // createAuth(env, ctx) call per request.\n\
         // eslint-disable-next-line @typescript-eslint/no-explicit-any\n\
         export function createAuth({auth_env}: any, {auth_ctx}: AuthSessionContext): Auth {{\n\
         \u{20}\u{20}{auth_body}\n\
         }}\n",
        imports.join("\n"),
        fields.join("\n"),
    );

    Ok(content)
}

/// Vendors implemented on the Rust side only (`fiducial-adapters`, feature of
/// the same name), read by the product's self-hosted server. The generated
/// TypeScript factory has no class for them, and says so when one is read,
/// rather than quietly building the `none` it would otherwise fall back to.
const RUST_ONLY: [(&str, &str); 3] = [("database", "sqlite"), ("auth", "native"), ("ai", "ollama")];

fn rust_only(contract: &str, vendor: &str) -> bool {
    RUST_ONLY.contains(&(contract, vendor))
}

/// The error a Rust-only vendor's TypeScript slot throws, as a TS expression.
fn rust_only_error(contract: &str, vendor: &str) -> String {
    format!(
        "new Error({})",
        ts_string(&format!(
            "[adapters] {contract} = \"{vendor}\" is implemented in Rust only \
             (fiducial-adapters, feature `{vendor}`): the self-hosted server reads it. \
             There is no TypeScript class; use it from the Rust server."
        ))
    )
}

/// TypeScript import line for a contract + vendor pair.
///
/// Until a vendor ships an implementation, it falls through to the `none`
/// import from `@fiducial/adapters`. As each vendor lands, add it here *and*
/// to `implementations` in `adapter::CONTRACTS` — the two must move together,
/// or `fid doctor` calls a selection valid that derive cannot actually wire.
fn vendor_ts_import(contract: &str, vendor: &str) -> String {
    let (class, path) = vendor_ts_class_and_path(contract, vendor);
    format!("import {{ {class} }} from \"{path}\";")
}

/// TypeScript class name for instantiation in the factory body.
fn vendor_ts_class(contract: &str, vendor: &str) -> String {
    vendor_ts_class_and_path(contract, vendor).0
}

/// Constructor arguments after `env`, as literal TypeScript source.
///
/// Empty for every vendor but one. `new {Class}(env)` is the shape
/// `createAdapters` relies on, and `auth` was kept out of `AdapterSet`
/// entirely rather than bend it — but that was about a *lifetime*: a session
/// store is request-scoped and cannot be built from `env` at Worker scope.
///
/// A declared model is not that. It is a constant `fid derive` already knows,
/// so writing it into the generated file as a literal is the same move every
/// other derived fact makes, and it keeps the slot env-scoped. The alternative
/// — a wrangler `[vars]` entry the class reads off `env` — puts the fact in a
/// file only Cloudflare products generate, and this contract is reached from
/// Next.js and SvelteKit server routes too.
fn vendor_extra_args(contract: &str, vendor: &str, config: &Config) -> String {
    match (contract, vendor) {
        ("ai", "openrouter") => format!(", {}", ts_string(&config.ai.model)),
        // Omitted when undeclared, rather than passed as `""`: the vendor
        // classes fall back to their tracking alias, and an empty string would
        // override that fallback with a model id that does not exist.
        ("systemOne", "openrouter" | "typesafe") if !config.system_one.model.is_empty() => {
            format!(", {}", ts_string(&config.system_one.model))
        }
        _ => String::new(),
    }
}

/// A TypeScript string literal for a value that came from `fiducial.toml`.
///
/// Escaped rather than interpolated: a declaration is product-supplied text,
/// and a stray quote in it would produce a generated file that does not parse.
fn ts_string(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

/// `(ClassName, import-path)` for a contract + vendor pair.
fn vendor_ts_class_and_path(contract: &str, vendor: &str) -> (String, String) {
    let none_class = match contract {
        "database" => ("NoneDatabase", "@fiducial/adapters/database"),
        "storage" => ("NoneStorage", "@fiducial/adapters/storage"),
        "email" => ("NoneEmail", "@fiducial/adapters/email"),
        "errors" => ("NoneDiagnostics", "@fiducial/adapters/diagnostics"),
        "botProtection" => ("NoneBotProtection", "@fiducial/adapters/bot-protection"),
        "queue" => ("NoneQueue", "@fiducial/adapters/queue"),
        "newsletter" => ("NoneNewsletter", "@fiducial/adapters/newsletter"),
        "ai" => ("NoneAi", "@fiducial/adapters/ai"),
        "auth" => ("NoneAuth", "@fiducial/adapters/auth"),
        "systemOne" => ("NoneSystemOne", "@fiducial/adapters/system-one"),
        _ => ("NoneDatabase", "@fiducial/adapters"),
    };

    // Real vendor implementations land here. Falling back to `none_class` for
    // an unrecognized (contract, vendor) pair is intentional: selecting a
    // candidate that has no implementation yet is caught by `fid doctor`;
    // derive still writes a file so the build stays green.
    let real = match (contract, vendor) {
        ("database", "d1") => Some(("D1Database", "@fiducial/adapters/database")),
        ("storage", "r2") => Some(("R2Storage", "@fiducial/adapters/storage")),
        ("email", "resend") => Some(("ResendEmail", "@fiducial/adapters/email")),
        ("botProtection", "turnstile") => Some(("Turnstile", "@fiducial/adapters/bot-protection")),
        ("queue", "cloudflare-queues") => Some(("CloudflareQueue", "@fiducial/adapters/queue")),
        ("newsletter", "resend") => Some(("ResendNewsletter", "@fiducial/adapters/newsletter")),
        ("ai", "openrouter") => Some(("OpenRouterAi", "@fiducial/adapters/ai")),
        ("auth", "supabase") => Some(("SupabaseAuth", "@fiducial/adapters/auth")),
        ("systemOne", "openrouter") => {
            Some(("OpenRouterSystemOne", "@fiducial/adapters/system-one"))
        }
        ("systemOne", "typesafe") => Some(("TypeSafeSystemOne", "@fiducial/adapters/system-one")),
        ("database", "supabase") => Some(("SupabaseDatabase", "@fiducial/adapters/database")),
        ("storage", "supabase-storage") => Some(("SupabaseStorage", "@fiducial/adapters/storage")),
        _ => None,
    };

    match real {
        Some((class, path)) => (class.to_string(), path.to_string()),
        None => (none_class.0.to_string(), none_class.1.to_string()),
    }
}

// ── Built-in fid-design executor ──────────────────────────────────────────────

/// Derive the theme stylesheet from `design-system.md`.
///
/// The declaration is `args[0]` (default `design-system.md`) and the single
/// output is the generated token stylesheet. The product's own `globals.css`
/// imports it and keeps everything that is not a token — the base layer, the
/// marks layer, the commentary. A generator that owned the whole stylesheet
/// would delete all of that on the next run.
///
/// The palette is measured before it is written: `fid:contrast` declares the
/// pairs and their minimums, and a palette that misses one fails here. That is
/// the difference between a design system that documents a rule and one that
/// holds it.
/// `protocol.toml` in, one codec per side out: `.rs` for the firmware, `.ts`
/// for the web. See `crate::protocol`.
fn run_fid_protocol(pipeline: &Pipeline, working_dir: &Path) -> Result<()> {
    let decl = pipeline
        .args
        .first()
        .map(String::as_str)
        .unwrap_or(crate::protocol::DECLARATION);
    let file = crate::protocol::load(working_dir, decl)?;
    let typed = crate::protocol::typed_literals(working_dir, &file);
    if !typed.is_empty() {
        bail!(
            "fid-protocol: code types what `{decl}` declares:\n{}",
            typed.join("\n")
        );
    }
    if pipeline.outputs.is_empty() {
        bail!("fid-protocol: no outputs declared (a `.rs` and/or a `.ts`)");
    }
    for out in &pipeline.outputs {
        let content = match Path::new(out).extension().and_then(|e| e.to_str()) {
            Some("rs") => crate::protocol::render_rust(&file, decl),
            Some("ts") => crate::protocol::render_ts(&file, decl),
            _ => bail!("fid-protocol: output `{out}` is neither `.rs` nor `.ts`"),
        };
        write_output(working_dir, out, &content)?;
    }
    Ok(())
}

fn run_fid_topology(pipeline: &Pipeline, working_dir: &Path) -> Result<()> {
    use crate::topology as topo;
    let decl = pipeline
        .args
        .first()
        .map(String::as_str)
        .unwrap_or(topo::DECLARATION);
    let t = topo::load(working_dir, decl)?;
    let lib = crate::modules::library(working_dir)?;
    let variant_dir = |rel: &str| {
        Path::new(rel)
            .parent()
            .map(|d| d.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default()
    };
    let role_of = |out: &str| -> String {
        out.strip_prefix("firmware/")
            .and_then(|r| r.split('/').next())
            .unwrap_or_default()
            .to_string()
    };
    let has = |role: &str, stem: &str| {
        pipeline.outputs.iter().any(|o| {
            role_of(o) == role
                && Path::new(o).file_stem().and_then(|s| s.to_str()) == Some(stem)
                && Path::new(o)
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| topo::FIRMWARE_EXTENSIONS.contains(&e))
        })
    };
    let mut missing: Vec<String> = Vec::new();
    for r in t.roles() {
        let mut stems = vec!["params"];
        if t.first_node_of(&r).is_some_and(|n| n.hardware.is_some()) {
            stems.push("board");
        }
        for stem in stems {
            if !has(&r, stem) {
                missing.push(format!(
                    "firmware/{r}/…/{stem}.<{}> (the extension is the firmware's language)",
                    topo::FIRMWARE_EXTENSIONS.join("|")
                ));
            }
        }
    }
    for n in &t.node {
        let mut expected = Vec::new();
        for f in topo::hardware_files(n) {
            let d = variant_dir(f);
            for name in ["wiring.csv", "bom.csv", "wiring.svg"] {
                expected.push(format!("{d}/generated/{name}"));
            }
        }
        if n.variants.len() > 1 {
            expected.push(format!("hardware/{}/variants.md", n.id));
        }
        missing.extend(
            expected
                .into_iter()
                .filter(|o| !pipeline.outputs.contains(o)),
        );
    }
    if !missing.is_empty() {
        bail!(
            "fid-topology: {decl} declares firmware or hardware that pipelines/{}.toml does not \
             derive — add to `outputs`:\n  {}",
            pipeline.name,
            missing.join("\n  ")
        );
    }
    for out in &pipeline.outputs {
        let file = Path::new(out)
            .file_name()
            .and_then(|f| f.to_str())
            .unwrap_or_default();
        let role_owned = role_of(out);
        let role = role_owned.as_str();
        let stem = Path::new(out)
            .file_stem()
            .and_then(|f| f.to_str())
            .unwrap_or_default();
        let ext = Path::new(out)
            .extension()
            .and_then(|f| f.to_str())
            .unwrap_or_default();
        let variant_of = |name: &str| {
            t.node
                .iter()
                .flat_map(topo::hardware_files)
                .find(|v| format!("{}/generated/{name}", variant_dir(v)) == *out)
                .cloned()
        };
        let content = match file {
            "wiring.csv" | "bom.csv" | "wiring.svg" => {
                let Some(v) = variant_of(file) else {
                    bail!("fid-topology: output `{out}` belongs to no node's hardware");
                };
                let h = crate::modules::load(working_dir, &v)?;
                if file == "bom.csv" {
                    crate::modules::render_bom(&h, &lib, &v)
                } else if file == "wiring.svg" {
                    crate::modules::render_wiring_svg(&h, &lib, &v)
                } else {
                    crate::modules::render_wiring(&h, &v)
                }
            }
            "variants.md" => {
                let id = out
                    .trim_start_matches("hardware/")
                    .trim_end_matches("/variants.md");
                let Some(n) = t.node.iter().find(|n| n.id == id) else {
                    bail!("fid-topology: output `{out}` names no node");
                };
                crate::modules::render_variants(&t, n, working_dir, &lib)?
            }
            _ if !role.is_empty() && stem == "board" => {
                let Some(h) = t.first_node_of(role).and_then(|n| n.hardware.clone()) else {
                    bail!("fid-topology: output `{out}`: firmware `{role}` runs on no node with hardware");
                };
                crate::modules::render_board(
                    &crate::modules::load(working_dir, &h)?,
                    &lib,
                    &h,
                    ext,
                )?
            }
            _ if !role.is_empty() && stem == "params" => topo::render_params(&t, role, decl, ext)?,
            _ if stem == "topics" => topo::render_topics(&t, decl, ext)?,
            _ if file == "topology.md" => topo::render_diagrams(&t, decl),
            _ => bail!(
                "fid-topology: unknown output `{out}` (supported: firmware/<role>/…/params and \
                 board as .rs, .h or .json; topics as .rs, .h or .json; per hardware variant \
                 wiring.csv, wiring.svg, bom.csv; hardware/<node>/variants.md; topology.md)"
            ),
        };
        if !role.is_empty() && t.first_node_of(role).is_none() {
            bail!("fid-topology: output `{out}` is for firmware `{role}`, which no node runs");
        }
        write_output(working_dir, out, &content)?;
    }
    Ok(())
}

/// The response headers, derived into one framework's file from the platform's
/// single table. `args[0]` names the form; the one output is where it goes.
fn run_fid_security(pipeline: &Pipeline, working_dir: &Path) -> Result<()> {
    use crate::security::{render, Format};
    let config = Config::load(&working_dir.join(crate::config::CONFIG_FILE))
        .context("fid-security needs fiducial.toml")?;
    let name = pipeline
        .args
        .first()
        .map(String::as_str)
        .unwrap_or_default();
    let Some(format) = Format::parse(name) else {
        bail!(
            "fid-security: pipelines/{}.toml names form `{name}`; known forms: {}",
            pipeline.name,
            Format::NAMES
        );
    };
    if crate::address::Space::is_declared(&config) {
        let (space, _) = crate::address::Space::load(working_dir, &config);
        for out in &pipeline.outputs {
            let unit = out.split('/').nth(1).unwrap_or_default();
            if !space.units.contains_key(unit) {
                bail!("fid-security: `{out}` is not inside a declared app");
            }
            let policy = space.policy(unit);
            write_output(
                working_dir,
                out,
                &crate::security::render_for(format, config.security.hsts_preload, Some(&policy)),
            )?;
        }
        return Ok(());
    }
    let [out] = pipeline.outputs.as_slice() else {
        bail!(
            "fid-security: expected exactly one output (the file the headers go in), got {}",
            pipeline.outputs.len()
        );
    };
    write_output(
        working_dir,
        out,
        &render(format, config.security.hsts_preload),
    )
}

fn run_fid_address(pipeline: &Pipeline, working_dir: &Path) -> Result<()> {
    let config = Config::load(&working_dir.join(crate::config::CONFIG_FILE))
        .context("fid-address needs fiducial.toml")?;
    let (space, problems) = crate::address::Space::load(working_dir, &config);
    if !problems.is_empty() {
        bail!("fid-address: {}", problems.join("; "));
    }
    for unit in space.units.keys() {
        let out = crate::address::render::module_path(&space, unit);
        if pipeline.outputs.contains(&out) {
            write_output(
                working_dir,
                &out,
                &crate::address::render::unit_module(&space, unit),
            )?;
        }
    }
    Ok(())
}

/// `deploy = "compose"`: the services, the proxy and the broker, derived from
/// the topology and `[adapters]`. See `crate::compose`.
fn run_fid_compose(pipeline: &Pipeline, working_dir: &Path) -> Result<()> {
    let config = Config::load(&working_dir.join(crate::config::CONFIG_FILE))
        .context("fid-compose needs fiducial.toml")?;
    let decl = pipeline
        .args
        .first()
        .map(String::as_str)
        .unwrap_or(crate::topology::DECLARATION);
    let topology = crate::compose::topology_if_any(working_dir, decl)?;
    let plan = crate::compose::plan(&config, topology.as_ref())?;
    // The broker's files are derivable only with a broker, and are owed
    // whenever there is one: a product that declares a broker and does not list
    // its config would deploy a broker nobody configured.
    let mut owed: Vec<&str> = crate::compose::ALWAYS.to_vec();
    if plan.broker.is_some() {
        owed.extend(["deploy/mosquitto/mosquitto.conf", "deploy/mosquitto/acl"]);
    }
    owed.extend(crate::compose::discovery_outputs(&plan));
    let missing: Vec<&str> = owed
        .into_iter()
        .filter(|o| !pipeline.outputs.iter().any(|x| x == o))
        .collect();
    if !missing.is_empty() {
        bail!(
            "fid-compose: this product derives files that pipelines/{}.toml does not list \
             — add to `outputs`:\n  {}",
            pipeline.name,
            missing.join("\n  ")
        );
    }
    for out in &pipeline.outputs {
        let content = crate::compose::render(&plan, out)?;
        write_output(working_dir, out, &content)?;
    }
    Ok(())
}

/// The firmware workflow: one job per toolchain group. See `crate::firmware_ci`.
fn run_fid_firmware_ci(pipeline: &Pipeline, working_dir: &Path) -> Result<()> {
    let groups = crate::firmware_ci::groups(working_dir)?;
    // A workflow with no jobs is not a workflow GitHub accepts.
    if groups.is_empty() {
        return Ok(());
    }
    for out in &pipeline.outputs {
        if out != crate::firmware_ci::OUTPUT {
            bail!(
                "fid-firmware-ci: unknown output `{out}` (expected {})",
                crate::firmware_ci::OUTPUT
            );
        }
        let content = crate::firmware_ci::render(&groups, crate::capability::PLATFORM_VERSION);
        write_output(working_dir, out, &content)?;
    }
    Ok(())
}

fn run_fid_monitoring(pipeline: &Pipeline, working_dir: &Path) -> Result<()> {
    use crate::{monitoring as mon, topology as topo};
    let decl = pipeline
        .args
        .first()
        .map(String::as_str)
        .unwrap_or(mon::DECLARATION);
    let topo_decl = pipeline
        .args
        .get(1)
        .map(String::as_str)
        .unwrap_or(topo::DECLARATION);
    let t = topo::load(working_dir, topo_decl)?;
    let m = mon::load(working_dir, decl, &t)?;
    let role_of = |out: &str| -> String {
        out.strip_prefix("firmware/")
            .and_then(|r| r.split('/').next())
            .unwrap_or_default()
            .to_string()
    };
    let missing: Vec<String> = t
        .roles()
        .into_iter()
        .filter(|r| !m.points_of_role(&t, r).is_empty())
        .filter(|r| {
            !pipeline.outputs.iter().any(|o| {
                role_of(o) == *r
                    && Path::new(o).file_stem().and_then(|s| s.to_str()) == Some("points")
            })
        })
        .map(|r| format!("firmware/{r}/…/points.<rs|h|json>"))
        .collect();
    if !missing.is_empty() {
        bail!(
            "fid-monitoring: {decl} declares points for firmware that pipelines/{}.toml does not \
             derive — add to `outputs`:\n  {}",
            pipeline.name,
            missing.join("\n  ")
        );
    }
    let has_output = |role: &str, stem: &str, ext: Option<&str>| {
        pipeline.outputs.iter().any(|o| {
            let p = Path::new(o);
            p.file_stem().and_then(|s| s.to_str()) == Some(stem)
                && match ext {
                    Some(e) => p.extension().and_then(|s| s.to_str()) == Some(e),
                    None => role_of(o) == role,
                }
        })
    };
    let mut absent: Vec<String> = Vec::new();
    if m.rule.iter().any(|r| !r.reasons.is_empty()) && !has_output("", "reasons", Some("ts")) {
        absent.push("apps/web/src/generated/reasons.ts".to_string());
    }
    for r in t.roles() {
        if !mon::reasons_of_role(&m, &r).is_empty() && !has_output(&r, "reasons", None) {
            absent.push(format!("firmware/{r}/…/reasons.<rs|h|json>"));
        }
        if m.schedule
            .iter()
            .any(|s| s.scope == r && s.timezone.is_some())
            && !has_output(&r, "timezones", None)
        {
            absent.push(format!("firmware/{r}/…/timezones.<rs|h|json>"));
        }
    }
    if !absent.is_empty() {
        bail!(
            "fid-monitoring: {decl} declares reasons or time zones that pipelines/{}.toml does \
             not derive — add to `outputs`:\n  {}",
            pipeline.name,
            absent.join("\n  ")
        );
    }
    if m.rule.iter().any(|r| !r.reasons.is_empty()) {
        check_reason_texts(working_dir, &m)?;
    }
    let dialect = Config::load(&working_dir.join(crate::config::CONFIG_FILE))
        .ok()
        .and_then(|c| c.adapters.selected.get("database").cloned())
        .map(|d| if d == "d1" { "sqlite".to_string() } else { d })
        .unwrap_or_else(|| "sqlite".to_string());
    for out in &pipeline.outputs {
        let stem = Path::new(out)
            .file_stem()
            .and_then(|f| f.to_str())
            .unwrap_or_default();
        let ext = Path::new(out)
            .extension()
            .and_then(|f| f.to_str())
            .unwrap_or_default();
        let role = role_of(out);
        let content = match (stem, ext) {
            ("points", "ts") => mon::render_points_ts(&m, &t, decl),
            ("cards", "ts") => mon::render_cards_ts(&m, &t, decl),
            ("points", _) if !role.is_empty() => mon::render_points(&m, &t, &role, decl, ext)?,
            ("schedules", _) if !role.is_empty() => mon::render_schedules(&m, &role, decl, ext)?,
            ("reasons", "ts") => mon::render_reasons_ts(&m, decl),
            ("reasons", _) if !role.is_empty() => mon::render_reasons(&m, &role, decl, ext)?,
            ("timezones", _) if !role.is_empty() => mon::render_zones(&m, &role, decl, ext)?,
            ("rules", "md") => mon::render_rules_md(&m, decl),
            (_, "sql") => mon::render_migration(&m, &t, decl, &dialect)?,
            _ => bail!(
                "fid-monitoring: unknown output `{out}` (supported: firmware/<role>/…/points, \
                 schedules, reasons and timezones as .rs, .h or .json; points.ts; cards.ts; \
                 reasons.ts; rules.md; migrations/*.sql)"
            ),
        };
        if !role.is_empty() && t.first_node_of(&role).is_none() {
            bail!("fid-monitoring: output `{out}` is for firmware `{role}`, which no node runs");
        }
        write_output(working_dir, out, &content)?;
    }
    Ok(())
}

fn check_reason_texts(working_dir: &Path, m: &crate::monitoring::Monitoring) -> Result<()> {
    let config = Config::load(&working_dir.join(crate::config::CONFIG_FILE))
        .context("fid-monitoring: a rule declares reasons, so [i18n] must hold their texts")?;
    let dir_name = config.i18n.messages_dir();
    let dir = working_dir.join(dir_name);
    let mut locales: Vec<(String, crate::i18n::Catalog)> = Vec::new();
    if dir.is_dir() {
        for entry in std::fs::read_dir(&dir).with_context(|| format!("reading {dir_name}/"))? {
            let path = entry?.path();
            if path.extension().is_none_or(|e| e != "json") {
                continue;
            }
            if let Some(locale) = path.file_stem().and_then(|s| s.to_str()) {
                locales.push((locale.to_string(), crate::i18n::load_catalog(&path)?));
            }
        }
    }
    if locales.is_empty() {
        bail!(
            "fid-monitoring: rules declare reasons but `{dir_name}/` holds no `<locale>.json` — \
             every reason needs a text in every locale (`fid add capability i18n`)"
        );
    }
    locales.sort_by(|a, b| a.0.cmp(&b.0));
    let mut missing = Vec::new();
    for r in &m.rule {
        for code in &r.reasons {
            let key = crate::monitoring::reason_key(&r.id, code);
            for (locale, catalog) in &locales {
                if !catalog.contains_key(&key) {
                    missing.push(format!("{dir_name}/{locale}.json: `{key}`"));
                }
            }
        }
    }
    if !missing.is_empty() {
        bail!(
            "fid-monitoring: a reason has no text in a locale — add these keys:\n  {}",
            missing.join("\n  ")
        );
    }
    Ok(())
}

fn run_fid_design(pipeline: &Pipeline, working_dir: &Path) -> Result<()> {
    let source = pipeline
        .args
        .first()
        .map(String::as_str)
        .unwrap_or("design-system.md");

    let src_path = working_dir.join(source);
    let md = std::fs::read_to_string(&src_path).with_context(|| {
        format!(
            "fid-design: cannot read `{source}`.\n  \
             It is the declaration — install it with `fid add design`."
        )
    })?;

    // `{:#}` so the reason reaches the terminal: derive prints only the
    // outermost message, and "does not parse" hid every rule `parse` holds.
    let system =
        crate::design::parse(&md).map_err(|e| anyhow::anyhow!("fid-design: `{source}`: {e:#}"))?;

    let pairs = system
        .check_contrast()
        .context("fid-design: the declared palette does not meet its own requirements")?;

    // Config is optional here: a design system is worth policing before a
    // product has a fiducial.toml worth reading.
    let config = Config::load(&working_dir.join(crate::config::CONFIG_FILE)).ok();
    if let Some(c) = &config {
        c.design.validate().context("fid-design")?;
    }
    let name = config
        .as_ref()
        .map(|c| c.product.name.clone())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "product".to_string());
    // `shadcn build` requires a homepage. The brand domain is the real one;
    // before a product has a domain the registry points at the placeholder
    // address reserved for documentation, and says so by being obviously one.
    let homepage = config
        .as_ref()
        .map(|c| c.brand.domain.trim().to_string())
        .filter(|d| !d.is_empty())
        .map(|d| format!("https://{d}"))
        .unwrap_or_else(|| "https://example.com".to_string());

    let icon_library = std::fs::read_to_string(working_dir.join("apps/web/components.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v["iconLibrary"].as_str().map(str::to_string));

    // One declaration, several projections, told apart by file name:
    //   *.css        the stylesheet the app imports
    //   tokens.json  W3C Design Tokens (DTCG), for Figma, Style Dictionary, …
    //   registry.json  a shadcn registry holding the theme, for `shadcn build`
    let mut written = 0;
    let mut waiting = 0;
    for out in &pipeline.outputs {
        let file = Path::new(out)
            .file_name()
            .and_then(|f| f.to_str())
            .unwrap_or("");
        let content = match file {
            f if f.ends_with(".css") => {
                // Waits for an app to land in.
                if !app_root_exists(working_dir, out) {
                    waiting += 1;
                    continue;
                }
                system.generate_css(source)
            }
            "tokens.json" => system.generate_dtcg(source),
            "registry.json" => {
                let published = crate::design::registry_items(
                    working_dir,
                    &name,
                    config.as_ref().map(|c| &c.design).unwrap_or(&Default::default()),
                    icon_library.as_deref(),
                );
                for why in &published.skipped {
                    print!(" [not published — {why}]");
                }
                system.generate_registry(&name, &homepage, published.items)
            }
            _ => bail!(
                "fid-design: unknown output `{out}` (supported: a .css file, tokens.json, registry.json)"
            ),
        };
        let abs = working_dir.join(out);
        if let Some(parent) = abs.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
        std::fs::write(&abs, content).with_context(|| format!("writing {}", abs.display()))?;
        written += 1;
    }

    // `components.json` carries the registries a product installs from. It is a
    // copy of `[design.registries]`, so shadcn needs no second list.
    if let Some(c) = &config {
        crate::design::sync_registries(working_dir, &c.design)?;
    }

    if waiting > 0 && written == 0 {
        print!(" [{pairs} contrast pairs ok; no app yet — nothing written]");
        return Ok(());
    }

    // Said out loud because a silent check is one nobody trusts: the whole
    // point of measuring in the pipeline is that the number is real.
    print!(" [{pairs} contrast pairs ok]");
    Ok(())
}

// ── Built-in fid-legal executor ───────────────────────────────────────────────

/// Derive localized legal page content from `[legal]`, `[brand]`, and `[i18n]`.
///
/// `[legal]` declares the jurisdiction, data protection email, and cookie
/// categories. `[brand]` provides the entity name and domain. `[i18n]` provides
/// the locale list. All three must be configured before this pipeline can run.
///
/// Output: a single TypeScript file `apps/web/src/generated/legal.ts` (or wherever
/// `pipelines/legal.toml` points) with:
/// - `LegalPage` type union
/// - `LegalCatalog` type (`Record<LegalPage, { title, body }>`)
/// - One constant per locale and a `legalCatalogs` map keyed by locale string
///
/// The generated file starts with a GDPR checklist comment naming every
/// decision a human must still make — read it after the first `fid derive`.
fn run_fid_legal(pipeline: &Pipeline, working_dir: &Path) -> Result<()> {
    let config = Config::load(&working_dir.join(crate::config::CONFIG_FILE))
        .context("fid-legal needs [legal], [brand], and [i18n] in fiducial.toml")?;
    let legal = &config.legal;

    if legal.is_empty() {
        bail!(
            "fid-legal: [legal] is not declared in fiducial.toml.\n\
             Add [legal] with jurisdiction, data_protection_email, and cookie_categories \
             (the `legal` capability seeds a placeholder — `fid add legal`)."
        );
    }
    legal.validate()?;
    let preticked = crate::legal::preticked_consent(working_dir);
    if !preticked.is_empty() {
        bail!(
            "fid-legal: consent must start unasked:\n{}",
            preticked.join("\n")
        );
    }

    if config.i18n.is_empty() {
        bail!(
            "fid-legal: [i18n] is not configured in fiducial.toml.\n\
             The legal pipeline generates localized content for every declared locale.\n\
             Add [i18n] with locales and default (the `i18n` capability — `fid add i18n`)."
        );
    }
    let default_locale = config.i18n.default_locale()?.to_string();
    let locales = config.i18n.locales.clone();

    if config.brand.is_empty() {
        bail!(
            "fid-legal: [brand] is not configured in fiducial.toml.\n\
             The legal pipeline reads the entity name, domain, and contact from [brand].\n\
             Add [brand] with legal_name, trading_name, domain and contact_email \
             (the `brand` capability — `fid add brand`)."
        );
    }
    config.brand.validate()?;

    let analytics_ctx = crate::legal::AnalyticsContext::from_analytics(&config.analytics);
    let rendered = crate::legal::render_legal_ts(
        legal,
        &config.brand,
        &locales,
        &default_locale,
        &analytics_ctx,
    )?;

    for out in &pipeline.outputs {
        let abs = working_dir.join(out);
        if let Some(parent) = abs.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating parent for `{out}`"))?;
        }
        std::fs::write(&abs, &rendered).with_context(|| format!("writing {out}"))?;
    }

    Ok(())
}

// ── Built-in fid-analytics executor ──────────────────────────────────────────

fn run_fid_analytics(pipeline: &Pipeline, working_dir: &Path) -> Result<()> {
    let config = Config::load(&working_dir.join(CONFIG_FILE))
        .context("fid-analytics needs [analytics] and [capabilities] in fiducial.toml")?;

    if config.analytics.is_empty() {
        bail!(
            "fid-analytics: [analytics] is not declared in fiducial.toml.\n\
             Add [analytics] with providers (the `analytics` capability seeds a \
             placeholder — `fid add capability analytics`)."
        );
    }

    config.analytics.validate(&config.capabilities)?;

    let analytics_ts = render_analytics_ts(&config);
    let retention_ts = render_analytics_retention_ts(&config);

    let outputs: Vec<&str> = pipeline.outputs.iter().map(|s| s.as_str()).collect();

    let first = outputs
        .first()
        .ok_or_else(|| anyhow::anyhow!("fid-analytics: pipeline declares no outputs"))?;
    let abs = working_dir.join(first);
    if let Some(parent) = abs.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating parent for `{first}`"))?;
    }
    std::fs::write(&abs, &analytics_ts).with_context(|| format!("writing {first}"))?;

    if let Some(second) = outputs.get(1) {
        let abs2 = working_dir.join(second);
        if let Some(parent) = abs2.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating parent for `{second}`"))?;
        }
        std::fs::write(&abs2, &retention_ts).with_context(|| format!("writing {second}"))?;
    }

    Ok(())
}

fn render_analytics_retention_ts(config: &crate::config::Config) -> String {
    let days = config.analytics.retention_days;
    format!(
        "// generated by `fid derive` — do not edit\n\
         // source of truth: [analytics] retention_days in fiducial.toml\n\
         //\n\
         // To change the window: edit [analytics] retention_days and re-run `fid derive`.\n\
         // Both this constant and the privacy notice update together — `fid derive --check`\n\
         // catches a stale file before it reaches production.\n\
         \n\
         export const ANALYTICS_RETENTION_DAYS = {days};\n\
         \n\
         /** The part of a D1 binding analytics uses; a `D1Database` satisfies it. */\n\
         export interface AnalyticsDb {{\n\
         \u{20}\u{20}prepare(query: string): {{\n\
         \u{20}\u{20}\u{20}\u{20}bind(...values: unknown[]): {{ run(): Promise<{{ meta: {{ changes?: number }} }}> }};\n\
         \u{20}\u{20}}};\n\
         }}\n\
         \n\
         export async function cleanupAnalyticsEvents(db: AnalyticsDb): Promise<number> {{\n\
         \u{20}\u{20}const cutoff = Date.now() - ANALYTICS_RETENTION_DAYS * 24 * 60 * 60 * 1000;\n\
         \u{20}\u{20}const result = await db\n\
         \u{20}\u{20}\u{20}\u{20}.prepare(\"DELETE FROM analytics_events WHERE ts < ?\")\n\
         \u{20}\u{20}\u{20}\u{20}.bind(cutoff)\n\
         \u{20}\u{20}\u{20}\u{20}.run();\n\
         \u{20}\u{20}return result.meta.changes ?? 0;\n\
         }}\n",
        days = days,
    )
}

fn render_analytics_ts(config: &crate::config::Config) -> String {
    let providers = &config.analytics.providers;
    let has_consent = config.capabilities.enabled.iter().any(|c| c == "consent");

    let mut imports: Vec<String> = Vec::new();
    let mut constructor_lines: Vec<String> = Vec::new();

    for id in providers {
        let class = provider_ts_class(id);
        imports.push(format!(
            "import {{ {class} }} from \"@fiducial/adapters/analytics\";",
        ));
        let p = crate::analytics::find(id);
        let requires = p.is_some_and(|p| p.requires_consent);
        if requires && has_consent {
            constructor_lines.push(format!(
                "    hasConsent(\"analytics\") ? new {class}(env) : new NoneAnalytics(env),"
            ));
        } else {
            constructor_lines.push(format!("    new {class}(env),"));
        }
    }

    let consent_import = if has_consent
        && providers
            .iter()
            .any(|id| crate::analytics::find(id).is_some_and(|p| p.requires_consent))
    {
        "import { hasConsent } from \"../generated/consent.js\";\n"
    } else {
        ""
    };

    let imports_deduped: Vec<String> = {
        let mut seen = std::collections::BTreeSet::new();
        imports
            .into_iter()
            .filter(|s| seen.insert(s.clone()))
            .collect()
    };

    let none_import = if constructor_lines
        .iter()
        .any(|l| l.contains("NoneAnalytics") && !l.contains("import"))
    {
        "import { NoneAnalytics } from \"@fiducial/adapters/analytics\";\n"
    } else {
        ""
    };

    format!(
        "// generated by `fid derive` — do not edit\n\
         // source of truth: [analytics] in fiducial.toml\n\
         //\n\
         // To change providers: edit [analytics] providers and re-run `fid derive`.\n\
         // CI gate: `fid derive --check` fails if this file is stale.\n\
         \n\
         {imports}\n\
         {none_import}\
         {consent_import}\
         import type {{ Analytics }} from \"@fiducial/adapters/analytics\";\n\
         \n\
         class FanOutAnalytics implements Analytics {{\n\
         \u{20}\u{20}private readonly ps: Analytics[];\n\
         \u{20}\u{20}constructor(ps: Analytics[]) {{ this.ps = ps; }}\n\
         \u{20}\u{20}async pageview(ctx: Parameters<Analytics[\"pageview\"]>[0]): Promise<void> {{\n\
         \u{20}\u{20}\u{20}\u{20}for (const p of this.ps) {{ try {{ await p.pageview(ctx); }} catch {{}} }}\n\
         \u{20}\u{20}}}\n\
         \u{20}\u{20}async track(event: Parameters<Analytics[\"track\"]>[0]): Promise<void> {{\n\
         \u{20}\u{20}\u{20}\u{20}for (const p of this.ps) {{ try {{ await p.track(event); }} catch {{}} }}\n\
         \u{20}\u{20}}}\n\
         }}\n\
         \n\
         // eslint-disable-next-line @typescript-eslint/no-explicit-any\n\
         export function createAnalytics(env?: any): Analytics {{\n\
         \u{20}\u{20}return new FanOutAnalytics([\n\
         {constructors}\
         \u{20}\u{20}]);\n\
         }}\n",
        imports = imports_deduped.join("\n"),
        none_import = none_import,
        consent_import = consent_import,
        constructors = constructor_lines.join("\n"),
    )
}

fn provider_ts_class(id: &str) -> &'static str {
    match id {
        "first-party" => "FirstPartyAnalytics",
        "cloudflare-web-analytics" => "CloudflareWebAnalytics",
        "posthog" => "PostHogAnalytics",
        "meta-pixel-capi" => "MetaPixelCapi",
        _ => "NoneAnalytics",
    }
}

// ── Built-in fid-consent executor ─────────────────────────────────────────────

fn run_fid_consent(pipeline: &Pipeline, working_dir: &Path) -> Result<()> {
    let config = Config::load(&working_dir.join(CONFIG_FILE))
        .context("fid-consent needs [legal] in fiducial.toml")?;

    if config.legal.is_empty() {
        bail!(
            "fid-consent: [legal] is not declared in fiducial.toml.\n\
             The consent pipeline derives cookie category rules from [legal].\n\
             Add the `legal` capability first (`fid add capability legal`)."
        );
    }
    config.legal.validate()?;

    let preticked = crate::legal::preticked_consent(working_dir);
    if !preticked.is_empty() {
        bail!(
            "fid-consent: consent must start unasked:\n{}",
            preticked.join("\n")
        );
    }

    let content = crate::legal::render_consent_ts(&config.legal);

    let out = pipeline
        .outputs
        .first()
        .ok_or_else(|| anyhow::anyhow!("fid-consent: pipeline declares no outputs"))?;
    let abs = working_dir.join(out);
    if let Some(parent) = abs.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("creating parent for `{out}`"))?;
    }
    std::fs::write(&abs, &content).with_context(|| format!("writing {out}"))?;
    Ok(())
}

// ── Command execution ─────────────────────────────────────────────────────────

fn run_pipeline_command(pipeline: &Pipeline, working_dir: &Path) -> Result<()> {
    let (program, base_args, extra_args): (&str, Vec<&str>, Vec<&str>) =
        match pipeline.executor.as_str() {
            "cargo-test" => (
                "cargo",
                vec!["test"],
                pipeline.args.iter().map(|s| s.as_str()).collect(),
            ),
            "shell" => {
                if pipeline.args.is_empty() {
                    bail!("shell executor requires at least one arg (the command)");
                }
                (
                    pipeline.args[0].as_str(),
                    pipeline.args[1..].iter().map(|s| s.as_str()).collect(),
                    Vec::new(),
                )
            }
            "fid-validate" => return run_fid_validate(pipeline, working_dir),
            "fid-mesh" => return run_fid_mesh(pipeline, working_dir),
            "fid-i18n" => return run_fid_i18n(pipeline, working_dir),
            "fid-brand" => return run_fid_brand(pipeline, working_dir),
            "fid-thesis" => return run_fid_thesis(pipeline, working_dir),
            "fid-deploy" => return run_fid_deploy(pipeline, working_dir),
            "fid-security" => return run_fid_security(pipeline, working_dir),
            "fid-address" => return run_fid_address(pipeline, working_dir),
            "fid-compose" => return run_fid_compose(pipeline, working_dir),
            "fid-firmware-ci" => return run_fid_firmware_ci(pipeline, working_dir),
            "fid-identity" => return run_fid_identity(pipeline, working_dir),
            "fid-adapters" => return run_fid_adapters(pipeline, working_dir),
            "fid-schema" => return run_fid_schema(pipeline, working_dir),
            "fid-legal" => return run_fid_legal(pipeline, working_dir),
            "fid-analytics" => return run_fid_analytics(pipeline, working_dir),
            "fid-consent" => return run_fid_consent(pipeline, working_dir),
            "fid-design" => return run_fid_design(pipeline, working_dir),
            "fid-protocol" => return run_fid_protocol(pipeline, working_dir),
            "fid-topology" => return run_fid_topology(pipeline, working_dir),
            "fid-monitoring" => return run_fid_monitoring(pipeline, working_dir),
            "fid-hardware" => return run_fid_hardware(pipeline, working_dir),
            other => bail!(
                "unknown executor `{other}` \
                 (supported: cargo-test, shell, fid-validate, fid-mesh, fid-i18n, fid-brand, \
                 fid-adapters, fid-deploy, fid-security, fid-compose, fid-firmware-ci, fid-identity, fid-schema, fid-legal, fid-analytics, fid-consent, fid-design, \
                 fid-protocol, fid-topology, fid-monitoring, fid-hardware)"
            ),
        };

    let sandbox = if program == "node" && pipeline.working_dir.is_none() {
        node_sandbox(pipeline, working_dir)
    } else {
        Vec::new()
    };
    let status = Command::new(program)
        .args(&sandbox)
        .args(&base_args)
        .args(&extra_args)
        .current_dir(working_dir)
        .status()
        .with_context(|| format!("spawning `{program}`"))?;

    if !status.success() {
        bail!("pipeline `{}` exited with {}", pipeline.name, status);
    }
    Ok(())
}

/// Node's permission model, scoped to what the pipeline declares: it may read
/// its own script directory, its declared inputs and `node_modules`, and write
/// only where its outputs go. A script that reads a file it does not declare
/// fails naming it, instead of producing an output whose input `fiducial.lock`
/// never recorded — so a change to that file could never make it stale.
///
/// Empty when this Node has no permission model (before 22), so an older Node
/// runs the script as before.
fn node_sandbox(pipeline: &Pipeline, root: &Path) -> Vec<String> {
    if !node_has_permissions() {
        return Vec::new();
    }
    let abs = |rel: &str| root.join(rel).to_string_lossy().into_owned();
    // Its own declaration, which a script may read for its outputs.
    let mut read: Vec<String> = vec![abs(&format!("pipelines/{}.toml", pipeline.name))];
    for arg in &pipeline.args[1..] {
        let p = root.join(arg);
        if p.is_file() {
            if let Some(dir) = p.parent() {
                read.push(format!("{}/*", dir.to_string_lossy()));
            }
        }
    }
    for input in &pipeline.inputs {
        let file = input
            .split('#')
            .next()
            .unwrap_or(input)
            .trim_end_matches('?');
        match file.find('*') {
            Some(i) => {
                let dir = file[..i].trim_end_matches('/');
                read.push(format!("{}/*", abs(if dir.is_empty() { "." } else { dir })));
            }
            None => read.push(abs(file)),
        }
    }
    for dir in root.ancestors() {
        let nm = dir.join("node_modules");
        if nm.is_dir() {
            read.push(format!("{}/*", nm.to_string_lossy()));
        }
    }
    // An output this product's configuration does not produce gets no directory
    // either: creating `apps/cms/tina/` for a hosted Pages editor left an empty
    // tree behind that nothing owns.
    let skip = outputs_not_applicable(pipeline, root);
    let mut write: Vec<String> = pipeline
        .outputs
        .iter()
        .filter(|o| !skip.contains(o))
        .filter_map(|o| {
            Path::new(o)
                .parent()
                .map(|d| d.to_string_lossy().into_owned())
        })
        .map(|d| {
            let _ = std::fs::create_dir_all(root.join(&d));
            format!("{}/*", abs(if d.is_empty() { "." } else { &d }))
        })
        .collect();
    write.sort();
    write.dedup();
    // A script reads back what it writes (a previous output, to keep it
    // stable), so output directories are readable too.
    read.extend(write.iter().cloned());
    read.sort();
    read.dedup();
    let mut flags = vec!["--permission".to_string()];
    flags.extend(read.into_iter().map(|r| format!("--allow-fs-read={r}")));
    flags.extend(write.into_iter().map(|w| format!("--allow-fs-write={w}")));
    flags
}

fn node_has_permissions() -> bool {
    static HAS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *HAS.get_or_init(|| {
        Command::new("node")
            .args(["--permission", "-e", "0"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    })
}

#[cfg(test)]
mod input_pattern_tests {
    use super::expand_inputs;

    fn tree(files: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for f in files {
            let p = dir.path().join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x").unwrap();
        }
        dir
    }

    fn expand(dir: &tempfile::TempDir, pats: &[&str]) -> Vec<String> {
        expand_inputs(
            dir.path(),
            &pats.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        )
    }

    #[test]
    fn a_star_stays_within_one_segment() {
        let d = tree(&[
            "messages/en.json",
            "messages/sr.json",
            "messages/old/en.json",
            "messages/notes.md",
        ]);
        assert_eq!(
            expand(&d, &["messages/*.json"]),
            ["messages/en.json", "messages/sr.json"]
        );
    }

    #[test]
    fn a_double_star_crosses_segments() {
        let d = tree(&[
            "content/posts/en/a.md",
            "content/posts/sr/a.md",
            "content.toml",
        ]);
        assert_eq!(
            expand(&d, &["content/**"]),
            ["content/posts/en/a.md", "content/posts/sr/a.md"]
        );
    }

    #[test]
    fn a_pattern_may_match_nothing_and_an_optional_path_may_be_absent() {
        let d = tree(&["fiducial.toml"]);
        assert!(expand(&d, &["press/**", "content.toml?"]).is_empty());
        assert_eq!(expand(&d, &["fiducial.toml?"]), ["fiducial.toml"]);
    }

    #[test]
    fn a_section_input_reads_only_its_key() {
        let d = tree(&[]);
        std::fs::write(
            d.path().join("fiducial.toml"),
            "[brand]\ndomain = \"a.com\"\n[capabilities]\nenabled = [\"i18n\"]\n",
        )
        .unwrap();
        let before = super::read_input(d.path(), "fiducial.toml#brand").unwrap();
        std::fs::write(
            d.path().join("fiducial.toml"),
            "[brand]\ndomain = \"a.com\"\n[capabilities]\nenabled = [\"i18n\", \"seo\"]\n",
        )
        .unwrap();
        assert_eq!(
            super::read_input(d.path(), "fiducial.toml#brand").unwrap(),
            before
        );
        assert!(super::read_input(d.path(), "fiducial.toml#press")
            .unwrap()
            .is_empty());
        assert!(!super::read_input(d.path(), "fiducial.toml#brand.domain")
            .unwrap()
            .is_empty());
    }

    #[test]
    fn a_plain_path_is_kept_even_when_missing() {
        let d = tree(&[]);
        assert_eq!(expand(&d, &["content.toml"]), ["content.toml"]);
    }
}

#[cfg(test)]
mod duration_tests {
    use super::{format_duration, Duration};

    #[test]
    fn reads_in_ms_below_a_second_then_seconds() {
        assert_eq!(format_duration(Duration::from_millis(12)), "12 ms");
        assert_eq!(format_duration(Duration::from_millis(999)), "999 ms");
        assert_eq!(format_duration(Duration::from_millis(1000)), "1.0 s");
        assert_eq!(format_duration(Duration::from_millis(12_340)), "12.3 s");
    }
}
