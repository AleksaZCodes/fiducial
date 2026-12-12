//! `fiducial.toml` — product configuration.
//!
//! A product declares its capabilities, its spine preference, and its guard
//! rules here. `fid` reads this file to decide what to check, what to allow,
//! and what to forbid.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const CONFIG_FILE: &str = "fiducial.toml";

/// The full `fiducial.toml` schema.
#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Config {
    pub product: Product,
    #[serde(default)]
    pub spine: Spine,
    #[serde(default)]
    pub capabilities: Capabilities,
    #[serde(default)]
    pub guard: Guard,
    /// Skipped when the product is not localized, so a non-localized product's
    /// `fiducial.toml` carries no empty `[i18n]` block.
    #[serde(default, skip_serializing_if = "I18n::is_empty")]
    pub i18n: I18n,
    /// `[adapters]` — one vendor per contract.
    #[serde(default, skip_serializing_if = "Adapters::is_empty")]
    pub adapters: Adapters,
    /// Skipped when the product declares no brand, so a product that has not
    /// added the `brand` capability carries no empty `[brand]` block.
    #[serde(default, skip_serializing_if = "Brand::is_empty")]
    pub brand: Brand,
    /// `[deploy]` — the facts a deploy target needs that nothing can derive.
    #[serde(default, skip_serializing_if = "Deploy::is_empty")]
    pub deploy: Deploy,
    /// `[identity]` — where this product keeps its permission rows.
    #[serde(default, skip_serializing_if = "Identity::is_empty")]
    pub identity: Identity,
    /// `[access]` — what anyone may read without signing in.
    #[serde(default, skip_serializing_if = "Access::is_empty")]
    pub access: Access,
    /// `[ai]` — the model this product talks to, and how it identifies itself.
    #[serde(default, skip_serializing_if = "Ai::is_empty")]
    pub ai: Ai,
    /// `[systemOne]` — the decision model this product asks typed questions of.
    #[serde(
        default,
        rename = "systemOne",
        alias = "system-one",
        skip_serializing_if = "SystemOne::is_empty"
    )]
    pub system_one: SystemOne,
    /// `[freshness]` — gates other than `fid derive --check`.
    #[serde(default, skip_serializing_if = "Freshness::is_empty")]
    pub freshness: Freshness,
    /// `[skills]` — which agents the platform installs and links skills for.
    #[serde(default, skip_serializing_if = "Skills::is_empty")]
    pub skills: Skills,
    /// `[design]` — the shadcn registries this product installs from.
    #[serde(default, skip_serializing_if = "Design::is_empty")]
    pub design: Design,
    /// `[legal]` — jurisdiction and cookie declarations for the legal pipeline.
    ///
    /// Skipped when the product declares no legal facts, so a product that has
    /// not added the `legal` capability carries no empty `[legal]` block.
    #[serde(default, skip_serializing_if = "Legal::is_empty")]
    pub legal: Legal,
    /// `[analytics]` — which providers collect traffic data, and how long it
    /// is kept. Skipped when the product declares no analytics.
    #[serde(default, skip_serializing_if = "Analytics::is_empty")]
    pub analytics: Analytics,
    /// `[advise]` — whether advisory review is part of this product's procedure.
    #[serde(default, skip_serializing_if = "Advise::is_empty")]
    pub advise: Advise,
    /// `[security]` — the one choice the response headers leave open.
    #[serde(default, skip_serializing_if = "Security::is_empty")]
    pub security: Security,
    /// `[apps.<name>]` — what each app is built with (`crate::apps`).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub apps: std::collections::BTreeMap<String, crate::apps::App>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub hosts: std::collections::BTreeMap<String, HostDecl>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mounts: Vec<crate::address::Mount>,

    /// Every other top-level block, kept verbatim.
    ///
    /// Without this, `fid` round-trips `fiducial.toml` through a typed struct
    /// and **silently deletes any block it does not have a field for** — which
    /// is every block a capability outside this binary declares. The platform
    /// invites exactly that: `[[declarations.config]] block = "..."` is how a
    /// capability says it owns a `fiducial.toml` block, and a capability can be
    /// installed `--from` a path or a git repository without the CLI knowing
    /// anything about it.
    ///
    /// It was found the ordinary way. The `press` capability declared
    /// `[press]`, a product filled it in, and three later `fid add` runs — for
    /// unrelated capabilities — dropped it. Nothing failed: the block was gone,
    /// the pipeline read empty strings, and the press page rendered with no
    /// contact address. A deletion that leaves a working build is the kind that
    /// reaches production.
    ///
    /// `flatten` collects them on read and writes them back on save, so a block
    /// this binary has never heard of survives contact with it.
    #[serde(
        flatten,
        default,
        skip_serializing_if = "std::collections::BTreeMap::is_empty"
    )]
    #[schemars(with = "std::collections::BTreeMap<String, serde_json::Value>")]
    pub extra: std::collections::BTreeMap<String, toml::Value>,
}

/// `[security]` — the choices the response headers leave open.
///
/// The headers themselves are not declared here: they are one table in the
/// platform (`security.rs`), derived into every framework's file by
/// `fid-security`. What a product may choose is the one thing that is a decision
/// rather than a fact.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Security {
    /// Add `preload` to `Strict-Transport-Security`. Off unless declared: it is
    /// a willingness to be submitted at hstspreload.org, which is slow to undo
    /// (`docs/specs/2026-09-20-hsts-preload.md`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hsts_preload: bool,
}

impl Security {
    pub fn is_empty(&self) -> bool {
        !self.hsts_preload
    }
}

/// `[advise]` — is advisory review part of this product's procedure.
///
/// On by default, and **off by declaration**: setting `enabled = false` is the
/// escape hatch (principle 3), usable at any point in a product's life, not a
/// choice that has to be made at `fid new`. It lives in `fiducial.toml` because
/// a switch that exists only in someone's shell or a CI dashboard cannot be
/// reviewed, reverted or known about by an agent (principle 4).
///
/// It switches the *asking* off and nothing else. `fid derive`, `fid doctor`
/// and the guard never read it, so it cannot change a build — the property
/// `tests/determinism.rs` holds for the key holds for this too.
#[derive(Debug, Clone, Default, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Advise {
    /// Absent means on: a product that predates this block is not silently
    /// opted out of the procedure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
}

impl Advise {
    pub fn is_empty(&self) -> bool {
        self.enabled.is_none()
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.unwrap_or(true)
    }
}

/// `[ai]` — what an AI gateway needs that nothing can derive.
///
/// The contract targets a gateway rather than a model vendor, so the vendor
/// axis (`[adapters] ai`) and the *model* axis are different facts: switching
/// from Claude to GPT is a one-line change here and no adapter change at all.
/// That is the whole point of the gateway decision, and it only holds if the
/// model is a declaration.
///
/// So it is declared once here and derived into the generated factory, where
/// `fid derive --check` gates it like every other derived fact. A per-call
/// `request.model` still wins — an agent that classifies with a small model
/// and answers with a large one is a normal agent, and forcing it to build a
/// second adapter would make this declaration a lie rather than a default.
#[derive(Debug, Clone, Default, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ai {
    /// Gateway model id, e.g. `anthropic/claude-opus-5`.
    ///
    /// Deliberately **not defaulted**. Any default the platform picked would
    /// be a vendor choice made on the product's behalf, and would age into a
    /// model that no longer exists — silently, since a gateway reports an
    /// unknown model at the first call rather than at deploy.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model: String,

    /// The OpenAI-compatible endpoint, for `ai = "ollama"`: a plain-http URL
    /// ending in `/v1`. Empty means the Compose service,
    /// `http://ollama:11434/v1`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub base_url: String,
}

/// `[systemOne]` — facts for the typed-decision contract.
///
/// Unlike [`Ai`], `model` here is **optional**, and the difference is not an
/// oversight. `[ai] model` has no safe default because any model the platform
/// picked would be a vendor choice made for the product, and would age into an
/// id that no longer exists. The decision vendors publish a *tracking alias* —
/// `~typesafe/jev-latest` through the gateway, `jev-latest` direct — which by
/// definition names the current model, so defaulting to it neither picks a
/// version nor rots. Declaring `model` pins a version instead, which is what a
/// product wants once an answer distribution matters to it.
#[derive(Debug, Clone, Default, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SystemOne {
    /// Decision model id, e.g. `typesafe/jev-1.13`. Empty means the vendor's
    /// tracking alias.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model: String,
}

