//! Documentation extractor for TypeScript `interface` declarations.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/docs/src/interface_extractor.ts`.

use tsrs_ast::{Kind, Node};
use tsrs_checker::Checker;
use tsrs_core::P;

use super::entities::InterfaceEntry;
use super::filters::{declaration_name_text, node_text};
use super::jsdoc_extractor::{extract_jsdoc_description, extract_jsdoc_tags, extract_raw_jsdoc};
use super::properties_extractor::PropertiesExtractor;

/// Extracts the [`InterfaceEntry`] for an `InterfaceDeclaration` AST node.
pub fn extract_interface(declaration: P<Node>, checker: &mut Checker) -> InterfaceEntry {
    let mut prop_extractor = PropertiesExtractor::new(declaration, checker);
    let extracted = prop_extractor.extract();

    InterfaceEntry {
        name: declaration_name_text(declaration).unwrap_or_default(),
        members: extracted.members,
        generics: extracted.generics,
        extends: extract_interface_inheritance(declaration),
        implements: PropertiesExtractor::extract_interface_conformance(declaration),
        description: extract_jsdoc_description(declaration),
        jsdoc_tags: extract_jsdoc_tags(declaration),
        raw_comment: extract_raw_jsdoc(declaration),
        aliases: None,
        source: None,
    }
}

fn extract_interface_inheritance(declaration: P<Node>) -> Vec<String> {
    let Some(clauses) = declaration.as_interface_declaration().heritage_clauses() else {
        return Vec::new();
    };

    for &clause in clauses.nodes() {
        let hc = clause.as_heritage_clause();
        if hc.token() == Kind::ExtendsKeyword {
            let types = hc.types().nodes();
            if !types.is_empty() {
                return types.iter().map(|&t| node_text(t)).collect();
            }
        }
    }

    Vec::new()
}
