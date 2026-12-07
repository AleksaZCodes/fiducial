//! Response headers every web app must send, declared once.
//!
//! # Why this is a module and not a template default
//!
//! A template is a starting point. A product edits `next.config.ts` for its own
//! reasons, drops a header while doing it, and nothing notices — the page still
//! renders, the build still passes, and the gap is visible only to whoever
//! thinks to run `curl -I` against production. That is how
//! `fire.outreachnet.work` came to serve **no security headers at all** on
//! 2026-09-20: nothing was misconfigured, the capability template simply never
//! had them, and no gate existed to say so.
//!
//! So the set lives here, in one place that two things read:
//!
//! - **The capability templates** apply it, each in its framework's idiom — a
//!   `headers()` function in Next, a `handle` hook in SvelteKit, a `fetch`
//!   wrapper in a Worker. One fact, several derivations.
//! - **`fid doctor`** verifies a product still sends it. That is the half that
//!   makes this an *ensure* rather than a default.
//!
//! Both reading the same list is the point: a checker with its own copy of the
//! expected headers is a second declaration, and the two drift the first time
//! one is updated alone.
//!
//! # Why the check reads the repository, not the network
//!
//! `fid` makes no network calls (see `commands/advise.rs` for the same boundary),
//! and a gate that probes production cannot run in CI before a deploy, cannot
//! run offline, and answers about whatever is deployed rather than what is about
//! to be. So this checks the **declaration**. A declaration that is present and
//! wrong is still possible; a declaration that is absent is the failure that
//! actually happened.

/// One header, why it exists, and how to recognise it in a config file.
pub struct SecurityHeader {
    /// Canonical header name, as sent.
    pub name: &'static str,
    /// What it stops. Printed by `fid doctor` when it is missing, because a
    /// finding that does not say what it protects gets waived.
    pub protects: &'static str,
    /// Whether a web app is *required* to send it.
    ///
    /// `Content-Security-Policy` is required; a strict `script-src` is not yet,
    /// because Next.js needs nonce middleware before `'unsafe-inline'` can go.
    /// Recording that as a level rather than omitting the header keeps the debt
    /// visible — see `docs/specs/2026-09-20-hsts-preload.md`.
    pub required: bool,
    /// The value sent. The one place it is written: every framework's file and
    /// the self-hosted Caddyfile are derived from it (`render`, `headers`).
    ///
    /// For `Strict-Transport-Security` this is the value *without* `preload`,
    /// which is a declared choice (`[security] hsts_preload`), not a default:
    /// see [`headers`].
    pub value: &'static str,
}

/// The canonical set. Ordered as a reader would want them explained, not
/// alphabetically — `fid doctor` prints them in this order.
pub static SECURITY_HEADERS: &[SecurityHeader] = &[
    SecurityHeader {
        name: "Strict-Transport-Security",
        protects: "a downgrade attack on a returning visitor. Needs max-age >= 1 year \
             and includeSubDomains to be preload-eligible",
        required: true,
        value: "max-age=63072000; includeSubDomains",
    },
    SecurityHeader {
        name: "Content-Security-Policy",
        protects: "injected <base> re-rooting every relative URL, a planted form \
             posting credentials off-site, plugin embedding, and framing",
        required: true,
        value: "default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob: https:; font-src 'self' data:; connect-src 'self'; media-src 'self' https:; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'; upgrade-insecure-requests",
    },
    SecurityHeader {
        name: "X-Content-Type-Options",
        protects: "an upload served back as text/html because its bytes looked like markup",
        required: true,
        value: "nosniff",
    },
    SecurityHeader {
        name: "Referrer-Policy",
        protects: "leaking full paths cross-site, and any referrer over plain HTTP",
        required: true,
        value: "strict-origin-when-cross-origin",
    },
    SecurityHeader {
        name: "X-Frame-Options",
        protects: "clickjacking in a browser too old for CSP frame-ancestors, which is \
             why both are sent",
        required: true,
        value: "DENY",
    },
    SecurityHeader {
        name: "Permissions-Policy",
        protects: "capabilities a content site never needs — camera, microphone, \
             geolocation, payment, usb",
        required: true,
        value: "accelerometer=(), camera=(), geolocation=(), gyroscope=(), magnetometer=(), microphone=(), payment=(), usb=()",
    },
    SecurityHeader {
        name: "Cross-Origin-Opener-Policy",
        protects: "a popup reaching back through window.opener",
        required: true,
        value: "same-origin",
    },
];

