//! Pure rendering: `[brand]` in, static text out.
//!
//! The `fid-brand` executor in `commands/derive.rs` owns the I/O — reading
//! `fiducial.toml` and writing outputs. Everything here is a pure function of
//! the declared facts, so it is testable without a scaffolded product, the
//! same split `i18n.rs` uses for catalog comparison and codegen.

/// Up to two initials from a trading name, uppercased.
///
/// `"Acme Robotics"` → `"AR"`, `"acme"` → `"A"`. A name with no alphabetic
/// character at all — every field here is already validated non-empty by
/// `Brand::validate`, but a name of pure punctuation is not impossible —
/// falls back to `"?"` rather than emitting an empty `<text>` a reader would
/// see as a blank favicon.
pub fn initials(trading_name: &str) -> String {
    let letters: String = trading_name
        .split_whitespace()
        .filter_map(|word| word.chars().find(|c| c.is_alphanumeric()))
        .take(2)
        .flat_map(|c| c.to_uppercase())
        .collect();
    if letters.is_empty() {
        "?".to_string()
    } else {
        letters
    }
}

/// A minimal, scalable favicon: a rounded square in the primary colour with
/// the trading name's initials in the background colour.
///
/// SVG rather than a rasterized format — every modern browser accepts an SVG
/// favicon, and it costs no image-rendering dependency to generate one, since
/// it is text the whole way down. A PNG/ICO fallback is real future work, not
/// something this function pretends to do.
pub fn render_favicon_svg(
    trading_name: &str,
    primary_color: &str,
    background_color: &str,
) -> String {
    let mark = initials(trading_name);
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 64 64\">\n  \
         <rect width=\"64\" height=\"64\" rx=\"14\" fill=\"{primary_color}\"/>\n  \
         <text x=\"32\" y=\"43\" text-anchor=\"middle\" \
         font-family=\"system-ui, -apple-system, sans-serif\" font-size=\"28\" \
         font-weight=\"700\" fill=\"{background_color}\">{mark}</text>\n\
         </svg>\n"
    )
}

/// `site.webmanifest` pointing at the generated favicon.
///
/// `short_name` is what a phone prints under a home-screen icon, in roughly
/// twelve characters. It used to be a second copy of `trading_name`, which
/// makes the field do nothing — the launcher truncates and the product gets
/// "Fire Outrea…". `[brand] short_name` overrides it; falling back to the
/// trading name is right for the many products whose name is already short.
pub fn render_manifest(
    trading_name: &str,
    short_name: &str,
    primary_color: &str,
    background_color: &str,
) -> String {
    format!(
        "{{\n  \
         \"name\": \"{trading_name}\",\n  \
         \"short_name\": \"{short_name}\",\n  \
         \"icons\": [\n    \
         {{ \"src\": \"/favicon.svg\", \"sizes\": \"any\", \"type\": \"image/svg+xml\" }}\n  \
         ],\n  \
         \"theme_color\": \"{primary_color}\",\n  \
         \"background_color\": \"{background_color}\",\n  \
         \"display\": \"standalone\"\n\
         }}\n"
    )
}

/// `robots.txt` allowing everything and pointing at the sitemap, or, for a site
/// that is not to be indexed, disallowing everything and naming no sitemap.
pub fn render_robots(domain: &str, indexable: bool) -> String {
    if !indexable {
        return "User-agent: *\nDisallow: /\n".to_string();
    }
    format!("User-agent: *\nAllow: /\n\nSitemap: https://{domain}/sitemap.xml\n")
}

/// `sitemap.xml` with a single entry for the domain root.
///
/// A product's real route list is a fact this pipeline is not given — that is
/// a router's declaration, not the brand's — so this seeds the one URL every
/// site has and is deliberately easy to extend by hand until routes become
/// their own declaration.
pub fn render_sitemap(domain: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n  \
         <url>\n    <loc>https://{domain}/</loc>\n  </url>\n\
         </urlset>\n"
    )
}