impl SystemOne {
    /// True when the product declares no decision facts at all.
    pub fn is_empty(&self) -> bool {
        self.model.is_empty()
    }
}

impl Ai {
    /// True when the product declares no AI facts at all.
    pub fn is_empty(&self) -> bool {
        self.model.is_empty() && self.base_url.is_empty()
    }

    /// The facts the selected vendor needs, named when missing.
    ///
    /// `ai = "none"` needs nothing: `NoneAi` fails at the call site with its
    /// own message, and demanding a model from a product that has not chosen a
    /// vendor would make the no-op cost something — which is the one thing
    /// `none` exists not to do.
    pub fn validate(&self, adapters: &Adapters) -> Result<()> {
        if adapters.get("ai") == Some("openrouter") && self.model.is_empty() {
            bail!(
                "[ai] model is missing, and `[adapters] ai = \"openrouter\"` \
                 needs one — a gateway routes by model id. Declare one (e.g. \
                 model = \"anthropic/claude-opus-5\")."
            );
        }
        if adapters.get("ai") == Some("ollama") && self.model.is_empty() {
            bail!(
                "[ai] model is missing, and `[adapters] ai = \"ollama\"` needs one — a \
                 name `ollama list` shows on the host (e.g. model = \"llama3.2\"). Pull it \
                 first with `ollama pull`."
            );
        }
        if !self.base_url.is_empty() && !self.base_url.starts_with("http://") {
            bail!(
                "[ai] base_url = \"{}\" is not plain http://. Ollama runs beside the \
                 product server, and the Rust adapter carries no TLS.",
                self.base_url
            );
        }
        Ok(())
    }
}

/// `[freshness]` — how this repository stops a stale artifact reaching `main`.
///
/// `fid dash` used to equate "gated" with "a workflow runs `fid derive
/// --check`", and reported *this* repository as ungated while seven gates ran
/// on every commit. The reason is in `fiducial.toml`: the protocol vectors and
/// the terminal captures are gated by Rust tests on purpose, because a gate
/// that runs through the tool it gates is blind exactly where it matters.
///
/// That is a judgment, so it is declared rather than guessed. `fid derive
/// --check` stays recognised without being listed — it is the default for a
/// scaffolded product, and requiring every product to restate it would be the
/// second declaration this block exists to avoid.
#[derive(Debug, Clone, Default, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Freshness {
    /// Commands that gate a generated artifact, matched as substrings against
    /// each workflow's text.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gates: Vec<String>,
}

impl Freshness {
    pub fn is_empty(&self) -> bool {
        self.gates.is_empty()
    }
}

/// `[design]` — registries the product's components come from.
///
/// ```toml
/// [design.registries]
/// "@acme" = "https://acme.example/r/{name}.json"
/// ```
///
/// shadcn resolves `npx shadcn add @acme/button` through the `registries` map
/// in `components.json`. That file is a copy of this declaration, rewritten by
/// `fid derive`, so the list a product installs from is written once.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Design {
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub registries: std::collections::BTreeMap<String, String>,
    /// `owner/repo` of the public GitHub repository this product is pushed to.
    ///
    /// shadcn reads a repository with a root `registry.json` as a registry
    /// (`npx shadcn add owner/repo/button`), with nothing to host or build. When
    /// this is declared, the registry's items name each other that way instead
    /// of through an `@namespace` the installing product would have to configure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub github: Option<String>,
}

impl Design {
    pub fn is_empty(&self) -> bool {
        self.registries.is_empty() && self.github.is_none()
    }

    /// shadcn's own rules for a namespace and its URL template, held here so a
    /// bad entry fails `fid derive` rather than the first `shadcn add`.
    pub fn validate(&self) -> anyhow::Result<()> {
        if let Some(g) = &self.github {
            let ok = g.split_once('/').is_some_and(|(o, r)| {
                let part = |x: &str| {
                    !x.is_empty()
                        && x.chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
                };
                part(o) && part(r) && !r.contains('/')
            });
            if !ok {
                anyhow::bail!("[design] github `{g}` must be `owner/repo`");
            }
        }
        for (ns, url) in &self.registries {
            let body = ns.strip_prefix('@').unwrap_or("");
            if body.is_empty()
                || !body
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
            {
                anyhow::bail!(
                    "[design.registries] `{ns}`: a namespace is `@` then lowercase letters, digits, - or _"
                );
            }
            if !url.starts_with("https://") || !url.contains("{name}") {
                anyhow::bail!(
                    "[design.registries] `{ns}`: the URL must be https and contain `{{name}}`, \
                     the item shadcn substitutes (got `{url}`)"
                );
            }
        }
        Ok(())
    }
}

/// `[skills]` — the agents this product's skills are linked for.
///
/// Skills live once in `.agents/skills/`, the directory the open `skills` CLI
/// treats as shared and that Codex, Cursor, GitHub Copilot, Gemini CLI, OpenCode,
/// Amp and others read directly. An agent with a directory of its own (Claude
/// Code reads `.claude/skills/`) gets a link to that copy. The default covers
/// both groups; list the agents the team actually uses to add or drop links.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Skills {
    /// `skills` CLI agent identifiers (`claude-code`, `codex`, `cursor`, …).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agents: Vec<String>,
}

impl Skills {
    /// The agents a product that says nothing links for: Claude Code, which has
    /// its own directory, and Codex, which stands for the shared one.
    pub const DEFAULT_AGENTS: [&'static str; 2] = ["claude-code", "codex"];

    pub fn is_empty(&self) -> bool {
        self.agents.is_empty()
    }

    /// The configured agents, or the default.
    pub fn agents(&self) -> Vec<String> {
        if self.agents.is_empty() {
            Self::DEFAULT_AGENTS.iter().map(|s| s.to_string()).collect()
        } else {
            self.agents.clone()
        }
    }
}

/// Which SQL dialect the grants table is generated for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SqlDialect {
    Sqlite,
    Postgres,
}

impl SqlDialect {
    pub fn as_str(&self) -> &'static str {
        match self {
            SqlDialect::Sqlite => "sqlite",
            SqlDialect::Postgres => "postgres",
        }
    }
}

/// `[identity]` — what grant storage cannot derive from the model.
///
/// The grants table's *shape* follows from the identity model: its `CHECK`
/// constraints are the `Principal`, `Resource` and `Role` variants. Three
/// things do not follow from it, and live here.
///
/// **The dialect is derived, not declared** — by default. `[adapters]
/// database` already names the vendor, and the vendor implies the dialect:
/// `d1` is SQLite, `supabase`/`neon`/`postgres` are Postgres. Declaring it
/// again would be the copy that goes wrong, so `dialect` is an *override* for
/// the case the platform cannot see (a product pointing `none` at a real
/// database of its own).
#[derive(Debug, Clone, Default, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Identity {
    /// Where the permission rows live: `sql` (the default) or `none`.
    ///
    /// `fid add identity` used to install the *rule* and the *storage*
    /// together. A product that wants `can()` and seeds its grants from config
    /// or `MemoryGrantStore` still got a migration it will never apply and a
    /// generated module it will never import.
    ///
    /// `none` is this platform's existing word for "wired in, reported, does
    /// nothing" — see the `NONE` adapter, which is a real implementation
    /// rather than a placeholder. Splitting identity into two capabilities was
    /// the alternative, and is more surface for the same result.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub storage: String,
    /// Table holding the permission rows. Defaults to `grants`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub table: String,
    /// Derive an append-only log of authorization decisions.
    ///
    /// Off by default. An audit log is a write on every decision and a
    /// retention obligation on every row, so it is a choice a product makes
    /// rather than something it acquires by installing identity.
    ///
    /// It arrives as `migrations/0002_audit.sql` — a *second* migration, not
    /// an edit to the first. Editing an applied migration is the one thing the
    /// migration runner refuses outright, and the generator does not get an
    /// exemption from the rule it generates for.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub audit: bool,
    /// `sqlite` | `postgres`. Empty means "derive it from `[adapters]
    /// database`", which is the normal case.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub dialect: String,
    /// Generate row-level security policies on the grants table.
    ///
    /// Postgres only — SQLite has no RLS. Off by default: a policy that
    /// cannot identify the current user locks the table rather than
    /// protecting it, and whether the database *can* identify them depends on
    /// how the product connects (see `current_user_sql`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rls: bool,
    /// The SQL expression yielding the current user's id, for RLS.
    ///
    /// Defaults to Supabase's `auth.uid()`. A product connecting with a
    /// per-request role instead would use something like
    /// `current_setting('app.user_id', true)`. Normalized to this platform's
    /// hex form by the generator, because `auth.uid()` returns a hyphenated
    /// UUID and `principal_id` holds 32 hex characters.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub current_user_sql: String,
}

