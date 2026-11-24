//! Documentation extractor for TypeScript `namespace` (`ModuleDeclaration`) blocks.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/docs/src/namespace_extractor.ts`.

use tsrs_ast::{
    ModifierFlags, Node, has_syntactic_modifier, is_function_declaration,
    is_interface_declaration, is_module_block, is_type_alias_declaration, is_variable_statement,
};
use tsrs_checker::Checker;
use tsrs_core::P;

use super::entities::{DocEntry, DocsError, NamespaceEntry};
use super::filters::declaration_name_text;
use super::function_extractor::FunctionExtractor;
use super::interface_extractor::extract_interface;
use super::jsdoc_extractor::{extract_jsdoc_description, extract_jsdoc_tags, extract_raw_jsdoc};
use super::type_alias_extractor::extract_type_alias;
use super::variable_extractor::extract_from_variable_statement;

/// Extracts a [`NamespaceEntry`] from a `ModuleDeclaration` AST node.
pub fn extract_namespace(
    node: P<Node>,
    checker: &mut Checker,
) -> Result<NamespaceEntry, DocsError> {
    let mut members = Vec::new();

    if let Some(body) = node.body()
        && is_module_block(body)
    {
        for &statement in body.statements() {
            if !has_syntactic_modifier(statement, ModifierFlags::Export) {
                continue;
            }

            if is_interface_declaration(statement) {
                members.push(DocEntry::Interface(extract_interface(statement, checker)));
            } else if is_type_alias_declaration(statement) {
                members.push(DocEntry::TypeAlias(extract_type_alias(statement)));
            } else if is_function_declaration(statement) {
                if let Some(name) = declaration_name_text(statement) {
                    members.push(DocEntry::Function(
                        FunctionExtractor::new(name, statement, checker).extract(),
                    ));
                }
            } else if is_variable_statement(statement) {
                members.extend(extract_from_variable_statement(statement, checker)?);
            }
        }
    }

    Ok(NamespaceEntry {
        name: declaration_name_text(node).unwrap_or_default(),
        description: extract_jsdoc_description(node),
        raw_comment: extract_raw_jsdoc(node),
        jsdoc_tags: extract_jsdoc_tags(node),
        members,
        aliases: None,
        source: None,
    })
}
