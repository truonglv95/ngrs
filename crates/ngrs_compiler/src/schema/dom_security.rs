//! Port of `@angular/compiler/src/schema/dom_security_schema.ts` and
//! `@angular/compiler/src/schema/trusted_types_sinks.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/schema/dom_security_schema.ts`
//! Reference: `_submodules/angular/packages/compiler/src/schema/trusted_types_sinks.ts`

use std::sync::OnceLock;

use rustc_hash::{FxHashMap, FxHashSet};

use super::security_context::SecurityContext;

pub const SVG_NAMESPACE: &str = "svg";
pub const MATH_ML_NAMESPACE: &str = "math";
const NO_NAMESPACE: &str = "";
const MATCH_ALL_ELEMENTS: &str = "*";

/// A security schema mapping property or attribute names to namespaces,
/// tag names, and finally their corresponding [`SecurityContext`].
///
/// - The first level keys are lowercase property or attribute names (e.g., `"href"`, `"srcdoc"`).
/// - The second level keys are lowercase namespaces (e.g., `""` for HTML/default, `"svg"`, `"math"`).
/// - The third level keys are lowercase tag names (e.g., `"a"`, `"iframe"`, or `"*"` for all elements)
///   mapping to the appropriate [`SecurityContext`] value.
pub type SecuritySchema = FxHashMap<String, FxHashMap<String, FxHashMap<String, SecurityContext>>>;

static SECURITY_SCHEMA_CACHE: OnceLock<SecuritySchema> = OnceLock::new();
static TRUSTED_TYPES_SINKS_CACHE: OnceLock<FxHashSet<&'static str>> = OnceLock::new();

/// Returns the cached DOM security schema mapping.
#[allow(non_snake_case)]
pub fn SECURITY_SCHEMA() -> &'static SecuritySchema {
    security_schema()
}

/// Returns the cached DOM security schema mapping.
pub fn security_schema() -> &'static SecuritySchema {
    SECURITY_SCHEMA_CACHE.get_or_init(|| {
        let mut schema = SecuritySchema::default();

        // Case is insignificant below, all element and attribute names are lower-cased for lookup.
        register_context(
            &mut schema,
            SecurityContext::Html,
            None,
            &[("iframe", &["srcdoc"]), ("*", &["innerHTML", "outerHTML"])],
        );
        register_context(
            &mut schema,
            SecurityContext::Style,
            None,
            &[("*", &["style"])],
        );
        // NB: no SCRIPT contexts here, they are never allowed due to the parser stripping them.
        register_context(
            &mut schema,
            SecurityContext::Url,
            None,
            &[
                ("*", &["formAction"]),
                ("area", &["href"]),
                ("a", &["href", "xlink:href"]),
                ("form", &["action"]),
            ],
        );

        register_context(
            &mut schema,
            SecurityContext::Url,
            Some(MATH_ML_NAMESPACE),
            &[("*", &["href", "xlink:href"])],
        );

        register_context(
            &mut schema,
            SecurityContext::ResourceUrl,
            None,
            &[
                ("base", &["href"]),
                ("embed", &["src"]),
                ("frame", &["src"]),
                ("iframe", &["src"]),
                ("link", &["href"]),
                ("object", &["codebase", "data"]),
            ],
        );

        register_context(
            &mut schema,
            SecurityContext::Url,
            Some(SVG_NAMESPACE),
            &[("a", &["href", "xlink:href"])],
        );

        // Keep this in sync with SECURITY_SENSITIVE_ELEMENTS in packages/core/src/sanitization/sanitization.ts
        // These are unsafe as `attributeName` can be `href` or `xlink:href`
        register_context(
            &mut schema,
            SecurityContext::AttributeNoBinding,
            Some(SVG_NAMESPACE),
            &[
                ("animate", &["attributeName", "values", "to", "from"]),
                ("set", &["to", "attributeName"]),
                ("animateMotion", &["attributeName"]),
                ("animateTransform", &["attributeName"]),
            ],
        );

        register_context(
            &mut schema,
            SecurityContext::AttributeNoBinding,
            None,
            &[
                (
                    "unknown",
                    &[
                        "attributeName",
                        "values",
                        "to",
                        "from",
                        "sandbox",
                        "allow",
                        "allowFullscreen",
                        "referrerPolicy",
                        "csp",
                        "fetchPriority",
                        "credentialless",
                    ],
                ),
                (
                    "iframe",
                    &[
                        "sandbox",
                        "allow",
                        "allowFullscreen",
                        "referrerPolicy",
                        "csp",
                        "fetchPriority",
                        "credentialless",
                    ],
                ),
            ],
        );

        schema
    })
}