/// `[access]` — the product's public-read declaration.
///
/// `can()` refuses anonymous callers and always will; a public page is not a
/// grant. This is where a product says which of its own resources are the
/// exception, once, so the Worker, the app and firmware read one list.
#[derive(Debug, Clone, Default, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Access {
    /// Resources anyone may read, signed in or not: `"status_board"` or
    /// `"status_board:read"`. Names are lowercase snake_case and unique.
    /// Read is the only level there is: `:write` and `:admin` are refused,
    /// because public write is not a policy a product should be able to
    /// declare by accident.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub public_read: Vec<String>,
}

impl Access {
    pub fn is_empty(&self) -> bool {
        self.public_read.is_empty()
    }

    /// The resource names, with any `:read` suffix removed, after validating
    /// every entry. The error names the entry.
    pub fn public_read_names(&self) -> anyhow::Result<Vec<String>> {
        let mut names: Vec<String> = Vec::new();
        for entry in &self.public_read {
            let (name, level) = match entry.split_once(':') {
                Some((n, l)) => (n, Some(l)),
                None => (entry.as_str(), None),
            };
            match level {
                None | Some("read") => {}
                Some(other) => anyhow::bail!(
                    "[access] public_read entry `{entry}`: `{other}` is not a level \
                     anyone may have without signing in — public access is read only. \
                     Write `\"{name}\"` or `\"{name}:read\"`."
                ),
            }
            let snake = !name.is_empty()
                && name.starts_with(|c: char| c.is_ascii_lowercase())
                && name
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
            if !snake {
                anyhow::bail!(
                    "[access] public_read entry `{entry}`: `{name}` is not a lowercase \
                     snake_case resource name (a-z, 0-9, `_`; starts with a letter)."
                );
            }
            if names.iter().any(|n| n == name) {
                anyhow::bail!("[access] public_read lists `{name}` more than once.");
            }
            names.push(name.to_string());
        }
        Ok(names)
    }
}

impl Identity {
    pub fn is_empty(&self) -> bool {
        self.storage.is_empty()
            && !self.audit
            && self.table.is_empty()
            && self.dialect.is_empty()
            && !self.rls
            && self.current_user_sql.is_empty()
    }

    /// Whether this product derives grant storage at all.
    ///
    /// Empty means `sql`: the default has to stay what it was, or adding this
    /// option would silently delete the migration of every product that
    /// already has one.
    pub fn stores_grants(&self) -> bool {
        !matches!(self.storage.as_str(), "none")
    }

    /// The table name to generate against, defaulted.
    pub fn table_name(&self) -> &str {
        if self.table.is_empty() {
            "grants"
        } else {
            &self.table
        }
    }

    /// The expression that yields the current user id in SQL, defaulted.
    pub fn current_user_expr(&self) -> &str {
        if self.current_user_sql.is_empty() {
            "auth.uid()"
        } else {
            &self.current_user_sql
        }
    }

    /// The dialect to generate: declared if overridden, otherwise **derived
    /// from the database vendor the product already selected**.
    ///
    /// An unknown or absent vendor falls back to SQLite, which is what `fid
    /// new` scaffolds toward and what D1 — the one real vendor — runs.
    pub fn resolve_dialect(&self, adapters: &Adapters) -> Result<SqlDialect> {
        if !self.dialect.is_empty() {
            return match self.dialect.as_str() {
                "sqlite" => Ok(SqlDialect::Sqlite),
                "postgres" | "postgresql" => Ok(SqlDialect::Postgres),
                other => bail!(
                    "[identity] dialect = \"{other}\" is not a SQL dialect this \
                     generates. Known: sqlite, postgres. Leave it empty to derive \
                     the dialect from [adapters] database."
                ),
            };
        }
        Ok(match adapters.get("database") {
            Some("supabase") | Some("neon") | Some("postgres") => SqlDialect::Postgres,
            _ => SqlDialect::Sqlite,
        })
    }

    /// Everything the pipeline needs, each problem named.
    pub fn validate(&self, adapters: &Adapters) -> Result<()> {
        match self.storage.as_str() {
            "" | "sql" | "none" => {}
            other => bail!(
                "[identity] storage = \"{other}\" is not a kind of grant storage \
                 this generates. Known: sql (the default), none.\n\
                 `none` installs the rule without the table — `can()` still works, \
                 against grants you supply yourself."
            ),
        }

        if !self.stores_grants() {
            // Every other key here configures a table that will not exist.
            // Silently ignoring them is how a product ends up believing `rls =
            // true` protects something.
            let ignored: Vec<&str> = [
                // `table = "grants"` is what the capability seeds, so it is
                // present in every product that ran `fid add identity` and
                // says nothing about intent. Only a name someone chose does.
                (!self.table.is_empty() && self.table != "grants").then_some("table"),
                (!self.dialect.is_empty()).then_some("dialect"),
                self.rls.then_some("rls"),
                self.audit.then_some("audit"),
                (!self.current_user_sql.is_empty()).then_some("current_user_sql"),
            ]
            .into_iter()
            .flatten()
            .collect();
            if !ignored.is_empty() {
                bail!(
                    "[identity] storage = \"none\", so no table is generated — but \
                     `{}` configure{} one.\n\
                     Remove {}, or set storage = \"sql\".",
                    ignored.join("`, `"),
                    if ignored.len() == 1 { "s" } else { "" },
                    if ignored.len() == 1 { "it" } else { "them" },
                );
            }
            return Ok(());
        }

        let name = self.table_name();
        let ok = !name.is_empty()
            && name
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !ok {
            bail!(
                "[identity] table = \"{name}\" is not a valid SQL identifier \
                 (letters, digits and underscore; not starting with a digit)."
            );
        }

        let dialect = self.resolve_dialect(adapters)?;
        if self.rls && dialect != SqlDialect::Postgres {
            bail!(
                "[identity] rls = true, but the dialect resolves to {}. Row-level \
                 security is a Postgres feature; SQLite has none. Either select a \
                 Postgres vendor in [adapters] database, or set rls = false and \
                 rely on `can()` in the application.",
                dialect.as_str()
            );
        }
        Ok(())
    }
}

/// One entry of `[hosts]`: a plain name (`main = "example.com"`), or a table
/// that also says how far the host is reached (`[hosts.lan] name = "…"`,
/// `reach = "lan"`). The two forms mean the same when `reach` is left out.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(untagged)]
pub enum HostDecl {
    Name(String),
    Detail(HostDetail),
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HostDetail {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reach: Option<Reach>,
}

/// How far a host is meant to be reached from.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Reach {
    /// Served on the deploy target's own network, addressed by name, never by a
    /// fixed IP address.
    Lan,
    /// Reachable from the internet: needs public ingress on a self-hosted target.
    Public,
}

impl HostDecl {
    pub fn name(&self) -> &str {
        match self {
            HostDecl::Name(n) => n,
            HostDecl::Detail(d) => &d.name,
        }
    }

    /// Public unless the host says otherwise: on Cloudflare every host is
    /// public natively, and a plain string has always meant that.
    pub fn reach(&self) -> Reach {
        match self {
            HostDecl::Name(_) => Reach::Public,
            HostDecl::Detail(d) => d.reach.unwrap_or(Reach::Public),
        }
    }
}

