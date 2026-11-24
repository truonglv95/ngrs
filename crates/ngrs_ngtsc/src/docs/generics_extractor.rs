//! Generic type parameter extraction (`<T extends Constraint = Default>`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/docs/src/generics_extractor.ts`.

use tsrs_ast::{Kind, Node};
use tsrs_core::P;

use super::entities::GenericEntry;
use super::filters::node_text;

/// Extracts all generic type parameters declared on `declaration`.
pub fn extract_generics(declaration: P<Node>) -> Vec<GenericEntry> {
    if !can_have_type_parameters(declaration) {
        return Vec::new();
    }

    let Some(list) = declaration.type_parameter_list() else {
        return Vec::new();
    };

    list.nodes()
        .iter()
        .map(|&tp| {
            let param = tp.as_type_parameter_declaration();
            GenericEntry {
                name: node_text(param.name()),
                constraint: param.constraint().map(node_text),
                default: param.default_type().map(node_text),
            }
        })
        .collect()
}

fn can_have_type_parameters(node: P<Node>) -> bool {
    matches!(
        node.kind(),
        Kind::ClassDeclaration
            | Kind::ClassExpression
            | Kind::InterfaceDeclaration
            | Kind::TypeAliasDeclaration
            | Kind::JSTypeAliasDeclaration
            | Kind::JSDocTemplateTag
    ) || node.function_like_data().is_some()
}