fn register_context(
    schema: &mut SecuritySchema,
    ctx: SecurityContext,
    namespace: Option<&str>,
    specs: &[(&str, &[&str])],
) {
    let ns_key = namespace.unwrap_or(NO_NAMESPACE);
    for &(element, attribute_names) in specs {
        let tag_name = element.to_ascii_lowercase();
        for &attr in attribute_names {
            let attr_lower = attr.to_ascii_lowercase();
            schema
                .entry(attr_lower)
                .or_default()
                .entry(ns_key.to_owned())
                .or_default()
                .insert(tag_name.clone(), ctx);
        }
    }
}

/// Extracts the local element name from a potentially namespaced tag name (`:ns:name` -> `name`).
pub fn element_name(tag_name: &str) -> &str {
    if !tag_name.starts_with(':') {
        return tag_name;
    }
    match tag_name[1..].find(':') {
        Some(offset) if offset > 0 => &tag_name[offset + 2..],
        _ => tag_name,
    }
}

/// Fast zero-allocation check returning `true` if `prop_name` appears anywhere in [`security_schema`].
#[inline]
pub fn prop_has_any_security_context(prop_name: &str) -> bool {
    let trimmed = prop_name.trim_start_matches(':');
    let security_schema = security_schema();
    if !trimmed.bytes().any(|b| b.is_ascii_uppercase()) {
        return security_schema.contains_key(trimmed);
    }
    let bytes = trimmed.as_bytes();
    if bytes.len() <= 64 {
        let mut buf = [0u8; 64];
        for (dst, &src) in buf[..bytes.len()].iter_mut().zip(bytes) {
            *dst = src.to_ascii_lowercase();
        }
        if let Ok(lower_str) = std::str::from_utf8(&buf[..bytes.len()]) {
            return security_schema.contains_key(lower_str);
        }
    }
    let normalized = trimmed.to_ascii_lowercase();
    security_schema.contains_key(normalized.as_str())
}