/// The brand facts, as a TypeScript module the application can import.
///
/// ## Why this output exists
///
/// Every other output of this pipeline is an artifact a *crawler* reads:
/// `robots.txt`, `sitemap.xml`, the manifest, the JSON-LD. None of them is
/// importable by the application, so the moment application code needs the
/// domain — for `metadataBase`, a canonical URL, an absolute OG image, an
/// email link — there is nowhere to get it and it gets retyped.
///
/// It gets retyped into exactly one line, which is what makes it dangerous.
/// The duplicate is invisible in review, and it is discovered the day the
/// domain changes and the sitemap, the manifest and the legal pages all move
/// while the canonical URL and the OG tags quietly keep pointing at the old
/// host. Nothing fails. The product just advertises the wrong origin.
///
/// So the brand declaration derives a module too, and application code imports
/// it. That is principle 1 applied to the one fact every web product needs in
/// both worlds at once.
/// Takes the declaration itself rather than its fields one by one. The
/// parameter list had reached eight and every new brand fact made it longer,
/// with the call site matching them up positionally — which is the shape of
/// bug where two `&str` arguments swap places and everything still compiles.
/// `Brand` is a plain struct, so this stays testable without a scaffolded
/// product, which is the property the split was for.
pub fn render_brand_ts(brand: &crate::config::Brand) -> String {
    let legal_name = &brand.legal_name;
    let trading_name = &brand.trading_name;
    let short_name = brand.short_name.as_deref().unwrap_or(&brand.trading_name);
    let domain = &brand.domain;
    let contact_email = &brand.contact_email;
    let primary_color = brand.primary_color();
    let background_color = brand.background_color();
    let platform_credit = brand.platform_credit;

    // Built line by line rather than as one continued string literal. A
    // multi-line literal with `\` continuations carries this file's own
    // indentation into the generated output unless every continuation is
    // exactly right, and the failure is silent — the module still compiles,
    // it is just indented like a quote block. Lines and a join cannot do that.
    let lines = [
        "// Generated by `fid derive` from [brand] in fiducial.toml. Do not edit.".to_string(),
        "//".to_string(),
        "// The domain lives in exactly one place and this is its derivation, not a".to_string(),
        "// second copy of it. Import from here rather than writing an origin into".to_string(),
        "// application code: the same value is already feeding robots.txt,".to_string(),
        "// sitemap.xml, site.webmanifest, organization.jsonld and every legal page,".to_string(),
        "// and a hand-typed origin is the one that will be missed when it changes.".to_string(),
        String::new(),
        format!("export const legalName = {legal_name:?} as const"),
        format!("export const tradingName = {trading_name:?} as const"),
        format!("export const shortName = {short_name:?} as const"),
        format!("export const domain = {domain:?} as const"),
        format!("export const contactEmail = {contact_email:?} as const"),
        format!("export const primaryColor = {primary_color:?} as const"),
        format!("export const backgroundColor = {background_color:?} as const"),
        String::new(),
        "/**".to_string(),
        " * Whether this product's footer credits the platform it was built on.".to_string(),
        " *".to_string(),
        " * Declared by `[brand] platform_credit` and false unless a product".to_string(),
        " * turns it on. A layout reads this constant; it does not keep a local".to_string(),
        " * one of its own, which is what every framework template here does.".to_string(),
        " */".to_string(),
        format!("export const platformCredit = {platform_credit} as const"),
        String::new(),
        "/** Declared by `[brand] indexable`; a layout turns it into `robots` metadata. */"
            .to_string(),
        format!("export const indexable = {} as const", !brand.noindex),
        String::new(),
        "/** The canonical origin, scheme included. */".to_string(),
        "export const siteUrl = `https://${domain}` as const".to_string(),
        String::new(),
        "/** An absolute URL for a root-relative path. */".to_string(),
        "export const absoluteUrl = (path: string): string =>".to_string(),
        "  new URL(path, siteUrl).toString()".to_string(),
    ];
    format!("{}\n", lines.join("\n"))
}