/// `[deploy]` — what a deploy config needs that `[adapters]` cannot imply.
///
/// The split is the whole point. Which bindings a Worker needs **is** derivable
/// — `[adapters]` already says `database = "d1"`, and the `D1Database` adapter
/// already reads a fixed `env.DB`. What is not derivable is everything only the
/// Cloudflare account knows: the database's id, the bucket's name, the route.
/// Those live here; the bindings are generated around them.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Deploy {
    /// Worker name. Defaults to `<product>-worker` when left empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Worker entrypoint, relative to the worker app.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub main: String,
    /// Wrangler `compatibility_date`. Pinned, never "today": a date that moves
    /// changes runtime behaviour under a product that did not ask it to.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub compatibility_date: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub compatibility_flags: Vec<String>,
    /// D1 database id — from `wrangler d1 create`. Only the account knows it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub d1_database_id: String,
    /// D1 database name, defaulting to the product name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub d1_database_name: String,
    /// R2 bucket name — from `wrangler r2 bucket create`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub r2_bucket_name: String,
    /// Queue name — from `wrangler queues create`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub queue_name: String,
    /// Route or custom domain this Worker answers on. Optional: a Worker on
    /// its `workers.dev` subdomain declares none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub route: String,

    /// The Cloudflare zones (domains registered in the account) the declared
    /// hosts live in. A host's zone is the longest entry that is the host or a
    /// parent of it; a route needs it, a custom domain does not.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub zones: Vec<String>,

    /// Whether `route` is a **custom domain** rather than a zone route.
    ///
    /// The distinction is not cosmetic, and getting it wrong fails the deploy
    /// rather than producing something subtly off:
    ///
    /// - A **zone route** (`"route": "example.com/*"`) matches traffic that
    ///   already arrives at Cloudflare. It needs a proxied DNS record for that
    ///   hostname to exist, and `wrangler deploy` will not create one. On a
    ///   registrar's parked apex it fails with `code: 100117`.
    /// - A **custom domain** (`"routes": [{ "pattern": …, "custom_domain":
    ///   true }]`) makes Cloudflare create the DNS record and issue the
    ///   certificate itself.
    ///
    /// For a product whose Worker *is* the site — `sveltekit` and `nextjs` —
    /// the custom domain is almost always what is meant, and it was
    /// inexpressible here until this field existed. `aleksa.works` therefore
    /// hand-edited the derived `wrangler.jsonc`, which is the single thing this
    /// capability exists to prevent.
    ///
    /// Left `false` so an existing product's generated config does not change
    /// shape under it: a zone route is what `route` has always meant.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub custom_domain: bool,

    /// Whether the Worker also answers on its `workers.dev` subdomain.
    ///
    /// `None` means "do not write the field", which is not the same as `false`:
    /// wrangler's own default is on when no route is declared and **off when
    /// one is**, so a product that declares a route silently loses the URL it
    /// has been checking deploys against. That happened on the first
    /// `aleksa.works` custom-domain deploy and took the preview URL down with
    /// it, which is why this is declarable at all rather than left to the
    /// default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workers_dev: Option<bool>,

    /// What is being deployed — and it is not the same artifact in both cases.
    ///
    /// `worker` (the default) is a standalone Worker at `apps/worker/`, whose
    /// entrypoint is a source file this repository wrote.
    ///
    /// `sveltekit` is a SvelteKit app where **`apps/web` is the Worker**, by
    /// way of `@sveltejs/adapter-cloudflare`: the entrypoint and the static
    /// assets are both *build output*, and the config lives at the product
    /// root because that is where the adapter looks for it.
    ///
    /// Without this, `fid add deploy` on a SvelteKit product wrote an
    /// `apps/worker/wrangler.toml` describing nothing the product runs, while
    /// the real config stayed untracked — worse than not running it, and the
    /// reason one product declared `[adapters] deploy = "cloudflare"` and
    /// deliberately did not install this capability.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub shape: String,

    /// The hostname a self-hosted product answers on (`deploy = "compose"`):
    /// a LAN name such as `building.local`, or a public domain. Read only by
    /// `fid-compose`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub host: String,

    /// Where the server image is pushed and pulled (`deploy = "compose"`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub registry: String,

    /// How Caddy gets its certificate (`deploy = "compose"`): `internal` (its
    /// own CA, for a LAN name, the default) or `acme` (a public domain).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tls: String,

    /// Which service Caddy proxies to (`deploy = "compose"`). Defaults to the
    /// first app of the first host node, or `server` with no topology.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub proxy: String,

    /// The port that service listens on. Defaults to 8080.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub proxy_port: u16,

    /// A static export Caddy serves (`deploy = "compose"`): the web app's build
    /// directory, relative to the product root, e.g. `apps/web/out`. Built with
    /// `STATIC_EXPORT=1` (`pnpm build:static`). With it, `proxy` receives only
    /// `api_prefix/*`; without it, `proxy` receives everything.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub static_dir: String,

    /// The path prefix Caddy proxies to the server when `static_dir` is set.
    /// Defaults to `/api`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub api_prefix: String,

    /// Services this product runs that nothing else declares: a database, a
    /// cache, a worker (`deploy = "compose"`). Apps, the broker and Ollama are
    /// derived and are not listed here.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub services: Vec<ComposeService>,

    /// The host ports Caddy and the broker publish (`deploy = "compose"`), for a
    /// machine that already holds 80 and 443. Defaults 443, 80 and 8883.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub https_port: u16,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub http_port: u16,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub broker_port: u16,

    /// The Wi-Fi network the machine hosts itself (`deploy = "compose"`): the SSID
    /// nodes join when the machine is the network. Derives a NetworkManager
    /// hotspot and the script that installs it. The passphrase is a secret, read
    /// from `ACCESS_POINT_PASSPHRASE` when the script runs, never written here.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub access_point: String,
    /// The access point's own address and network, `10.42.0.1/24` unless set. The
    /// `address` way of a bus names this address.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub access_point_address: String,
    /// The Wi-Fi interface that hosts it, `wlan0` unless set.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub access_point_interface: String,

    /// Which installation this is (`deploy = "compose"`): another school or a
    /// test bench is one value. A DNS label; defaults to the product slug.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub deployment: String,

    /// Where the adapter writes the static assets it wants served.
    ///
    /// Only read for `shape = "sveltekit"` and `"nextjs"`, and defaulted to the adapter's own
    /// output directory — a product that has not moved it declares nothing.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub assets_directory: String,

    /// The binding the Worker reads those assets through.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub assets_binding: String,

    /// Whether to turn on Workers observability.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub observability: bool,

    /// KV namespaces this product binds that no `[adapters]` contract covers.
    ///
    /// The derived bindings come from vendor selections, which is right for
    /// the contracts that exist — but a product's own KV namespace is not a
    /// vendor choice, it is a fact about its account. One product's live
    /// signup counter is written by an external script into a namespace whose
    /// id must survive every migration; there was nowhere to declare that, so
    /// its config could not be derived at all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kv_namespaces: Vec<KvNamespace>,

    /// Paths that run the Worker **before** the static assets are consulted
    /// (`["/api/*"]`). A static site served as Workers Static Assets answers
    /// every request from files and wakes no code; a site with one dynamic
    /// route (a counter, a form handler) names that route here and keeps every
    /// other request free. Needs a Worker (`main`), since a path with nothing to
    /// run is a typo, not a setting.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub run_worker_first: Vec<String>,

    /// Durable Object classes this Worker exports and binds. Like KV, a fact
    /// about the product's own Worker rather than a vendor choice. The class
    /// must be exported from `main` (for the Next.js shape, a one-line
    /// re-export beside OpenNext's handler). Declared as SQLite-backed, the
    /// only kind the free plan allows.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub durable_objects: Vec<DurableObject>,

    /// Plain environment variables. Values are **not** secrets — those are
    /// named in a comment and set with `wrangler secret put`, never written
    /// into a file in the repository.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub vars: std::collections::BTreeMap<String, String>,

    /// Cron expressions this Worker is triggered on, e.g. `["0 2 * * *"]`.
    ///
    /// Emitted as `triggers.crons` in the derived wrangler config. The
    /// expressions are Cloudflare's cron syntax (UTC), and each one becomes a
    /// scheduled trigger that runs the Worker's `scheduled` handler.
    ///
    /// Because cron schedules are facts about the product — not vendor account
    /// data — they belong here rather than in a hand-edited config section.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub crons: Vec<String>,

    /// Secret names this Worker reads that no `[adapters]` selection implies.
    ///
    /// Names only, never values. Each name appears in the generated
    /// `wrangler secret put` comment block so a deployer knows what to set.
    /// Values must never enter a file in the repository.
    ///
    /// Adapter-implied secrets (`TURNSTILE_SECRET_KEY`, `RESEND_API_KEY`, …)
    /// are already added automatically; list only secrets the product's own
    /// code reads that nothing else declares.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub secrets: Vec<String>,
}

fn is_zero(n: &u16) -> bool {
    *n == 0
}

