//! Type formatting utilities for Angular documentation extraction.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/docs/src/type_extractor.ts`.

use tsrs_ast::{Kind, Node};
use tsrs_checker::{Checker, Type, TypeFormatFlags};
use tsrs_core::P;

use super::filters::node_text;

/// Default base flags applied by TypeScript's public `checker.typeToString` API.
pub const BASE_DOC_TYPE_FORMAT_FLAGS: TypeFormatFlags = TypeFormatFlags::from_bits_retain(
    TypeFormatFlags::AllowUniqueESSymbolType.bits()
        | TypeFormatFlags::UseAliasDefinedOutsideCurrentScope.bits()
        | TypeFormatFlags::NoTruncation.bits(),
);

/// Formats `ty` using `NoTruncation` (plus TypeScript's default `typeToString` flags).
pub fn format_type_no_truncation(ty: P<Type>, checker: &mut Checker) -> String {
    let raw = checker.type_to_string_ex_exported(ty, None, BASE_DOC_TYPE_FORMAT_FLAGS, None);
    clean_unresolved_marker(raw)
}

/// Formats `ty` using `NoTypeReduction | NoTruncation` (preserving e.g. `T | undefined`).
pub fn format_type_no_reduction(ty: P<Type>, checker: &mut Checker) -> String {
    let raw = checker.type_to_string_ex_exported(
        ty,
        None,
        BASE_DOC_TYPE_FORMAT_FLAGS | TypeFormatFlags::NoTypeReduction,
        None,
    );
    clean_unresolved_marker(raw)
}

/// Returns the string representation of `node`'s resolved type, falling back to `node`'s explicit
/// type annotation text when an external symbol is unresolved under `no_lib`.
pub fn extract_resolved_type_string(node: P<Node>, checker: &mut Checker) -> String {
    let ty = checker.get_type_at_location(node);
    let raw = checker.type_to_string_ex_exported(ty, None, BASE_DOC_TYPE_FORMAT_FLAGS, None);
    if raw.contains("/*unresolved*/")
        && let Some(type_node) = node.type_node()
        && type_node.kind() != Kind::AnyKeyword
    {
        let text = node_text(type_node);
        if node.kind() == Kind::Parameter
            && node.as_parameter_declaration().question_token().is_some()
        {
            return format!("{text} | undefined");
        }
        return text;
    }
    clean_unresolved_marker(raw)
}

fn clean_unresolved_marker(s: String) -> String {
    if s.contains("/*unresolved*/") {
        s.replace("any /*unresolved*/", "any")
            .replace("/*unresolved*/ ", "")
            .replace("/*unresolved*/", "")
    } else {
        s
    }
}