/// A `schema.org` `Organization` record, as JSON-LD.
///
/// Written as a plain `.jsonld` file rather than inlined into a
/// `<script type=\"application/ld+json\">` tag — templating that tag is the
/// web framework's job, and differs between Next.js and SvelteKit. This is
/// the declaration's derivation; wiring it into a page is one `<script>` tag
/// reading this file.
pub fn render_jsonld(
    legal_name: &str,
    trading_name: &str,
    domain: &str,
    contact_email: &str,
) -> String {
    format!(
        "{{\n  \
         \"@context\": \"https://schema.org\",\n  \
         \"@type\": \"Organization\",\n  \
         \"name\": \"{legal_name}\",\n  \
         \"alternateName\": \"{trading_name}\",\n  \
         \"url\": \"https://{domain}\",\n  \
         \"email\": \"{contact_email}\"\n\
         }}\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initials_take_the_first_letter_of_up_to_two_words() {
        assert_eq!(initials("Acme Robotics"), "AR");
        assert_eq!(initials("acme"), "A");
        assert_eq!(initials("Acme Robotics Corp"), "AR");
    }

    #[test]
    fn initials_never_produce_an_empty_mark() {
        assert_eq!(initials("   "), "?");
        assert_eq!(initials("!!!"), "?");
    }

    #[test]
    fn favicon_embeds_the_initials_and_both_colours() {
        let svg = render_favicon_svg("Acme Robotics", "#0EA5E9", "#0B1120");
        assert!(svg.contains("<svg"));
        assert!(svg.contains("AR"));
        assert!(svg.contains("#0EA5E9"));
        assert!(svg.contains("#0B1120"));
    }

    #[test]
    fn manifest_is_valid_json_pointing_at_the_favicon() {
        let manifest = render_manifest("Acme", "Acme", "#0EA5E9", "#0B1120");
        let value: serde_json::Value = serde_json::from_str(&manifest).expect("valid JSON");
        assert_eq!(value["name"], "Acme");
        assert_eq!(value["icons"][0]["src"], "/favicon.svg");
    }

    #[test]
    fn short_name_is_its_own_fact_not_a_copy_of_the_long_one() {
        // `short_name` is what a launcher prints under an icon, in about twelve
        // characters. It used to be a second copy of the trading name, which
        // makes the field do nothing but truncate.
        let manifest = render_manifest("Acme Instruments", "ACME", "#b85207", "#110a07");
        let value: serde_json::Value = serde_json::from_str(&manifest).expect("valid JSON");
        assert_eq!(value["name"], "Acme Instruments");
        assert_eq!(value["short_name"], "ACME");
    }

    #[test]
    fn robots_points_at_the_declared_domains_sitemap() {
        let robots = render_robots("example.com", true);
        assert!(robots.contains("Sitemap: https://example.com/sitemap.xml"));
    }

    #[test]
    fn a_site_that_is_not_indexable_disallows_everything_and_names_no_sitemap() {
        let robots = render_robots("example.com", false);
        assert!(robots.contains("Disallow: /") && !robots.contains("Sitemap"));
    }

    #[test]
    fn sitemap_is_well_formed_xml_for_the_domain_root() {
        let sitemap = render_sitemap("example.com");
        assert!(sitemap.starts_with("<?xml"));
        assert!(sitemap.contains("<loc>https://example.com/</loc>"));
    }

    #[test]
    fn jsonld_is_valid_json_with_the_organization_type() {
        let jsonld = render_jsonld("Example LLC", "Example", "example.com", "hello@example.com");
        let value: serde_json::Value = serde_json::from_str(&jsonld).expect("valid JSON");
        assert_eq!(value["@type"], "Organization");
        assert_eq!(value["name"], "Example LLC");
        assert_eq!(value["email"], "hello@example.com");
    }
}
