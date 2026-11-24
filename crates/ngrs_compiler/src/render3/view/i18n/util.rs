//! Port of `@angular/compiler/src/render3/view/i18n/util.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/view/i18n/util.ts`

use indexmap::IndexMap;

use crate::i18n::i18n_ast as i18n;
use crate::i18n::serializers::xmb::to_public_name;
use crate::ml_parser::ast as html;
use crate::output::output_ast::{Expression, LiteralExpr};

/// Root `i18n` attribute name.
pub const I18N_ATTR: &str = "i18n";
/// Prefix for attribute-specific `i18n-*` attributes.
pub const I18N_ATTR_PREFIX: &str = "i18n-";
/// Prefix of `VAR_*` expressions used in ICUs.
pub const I18N_ICU_VAR_PREFIX: &str = "VAR_";

/// Returns `true` if `name` is `i18n` or starts with `i18n-`.
pub fn is_i18n_attribute(name: &str) -> bool {
    name == I18N_ATTR || name.starts_with(I18N_ATTR_PREFIX)
}

/// Returns `true` if `node` has any `i18n` or `i18n-*` attribute.
pub fn has_i18n_attrs(node: &html::Element) -> bool {
    node.attrs.iter().any(|attr| is_i18n_attribute(&attr.name))
}

/// Extracts the ICU placeholder name from the leading [`i18n::Icu`] or [`i18n::IcuPlaceholder`]
/// node in `message`, if present.
pub fn icu_from_i18n_message(message: &i18n::Message) -> Option<&str> {
    match message.nodes.first() {
        Some(i18n::Node::Icu(icu)) if !icu.name.is_empty() => Some(icu.name.as_str()),
        Some(i18n::Node::IcuPlaceholder(ph)) => Some(ph.name.as_str()),
        _ => None,
    }
}

/// Mutable variant of [`icu_from_i18n_message`] returning a mutable reference to the ICU's `.name`.
pub fn icu_from_i18n_message_mut(message: &mut i18n::Message) -> Option<&mut String> {
    match message.nodes.first_mut() {
        Some(i18n::Node::Icu(icu)) => Some(&mut icu.name),
        Some(i18n::Node::IcuPlaceholder(ph)) => Some(&mut ph.name),
        _ => None,
    }
}

/// Converts a placeholder-to-values map into literal parameter expressions.
pub fn placeholders_to_params(
    placeholders: &IndexMap<String, Vec<String>>,
) -> IndexMap<String, LiteralExpr> {
    let mut params = IndexMap::with_capacity(placeholders.len());
    for (key, values) in placeholders {
        let formatted = if values.len() > 1 {
            format!("[{}]", values.join("|"))
        } else {
            values.first().cloned().unwrap_or_default()
        };
        params.insert(key.clone(), LiteralExpr::new(formatted, None, None));
    }
    params
}

/// Formats all placeholder keys in `params` from internal (`START_TAG_DIV_1`) to external
/// (`startTagDiv_1` or `START_TAG_DIV_1`) format.
pub fn format_i18n_placeholder_names_in_map(
    params: &IndexMap<String, Expression>,
    use_camel_case: bool,
) -> IndexMap<String, Expression> {
    let mut formatted = IndexMap::with_capacity(params.len());
    for (key, value) in params {
        formatted.insert(
            format_i18n_placeholder_name(key, use_camel_case),
            value.clone(),
        );
    }
    formatted
}

/// Converts an internal placeholder name (e.g. `START_TAG_DIV_1`) to public-facing format
/// (e.g. `startTagDiv_1` when `use_camel_case == true`, or `START_TAG_DIV_1` when `false`).
pub fn format_i18n_placeholder_name(name: &str, use_camel_case: bool) -> String {
    let public_name = to_public_name(name);
    if !use_camel_case {
        return public_name;
    }

    let mut chunks: Vec<&str> = public_name.split('_').collect();
    if chunks.len() == 1 {
        return name.to_lowercase();
    }

    let postfix = if chunks
        .last()
        .is_some_and(|last| !last.is_empty() && last.bytes().all(|b| b.is_ascii_digit()))
    {
        chunks.pop()
    } else {
        None
    };

    let first = chunks.first().copied().unwrap_or("");
    let mut raw = first.to_lowercase();
    for &chunk in &chunks[1..] {
        let mut chars = chunk.chars();
        if let Some(first_ch) = chars.next() {
            raw.extend(first_ch.to_uppercase());
            raw.push_str(&chars.as_str().to_lowercase());
        }
    }

    match postfix {
        Some(pf) => format!("{raw}_{pf}"),
        None => raw,
    }
}
