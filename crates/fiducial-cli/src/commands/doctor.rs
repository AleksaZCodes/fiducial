//! `fid doctor` — check for drift in the current product.
//!
//! Checks:
//!   1. `fiducial.toml` exists and parses.
//!   2. `fiducial.lock` exists and parses.
//!   3. Every template file recorded in the lock is present.
//!   4. No template file recorded in the lock has been hand-modified
//!      (its SHA-256 matches the lock record).
//!   5. Templates with upstream changes available — run `fid upgrade`.
//!   6. Pending codemod migrations — run `fid upgrade`.

use anyhow::{Context, Result};
use std::{collections::BTreeMap, env, path::Path};

use crate::{
    adapter,
    capability::PLATFORM_VERSION,
    config::{Config, CONFIG_FILE},
    guard,
    lock::{Lock, LOCK_FILE},
    migration, templates,
};

pub fn run() -> Result<()> {
    let cwd = env::current_dir().context("getting current directory")?;
    let root = Config::find_root(&cwd)?;

    println!("✦ fid doctor — {}", root.display());
    println!();

    let mut issues: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut ok: Vec<String> = Vec::new();
    // Kept apart from `warnings`, which the summary line calls "upgrade
    // hint(s)". A hardcoded string is not something `fid upgrade` fixes, and
    // folding it in would make that line untrue.
    let mut reports: Vec<String> = Vec::new();

    // ── 1. fiducial.toml ──────────────────────────────────────────────────
    let cfg = check_config(&root, &mut ok, &mut issues);

    // ── 2–4. fiducial.lock ────────────────────────────────────────────────
    let lock_path = root.join(LOCK_FILE);
    let lock = check_lock(&root, lock_path.as_path(), &mut ok, &mut issues);

    // ── 5. Upstream template changes available ────────────────────────────
    if let (Some(cfg), Some(lock)) = (&cfg, &lock) {
        check_upstream_templates(&root, cfg, lock, &mut warnings, &mut ok);
        // ── 6. Pending migrations ─────────────────────────────────────────
        check_pending_migrations(cfg, lock, &mut warnings, &mut ok);
    }

    // ── 7. Adapter selections ─────────────────────────────────────────────
    if let Some(cfg) = &cfg {
        check_adapters(cfg, lock.as_ref(), &mut issues, &mut ok);
        check_apps(cfg, &mut issues, &mut ok);
        check_address(cfg, &mut issues, &mut ok);
        check_analytics(cfg, &mut issues, &mut ok);
        if let Some((good, missing)) = crate::commands::build::doctor(&root) {
            ok.extend(good);
            warnings.extend(missing);
        }
    }

    // ── 8. Hardcoded user-visible strings ─────────────────────────────────
    if let Some(cfg) = &cfg {
        check_hardcoded_strings(&root, cfg, &mut reports, &mut ok);
    }

    // ── 9. External tools the installed capabilities need ─────────────────
    if let Some(cfg) = &cfg {
        check_tools(cfg, &mut reports, &mut ok);
    }

    // ── 10. Does the remote enforce what `[guard]` claims? ────────────────
    if let Some(cfg) = &cfg {
        check_branch_protection(&root, cfg, &mut reports, &mut ok);
    }

    // ── 11. Does every web app still send its security headers? ───────────
    check_security_headers(&root, &mut issues, &mut ok);

    // ── 12. Does CI still run the gate? ───────────────────────────────────
    let tracked = lock
        .as_ref()
        .is_some_and(|l| l.templates.contains_key(".github/workflows/ci.yml"));
    let gate = crate::gate::problems(&root, tracked);
    if gate.is_empty() {
        ok.push("CI runs `fid derive --check` for this product".to_string());
    } else {
        issues.extend(gate.into_iter().map(|g| g.trim().to_string()));
    }

    // ── 13. Is the `fid` version CI installs still current? ───────────────
    check_ci_pin(&root, &mut warnings, &mut ok);

    // ── Report ────────────────────────────────────────────────────────────
    for msg in &ok {
        println!("  ✓ {msg}");
    }

    let has_problems = !issues.is_empty();

    if !warnings.is_empty() {
        println!();
        for w in &warnings {
            println!("  ⚠ {w}");
        }
    }

    if !reports.is_empty() {
        println!();
        for r in &reports {
            println!("  · {r}");
        }
    }

    if has_problems {
        println!();
        for issue in &issues {
            println!("  ✗ {issue}");
        }
        println!();
        anyhow::bail!(
            "fiducial doctor: {} issue{} found",
            issues.len(),
            if issues.len() == 1 { "" } else { "s" }
        )
    } else {
        println!();
        if warnings.is_empty() {
            println!("✦ fiducial doctor: clean");
        } else {
            println!(
                "✦ fiducial doctor: clean (with {} upgrade hint(s) — run `fid upgrade`)",
                warnings.len()
            );
        }
        Ok(())
    }
}