// ── Derived forms ────────────────────────────────────────────────────────────

/// The headers to send, as `(name, value)`, in the canonical order.
///
/// `hsts_preload` is the one real choice. `preload` only *declares willingness*:
/// the site must still be submitted at hstspreload.org, and that is a
/// deliberate, slow-to-undo step (removal takes months and browsers keep the
/// pin until they next update, so a subdomain that later needs plain HTTP is
/// unreachable in the meantime — `docs/specs/2026-09-20-hsts-preload.md`). So it
/// is off unless a product declares it, and `fid derive` is where it is written.
pub fn headers(hsts_preload: bool) -> Vec<(&'static str, String)> {
    headers_for(hsts_preload, None)
}

pub fn headers_for(
    hsts_preload: bool,
    policy: Option<&crate::address::policy::Policy>,
) -> Vec<(&'static str, String)> {
    SECURITY_HEADERS
        .iter()
        .map(|h| {
            let mut v = h.value.to_string();
            if hsts_preload && h.name == "Strict-Transport-Security" {
                v.push_str("; preload");
            }
            if let Some(p) = policy {
                match h.name {
                    "Content-Security-Policy" => {
                        if !p.connect_src.is_empty() {
                            v = v.replace(
                                "connect-src 'self'",
                                &format!("connect-src 'self' {}", p.connect_src.join(" ")),
                            );
                        }
                        if !p.frame_ancestors.is_empty() {
                            v = v.replace(
                                "frame-ancestors 'none'",
                                &format!("frame-ancestors {}", p.frame_ancestors.join(" ")),
                            );
                        }
                    }
                    "X-Frame-Options" if !p.frame_ancestors.is_empty() => {
                        v = "SAMEORIGIN".to_string();
                    }
                    _ => {}
                }
            }
            (h.name, v)
        })
        .collect()
}

/// The file forms the headers are derived into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// Cloudflare's `_headers` file, read by Workers Static Assets from the
    /// build output (an Astro static site has no server to set headers).
    HeadersFile,
    /// `export const responseHeaders = [["Name", "value"], …]`, read by a Worker
    /// entry that sets them on every response (React Router, TanStack Start).
    TsPairs,
    /// `export const securityHeaders = [{ key, value }, …]`, the shape Next.js's
    /// `headers()` takes.
    TsObjects,
}

impl Format {
    pub fn parse(name: &str) -> Option<Format> {
        match name {
            "headers-file" => Some(Format::HeadersFile),
            "ts-pairs" => Some(Format::TsPairs),
            "ts-objects" => Some(Format::TsObjects),
            _ => None,
        }
    }

    pub const NAMES: &'static str = "headers-file, ts-pairs, ts-objects";
}

const DERIVED: &str = "Derived by fid-security from [security] in fiducial.toml — do not edit.\n\
The values are one table in the platform (security.rs), so this file, the other \
frameworks' and the self-hosted Caddyfile cannot disagree.";

/// Development-only framing. A workbench previews a product in a frame, and the
/// production headers (`frame-ancestors 'none'`, `X-Frame-Options: DENY`) forbid
/// exactly that. The relaxation is generated here, once, from the same table, so
/// no framework restates it. It takes a plain list of origins or `'self'`, and
/// anything else (a `;`, a `,`, a newline) leaves the headers untouched, so the
/// value cannot inject a directive or a header. A consumer passes it only when
/// its dev server is running, so a production build never reads it.
const FRAME_ANCESTORS_PATTERN: &str = r"/^(?:'self'|https?:\/\/[A-Za-z0-9.*:\[\]-]+)(?: (?:'self'|https?:\/\/[A-Za-z0-9.*:\[\]-]+))*$/";

const FRAMED_BY_OBJECTS: &str = concat!(
    "\n/** Development only: allow these origins to frame the page. Anything that is not a plain\n",
    " * list of origins leaves the production headers as they are. */\n",
    "export function framedBy(ancestors: string | undefined): typeof securityHeaders {\n",
    "  if (!ancestors || !FRAME_ANCESTORS.test(ancestors)) return securityHeaders;\n",
    "  return securityHeaders\n",
    "    .filter((h) => h.key !== \"X-Frame-Options\")\n",
    "    .map((h) =>\n",
    "      h.key === \"Content-Security-Policy\"\n",
    "        ? { ...h, value: h.value.replace(\"frame-ancestors 'none'\", `frame-ancestors ${ancestors}`) }\n",
    "        : h,\n",
    "    );\n",
    "}\n",
);

