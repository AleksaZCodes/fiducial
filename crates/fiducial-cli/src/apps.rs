//! `[apps.<name>]` — what each app of a product is built with, declared once.
//!
//! One product can legitimately be an Astro marketing site, a React Router
//! dashboard and a Hono API, so the choice is per **app**, not per product
//! (`docs/specs/2026-11-13-one-product-many-shapes.md`):
//!
//! ```toml
//! [apps.web]
//! framework = "astro"
//! editor    = "keystatic"
//!
//! [apps.api]
//! framework = "hono"
//! orm       = "drizzle"
//! ```
//!
//! **The choice is data, and so is the rule.** Each field has a table of what is
//! implemented and what is only intended, the way `[adapters]` does
//! (`adapter::CONTRACTS`): a name under *intended* is a known direction that
//! nothing builds yet, and says so, instead of generating something that half
//! works. `fid doctor` reports every problem here with its reason.
//!
//! **A default is a recommendation, never a behaviour.** Nothing here switches an
//! existing app, and a product that declares no `[apps]` is read exactly as it was
//! before this block existed.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::config::Config;

/// One app's choices. Every field is optional: an app declares only what it
/// chooses, and a missing field is the capability's own default.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct App {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub framework: String,
    /// The content editor for this app's files: `keystatic`, `tina`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub editor: String,
    /// Zero or more native shells that wrap the built app.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shell: Vec<String>,
    /// The backend this app talks to, when it is not its own: `hono`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub api: String,
    /// Typed queries over the `database` contract: `drizzle`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub orm: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub trust: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub calls: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub provisions_hosts: bool,
    #[serde(default, skip_serializing_if = "crate::config::Deploy::is_empty")]
    pub deploy: crate::config::Deploy,
}

pub fn shape_of(framework: &str) -> &'static str {
    match framework {
        "next" => "nextjs",
        "sveltekit" => "sveltekit",
        "astro" => "astro",
        "react-router" => "reactrouter",
        "tanstack-start" => "tanstackstart",
        _ => "worker",
    }
}

/// What a field can be: `implemented` is selectable today, `intended` is a named
/// direction nothing builds yet.
pub struct Choices {
    pub field: &'static str,
    pub implemented: &'static [&'static str],
    pub intended: &'static [&'static str],
}

pub const FRAMEWORK: Choices = Choices {
    field: "framework",
    implemented: &[
        "next",
        "sveltekit",
        "astro",
        "hono",
        "axum",
        "react-router",
        "tanstack-start",
    ],
    intended: &[],
};
pub const EDITOR: Choices = Choices {
    field: "editor",
    implemented: &["keystatic", "tina", "pages"],
    intended: &[],
};
pub const SHELL: Choices = Choices {
    field: "shell",
    implemented: &["tauri"],
    intended: &["capacitor", "electron"],
};
pub const API: Choices = Choices {
    field: "api",
    implemented: &["hono"],
    intended: &[],
};
pub const ORM: Choices = Choices {
    field: "orm",
    implemented: &["drizzle"],
    intended: &[],
};

impl Choices {
    fn check(&self, app: &str, value: &str, out: &mut Vec<String>) {
        if value.is_empty() || self.implemented.contains(&value) {
            return;
        }
        let selectable = if self.implemented.is_empty() {
            "nothing yet".to_string()
        } else {
            self.implemented.join(", ")
        };
        if self.intended.contains(&value) {
            out.push(format!(
                "[apps.{app}] {} = \"{value}\" names an intended choice that nothing builds \
                 yet. Selectable today: {selectable}.",
                self.field
            ));
        } else {
            out.push(format!(
                "[apps.{app}] {} = \"{value}\" is not a known choice. Selectable today: \
                 {selectable}; planned: {}.",
                self.field,
                if self.intended.is_empty() {
                    "none".to_string()
                } else {
                    self.intended.join(", ")
                }
            ));
        }
    }
}

/// Backends: services with routes and no pages. `axum` is Rust and runs only on
/// the self-hosted target.
pub fn is_backend(framework: &str) -> bool {
    matches!(framework, "hono" | "axum")
}

/// Frameworks that render pages. A backend is not one of these.
fn renders_pages(framework: &str) -> bool {
    !framework.is_empty() && !is_backend(framework)
}

