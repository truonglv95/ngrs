//! Filtering predicates and AST text helpers for Angular documentation extraction.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/docs/src/filters.ts`.

use tsrs_ast::{Kind, Node, get_source_file_of_node};
use tsrs_core::P;

use crate::translator::print_node;
use crate::util::typescript::node_start;

/// Returns `true` if `name` starts with `ɵ` or `_`, indicating an Angular-private symbol.
#[inline]
pub fn is_angular_private_name(name: &str) -> bool {
    matches!(name.chars().next(), Some('ɵ' | '_'))
}

/// Returns the trimmed source text of `node` (matching TypeScript's `node.getText()`).
pub fn node_text(node: P<Node>) -> String {
    if let Some(sf) = get_source_file_of_node(node)
        && let Some(start) = node_start(node, Some(sf))
        && let Some(end) = node.end().source_offset()
    {
        let text = sf.text();
        let s = (start as usize).min(text.len());
        let e = (end as usize).min(text.len());
        if s <= e && text.is_char_boundary(s) && text.is_char_boundary(e) {
            return text[s..e].to_owned();
        }
    }
    match node.kind() {
        Kind::Identifier
        | Kind::PrivateIdentifier
        | Kind::StringLiteral
        | Kind::NumericLiteral
        | Kind::BigIntLiteral
        | Kind::NoSubstitutionTemplateLiteral => node.text().to_owned(),
        _ => print_node(node),
    }
}

/// Returns the full source slice of `node` including leading trivia (matching `node.getFullText()`).
pub fn node_full_text(node: P<Node>) -> String {
    if let Some(sf) = get_source_file_of_node(node)
        && let Some(pos) = node.pos().source_offset()
        && let Some(end) = node.end().source_offset()
    {
        let text = sf.text();
        let s = (pos as usize).min(text.len());
        let e = (end as usize).min(text.len());
        if s <= e && text.is_char_boundary(s) && text.is_char_boundary(e) {
            return text[s..e].to_owned();
        }
    }
    node_text(node)
}

/// Extracts the declaration or property name text matching TypeScript's `decl.name.getText()`.
pub fn declaration_name_text(node: P<Node>) -> Option<String> {
    let name_node = node.name()?;
    Some(node_text(name_node))
}