const FRAMED_BY_PAIRS: &str = concat!(
    "\n/** Development only: allow these origins to frame the page. Anything that is not a plain\n",
    " * list of origins leaves the production headers as they are. */\n",
    "export function framedBy(ancestors: string | undefined): typeof responseHeaders {\n",
    "  if (!ancestors || !FRAME_ANCESTORS.test(ancestors)) return responseHeaders;\n",
    "  return responseHeaders\n",
    "    .filter(([name]) => name !== \"X-Frame-Options\")\n",
    "    .map(([name, value]) =>\n",
    "      name === \"Content-Security-Policy\"\n",
    "        ? ([name, value.replace(\"frame-ancestors 'none'\", `frame-ancestors ${ancestors}`)] as const)\n",
    "        : ([name, value] as const),\n",
    "    );\n",
    "}\n",
);

/// The text of one derived file.
pub fn render(format: Format, hsts_preload: bool) -> String {
    render_for(format, hsts_preload, None)
}

pub fn render_for(
    format: Format,
    hsts_preload: bool,
    policy: Option<&crate::address::policy::Policy>,
) -> String {
    let headers = headers_for(hsts_preload, policy);
    let note = |prefix: &str| {
        DERIVED
            .lines()
            .map(|l| format!("{prefix} {l}\n"))
            .collect::<String>()
    };
    let q = |v: &str| format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\""));
    match format {
        Format::HeadersFile => {
            let mut s = note("#");
            s.push_str("/*\n");
            for (k, v) in &headers {
                s.push_str(&format!("  {k}: {v}\n"));
            }
            s
        }
        Format::TsPairs => {
            let mut s = note("//");
            s.push_str(&format!(
                "\nconst FRAME_ANCESTORS = {FRAME_ANCESTORS_PATTERN};\n"
            ));
            s.push_str(
                "\nexport const responseHeaders: ReadonlyArray<readonly [string, string]> = [\n",
            );
            for (k, v) in &headers {
                s.push_str(&format!("  [{}, {}],\n", q(k), q(v)));
            }
            s.push_str("];\n");
            s.push_str(FRAMED_BY_PAIRS);
            s
        }
        Format::TsObjects => {
            let mut s = note("//");
            s.push_str(&format!(
                "\nconst FRAME_ANCESTORS = {FRAME_ANCESTORS_PATTERN};\n"
            ));
            s.push_str("\nexport const securityHeaders = [\n");
            for (k, v) in &headers {
                s.push_str(&format!("  {{ key: {}, value: {} }},\n", q(k), q(v)));
            }
            s.push_str("];\n");
            s.push_str(FRAMED_BY_OBJECTS);
            s
        }
    }
}

/// Where a framework declares its response headers.
///
/// Each entry is the file `fid doctor` reads for a product that has that app
/// shape. A framework absent from this list is a framework whose headers nothing
/// checks, which is worth being explicit about rather than silently true.
pub struct WebAppShape {
    /// Human name, for the doctor line.
    pub name: &'static str,
    /// Path relative to the product root.
    pub config: &'static str,
    /// Present only when this shape is actually installed.
    pub marker: &'static str,
    /// Other files that may legitimately carry some of the headers.
    ///
    /// A framework sometimes owns a header itself, and owning it is better
    /// than restating it: a header declared where the framework can complete
    /// it beats the same header hand-written where the framework cannot. The
    /// check reads these alongside `config` so doing the correct thing does
    /// not fail the gate — see the SvelteKit entry for the case this exists
    /// for.
    pub also: &'static [&'static str],
}