/// One extra service in a self-hosted product's Compose file.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ComposeService {
    pub name: String,
    pub image: String,
    /// `host:container`, published on the host.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ports: Vec<String>,
    /// Plain values only. A secret is named in `secrets` and set in `.env`.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub environment: std::collections::BTreeMap<String, String>,
    /// Names of secrets, written as `${NAME}`, never as a value.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub secrets: Vec<String>,
    /// `name:/path` is a named volume; `./dir:/path` is a bind mount.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub volumes: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub depends_on: Vec<String>,
    /// A shell command; exit 0 is healthy.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub healthcheck: String,
}

/// One KV namespace binding: the name the Worker reads, and the account's id.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KvNamespace {
    /// The binding name in the Worker, e.g. `SPOTS`.
    pub binding: String,
    /// The namespace id from `wrangler kv namespace create`. Account-specific,
    /// and **load-bearing**: point a deploy at a different id and the data is
    /// silently gone rather than missing.
    pub id: String,
}

/// One Durable Object binding: the name the Worker reads, and the class it is.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DurableObject {
    /// The binding name in the Worker, e.g. `REALTIME`.
    pub binding: String,
    /// The exported class, e.g. `RealtimeDO` (from `@fiducial/realtime`).
    pub class: String,
}

/// Which artifact `fid-deploy` is describing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeployShape {
    /// A standalone Worker at `apps/worker/`.
    Worker,
    /// A SvelteKit app deployed through `@sveltejs/adapter-cloudflare`.
    SvelteKit,
    /// A Next.js app deployed through `@opennextjs/cloudflare`.
    NextJs,
    /// An Astro site built to static files and served by Workers Static
    /// Assets: no Worker entry and no binding, only the build directory.
    Astro,
    /// A React Router app whose Worker is built by `@cloudflare/vite-plugin`:
    /// the entry is a source file, and the plugin produces the deployed config
    /// and the assets, so neither is named here.
    ReactRouter,
    /// A TanStack Start app built the same way: `@cloudflare/vite-plugin`
    /// produces the deployed config, and the entry is the product's `src/server.ts`.
    TanStackStart,
}

impl Deploy {
    /// True when the product declares no deploy target at all.
    pub fn is_empty(&self) -> bool {
        self.name.is_empty()
            && self.main.is_empty()
            && self.compatibility_date.is_empty()
            && self.compatibility_flags.is_empty()
            && self.d1_database_id.is_empty()
            && self.r2_bucket_name.is_empty()
            && self.queue_name.is_empty()
            && self.route.is_empty()
            && self.zones.is_empty()
            && self.shape.is_empty()
            && !self.custom_domain
            && self.workers_dev.is_none()
            && self.host.is_empty()
            && self.registry.is_empty()
            && self.tls.is_empty()
            && self.proxy.is_empty()
            && self.proxy_port == 0
            && self.static_dir.is_empty()
            && self.api_prefix.is_empty()
            && self.services.is_empty()
            && self.https_port == 0
            && self.http_port == 0
            && self.broker_port == 0
            && self.access_point.is_empty()
            && self.access_point_address.is_empty()
            && self.access_point_interface.is_empty()
            && self.deployment.is_empty()
            && self.assets_directory.is_empty()
            && self.assets_binding.is_empty()
            && !self.observability
            && self.d1_database_name.is_empty()
            && self.compatibility_date.is_empty()
            && self.kv_namespaces.is_empty()
            && self.run_worker_first.is_empty()
            && self.durable_objects.is_empty()
            && self.vars.is_empty()
            && self.crons.is_empty()
            && self.secrets.is_empty()
    }

    /// Which artifact is being described, defaulting to a standalone Worker.
    ///
    /// An unknown value is an error rather than a silent fall back to the
    /// default: a typo would otherwise generate a perfectly valid config for
    /// the wrong thing, which is the failure mode this field exists to end.
    pub fn resolve_shape(&self) -> Result<DeployShape> {
        match self.shape.as_str() {
            "" | "worker" => Ok(DeployShape::Worker),
            "sveltekit" => Ok(DeployShape::SvelteKit),
            "nextjs" => Ok(DeployShape::NextJs),
            "astro" => Ok(DeployShape::Astro),
            "reactrouter" => Ok(DeployShape::ReactRouter),
            "tanstackstart" => Ok(DeployShape::TanStackStart),
            other => bail!(
                "[deploy] shape = \"{other}\" is not a shape this executor knows. \
                 Use \"worker\" (a standalone Worker at apps/worker/), \
                 \"sveltekit\" (apps/web IS the Worker, via adapter-cloudflare) or \
                 \"nextjs\" (apps/web IS the Worker, via @opennextjs/cloudflare) or \
                 \"astro\" (a static site: apps/web/dist served as assets, no Worker entry) or \
                 \"reactrouter\" or \"tanstackstart\" (apps/web IS the Worker, built by \
                 @cloudflare/vite-plugin)."
            ),
        }
    }

    /// Where the shape's adapter writes what it wants served: SvelteKit's
    /// `.svelte-kit/cloudflare`, OpenNext's `.open-next/assets`.
    pub fn resolved_assets_directory(&self, shape: DeployShape) -> &str {
        if self.assets_directory.is_empty() {
            match shape {
                DeployShape::NextJs => ".open-next/assets",
                DeployShape::Astro => "dist",
                // The Vite plugin serves the client build itself.
                DeployShape::ReactRouter => "build/client",
                DeployShape::TanStackStart => "dist/client",
                DeployShape::SvelteKit | DeployShape::Worker => ".svelte-kit/cloudflare",
            }
        } else {
            &self.assets_directory
        }
    }

    /// The binding the Worker reads its assets through.
    pub fn resolved_assets_binding(&self) -> &str {
        if self.assets_binding.is_empty() {
            "ASSETS"
        } else {
            &self.assets_binding
        }
    }

    /// The facts the pipeline needs, each named when it is missing.
    ///
    /// `compatibility_date` is the one field with no sensible default: every
    /// other gap either has a product-derived fallback or belongs to a vendor
    /// the product did not select. An id placeholder that survived to a real
    /// derive is named here rather than written into a `wrangler.toml` that
    /// would fail at `wrangler deploy` with a far less obvious message.
    pub fn validate(&self, adapters: &Adapters) -> Result<()> {
        if self.compatibility_date.is_empty() {
            bail!(
                "[deploy] compatibility_date is missing. Pin one (e.g. \
                 \"2025-01-01\") — a date that moves changes runtime behaviour \
                 under a product that did not ask it to."
            );
        }

        // Only demand the ids for vendors this product actually selected.
        let needs: [(&str, &str, &str, &str); 3] = [
            (
                "database",
                "d1",
                "d1_database_id",
                "wrangler d1 create <name>",
            ),
            (
                "storage",
                "r2",
                "r2_bucket_name",
                "wrangler r2 bucket create <name>",
            ),
            (
                "queue",
                "cloudflare-queues",
                "queue_name",
                "wrangler queues create <name>",
            ),
        ];
        for (contract, vendor, field, how) in needs {
            if adapters.get(contract) != Some(vendor) {
                continue;
            }
            let value = match field {
                "d1_database_id" => &self.d1_database_id,
                "r2_bucket_name" => &self.r2_bucket_name,
                _ => &self.queue_name,
            };
            if value.is_empty() || value.starts_with("REPLACE_") {
                bail!(
                    "[deploy] {field} is required because [adapters] {contract} = \
                     \"{vendor}\". Get it from `{how}`."
                );
            }
        }
        Ok(())
    }
}

/// `[adapters]` — which implementation satisfies each contract.
///
/// A plain map rather than a struct with a field per contract: the contract set
/// is declared once in `crate::adapter::CONTRACTS`, and a struct here would be
/// a second copy of it that drifts the first time one is added.
#[derive(Debug, Clone, Default, Deserialize, Serialize, schemars::JsonSchema)]
pub struct Adapters {
    #[serde(flatten)]
    pub selected: std::collections::BTreeMap<String, String>,
}

impl Adapters {
    /// True when the product selects no adapters at all.
    pub fn is_empty(&self) -> bool {
        self.selected.is_empty()
    }