// ── Check helpers ─────────────────────────────────────────────────────────────

/// Every `[apps.<name>]` choice is one that can be built, and fits the others.
///
/// An **issue**: a framework nothing builds, or an editor on a backend, is a
/// declaration that cannot be honoured, and saying so here is cheaper than the
/// scaffold that half works.
fn check_apps(cfg: &Config, issues: &mut Vec<String>, ok: &mut Vec<String>) {
    if cfg.apps.is_empty() {
        return;
    }
    let found = crate::apps::problems(cfg, &cfg.apps);
    if found.is_empty() {
        ok.push(format!(
            "[apps]: {} app(s), every choice buildable and consistent",
            cfg.apps.len()
        ));
    }
    for p in found {
        issues.push(format!("fiducial.toml {p}"));
    }
}

fn check_address(cfg: &Config, issues: &mut Vec<String>, ok: &mut Vec<String>) {
    if !crate::address::Space::is_declared(cfg) {
        return;
    }
    let found = crate::address::problems(cfg);
    if found.is_empty() {
        ok.push(format!(
            "[hosts]/[[mounts]]: {} host(s), {} mount(s), every address owned once",
            cfg.hosts.len(),
            cfg.mounts.len()
        ));
    }
    for p in found {
        issues.push(format!("fiducial.toml {p}"));
    }
}

/// Every `[adapters]` selection resolves, and every required contract is filled.
///
/// An **issue**, not a report: a selection that names nothing is a build that
/// cannot work, and a capability whose contract nobody filled is a product that
/// will discover the gap at runtime. Both are unambiguous, which is the test
/// for whether something belongs in `issues`.
fn check_adapters(
    cfg: &Config,
    lock: Option<&Lock>,
    issues: &mut Vec<String>,
    ok: &mut Vec<String>,
) {
    let mut bad = false;
    for (contract, vendor) in &cfg.adapters.selected {
        if let Some(problem) = adapter::problem(contract, vendor) {
            issues.push(format!("fiducial.toml [adapters]: {problem}"));
            bad = true;
        }
    }

    // A capability can need a contract without choosing the vendor — that is
    // the point of the split. What it cannot do is need one nobody filled.
    for id in &cfg.capabilities.enabled {
        // The lock first: a capability resolved from outside the binary is not
        // in the built-in registry, and its requirements are still its
        // requirements.
        let required: Vec<String> = match lock.and_then(|l| l.capabilities.get(id)) {
            Some(record) => record.requires_adapters.clone(),
            None => match crate::capability::find(id) {
                Some(cap) => cap.requires_adapters.clone(),
                None => continue,
            },
        };
        for contract in &required {
            if cfg.adapters.get(contract).is_none() {
                issues.push(format!(
                    "capability `{id}` requires the `{contract}` adapter, and \
                     `[adapters]` selects none. Add `{contract} = \"{}\"` to \
                     wire it in as a no-op, or name a vendor.",
                    adapter::NONE
                ));
                bad = true;
            }
        }
    }

    if !bad && !cfg.adapters.is_empty() {
        ok.push(format!(
            "adapters: {} contract(s) selected, all resolvable",
            cfg.adapters.selected.len()
        ));
    }
}

/// Report analytics configuration problems.
///
/// A `requires_consent` provider without the `consent` capability is an issue
/// (a misconfiguration the product cannot legally run), not a report.
fn check_analytics(cfg: &Config, issues: &mut Vec<String>, ok: &mut Vec<String>) {
    if cfg.analytics.is_empty() {
        return;
    }
    if let Some(problem) =
        crate::analytics::problem(&cfg.analytics.providers, &cfg.capabilities.enabled)
    {
        issues.push(format!("fiducial.toml [analytics]: {problem}"));
    } else {
        for id in &cfg.analytics.providers {
            let stores = crate::analytics::find(id).map_or("unknown provider", |p| p.stores);
            ok.push(format!("analytics: {id} — {stores}"));
        }
    }
}