pub static WEB_APP_SHAPES: &[WebAppShape] = &[
    WebAppShape {
        name: "Next.js",
        config: "apps/web/next.config.ts",
        marker: "apps/web/next.config.ts",
        also: &[],
    },
    WebAppShape {
        name: "SvelteKit",
        config: "apps/web/src/hooks.server.ts",
        marker: "apps/web/svelte.config.js",
        // `svelte.config.js` counts too, and for CSP it is the **right**
        // place rather than an alternative one.
        //
        // SvelteKit boots the client from an inline `<script>` it generates.
        // A `Content-Security-Policy` written by hand in `hooks.server.ts`
        // cannot know that script's hash, so `script-src 'self'` blocks it and
        // the app never hydrates — SSR output still looks perfect, and every
        // interactive component is silently dead. That shipped: a countdown
        // frozen at 00:00:00 and a language picker that would not open, on a
        // product whose build, typecheck and this very check were all green.
        //
        // `kit.csp` in `svelte.config.js` is the declaration SvelteKit can
        // derive the hashes into. Looking here as well is what lets a product
        // do the correct thing without failing the gate for it.
        also: &["apps/web/svelte.config.js"],
    },
    WebAppShape {
        name: "Astro",
        // A static site has no server to set headers, so they are a file the
        // static-assets host reads from the build output.
        config: "apps/web/public/_headers",
        marker: "apps/web/astro.config.mjs",
        also: &[],
    },
    WebAppShape {
        name: "React Router",
        // The Worker sets the headers (`workers/app.ts`) from this module.
        config: "apps/web/app/security.generated.ts",
        marker: "apps/web/react-router.config.ts",
        also: &[],
    },
    WebAppShape {
        name: "TanStack Start",
        // The server entry sets the headers from this module.
        config: "apps/web/src/security.generated.ts",
        marker: "apps/web/tsr.config.json",
        also: &[],
    },
    WebAppShape {
        name: "Cloudflare Worker",
        config: "src/index.ts",
        marker: "wrangler.jsonc",
        also: &[],
    },
];

