//! Documentation extractor for TypeScript `enum` declarations.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/docs/src/enum_extractor.ts`.

use tsrs_ast::{
    Kind, Node, is_numeric_literal, is_prefix_unary_expression, is_string_literal,
};
use tsrs_checker::Checker;
use tsrs_core::P;

use super::entities::{EnumEntry, EnumMemberEntry, MemberType};
use super::filters::{declaration_name_text, node_text};
use super::jsdoc_extractor::{extract_jsdoc_description, extract_jsdoc_tags, extract_raw_jsdoc};
use super::type_extractor::extract_resolved_type_string;

/// Extracts the [`EnumEntry`] for an `EnumDeclaration` AST node.
pub fn extract_enum(declaration: P<Node>, checker: &mut Checker) -> EnumEntry {
    EnumEntry {
        name: declaration_name_text(declaration).unwrap_or_default(),
        members: extract_enum_members(declaration, checker),
        raw_comment: extract_raw_jsdoc(declaration),
        description: extract_jsdoc_description(declaration),
        jsdoc_tags: extract_jsdoc_tags(declaration),
        aliases: None,
        source: None,
    }
}

fn extract_enum_members(declaration: P<Node>, checker: &mut Checker) -> Vec<EnumMemberEntry> {
    declaration
        .members()
        .iter()
        .map(|&member| EnumMemberEntry {
            name: declaration_name_text(member).unwrap_or_default(),
            r#type: extract_resolved_type_string(member, checker),
            value: get_enum_member_value(member),
            member_type: MemberType::EnumItem,
            jsdoc_tags: extract_jsdoc_tags(member),
            description: extract_jsdoc_description(member),
            member_tags: Vec::new(),
        })
        .collect()
}

/// Gets the explicitly assigned literal value for an enum member, or `""` if none is present.
fn get_enum_member_value(member_node: P<Node>) -> String {
    let Some(init) = member_node.as_enum_member().initializer() else {
        return String::new();
    };

    let is_supported_literal = is_numeric_literal(init)
        || is_string_literal(init)
        || (is_prefix_unary_expression(init)
            && init.as_prefix_unary_expression().operator == Kind::MinusToken
            && is_numeric_literal(init.as_prefix_unary_expression().operand));

    if is_supported_literal {
        node_text(init)
    } else {
        String::new()
    }
}