    /// The vendor chosen for a contract, if the product chose one.
    pub fn get(&self, contract: &str) -> Option<&str> {
        self.selected.get(contract).map(|s| s.as_str())
    }
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Product {
    /// Snake-case product identifier; also used as the crate/package name prefix.
    pub name: String,
    /// Semver version of the product.
    #[serde(default = "default_version")]
    pub version: String,
}

fn default_version() -> String {
    "0.1.0".into()
}

/// Whether this product uses the L0 Rust spine (fiducial-core etc.).
/// Pure web products may leave this false.
#[derive(Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Spine {
    #[serde(default)]
    pub enabled: bool,
}

/// Capability declarations.
#[derive(Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Capabilities {
    /// Installed capability identifiers, e.g. ["web-next", "firmware-rp2040"].
    #[serde(default)]
    pub enabled: Vec<String>,
}

/// `[i18n]` — the locales this product ships.
///
/// Declared rather than inferred. `default` is **not** `locales[0]`: which
/// language a product falls back to is a decision, and inferring it from list
/// order is exactly the kind of implicit fact this platform exists to delete.
///
/// Empty `locales` means the product is not localized. That is a valid state
/// for a CLI or a firmware image, and `fid new --locales none` asks for it — but
/// `fid new` seeds the `i18n` capability's own locales otherwise, because a product that can be
/// built monolingual will be, and principle 1c says monolingual is a state you
/// pass through before the first commit.
#[derive(Debug, Clone, Default, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct I18n {
    #[serde(default)]
    pub locales: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    /// Directory holding `<locale>.json`, relative to the product root.
    ///
    /// `serde(default)` fills this when *reading*; without the matching skip it
    /// round-tripped a `Default::default()` value back out as `""`, which then
    /// failed to resolve on the next read.
    #[serde(
        default = "default_messages_dir",
        skip_serializing_if = "is_default_messages_dir"
    )]
    pub messages_dir: String,
    /// Keys whose value is the same in every locale on purpose — a product
    /// name, "Wi-Fi". Any other value identical to the default locale's is
    /// untranslated, and `fid derive --check` refuses it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub same: Vec<String>,
}

fn is_default_messages_dir(dir: &str) -> bool {
    dir.is_empty() || dir == default_messages_dir()
}

fn default_messages_dir() -> String {
    "messages".to_string()
}

impl I18n {
    /// True when the product declares no locales.
    pub fn is_empty(&self) -> bool {
        self.locales.is_empty()
    }

    /// The messages directory, defaulted for a value that round-tripped empty.
    pub fn messages_dir(&self) -> &str {
        if self.messages_dir.is_empty() {
            "messages"
        } else {
            &self.messages_dir
        }
    }

    /// The fallback locale, or an error naming what to add.
    pub fn default_locale(&self) -> Result<&str> {
        match (&self.default, self.locales.first()) {
            (Some(d), _) => {
                if self.locales.iter().any(|l| l == d) {
                    Ok(d)
                } else {
                    anyhow::bail!(
                        "[i18n] default = \"{d}\" is not in locales = {:?}.\n\
                         The fallback must be one of the locales the product ships.",
                        self.locales
                    )
                }
            }
            (None, Some(_)) => anyhow::bail!(
                "[i18n] declares locales but no `default`.\n\
                 Add `default = \"<locale>\"` — which language a reader falls back to \n\
                 is a decision, not the first entry in a list."
            ),
            (None, None) => anyhow::bail!("[i18n] declares no locales"),
        }
    }
}

/// `[brand]` — the one declaration every brand-derived artifact reads.
///
/// Legal name, trading name, domain and contact email have no platform
/// default — they are facts about one product, not a decision this platform
/// can make on a product's behalf. The `brand` capability seeds them as
/// placeholder text precisely so `is_empty` is false and the pipeline it
/// installs does not fail on the very next `fid derive`; `validate` then
/// catches whichever placeholder a product forgot to replace.
// `Default` is derived rather than written out. Every field's default is its
// type's — empty strings, `None`, and `platform_credit: false`, which is the
// opt-in default a credit line should have. A hand-written impl listing nine
// fields is one more place to forget a field when a tenth is added.
#[derive(Debug, Clone, Default, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Brand {
    #[serde(default)]
    pub legal_name: String,
    #[serde(default)]
    pub trading_name: String,
    #[serde(default)]
    pub domain: String,
    #[serde(default)]
    pub contact_email: String,
    #[serde(
        default = "default_primary_color",
        skip_serializing_if = "is_default_primary_color"
    )]
    pub primary_color: String,
    #[serde(
        default = "default_background_color",
        skip_serializing_if = "is_default_background_color"
    )]
    pub background_color: String,
    /// Home-screen label. Falls back to `trading_name`.
    ///
    /// `site.webmanifest` used to put the trading name in both `name` and
    /// `short_name`, which defeats the point of the field: `short_name` is what
    /// a phone prints under an icon, in about twelve characters, and "Fire
    /// Outreach Network" is not that. A product with a short name already
    /// declares nothing here and loses nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub short_name: Option<String>,
    /// A product-supplied favicon, relative to the product root.
    ///
    /// The generated favicon is initials on a coloured square, which is the
    /// right default and the wrong answer for any product that has an actual
    /// mark. Without this, the only ways out are hand-editing a derived file —
    /// which `fid derive --check` correctly fails — or dropping `favicon.svg`
    /// from the pipeline's outputs, which silently loses the artifact.
    ///
    /// So this is the documented override that MISSION.md principle 3 requires:
    /// the file stays derived, `--check` still guards it, and the declaration
    /// says where its content comes from. The file is copied verbatim; nothing
    /// here parses or rewrites SVG.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub favicon: Option<String>,
    /// Whether the product's footer credits Fiducial.
    ///
    /// **Opt-in, and false by default.** A credit line is a sentence printed on
    /// somebody else's page, under their brand, to their readers. A platform
    /// that adds one unless you find the switch has made a claim on a surface
    /// it does not own, and the products most likely to never notice are
    /// exactly the ones — a client site, a white-label build — where it is
    /// least appropriate. Opting in costs one line; opting out of something you
    /// never knew was there costs finding out from the client.
    ///
    /// Always serialized rather than hidden when false, so the flag is
    /// discoverable by reading `fiducial.toml` instead of by reading this
    /// struct (MISSION.md 4: everything explicit, in git).
    #[serde(default)]
    pub platform_credit: bool,
    /// `true` keeps search engines out. Default false (indexable).
    ///
    /// For a product that is not public: `robots.txt` disallows everything and
    /// names no sitemap, the sitemap is not derived, the derived Caddy sites send
    /// `X-Robots-Tag: noindex, nofollow`, and `brand.ts` exports
    /// `indexable = false` for the app's own metadata. A robots file alone is a
    /// request a crawler may ignore, and it does not stop a page it is linked to
    /// from being listed; the header does.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub noindex: bool,
}

fn default_primary_color() -> String {
    "#0EA5E9".to_string()
}

fn is_default_primary_color(c: &str) -> bool {
    c.is_empty() || c == default_primary_color()
}

fn default_background_color() -> String {
    "#0B1120".to_string()
}

fn is_default_background_color(c: &str) -> bool {
    c.is_empty() || c == default_background_color()
}

impl Brand {
    /// True when the product declares no brand at all.
    pub fn is_empty(&self) -> bool {
        self.legal_name.is_empty()
            && self.trading_name.is_empty()
            && self.domain.is_empty()
            && self.contact_email.is_empty()
    }

    /// The colour to render with, defaulted for a value that round-tripped empty.
    pub fn primary_color(&self) -> &str {
        if self.primary_color.is_empty() {
            "#0EA5E9"
        } else {
            &self.primary_color
        }
    }

    pub fn background_color(&self) -> &str {
        if self.background_color.is_empty() {
            "#0B1120"
        } else {
            &self.background_color
        }
    }