/// What is wrong with the declared apps, each problem with its reason. Empty when
/// nothing is declared.
pub fn problems(cfg: &Config, apps: &BTreeMap<String, App>) -> Vec<String> {
    let mut out = Vec::new();
    for (name, a) in apps {
        FRAMEWORK.check(name, &a.framework, &mut out);
        EDITOR.check(name, &a.editor, &mut out);
        for s in &a.shell {
            SHELL.check(name, s, &mut out);
        }
        API.check(name, &a.api, &mut out);
        ORM.check(name, &a.orm, &mut out);

        // An editor edits a site's files; a backend has none.
        if !a.editor.is_empty() && !renders_pages(&a.framework) && !a.framework.is_empty() {
            out.push(format!(
                "[apps.{name}] editor = \"{}\" on framework = \"{}\": an editor edits a \
                 site's content files, and a backend has none. Put the editor on the app \
                 that renders pages.",
                a.editor, a.framework
            ));
        }
        // A shell wraps a built web app.
        if !a.shell.is_empty() && is_backend(&a.framework) {
            out.push(format!(
                "[apps.{name}] shell = {:?} on framework = \"{}\": a shell wraps a built \
                 web app, and a backend is not one.",
                a.shell, a.framework
            ));
        }
        // An app that has its own backend does not name another.
        if !a.api.is_empty() && is_backend(&a.framework) {
            out.push(format!(
                "[apps.{name}] is a `{}` backend and also names api = \"{}\": an API names \
                 no API. Declare it on the app that calls it.",
                a.framework, a.api
            ));
        }
        // A Rust service has no Worker form: it is a container.
        if a.framework == "axum" && cfg.adapters.get("deploy") == Some("cloudflare") {
            out.push(format!(
                "[apps.{name}] framework = \"axum\" cannot deploy with [adapters] deploy = \
                 \"cloudflare\": a Rust service runs in a container, and a Worker is not one. \
                 Select deploy = \"compose\", or use framework = \"hono\" for this unit."
            ));
        }
        // An ORM is typed queries over a database; with none selected there is
        // nothing to query.
        if !a.orm.is_empty()
            && matches!(cfg.adapters.get("database"), None | Some("none") | Some(""))
        {
            out.push(format!(
                "[apps.{name}] orm = \"{}\" but `[adapters] database` is \"none\": an ORM is \
                 a layer over the `database` contract. Select a database first.",
                a.orm
            ));
        }
        // The deploy shape and the framework are one fact seen twice: say so
        // when they disagree.
        if name == "web" {
            let shape = cfg.deploy.shape.as_str();
            let want = match a.framework.as_str() {
                "next" => Some("nextjs"),
                "sveltekit" => Some("sveltekit"),
                "astro" => Some("astro"),
                "react-router" => Some("reactrouter"),
                "tanstack-start" => Some("tanstackstart"),
                _ => None,
            };
            if let Some(want) = want {
                if !shape.is_empty() && shape != want {
                    out.push(format!(
                        "[apps.web] framework = \"{}\" but [deploy] shape = \"{shape}\": the app \
                         deploys as \"{want}\". Set shape = \"{want}\", or change the framework.",
                        a.framework
                    ));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod mirror_tests {
    use super::*;

    fn app(dir: &str, framework: &str) -> Mirror {
        Mirror {
            dir: dir.into(),
            framework: framework.into(),
        }
    }

    #[test]
    fn outputs_map_into_each_app_by_kind() {
        let docs = app("docs", "astro");
        let blog = app("blog", "sveltekit");
        let shop = app("shop", "next");
        assert_eq!(
            mirror_path("apps/web/src/generated/messages.ts", "next", &docs).as_deref(),
            Some("apps/docs/src/generated/messages.ts")
        );
        assert_eq!(
            mirror_path("apps/web/public/robots.txt", "next", &blog).as_deref(),
            Some("apps/blog/static/robots.txt")
        );
        assert_eq!(
            mirror_path("apps/web/static/brand", "sveltekit", &docs).as_deref(),
            Some("apps/docs/public/brand")
        );
        assert_eq!(
            mirror_path("apps/web/src/app/tokens.css", "next", &shop).as_deref(),
            Some("apps/shop/src/app/tokens.css")
        );
        assert_eq!(
            mirror_path("apps/web/src/app/tokens.css", "next", &docs),
            None
        );
        assert_eq!(mirror_path("apps/web/wrangler.jsonc", "next", &shop), None);
        assert_eq!(mirror_path("design/tokens.json", "next", &shop), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(extra: &str) -> Config {
        toml::from_str(&format!(
            "[product]\nname = \"p\"\nversion = \"0.1.0\"\n{extra}"
        ))
        .unwrap()
    }

    fn check(extra: &str) -> Vec<String> {
        let c = cfg(extra);
        problems(&c, &c.apps)
    }

    #[test]
    fn nothing_declared_is_nothing_wrong() {
        assert!(check("").is_empty());
    }

    #[test]
    fn what_is_built_passes() {
        assert!(check(
            "[apps.web]\nframework = \"next\"\neditor = \"keystatic\"\nshell = [\"tauri\"]\n"
        )
        .is_empty());
        assert!(check("[apps.web]\nframework = \"sveltekit\"\neditor = \"tina\"\n").is_empty());
        assert!(check("[apps.web]\nframework = \"astro\"\neditor = \"pages\"\n").is_empty());
    }

    #[test]
    fn an_intended_choice_says_nothing_builds_it() {
        let p = check("[apps.web]\nframework = \"next\"\nshell = [\"electron\"]\n").join("\n");
        assert!(p.contains("intended choice that nothing builds yet"), "{p}");
        assert!(p.contains("Selectable today: tauri"), "{p}");
    }

    #[test]
    fn an_unknown_choice_lists_what_is_known() {
        let p = check("[apps.web]\nframework = \"rails\"\n").join("\n");
        assert!(p.contains("not a known choice"), "{p}");
        assert!(p.contains("planned: none"), "{p}");
    }

    #[test]
    fn a_combination_that_does_not_fit_fails_with_the_reason() {
        let table: [(&str, &str); 6] = [
            (
                "[apps.api]\nframework = \"axum\"\neditor = \"keystatic\"\n",
                "a backend has none",
            ),
            (
                "[adapters]\ndeploy = \"cloudflare\"\n[apps.api]\nframework = \"axum\"\n",
                "a Rust service runs in a container",
            ),
            (
                "[apps.api]\nframework = \"hono\"\neditor = \"keystatic\"\n",
                "a backend has none",
            ),
            (
                "[apps.api]\nframework = \"hono\"\nshell = [\"tauri\"]\n",
                "a backend is not one",
            ),
            (
                "[apps.api]\nframework = \"hono\"\napi = \"hono\"\n",
                "an API names no API",
            ),
            (
                "[apps.web]\nframework = \"next\"\norm = \"drizzle\"\n",
                "layer over the `database` contract",
            ),
        ];
        for (toml, reason) in table {
            let p = check(toml).join("\n");
            assert!(p.contains(reason), "{toml}\n→ {p}");
        }
    }

    #[test]
    fn an_orm_over_a_selected_database_is_fine() {
        let p = check(
            "[adapters]\ndatabase = \"d1\"\n[apps.api]\nframework = \"hono\"\norm = \"drizzle\"\n",
        );
        assert!(p.is_empty(), "{p:?}");
    }

    #[test]
    fn the_framework_and_the_deploy_shape_must_agree() {
        let p =
            check("[deploy]\nshape = \"sveltekit\"\n[apps.web]\nframework = \"next\"\n").join("\n");
        assert!(p.contains("the app deploys as \"nextjs\""), "{p}");
        assert!(
            check("[deploy]\nshape = \"nextjs\"\n[apps.web]\nframework = \"next\"\n").is_empty()
        );
        assert!(check("[apps.web]\nframework = \"next\"\n").is_empty());
    }
}

/// A named app that renders pages, beside the primary `apps/web/`: where the
/// product's derived facts are also written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mirror {
    pub dir: String,
    pub framework: String,
}

/// The framework of the app at `apps/<dir>/`, from its declaration or else from
/// the files that mark each framework.
pub fn framework_of(root: &std::path::Path, cfg: &Config, dir: &str) -> String {
    if let Some(app) = cfg.apps.get(dir).filter(|a| !a.framework.is_empty()) {
        return app.framework.clone();
    }
    let base = root.join("apps").join(dir);
    for (marker, framework) in [
        ("next.config.ts", "next"),
        ("next.config.mjs", "next"),
        ("svelte.config.js", "sveltekit"),
        ("astro.config.mjs", "astro"),
        ("react-router.config.ts", "react-router"),
        ("tsr.config.json", "tanstack-start"),
    ] {
        if base.join(marker).exists() {
            return framework.to_string();
        }
    }
    String::new()
}

/// Every named app that renders pages and exists on disk.
pub fn mirrors(root: &std::path::Path, cfg: &Config) -> Vec<Mirror> {
    cfg.apps
        .iter()
        .filter(|(dir, a)| dir.as_str() != "web" && renders_pages(&a.framework))
        .filter(|(dir, _)| root.join("apps").join(dir.as_str()).is_dir())
        .map(|(dir, a)| Mirror {
            dir: dir.clone(),
            framework: a.framework.clone(),
        })
        .collect()
}

fn public_dir(framework: &str) -> &'static str {
    if framework == "sveltekit" {
        "static/"
    } else {
        "public/"
    }
}

/// Where an output derived into `apps/web/` belongs in a named app, or `None`
/// when it does not apply there: generated modules always, public files in the
/// app's own public directory, anything framework-specific only in an app of
/// the same framework, and the deploy config never (deploying is per product).
pub fn mirror_path(out: &str, web_framework: &str, app: &Mirror) -> Option<String> {
    let rest = out.strip_prefix("apps/web/")?;
    if rest == "wrangler.jsonc" || rest == "wrangler.toml" {
        return None;
    }
    let to = |r: &str| Some(format!("apps/{}/{r}", app.dir));
    if rest.starts_with("src/generated/") {
        return to(rest);
    }
    if let Some(file) = rest.strip_prefix(public_dir(web_framework)) {
        return to(&format!("{}{file}", public_dir(&app.framework)));
    }
    if !web_framework.is_empty() && web_framework == app.framework {
        return to(rest);
    }
    None
}