/// Report user-visible strings that never reached a catalog.
///
/// **Never an issue.** `fid doctor` exits non-zero on issues, and the detector
/// is a heuristic — it cannot tell prose from a `data-testid` with certainty.
/// Making it fatal would mean every false positive blocks someone until the
/// rule gets loosened for everybody. Reported instead, where it cannot be
/// scrolled past, and carried in `fid dash --json` for an agent to act on.
fn check_hardcoded_strings(
    root: &Path,
    cfg: &Config,
    reports: &mut Vec<String>,
    ok: &mut Vec<String>,
) {
    if cfg.i18n.is_empty() {
        return;
    }
    let found = crate::i18n::scan_product(root);
    if found.is_empty() {
        ok.push("no hardcoded user-visible strings found".to_string());
        return;
    }
    reports.push(format!(
        "{} hardcoded user-visible string(s) — these warn, they never fail a build:",
        found.len()
    ));
    for h in found.iter().take(MAX_HARDCODED_LISTED) {
        reports.push(format!(
            "  {}:{}  {} {:?}",
            h.file, h.line, h.context, h.text
        ));
    }
    if found.len() > MAX_HARDCODED_LISTED {
        reports.push(format!(
            "  … and {} more — `fid dash --section i18n --json` for the full list",
            found.len() - MAX_HARDCODED_LISTED
        ));
    }
}

/// How many findings `fid doctor` lists before summarising.
const MAX_HARDCODED_LISTED: usize = 10;

/// Is every external command the installed capabilities need actually on PATH?
///
/// A capability can install every file it owns and still not work. `deploy`
/// derives a `wrangler.toml` that only `wrangler` can act on; a product whose
/// CI opens PRs needs `gh`. Those are dependencies, and until now they were the
/// kind that announces itself as a command-not-found halfway through a release
/// rather than at the moment the capability is installed.
///
/// Reported, not failed: a missing tool is a fact about this machine, and CI
/// runners legitimately have a different set from a laptop. `fid doctor` says
/// what is absent; it does not decide that absence is wrong.
fn check_tools(cfg: &Config, reports: &mut Vec<String>, ok: &mut Vec<String>) {
    // `git` is not capability-specific — `fid new` runs it, and every guard
    // rule about pushing presumes it.
    let mut needed: BTreeMap<String, Vec<String>> = BTreeMap::new();
    needed
        .entry("git".to_string())
        .or_default()
        .push("the platform".into());

    for id in &cfg.capabilities.enabled {
        let Some(cap) = crate::capability::find(id) else {
            continue;
        };
        for tool in &cap.requires_tools {
            needed.entry(tool.clone()).or_default().push(id.clone());
        }
    }

    let mut missing: Vec<String> = Vec::new();
    let mut short: std::collections::BTreeSet<String> = Default::default();
    for (tool, wanted_by) in &needed {
        if which(tool).is_none() {
            missing.push(format!("`{tool}` — needed by {}", wanted_by.join(", ")));
            short.extend(wanted_by.iter().cloned());
        }
    }

    if missing.is_empty() {
        ok.push(format!("tooling: {} command(s) present", needed.len()));
    } else {
        for m in missing {
            reports.push(format!("not on PATH: {m}"));
        }
        // Saying what is absent without saying how to get it sent people to
        // read CI's YAML. A capability that ships a `setup.sh` is the answer:
        // the directory is the declaration, so no manifest key is needed.
        for id in short {
            let Some(cap) = crate::capability::find(&id) else {
                continue;
            };
            if let Some(setup) = cap.templates.iter().find(|f| f.path.ends_with("/setup.sh")) {
                reports.push(format!("  `{}` installs what {id} needs", setup.path));
            }
        }
    }
}

