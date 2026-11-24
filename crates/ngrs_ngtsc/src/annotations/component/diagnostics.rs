//! Component-specific diagnostic helpers (cyclic imports & `ShadowDom` custom element selectors).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/component/src/diagnostics.ts`.

use crate::cycles::Cycle;
use crate::diagnostics::{NgRelatedInformation, make_related_information};
use crate::imports::{Reference, ReferenceNode};

/// Generates an [`NgRelatedInformation`] object describing a potential cyclic import path.
///
/// Mirrors `makeCyclicImportInfo` in
/// `@angular/compiler-cli/src/ngtsc/annotations/component/src/diagnostics.ts`.
pub fn make_cyclic_import_info<T: ReferenceNode>(
    ref_: &Reference<T>,
    type_label: &str,
    cycle: &Cycle,
) -> NgRelatedInformation {
    let name = ref_.debug_name().unwrap_or("(unknown)");
    let path = cycle
        .get_path()
        .iter()
        .map(|sf| sf.file_name())
        .collect::<Vec<_>>()
        .join(" -> ");
    let message =
        format!("The {type_label} '{name}' is used in the template but importing it would create a cycle: {path}");
    make_related_information(ref_.node.as_ts_node(), message)
}

/// Checks whether a component selector is a valid custom element tag name when using
/// `ViewEncapsulation.ShadowDom` or `ViewEncapsulation.ExperimentalIsolatedShadowDom`.
///
/// Returns `Some(error_message)` if invalid, or `None` if valid (or if the selector contains an
/// attribute/class part).
///
/// Mirrors `checkCustomElementSelectorForErrors` in `diagnostics.ts`.
pub fn check_custom_element_selector_for_errors(selector: &str) -> Option<&'static str> {
    if selector.contains('.') || (selector.contains('[') && selector.contains(']')) {
        return None;
    }

    if !selector
        .bytes()
        .next()
        .is_some_and(|b| b.is_ascii_lowercase())
    {
        return Some(
            "Selector of a ShadowDom-encapsulated component must start with a lower case letter.",
        );
    }

    if selector.bytes().any(|b| b.is_ascii_uppercase()) {
        return Some(
            "Selector of a ShadowDom-encapsulated component must all be in lower case.",
        );
    }

    if !selector.contains('-') {
        return Some(
            "Selector of a component that uses ViewEncapsulation.ShadowDom must contain a hyphen.",
        );
    }

    None
}