    /// Every fact the brand pipeline needs is present and well-formed.
    ///
    /// Named field by field, like `[i18n] default`'s error, rather than one
    /// generic "invalid `[brand]`" — an agent fixing this reads it once.
    pub fn validate(&self) -> Result<()> {
        let mut missing = Vec::new();
        if self.legal_name.trim().is_empty() {
            missing.push("legal_name");
        }
        if self.trading_name.trim().is_empty() {
            missing.push("trading_name");
        }
        if self.domain.trim().is_empty() {
            missing.push("domain");
        }
        if self.contact_email.trim().is_empty() {
            missing.push("contact_email");
        }
        if !missing.is_empty() {
            bail!(
                "[brand] is missing: {}.\n\
                 Every brand-derived artifact reads these — fill them in before running `fid derive`.",
                missing.join(", ")
            );
        }
        // A domain is a host name, not a URL: the generators add the scheme,
        // so `https://example.com` would come out as `https://https://…`.
        if !is_host_name(self.domain.trim()) {
            bail!(
                "[brand] domain = \"{}\" is not a bare host name.\n\
                 Write it as `example.com` — no scheme, path, port or spaces; \
                 every page that links to the site adds `https://` itself.",
                self.domain
            );
        }
        for (field, value) in [
            ("primary_color", self.primary_color()),
            ("background_color", self.background_color()),
        ] {
            if !is_hex_color(value) {
                bail!("[brand] {field} = \"{value}\" is not a `#RRGGBB` hex colour.");
            }
        }
        Ok(())
    }
}

/// `example.com`, `www.example.co.uk`: dot-separated labels of letters, digits
/// and hyphens (any non-ASCII letter too, for an IDN), at least two of them.
fn is_host_name(s: &str) -> bool {
    let labels: Vec<&str> = s.split('.').collect();
    labels.len() >= 2
        && labels.iter().all(|l| {
            !l.is_empty()
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.chars().all(|c| c == '-' || c.is_alphanumeric())
        })
}

/// `#` followed by exactly six hex digits.
fn is_hex_color(s: &str) -> bool {
    let Some(digits) = s.strip_prefix('#') else {
        return false;
    };
    digits.len() == 6 && digits.chars().all(|c| c.is_ascii_hexdigit())
}

/// `[legal]` — what the legal pipeline needs that `[brand]` cannot imply.
///
/// Jurisdiction affects which pages are generated and which clauses are
/// included. Cookie categories name every tracking purpose the product
/// declares. `"necessary"` is always included regardless of what the product
/// lists — it is not a choice.
///
/// The `legal` pipeline depends on both `[brand]` (for the entity name, domain,
/// and contact) and `[i18n]` (for the locale set). Neither dependency is
/// restated here: they are declared once in their own blocks.
#[derive(Debug, Clone, Default, Deserialize, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Legal {
    /// `EU` | `US` | `UK` | `RS` | `other`. Affects which pages are generated
    /// and which compliance checklist items appear.
    #[serde(default)]
    pub jurisdiction: String,
    /// Email address for data protection enquiries. Appears in every page.
    #[serde(default)]
    pub data_protection_email: String,
    /// Tracking purposes declared. `"necessary"` is always present.
    #[serde(default)]
    pub cookie_categories: Vec<String>,
    /// The date these pages were last reviewed by a person, `YYYY-MM-DD`.
    ///
    /// Declared rather than stamped at derive time on purpose. A generated
    /// timestamp would change on every `fid derive` — which breaks
    /// `--check` — and, worse, it would say "reviewed today" about a page
    /// nobody has read since it was scaffolded. This is a human fact, so a
    /// human types it. Omitted, the pages say so out loud.
    #[serde(default)]
    pub last_updated: Option<String>,
    /// Statutory identifiers for the entity, shown on the pages that need them.
    ///
    /// Serbia's Zakon o elektronskoj trgovini requires a trader to publish its
    /// registration and tax numbers; the EU e-Commerce Directive asks for the
    /// equivalent. An unincorporated project has neither, and omitting them is
    /// correct in that case — inventing them is not.
    #[serde(default)]
    pub registration_number: Option<String>,
    #[serde(default)]
    pub tax_number: Option<String>,
    /// Postal address of the controller. GDPR Art. 13(1)(a) asks for the
    /// controller's identity and contact details; an email alone is thin.
    #[serde(default)]
    pub postal_address: Option<String>,
}

impl Legal {
    /// True when the product declares no legal facts at all.
    pub fn is_empty(&self) -> bool {
        self.jurisdiction.is_empty()
    }

    /// Every fact the legal pipeline needs is present and well-formed, and
    /// the jurisdiction's profile (`profiles/legal.toml`) is met.
    pub fn validate(&self) -> anyhow::Result<()> {
        let profile = crate::legal::profile();
        let Some(rules) = profile.jurisdiction.get(&self.jurisdiction) else {
            anyhow::bail!(
                "[legal] jurisdiction = \"{}\" is not a known jurisdiction.\n\
                 Known: {}.",
                self.jurisdiction,
                profile
                    .jurisdiction
                    .keys()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        };
        if self.data_protection_email.trim().is_empty() {
            anyhow::bail!(
                "[legal] data_protection_email is missing.\n\
                 It appears in every generated legal page — add a real address."
            );
        }
        for cat in &self.cookie_categories {
            if !profile.categories.contains(cat) {
                anyhow::bail!(
                    "[legal] cookie_categories contains \"{cat}\", which is not a \
                     known category.\n\
                     Known: {}.",
                    profile.categories.join(", ")
                );
            }
        }
        // Stated, not supplied: a declaration the pipeline quietly repairs is
        // no longer the truth about the product (the paper's independent
        // set, I7, dropped `necessary` and nothing said so).
        let missing: Vec<&str> = rules
            .categories
            .iter()
            .filter(|c| !self.cookie_categories.contains(c))
            .map(String::as_str)
            .collect();
        if !missing.is_empty() {
            anyhow::bail!(
                "[legal] cookie_categories = {:?} leaves out {} — required in {} ({}). \
                 The site sets them whatever is declared, so the declaration has to say so.",
                self.cookie_categories,
                missing
                    .iter()
                    .map(|c| format!("\"{c}\""))
                    .collect::<Vec<_>>()
                    .join(", "),
                self.jurisdiction,
                rules.source
            );
        }
        Ok(())
    }

    /// The declared cookie categories, which `validate` has checked include
    /// every one the jurisdiction requires.
    pub fn effective_categories(&self) -> Vec<&str> {
        self.cookie_categories.iter().map(|s| s.as_str()).collect()
    }
}

/// Guard configuration — what `fid guard-check` enforces in this product.
#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Guard {
    /// Named rule sets that are active.
    #[serde(default = "default_rules")]
    pub rules: Vec<String>,
}

impl Default for Guard {
    fn default() -> Self {
        Self {
            rules: default_rules(),
        }
    }
}

/// Guard rules every product starts with.
///
/// Only names `guard::rule_by_name` resolves belong here — asserted by
/// `every_declared_guard_rule_is_implemented`. This list used to carry
/// `no-hand-edit-generated`, which has never existed: the guard reads Bash
/// commands, and hand-editing a generated file happens through an editor, not
/// through a shell. Naming it bought nothing and told `fid dash` to report the
/// product as guarded by three rules when one worked.
fn default_rules() -> Vec<String> {
    vec!["no-direct-main-push".into(), "no-unpinned-cli-fetch".into()]
}

impl Config {
    /// Load from a specific path.
    pub fn load(path: &Path) -> Result<Self> {
        let raw =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        toml::from_str(&raw).with_context(|| format!("parsing {}", path.display()))
    }

    /// Walk up from `start` to find the product root (directory containing `fiducial.toml`).
    pub fn find_root(start: &Path) -> Result<PathBuf> {
        let mut dir = start.to_path_buf();
        loop {
            if dir.join(CONFIG_FILE).exists() {
                return Ok(dir);
            }
            if !dir.pop() {
                bail!(
                    "no `fiducial.toml` found in `{}` or any parent directory.\n\
                     Run `fid new <name>` to scaffold a product.",
                    start.display()
                );
            }
        }
    }
}

#[cfg(test)]
mod brand_tests {
    use super::{Brand, Config};

    fn filled() -> Brand {
        Brand {
            legal_name: "Example LLC".into(),
            trading_name: "Example".into(),
            domain: "example.com".into(),
            contact_email: "hello@example.com".into(),
            primary_color: String::new(),
            background_color: String::new(),
            short_name: None,
            favicon: None,
            platform_credit: false,
            noindex: false,
        }
    }

    #[test]
    fn a_product_with_no_brand_declared_is_empty() {
        assert!(Brand::default().is_empty());
    }

    #[test]
    fn a_declared_brand_is_not_empty() {
        assert!(!filled().is_empty());
    }

    #[test]
    fn empty_colors_round_trip_to_the_platform_default() {
        let brand = filled();
        assert_eq!(brand.primary_color(), "#0EA5E9");
        assert_eq!(brand.background_color(), "#0B1120");
        assert!(brand.validate().is_ok());
    }