/// Is `<tool>` on PATH?
///
/// Spelled out rather than shelling out to `which`/`where`: the answer differs
/// per platform and a subprocess to answer "does this file exist" is a
/// subprocess per tool per run.
fn which(tool: &str) -> Option<std::path::PathBuf> {
    // A JavaScript product installs its tools into `node_modules/.bin`, not
    // onto `PATH` — `wrangler` is a devDependency and is run as `npx wrangler`
    // or through a package script. Looking only at `PATH` reports a tool the
    // product demonstrably has as missing, and a check that cries wolf is one
    // people learn to scroll past, which costs more than the check is worth.
    for root in ["node_modules/.bin", "apps/web/node_modules/.bin"] {
        let candidate = std::path::Path::new(root).join(tool);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    let path = env::var_os("PATH")?;
    env::split_paths(&path).find_map(|dir| {
        let candidate = dir.join(tool);
        candidate.is_file().then_some(candidate)
    })
}

/// Does the remote enforce the guard rule this product declares?
///
/// `no-direct-main-push` is a local hook. It fires on `git push` from a machine
/// that has the hook installed, and on no other machine, and on nothing CI or a
/// token does. A product declaring it therefore believes main is protected while
/// GitHub allows anyone to push to it.
///
/// This repository already treats a guard rule with no implementation as a
/// finding rather than a shrug — "a product listing it believes it is guarded
/// and is not". This is the same sentence one layer out, and it went unsaid
/// until someone noticed the branch was open.
///
/// Reported, not failed: not every product has a GitHub remote, and protection
/// needs admin rights `fid` cannot assume it has.
fn check_branch_protection(
    root: &Path,
    cfg: &Config,
    reports: &mut Vec<String>,
    ok: &mut Vec<String>,
) {
    if !cfg.guard.rules.iter().any(|r| r == "no-direct-main-push") {
        return;
    }
    let Some(slug) = github_slug(root) else {
        return; // No GitHub remote — nothing to ask about.
    };
    if which("gh").is_none() {
        reports.push(format!(
            "`[guard] no-direct-main-push` is declared and `gh` is not on PATH, \
             so whether {slug} actually protects main could not be checked"
        ));
        return;
    }

    let out = std::process::Command::new("gh")
        .args([
            "api",
            &format!("repos/{slug}/branches/main/protection"),
            "--silent",
        ])
        .output();

    match out {
        Ok(o) if o.status.success() => {
            ok.push(format!("{slug}: main is protected on the remote"));
        }
        Ok(o) => {
            let err = String::from_utf8_lossy(&o.stderr);
            if err.contains("Branch not protected") {
                reports.push(format!(
                    "{slug}: `[guard] no-direct-main-push` is declared, but main is \
                     NOT protected on the remote.\n      \
                     The hook stops this machine; it stops nothing else.\n      \
                     Fix it: fid repo protect --apply"
                ));
            } else {
                // 403 without admin, no network, not logged in — all real, none
                // of them evidence that the branch is open.
                reports.push(format!(
                    "{slug}: could not read branch protection ({})",
                    err.lines().next().unwrap_or("unknown error").trim()
                ));
            }
        }
        Err(e) => reports.push(format!("{slug}: could not run `gh` ({e})")),
    }
}

/// `owner/repo` for the `origin` remote, when it is a GitHub one.
fn github_slug(root: &Path) -> Option<String> {
    let out = std::process::Command::new("git")
        .args(["remote", "get-url", "origin"])
        .current_dir(root)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let url = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let rest = url
        .strip_prefix("https://github.com/")
        .or_else(|| url.strip_prefix("git@github.com:"))?;
    Some(rest.trim_end_matches(".git").to_string())
}

fn check_config(root: &Path, ok: &mut Vec<String>, issues: &mut Vec<String>) -> Option<Config> {
    let path = root.join(CONFIG_FILE);
    match Config::load(&path) {
        Ok(cfg) => {
            ok.push(format!(
                "fiducial.toml valid  (product: {}, v{})",
                cfg.product.name, cfg.product.version
            ));

            // A guard rule name with no implementation is the one thing worse
            // than no guard rule: the product believes it is protected. This
            // shipped for five phases — `no-hand-edit-generated` was in every
            // scaffold and has never existed — so an existing product is told
            // rather than silently downgraded when the scaffold drops it.
            let unknown: Vec<&String> = cfg
                .guard
                .rules
                .iter()
                .filter(|r| guard::rule_by_name(r).is_none())
                .collect();
            if unknown.is_empty() {
                ok.push(format!(
                    "guard: {} rule(s), all implemented",
                    cfg.guard.rules.len()
                ));
            } else {
                for name in unknown {
                    issues.push(format!(
                        "fiducial.toml [guard]: `{name}` is not an implemented rule — it \
                         guards nothing. Remove it from `rules`, or run `fid upgrade` to \
                         take the current list."
                    ));
                }
            }
            Some(cfg)
        }
        Err(e) => {
            issues.push(format!("fiducial.toml: {e}"));
            None
        }
    }
}

fn check_lock(
    root: &Path,
    lock_path: &Path,
    ok: &mut Vec<String>,
    issues: &mut Vec<String>,
) -> Option<Lock> {
    if !lock_path.exists() {
        issues.push(
            "fiducial.lock not found. Run `fid new` to scaffold, or \
             `fid upgrade` if upgrading an existing product."
                .into(),
        );
        return None;
    }

    let lock = match Lock::load(lock_path) {
        Ok(l) => l,
        Err(e) => {
            issues.push(format!("fiducial.lock: {e}"));
            return None;
        }
    };

    // Retirement is per product: a path one capability gave up may still be
    // shipped by another this product has.
    let enabled = Config::load(&root.join(crate::config::CONFIG_FILE))
        .map(|c| c.capabilities.enabled)
        .unwrap_or_default();

    ok.push(format!(
        "fiducial.lock valid  ({} template(s) tracked, {} migration(s) applied)",
        lock.templates.len(),
        lock.applied_migrations.len()
    ));

    // Check every recorded template file using lock.verify(), then split the
    // result by who owns the file.
    //
    // Editing a product-owned file is the intended use — `MISSION.md`'s own
    // footer says "It is product-owned — edit it freely" — so reporting it as
    // an issue meant the platform contradicted its own templates. The first product had
    // seventeen of them and runs `fid doctor` with `continue-on-error` as a
    // result, which costs every real finding too. See `crate::ownership`.
    let (mut drifted, owned_edits) = platform_drift(root, &lock, &enabled);

    // The vendor skills the capabilities name: enabled, current, and installed.
    let agents = Config::load(&root.join(crate::config::CONFIG_FILE))
        .map(|c| c.skills.agents())
        .unwrap_or_default();
    let skill_findings = crate::agent_skills::problems(root, &enabled, &agents);
    if skill_findings.is_empty() {
        ok.push("agent skills match the installed capabilities".into());
    }
    issues.extend(skill_findings);

    if owned_edits > 0 {
        // Counted rather than silent: "you have edited 17 of your own files" is
        // a true and occasionally useful thing to know. It is not a problem,
        // so it goes in the ✓ column.
        ok.push(format!(
            "{owned_edits} product-owned file(s) edited — expected, not drift"
        ));
    }

    if drifted.is_empty() {
        ok.push("no platform-owned file has been modified".into());
    } else {
        issues.append(&mut drifted);
    }

    Some(lock)
}

fn check_upstream_templates(
    root: &Path,
    cfg: &Config,
    lock: &Lock,
    warnings: &mut Vec<String>,
    ok: &mut Vec<String>,
) {
    let mut upgrades_available = 0usize;

    for (rel_path, record) in &lock.templates {
        let base = match &record.base_content {
            Some(b) => b,
            None => continue, // Pre-Phase-4 lock entry — skip.
        };
        if lock.superseded_externally(rel_path) {
            continue; // Replaced by a capability this binary does not ship.
        }
        let raw = match templates::raw_for(rel_path, &cfg.capabilities.enabled) {
            Some(r) => r,
            None => continue, // Path not in registry.
        };
        // As this product would receive it — icons in its declared library.
        let raw = match templates::for_product(root, raw) {
            Ok(r) => r,
            Err(e) => {
                warnings.push(format!("{rel_path}: {e}"));
                continue;
            }
        };
        let raw = raw.as_ref();
        // Compared at the version the product recorded, not at this binary's:
        // otherwise every template carrying a `{{version}}` stamp reads as
        // drift the moment the platform version moves. See
        // `templates::upstream_changed`.
        let base = templates::merge_base(
            rel_path,
            base,
            raw,
            &cfg.product.name,
            &record.source_version,
        );
        if templates::upstream_changed(raw, &cfg.product.name, &record.source_version, &base) {
            warnings.push(format!(
                "{rel_path}: upstream template updated (installed: {}, current: {}) — run `fid upgrade`",
                record.source_version, PLATFORM_VERSION
            ));
            upgrades_available += 1;
        }
    }

    if upgrades_available == 0 {
        ok.push(format!(
            "templates up to date with platform v{PLATFORM_VERSION}"
        ));
    }
}

/// The `fiducial-cli` version CI installs, against the one this binary is.
///
/// # Why this is not covered by the template check
///
/// `ci.yml` carries the platform version as a `{{version}}` stamp, and
/// `templates::upstream_changed` compares a template at the version the product
/// *recorded* precisely so that a moving stamp does not read as drift. That is
/// right for every other template and wrong for this one line, because here the
/// version is not a stamp — it is the whole behaviour. The pin decides which
/// `fid` runs the gate.
///
/// So the pin goes stale silently, and the failure is specific and confusing:
/// CI installs an old `fid` that does not know a field the product now declares,
/// and the gate fails on the *product* for being invalid rather than on itself
/// for being old. `aleksa-works` pinned 0.9.4 against a config declaring
/// `shape = "nextjs"`, which 0.9.4 rejects by name — the error named the
/// product's config, not the pin.
///
/// # Why a warning and not an issue
///
/// An older pin is a correct state while a product is deliberately held back,
/// and a newer one is normal for a few minutes after a release. Neither is a
/// broken repository, so neither should fail `fid doctor`. What is not
/// acceptable is finding out from a red CI run.
///
/// A missing or unparseable workflow is silent: `crate::gate` already reports a
/// product whose CI does not run the gate at all, and saying it twice trains
/// people to skim.
fn check_ci_pin(root: &Path, warnings: &mut Vec<String>, ok: &mut Vec<String>) {
    let path = root.join(".github/workflows/ci.yml");
    let Ok(body) = std::fs::read_to_string(&path) else {
        return;
    };

    let Some(pinned) = pinned_cli_version(&body) else {
        return;
    };

    if pinned == PLATFORM_VERSION {
        ok.push(format!("CI pins fiducial-cli {PLATFORM_VERSION}"));
    } else {
        warnings.push(format!(
            ".github/workflows/ci.yml pins fiducial-cli {pinned}, but this is \
             {PLATFORM_VERSION} — CI is gating with a different `fid` than you are. \
             Set `FID_VERSION` (or the `cargo install fiducial-cli --version` line) to {PLATFORM_VERSION}. \
             `fid upgrade` leaves it alone on purpose, so nothing else will."
        ));
    }
}

/// The version in a `cargo install fiducial-cli --version <v>` line, if any.
///
/// Deliberately a scan for the two tokens rather than a YAML parse: the line may
/// be a `run:` scalar, a block, or one command in a `&&` chain, and a parser
/// that understands all three is more to get wrong than this is. A commented-out
/// line is skipped, because a product that has commented the install out has
/// already told `crate::gate` it is not running the gate.
fn pinned_cli_version(body: &str) -> Option<String> {
    // The current template declares the version once, as `FID_VERSION: "x"`,
    // and both the download and the compile fallback read it. Looked for
    // first: under that template the `cargo install` line names the variable,
    // not a version.
    let declared = body
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .find_map(|l| l.strip_prefix("FID_VERSION:"))
        .map(|v| v.trim().trim_matches(|c| c == '"' || c == '\'').to_string())
        .filter(|v| !v.is_empty() && !v.contains('$'));
    if declared.is_some() {
        return declared;
    }

    body.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .filter(|l| l.contains("cargo install") && l.contains("fiducial-cli"))
        .find_map(|l| {
            let mut toks = l.split_whitespace();
            while let Some(t) = toks.next() {
                if t == "--version" {
                    return toks.next().map(|v| v.trim_matches('"').to_string());
                }
            }
            None
        })
}

fn check_pending_migrations(
    cfg: &Config,
    lock: &Lock,
    warnings: &mut Vec<String>,
    ok: &mut Vec<String>,
) {
    // Only surface migrations whose capability prefix is installed in this product.
    // A migration id has the form `<capability-id>/<version>/<slug>`.
    // Migrations for uninstalled capabilities are silently skipped — they would
    // modify 0 files anyway, and showing them to the user is misleading.
    let pending: Vec<_> = migration::pending(&lock.applied_migrations)
        .into_iter()
        .filter(|m| {
            let cap_prefix = m.id.split('/').next().unwrap_or("");
            cfg.capabilities.enabled.iter().any(|c| c == cap_prefix)
        })
        .collect();

    if pending.is_empty() {
        ok.push("no pending codemod migrations".into());
    } else {
        for m in &pending {
            warnings.push(format!(
                "migration pending: {} — {} (run `fid upgrade`)",
                m.id, m.description
            ));
        }
    }
}

/// Every web app this product has still declares the required response headers.
///
/// # Why this is an issue and not a warning
///
/// A missing security header is not drift from a preference — it is protection
/// the product is believed to have and does not. `fire.outreachnet.work` served
/// none of these for its whole life: the capability template never had them, no
/// build failed, no page broke, and the gap was visible only to someone who
/// thought to run `curl -I`. A warning would have been read the same way the
/// absence was.
///
/// # Why it reads the config and not the deployed response
///
/// `fid` makes no network calls, and a gate that probes production cannot run in
/// CI before a deploy, cannot run offline, and answers about what *is* deployed
/// rather than what is about to be. The declaration is the thing a commit can
/// change, so the declaration is what this checks — see `crate::security` for
/// the coarseness that buys and what it therefore cannot catch.
///
/// Shapes the product does not have are skipped silently. A product with no web
/// app is not failing a web rule.
fn check_security_headers(root: &Path, issues: &mut Vec<String>, ok: &mut Vec<String>) {
    use crate::security::{missing_headers, WEB_APP_SHAPES};

    let mut checked = 0usize;

    for shape in WEB_APP_SHAPES {
        if !root.join(shape.marker).exists() {
            continue;
        }
        checked += 1;

        let config = root.join(shape.config);
        let Ok(primary) = std::fs::read_to_string(&config) else {
            issues.push(format!(
                "{} app has no `{}`, so nothing sets its response headers.\n      \
                 Every request it serves goes out without HSTS, CSP, or any of the rest.\n      \
                 `fid derive` writes it from [security]; run it if this app was just added.",
                shape.name, shape.config
            ));
            continue;
        };

        // A header may be declared in the framework's own config rather than
        // in the headers file — for SvelteKit, `Content-Security-Policy`
        // *belongs* in `svelte.config.js`, because only SvelteKit can hash the
        // inline bootstrap script it emits. Reading both means the check still
        // fails when a header is absent everywhere, and stops failing a
        // product for putting it where it works.
        let source = shape.also.iter().fold(primary, |mut acc, extra| {
            if let Ok(more) = std::fs::read_to_string(root.join(extra)) {
                acc.push('\n');
                acc.push_str(&more);
            }
            acc
        });

        let missing = missing_headers(&source);
        if missing.is_empty() {
            continue;
        }

        let mut detail = format!(
            "{} app is missing {} required security header(s) in `{}`:",
            shape.name,
            missing.len(),
            shape.config
        );
        for h in &missing {
            detail.push_str(&format!(
                "\n      · {} — without it: {}",
                h.name, h.protects
            ));
        }
        detail.push_str(
            "\n      Fix by extending the platform set rather than restating it:\n        \
             import { securityHeaders } from … ; headers: [...securityHeaders]\n      \
             Reasoning and the HSTS preload caveat: docs/specs/2026-09-20-hsts-preload.md",
        );
        issues.push(detail);
    }

    if checked > 0 && issues.is_empty() {
        ok.push(format!(
            "security headers: {checked} web app(s) declare all {} required",
            crate::security::SECURITY_HEADERS
                .iter()
                .filter(|h| h.required)
                .count()
        ));
    }
}

/// Platform-owned files recorded in the lock and edited since, as lines
/// naming each; and how many product-owned files were edited (expected).
///
/// Shared with `fid derive --check`: a platform-owned file is generator code
/// or scaffolding the platform rewrites, so an unrecorded edit is a change to
/// how artifacts are derived that no declaration states (the paper's fourth
/// set, F14 and F15, edited two generator scripts).
/// Whether a file differs from the platform's record only in its `FID_VERSION`.
///
/// The record is a hash of the file as last accepted (scaffolded, merged or
/// rebaselined), so the question is whether putting an earlier pin back makes
/// the file hash to it. A product with its own CI edits, rebaselined, keeps
/// them and is still only "pin moved".
fn only_the_ci_pin_differs(path: &Path, record: Option<&crate::lock::TemplateRecord>) -> bool {
    let (Ok(now), Some(record)) = (std::fs::read_to_string(path), record) else {
        return false;
    };
    let pin_of = |text: &str| -> Option<String> {
        text.lines()
            .find_map(|l| l.trim_start().strip_prefix("FID_VERSION:"))
            .map(|v| v.trim().trim_matches('"').to_string())
    };
    let Some(current) = pin_of(&now) else {
        return false;
    };
    let mut candidates: Vec<String> = record
        .base_content
        .as_deref()
        .and_then(pin_of)
        .into_iter()
        .collect();
    candidates.push(record.source_version.clone());
    // The pin the record was accepted with is not stored, only its hash, and
    // it is often neither the merge base's nor the record's version (a pin
    // moved by hand and then rebaselined). Every release up to this one is a
    // candidate: a few hundred hashes of one small file.
    let mut this = PLATFORM_VERSION
        .split('.')
        .map(|n| n.parse::<u32>().unwrap_or(0));
    let (major, minor) = (this.next().unwrap_or(0), this.next().unwrap_or(0));
    for m in 0..=minor {
        for patch in 0..=30 {
            candidates.push(format!("{major}.{m}.{patch}"));
        }
    }
    candidates.iter().any(|old| {
        let restored = now.replacen(
            &format!("FID_VERSION: \"{current}\""),
            &format!("FID_VERSION: \"{old}\""),
            1,
        );
        crate::lock::sha256_hex(restored.as_bytes()) == record.hash
    })
}

pub(crate) fn platform_drift(root: &Path, lock: &Lock, enabled: &[String]) -> (Vec<String>, usize) {
    let mut drifted: Vec<String> = Vec::new();
    let mut owned_edits = 0usize;

    for (path, problem) in lock.verify(root) {
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .display()
            .to_string();
        // `fiducial.lock` keys are forward-slashed; a Windows path is not.
        let key = rel.replace('\\', "/");

        // A file a capability names as its declaration is the product's by
        // definition: editing it is how the product states its facts. The
        // list above is for scaffolded files no capability claims; without
        // this, every new capability's declaration (`protocol.toml`) read as
        // drift until someone remembered to add it there too.
        let declared = lock
            .capabilities
            .values()
            .any(|c| c.declarations.contains(&key));
        if declared || crate::ownership::of(&key).is_product() {
            owned_edits += 1;
            continue;
        }
        // Moving the CI pin is the product's call (`fid upgrade` leaves it, and
        // `check_ci_pin` asks for it), so a `ci.yml` that differs from what the
        // platform wrote only in `FID_VERSION` is not drift. Reporting it was
        // the one warning every upgraded product had to rebaseline away.
        if key == ".github/workflows/ci.yml"
            && only_the_ci_pin_differs(&path, lock.templates.get(&key))
        {
            continue;
        }
        if let Some((_, why)) = crate::templates::RETIRED_TEMPLATES
            .iter()
            .find(|(p, _)| *p == key)
            .filter(|(p, _)| crate::templates::raw_for(p, enabled).is_none())
        {
            drifted.push(format!(
                "{rel}: the platform no longer ships it ({why}). `fid upgrade` stops \
                 tracking it, and removes it only if it is unedited."
            ));
            continue;
        }
        drifted.push(format!(
            "{rel}: {problem}. This file is platform-owned — `fid upgrade` will \
             rewrite it, so an edit here will be merged over."
        ));
    }

    (drifted, owned_edits)
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_moved_ci_pin_is_not_drift_and_anything_else_is() {
        let base = "env:\n      FID_VERSION: \"0.14.0\"\nsteps: []\n";
        // The product's own CI edit, accepted (rebaselined) at 0.14.0.
        let accepted = base.replace("steps: []", "steps: [lint]");
        let record = crate::lock::TemplateRecord {
            source_version: "0.14.0".into(),
            hash: crate::lock::sha256_hex(accepted.as_bytes()),
            base_content: Some(base.into()),
        };
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("ci.yml");
        std::fs::write(&path, accepted.replace("0.14.0", "0.15.0")).unwrap();
        assert!(super::only_the_ci_pin_differs(&path, Some(&record)));
        std::fs::write(&path, accepted.replace("steps: [lint]", "steps: [x]")).unwrap();
        assert!(!super::only_the_ci_pin_differs(&path, Some(&record)));

        // Scaffolded at 0.12.0, pin moved to 0.14.0 and rebaselined, now 0.15.0:
        // the accepted pin is in neither the base nor the record's version.
        let base = "env:\n      FID_VERSION: \"0.12.0\"\nsteps: []\n";
        let accepted = base.replace("0.12.0", "0.14.0");
        let record = crate::lock::TemplateRecord {
            source_version: "0.12.0".into(),
            hash: crate::lock::sha256_hex(accepted.as_bytes()),
            base_content: Some(base.into()),
        };
        std::fs::write(&path, accepted.replace("0.14.0", "0.15.0")).unwrap();
        assert!(super::only_the_ci_pin_differs(&path, Some(&record)));
    }
    use super::pinned_cli_version;

    #[test]
    fn reads_the_version_from_the_scaffolded_install_step() {
        let y = "      - name: Install fid\n        run: cargo install fiducial-cli --version 0.9.4 --locked\n";
        assert_eq!(pinned_cli_version(y).as_deref(), Some("0.9.4"));
    }

    /// The line may be one command in a chain rather than the whole `run:`.
    #[test]
    fn reads_it_out_of_a_chained_command() {
        let y =
            "        run: rustup update && cargo install fiducial-cli --version 0.10.5 --locked\n";
        assert_eq!(pinned_cli_version(y).as_deref(), Some("0.10.5"));
    }

    /// A commented-out install is not a pin. `crate::gate` already reports a
    /// product whose CI does not run the gate, and saying it twice teaches
    /// people to skim both.
    #[test]
    fn the_declared_fid_version_is_the_pin() {
        let y = "    env:\n      FID_VERSION: \"0.11.2\"\n    steps:\n      - run: cargo install fiducial-cli --version \"${FID_VERSION}\" --locked\n";
        assert_eq!(pinned_cli_version(y).as_deref(), Some("0.11.2"));
        // Commented out, it is not a pin.
        let y = "      # FID_VERSION: \"0.11.2\"\n";
        assert_eq!(pinned_cli_version(y), None);
    }

    #[test]
    fn a_commented_out_install_is_not_a_pin() {
        let y = "      # run: cargo install fiducial-cli --version 0.9.4 --locked\n";
        assert_eq!(pinned_cli_version(y), None);
    }

    /// An unpinned install has no version to compare, and `no-unpinned-cli-fetch`
    /// is the rule that cares about it.
    #[test]
    fn an_unpinned_install_yields_nothing() {
        let y = "        run: cargo install fiducial-cli --locked\n";
        assert_eq!(pinned_cli_version(y), None);
    }

    #[test]
    fn a_workflow_without_the_install_yields_nothing() {
        assert_eq!(pinned_cli_version("jobs:\n  ci:\n    steps: []\n"), None);
    }
}
