//! Documentation extractor for TypeScript `type` alias declarations.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/docs/src/type_alias_extractor.ts`.

use tsrs_ast::Node;
use tsrs_core::P;

use super::entities::TypeAliasEntry;
use super::filters::{declaration_name_text, node_text};
use super::generics_extractor::extract_generics;
use super::jsdoc_extractor::{extract_jsdoc_description, extract_jsdoc_tags, extract_raw_jsdoc};

/// Extracts the [`TypeAliasEntry`] for a `TypeAliasDeclaration` AST node.
pub fn extract_type_alias(declaration: P<Node>) -> TypeAliasEntry {
    let type_text = declaration
        .type_node()
        .map_or_else(String::new, node_text);

    TypeAliasEntry {
        name: declaration_name_text(declaration).unwrap_or_default(),
        r#type: type_text,
        generics: extract_generics(declaration),
        members: Vec::new(),
        raw_comment: extract_raw_jsdoc(declaration),
        description: extract_jsdoc_description(declaration),
        jsdoc_tags: extract_jsdoc_tags(declaration),
        aliases: None,
        source: None,
    }
}