    #[test]
    fn a_domain_is_a_host_name_not_a_url() {
        for bad in [
            "https://example.com",
            "example.com/",
            "example",
            "exa mple.com",
            "example.com:443",
        ] {
            let b = Brand {
                domain: bad.into(),
                ..filled()
            };
            assert!(b.validate().is_err(), "{bad} passed");
        }
        for good in [
            "example.com",
            "www.example.co.uk",
            "my-shop.rs",
            "primer.срб",
        ] {
            let b = Brand {
                domain: good.into(),
                ..filled()
            };
            assert!(b.validate().is_ok(), "{good} failed");
        }
    }

    #[test]
    fn validate_names_every_missing_field_at_once() {
        let err = Brand::default().validate().unwrap_err();
        let msg = format!("{err:#}");
        for field in ["legal_name", "trading_name", "domain", "contact_email"] {
            assert!(msg.contains(field), "{msg}");
        }
    }

    #[test]
    fn a_malformed_colour_is_named_rather_than_a_generic_error() {
        let mut brand = filled();
        brand.primary_color = "blue".into();
        let err = brand.validate().unwrap_err();
        assert!(format!("{err:#}").contains("primary_color"));
    }

    /// A block this binary has never heard of survives a read/write round trip.
    ///
    /// The regression: `fid` round-trips `fiducial.toml` through this struct,
    /// and before `Config::extra` existed it silently dropped every top-level
    /// block without a matching field. That is every block a capability outside
    /// this binary declares — and the platform explicitly invites those, via
    /// `[[declarations.config]]` and `fid add capability --from`.
    ///
    /// It cost a product its `[press]` block. Nothing failed: the pipeline read
    /// empty strings and the press page rendered with no contact address. A
    /// deletion that leaves a green build is the kind that ships.
    #[test]
    fn unknown_blocks_survive_a_round_trip() {
        let src = r#"
[product]
name = "x"
version = "0.1.0"

[press]
press_email = "keep@me.com"
founded = "2026"

[whatever-someone-ships-next]
nested = { a = 1 }
"#;
        let config: Config = toml::from_str(src).expect("parses");
        let out = toml::to_string_pretty(&config).expect("serializes");

        assert!(
            out.contains("[press]"),
            "the [press] block was dropped:\n{out}"
        );
        assert!(
            out.contains("keep@me.com"),
            "a value inside it was dropped:\n{out}"
        );
        // Asserted on the data, not the spelling: TOML writes a table whose
        // only member is a table as `[a.b]`, which is the same document. A test
        // that pins the header text fails on a correct serializer.
        assert!(
            out.contains("whatever-someone-ships-next"),
            "an unknown block was dropped:\n{out}"
        );
        let reparsed: toml::Value = toml::from_str(&out).expect("valid toml");
        assert_eq!(
            reparsed["whatever-someone-ships-next"]["nested"]["a"].as_integer(),
            Some(1),
            "a nested value inside an unknown block was lost:\n{out}"
        );

        // And it is still there after a second trip, which is what `fid add`
        // followed by `fid add` actually does.
        let again: Config = toml::from_str(&out).expect("reparses");
        let twice = toml::to_string_pretty(&again).expect("reserializes");
        assert!(
            twice.contains("keep@me.com"),
            "lost on the second trip:\n{twice}"
        );
    }
}

/// The content editor `[cms] editor` selects, as written in `fiducial.toml`.
///
/// Read from the raw file rather than through [`Config`]: callers ask it from
/// places that must not fail on an unrelated parse error (a derive check, a
/// template restore), and `[cms]` is a block the platform does not type.
pub fn cms_editor(root: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(root.join(CONFIG_FILE)).ok()?;
    let table: toml::Table = raw.parse().ok()?;
    table
        .get("cms")?
        .get("editor")?
        .as_str()
        .map(str::to_string)
}

/// Templates this product's configuration has no use for.
///
/// `[cms] editor = "pages"` is a hosted editor that reads `.pages.yml` through
/// GitHub, so the Keystatic and Tina workspace under `apps/cms/` is dead weight
/// there: nothing runs it, and `pnpm install` would still fetch Next.js for it.
/// A template in this state is not required (`fid doctor`), not restored or
/// added (`fid upgrade`), and its derived config is not an output
/// (`fid derive`), so deleting the folder is the whole of opting out.
pub fn template_unused(root: &Path, rel: &str) -> bool {
    is_cms_workspace(rel) && cms_editor(root).as_deref() == Some("pages")
}

/// Is this a file of the Keystatic/Tina editor workspace?
pub fn is_cms_workspace(rel: &str) -> bool {
    rel.starts_with("apps/cms/")
}

#[cfg(test)]
mod template_unused_tests {
    use super::*;

    fn product(editor: Option<&str>) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let cms = editor
            .map(|e| format!("\n[cms]\neditor = \"{e}\"\n"))
            .unwrap_or_default();
        std::fs::write(
            dir.path().join(CONFIG_FILE),
            format!("[product]\nname = \"p\"\nversion = \"0.1.0\"\n{cms}"),
        )
        .unwrap();
        dir
    }

    #[test]
    fn the_keystatic_workspace_is_unused_only_under_pages() {
        for (editor, unused) in [
            (Some("pages"), true),
            (Some("keystatic"), false),
            (Some("tina"), false),
            (None, false),
        ] {
            let dir = product(editor);
            assert_eq!(
                template_unused(dir.path(), "apps/cms/next.config.ts"),
                unused,
                "{editor:?}"
            );
        }
    }

    #[test]
    fn only_the_cms_workspace_is_ever_unused() {
        let dir = product(Some("pages"));
        for rel in [
            "apps/web/src/a.ts",
            ".pages.yml",
            "scripts/derive-cms.mjs",
            "apps/cmsx/a.ts",
        ] {
            assert!(!template_unused(dir.path(), rel), "{rel}");
        }
    }

    #[test]
    fn an_unreadable_config_is_never_a_reason_to_skip() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!template_unused(dir.path(), "apps/cms/a.ts"));
        std::fs::write(dir.path().join(CONFIG_FILE), "not = [valid").unwrap();
        assert!(!template_unused(dir.path(), "apps/cms/a.ts"));
    }
}

/// `[analytics]` — which providers collect traffic data and for how long.
///
/// A list rather than a single vendor (unlike `[adapters]`): several providers
/// run together, and the generated factory fans out. D16 gives the full
/// reasoning for why this is not `[adapters] analytics`.
///
/// Per-provider sub-tables (`[analytics.cloudflare-web-analytics]`) are kept in
/// `extra` via `flatten` — the keys contain hyphens, so they cannot be named
/// Rust fields, and the CLI reads only the top-level declarations at validate
/// time; the generated TypeScript reads them from the same `fiducial.toml`.
#[derive(Debug, Clone, Default, Deserialize, Serialize, schemars::JsonSchema)]
pub struct Analytics {
    /// Provider ids to enable, e.g. `["first-party", "cloudflare-web-analytics"]`.
    #[serde(default)]
    pub providers: Vec<String>,
    /// How many days first-party event rows are kept. Seeded at 396 (13 months).
    #[serde(
        default = "default_retention_days",
        skip_serializing_if = "is_default_retention_days"
    )]
    pub retention_days: u32,
    /// Per-provider sub-tables and any other keys this binary does not need to
    /// parse at validation time (e.g. `[analytics.cloudflare-web-analytics]`).
    #[serde(
        flatten,
        default,
        skip_serializing_if = "std::collections::BTreeMap::is_empty"
    )]
    #[schemars(with = "std::collections::BTreeMap<String, serde_json::Value>")]
    pub extra: std::collections::BTreeMap<String, toml::Value>,
}

fn default_retention_days() -> u32 {
    396
}

fn is_default_retention_days(v: &u32) -> bool {
    *v == default_retention_days()
}

impl Analytics {
    /// True when the product has not declared analytics at all.
    pub fn is_empty(&self) -> bool {
        self.providers.is_empty()
    }

    /// Fail when any listed provider requires consent and the `consent`
    /// capability is not in the enabled list.
    pub fn validate(&self, capabilities: &Capabilities) -> anyhow::Result<()> {
        if let Some(p) = crate::analytics::problem(&self.providers, &capabilities.enabled) {
            anyhow::bail!("{p}");
        }
        Ok(())
    }
}
