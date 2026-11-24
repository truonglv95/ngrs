//! Documentation extractor for exported constants (including `@object-literal-as-enum` constants).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/docs/src/constant_extractor.ts`.

use tsrs_ast::{
    Kind, Node, is_identifier, is_numeric_literal, is_object_literal_expression,
    is_parenthesized_expression, is_property_assignment, is_string_literal_like,
};
use tsrs_checker::Checker;
use tsrs_core::P;

use super::entities::{ConstantEntry, DocEntry, DocsError, EnumEntry, EnumMemberEntry, MemberType};
use super::filters::{declaration_name_text, node_text};
use super::jsdoc_extractor::{extract_jsdoc_description, extract_jsdoc_tags, extract_raw_jsdoc};
use super::type_extractor::format_type_no_truncation;

/// Tag indicating that a `const` object literal should be documented as an enum.
const LITERAL_AS_ENUM_TAG: &str = "object-literal-as-enum";

/// Extracts a [`DocEntry::Constant`] (or [`DocEntry::Enum`] when tagged with `@object-literal-as-enum`)
/// from a `VariableDeclaration` node.
pub fn extract_constant(
    declaration: P<Node>,
    checker: &mut Checker,
) -> Result<DocEntry, DocsError> {
    let var_type = checker.get_type_at_location(declaration);
    let resolved_type = checker.get_base_type_of_literal_type_exported(var_type);

    let raw_comment = declaration
        .parent()
        .and_then(|p| p.parent())
        .map_or_else(|| extract_raw_jsdoc(declaration), extract_raw_jsdoc);
    let jsdoc_tags = extract_jsdoc_tags(declaration);
    let description = extract_jsdoc_description(declaration);
    let name = declaration_name_text(declaration).unwrap_or_default();

    if jsdoc_tags.iter().any(|tag| tag.name == LITERAL_AS_ENUM_TAG) {
        let members = extract_literal_properties_as_enum_members(declaration, &name)?;
        let filtered_tags = jsdoc_tags
            .into_iter()
            .filter(|tag| tag.name != LITERAL_AS_ENUM_TAG)
            .collect();
        return Ok(DocEntry::Enum(EnumEntry {
            name,
            members,
            raw_comment,
            description,
            jsdoc_tags: filtered_tags,
            aliases: None,
            source: None,
        }));
    }

    Ok(DocEntry::Constant(ConstantEntry {
        name,
        r#type: format_type_no_truncation(resolved_type, checker),
        raw_comment,
        description,
        jsdoc_tags,
        aliases: None,
        source: None,
    }))
}

/// Returns `true` if `declaration` is an Angular-synthesized constant that should be omitted from docs.
pub fn is_synthetic_angular_constant(declaration: P<Node>) -> bool {
    declaration_name_text(declaration).as_deref() == Some("USED_FOR_NG_TYPE_CHECKING")
}

fn extract_literal_properties_as_enum_members(
    declaration: P<Node>,
    const_name: &str,
) -> Result<Vec<EnumMemberEntry>, DocsError> {
    let mut initializer = declaration.as_variable_declaration().initializer();

    while let Some(init) = initializer {
        if init.kind() == Kind::AsExpression || is_parenthesized_expression(init) {
            initializer = init.expression();
        } else {
            break;
        }
    }

    let Some(obj) = initializer.filter(|&n| is_object_literal_expression(n)) else {
        let kind_str = initializer.map_or_else(|| "undefined".to_owned(), |n| n.kind_string());
        return Err(DocsError::InvalidObjectLiteralAsEnum(format!(
            "Declaration tagged with \"{LITERAL_AS_ENUM_TAG}\" must be initialized to an object literal, but received {kind_str}"
        )));
    };

    let mut members = Vec::new();
    for &prop in obj.as_object_literal_expression().properties.nodes() {
        if !is_property_assignment(prop) {
            return Err(DocsError::InvalidObjectLiteralAsEnum(format!(
                "Property in declaration tagged with \"{LITERAL_AS_ENUM_TAG}\" must be a property assignment with a static name"
            )));
        }
        let prop_assign = prop.as_property_assignment();
        let prop_name_node = prop_assign.name();
        if !is_identifier(prop_name_node) {
            return Err(DocsError::InvalidObjectLiteralAsEnum(format!(
                "Property in declaration tagged with \"{LITERAL_AS_ENUM_TAG}\" must be a property assignment with a static name"
            )));
        }
        let prop_init = prop_assign.initializer();
        if !is_numeric_literal(prop_init) && !is_string_literal_like(prop_init) {
            return Err(DocsError::InvalidObjectLiteralAsEnum(format!(
                "Property in declaration tagged with \"{LITERAL_AS_ENUM_TAG}\" must be initialized to a number or string literal"
            )));
        }

        let prop_name = prop_name_node.text().to_owned();
        members.push(EnumMemberEntry {
            r#type: format!("{const_name}.{prop_name}"),
            name: prop_name,
            value: node_text(prop_init),
            member_type: MemberType::EnumItem,
            jsdoc_tags: extract_jsdoc_tags(prop),
            description: extract_jsdoc_description(prop),
            member_tags: Vec::new(),
        });
    }

    Ok(members)
}