/// Checks the [`SecurityContext`] for a given tag and property.
///
/// - `tag_name`: The tag name (e.g. `"div"`, or `"a"`)
/// - `prop_name`: The property or attribute name
/// - `namespace`: The namespace of the element, if any (e.g. `"svg"` or `"math"`)
pub fn check_security_context(
    tag_name: &str,
    prop_name: &str,
    namespace: Option<&str>,
) -> SecurityContext {
    let security_schema = security_schema();
    let trimmed_prop = prop_name.trim_start_matches(':');
    let mut prop_buf = [0u8; 64];
    let prop_owned: String;
    let prop_lower: &str = if !trimmed_prop.bytes().any(|b| b.is_ascii_uppercase()) {
        trimmed_prop
    } else if trimmed_prop.len() <= prop_buf.len() {
        for (dst, src) in prop_buf[..trimmed_prop.len()]
            .iter_mut()
            .zip(trimmed_prop.bytes())
        {
            *dst = src.to_ascii_lowercase();
        }
        std::str::from_utf8(&prop_buf[..trimmed_prop.len()]).unwrap_or(trimmed_prop)
    } else {
        prop_owned = trimmed_prop.to_ascii_lowercase();
        prop_owned.as_str()
    };

    let Some(attr_schema) = security_schema.get(prop_lower) else {
        return SecurityContext::None;
    };

    let mut tag_buf = [0u8; 64];
    let tag_owned: String;
    let tag_lower: &str = if !tag_name.bytes().any(|b| b.is_ascii_uppercase()) {
        tag_name
    } else if tag_name.len() <= tag_buf.len() {
        for (dst, src) in tag_buf[..tag_name.len()].iter_mut().zip(tag_name.bytes()) {
            *dst = src.to_ascii_lowercase();
        }
        std::str::from_utf8(&tag_buf[..tag_name.len()]).unwrap_or(tag_name)
    } else {
        tag_owned = tag_name.to_ascii_lowercase();
        tag_owned.as_str()
    };

    let mut context: Option<SecurityContext> = None;

    if let Some(ns) = namespace.filter(|ns| !ns.is_empty())
        && let Some(ns_schema) = attr_schema.get(ns)
    {
        context = ns_schema
            .get(tag_lower)
            .or_else(|| ns_schema.get(MATCH_ALL_ELEMENTS))
            .copied();
    }

    if context.is_none()
        && let Some(default_schema) = attr_schema.get(NO_NAMESPACE)
    {
        context = default_schema
            .get(tag_lower)
            .or_else(|| default_schema.get(MATCH_ALL_ELEMENTS))
            .copied();
    }

    // An SVG animation element declared outside of an `<svg>` has no explicit namespace at compile
    // time, but can still animate once it is projected into an SVG subtree.
    if context.is_none()
        && namespace.is_none_or(str::is_empty)
        && let Some(svg_schema) = attr_schema.get(SVG_NAMESPACE)
    {
        context = svg_schema.get(tag_lower).copied();
    }

    context.unwrap_or(SecurityContext::None)
}

/// Alias for [`check_security_context`].
pub fn security_context(
    tag_name: &str,
    prop_name: &str,
    namespace: Option<&str>,
) -> SecurityContext {
    check_security_context(tag_name, prop_name, namespace)
}

#[allow(dead_code)]
fn trusted_types_sinks() -> &'static FxHashSet<&'static str> {
    TRUSTED_TYPES_SINKS_CACHE.get_or_init(|| {
        [
            // TrustedHTML
            "iframe|srcdoc",
            "*|innerhtml",
            "*|outerhtml",
            // TrustedScriptURL
            "embed|src",
            "iframe|src",
            "object|codebase",
            "object|data",
        ]
        .into_iter()
        .collect()
    })
}

/// Returns `true` if the given property on the given DOM tag is a Trusted Types sink.
///
/// In that case, use `ElementSchemaRegistry::security_context` to determine which particular
/// Trusted Type is required for values passed to the sink:
/// - `SecurityContext::Html` corresponds to `TrustedHTML`
/// - `SecurityContext::ResourceUrl` corresponds to `TrustedScriptURL`
#[inline]
pub fn is_trusted_types_sink(tag_name: &str, prop_name: &str) -> bool {
    match prop_name.len() {
        3 if prop_name.eq_ignore_ascii_case("src") => {
            tag_name.eq_ignore_ascii_case("iframe") || tag_name.eq_ignore_ascii_case("embed")
        }
        4 if prop_name.eq_ignore_ascii_case("data") => tag_name.eq_ignore_ascii_case("object"),
        6 if prop_name.eq_ignore_ascii_case("srcdoc") => tag_name.eq_ignore_ascii_case("iframe"),
        8 if prop_name.eq_ignore_ascii_case("codebase") => tag_name.eq_ignore_ascii_case("object"),
        9 => prop_name.eq_ignore_ascii_case("innerhtml") || prop_name.eq_ignore_ascii_case("outerhtml"),
        _ => false,
    }
}