/// The required headers a config file does not mention.
///
/// Matched by name, case-insensitively, anywhere in the file. That is a coarse
/// test on purpose: parsing TypeScript to prove a header reaches a response
/// would be a compiler, and the failure this catches is the header being *absent
/// entirely*, which a name search answers exactly. A product that imports the
/// shared `securityHeaders` constant satisfies it by naming the headers in the
/// file it imports from — so the check also accepts an import of that symbol.
pub fn missing_headers(config_source: &str) -> Vec<&'static SecurityHeader> {
    let haystack = config_source.to_ascii_lowercase();

    // A product extending the platform constant is compliant without naming
    // every header itself — that is the escape hatch working, not a gap.
    if haystack.contains("securityheaders") {
        return Vec::new();
    }

    SECURITY_HEADERS
        .iter()
        .filter(|h| h.required && !haystack.contains(&h.name.to_ascii_lowercase()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_config_with_nothing_is_missing_everything_required() {
        let missing = missing_headers("export default { reactStrictMode: true };");
        assert_eq!(
            missing.len(),
            SECURITY_HEADERS.iter().filter(|h| h.required).count()
        );
    }

    #[test]
    fn importing_the_shared_constant_satisfies_the_check() {
        // The escape hatch: extend rather than restate. A product doing this is
        // compliant, and a check that failed it would push products to copy the
        // list — which is the duplication this module exists to prevent.
        let src = r#"import { securityHeaders } from "./security";"#;
        assert!(missing_headers(src).is_empty());
    }

    #[test]
    fn naming_every_header_inline_also_satisfies_it() {
        let mut src = String::new();
        for h in SECURITY_HEADERS.iter().filter(|h| h.required) {
            src.push_str(h.name);
            src.push('\n');
        }
        assert!(missing_headers(&src).is_empty());
    }

    #[test]
    fn one_absent_header_is_reported_by_name() {
        let mut src = String::new();
        for h in SECURITY_HEADERS.iter().filter(|h| h.required) {
            if h.name == "Referrer-Policy" {
                continue;
            }
            src.push_str(h.name);
            src.push('\n');
        }
        let missing = missing_headers(&src);
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].name, "Referrer-Policy");
    }

    #[test]
    fn matching_ignores_case_as_http_does() {
        let mut src = String::new();
        for h in SECURITY_HEADERS.iter().filter(|h| h.required) {
            src.push_str(&h.name.to_ascii_lowercase());
            src.push('\n');
        }
        assert!(missing_headers(&src).is_empty());
    }

    #[test]
    fn every_header_says_what_it_protects() {
        // A finding without a consequence gets waived, so the text is required
        // rather than optional.
        for h in SECURITY_HEADERS {
            assert!(h.protects.len() > 20, "{} has no rationale", h.name);
        }
    }

    #[test]
    fn every_derived_form_carries_every_header_with_the_same_value() {
        for preload in [false, true] {
            let want = headers(preload);
            let file = render(Format::HeadersFile, preload);
            let pairs = render(Format::TsPairs, preload);
            let objects = render(Format::TsObjects, preload);
            for (k, v) in &want {
                assert!(
                    file.contains(&format!("{k}: {v}")),
                    "headers-file lacks {k}"
                );
                assert!(
                    pairs.contains(&format!("\"{k}\", \"{v}\"")),
                    "ts-pairs lacks {k}"
                );
                assert!(
                    objects.contains(&format!("key: \"{k}\", value: \"{v}\"")),
                    "ts-objects lacks {k}"
                );
            }
        }
    }

    #[test]
    fn preload_is_a_declared_choice_and_only_on_hsts() {
        let off = headers(false);
        let on = headers(true);
        let hsts = |h: &[(&str, String)]| {
            h.iter()
                .find(|(k, _)| *k == "Strict-Transport-Security")
                .unwrap()
                .1
                .clone()
        };
        assert!(!hsts(&off).contains("preload"));
        assert!(hsts(&on).ends_with("; preload"));
        // Nothing else changes.
        assert_eq!(
            off.iter()
                .filter(|(k, _)| *k != "Strict-Transport-Security")
                .collect::<Vec<_>>(),
            on.iter()
                .filter(|(k, _)| *k != "Strict-Transport-Security")
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn what_the_doctor_requires_is_what_is_derived() {
        for h in SECURITY_HEADERS.iter().filter(|h| h.required) {
            assert!(!h.value.is_empty(), "{} has no value to derive", h.name);
        }
        let out = render(Format::TsPairs, false);
        assert!(
            missing_headers(&out).is_empty(),
            "a derived file fails the doctor's own check"
        );
    }

    #[test]
    fn a_dev_server_can_let_a_workbench_frame_it_and_nothing_can_inject() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("objects.ts"),
            render(Format::TsObjects, false),
        )
        .unwrap();
        std::fs::write(dir.path().join("pairs.ts"), render(Format::TsPairs, false)).unwrap();
        std::fs::write(
            dir.path().join("run.mjs"),
            r#"
import { securityHeaders, framedBy } from "./objects.ts";
import { responseHeaders, framedBy as framedPairs } from "./pairs.ts";
const csp = (list) => list.find((h) => h.key === "Content-Security-Policy").value;
const out = {};
out.untouched = framedBy(undefined) === securityHeaders && framedBy("") === securityHeaders;
const framed = framedBy("http://127.0.0.1:7777 https://studio.example.com");
out.csp = csp(framed);
out.noXfo = !framed.some((h) => h.key === "X-Frame-Options");
out.prodXfo = securityHeaders.some((h) => h.key === "X-Frame-Options");
out.rejected = ["'self'; script-src *", "http://a.com, https://b.com", "http://a.com\r\nSet-Cookie: x=1", "javascript:alert(1)", "*"].map((v) => framedBy(v) === securityHeaders);
const pairs = framedPairs("http://localhost:7777");
out.pairsCsp = pairs.find(([n]) => n === "Content-Security-Policy")[1];
out.pairsNoXfo = !pairs.some(([n]) => n === "X-Frame-Options");
out.pairsRejected = framedPairs("a b; c") === responseHeaders;
out.sameLength = framed.length === securityHeaders.length - 1;
console.log(JSON.stringify(out));
"#,
        )
        .unwrap();
        let ran = std::process::Command::new("node")
            .args(["--experimental-strip-types", "--no-warnings", "run.mjs"])
            .current_dir(dir.path())
            .output()
            .expect("node runs the derived TypeScript");
        assert!(
            ran.status.success(),
            "{}",
            String::from_utf8_lossy(&ran.stderr)
        );
        let v: serde_json::Value = serde_json::from_slice(&ran.stdout).unwrap();
        assert_eq!(v["untouched"], true);
        assert_eq!(v["noXfo"], true);
        assert_eq!(
            v["prodXfo"], true,
            "the production set still forbids framing"
        );
        assert_eq!(v["pairsNoXfo"], true);
        assert_eq!(v["pairsRejected"], true);
        assert_eq!(v["sameLength"], true);
        assert!(v["csp"]
            .as_str()
            .unwrap()
            .contains("frame-ancestors http://127.0.0.1:7777 https://studio.example.com;"));
        assert!(!v["csp"]
            .as_str()
            .unwrap()
            .contains("frame-ancestors 'none'"));
        assert!(v["pairsCsp"]
            .as_str()
            .unwrap()
            .contains("frame-ancestors http://localhost:7777;"));
        assert_eq!(
            v["rejected"],
            serde_json::json!([true, true, true, true, true])
        );
    }
}
