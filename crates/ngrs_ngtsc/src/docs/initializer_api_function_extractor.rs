//! Documentation extractor for Angular initializer API functions (`input()`, `output()`, `model()`,
//! `viewChild()`, `contentChildren()`, etc.) annotated with `@initializerApiFunction`.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/docs/src/initializer_api_function_extractor.ts`.

use tsrs_ast::{
    Kind, Node, is_function_declaration, is_identifier, is_variable_declaration,
    is_variable_declaration_list, is_variable_statement,
};
use tsrs_checker::{Checker, Type};
use tsrs_core::P;

use super::entities::{
    DocsError, EntryType, FunctionDefinitionEntry, FunctionSignatureMetadata,
    InitializerApiDocsMetadata, InitializerApiFunctionEntry,
};
use super::function_extractor::{
    extract_all_params, extract_call_signatures, extract_return_type,
    find_implementation_of_function,
};
use super::generics_extractor::extract_generics;
use super::jsdoc_extractor::{extract_jsdoc_description, extract_jsdoc_tags, extract_raw_jsdoc};

/// `JSDoc` tag name used to recognize an initializer API function.
const INITIALIZER_API_TAG: &str = "initializerApiFunction";

/// Returns `true` if `node` is a `FunctionDeclaration` or `VariableDeclaration` annotated with
/// `@initializerApiFunction` (resolving function overload declarations to their implementation).
pub fn is_initializer_api_function(node: P<Node>, checker: &mut Checker) -> bool {
    let mut resolved = node;
    if is_function_declaration(resolved)
        && resolved.name().is_some()
        && resolved.body().is_none()
        && let Some(impl_decl) = find_implementation_of_function(resolved, checker)
    {
        resolved = impl_decl;
    }

    if !is_function_declaration(resolved) && !is_variable_declaration(resolved) {
        return false;
    }

    let tag_container = if is_function_declaration(resolved) {
        Some(resolved)
    } else {
        get_container_variable_statement(resolved)
    };
    let Some(container) = tag_container else {
        return false;
    };

    extract_jsdoc_tags(container)
        .iter()
        .any(|t| t.name == INITIALIZER_API_TAG)
}

/// Extracts an [`InitializerApiFunctionEntry`] from `node` (`VariableDeclaration` or `FunctionDeclaration`).
pub fn extract_initializer_api_function(
    node: P<Node>,
    checker: &mut Checker,
) -> Result<InitializerApiFunctionEntry, DocsError> {
    let Some(name_node) = node.name().filter(|&n| is_identifier(n)) else {
        return Err(DocsError::InvalidInitializerApi(
            "Initializer API: Expected literal variable name.".to_owned(),
        ));
    };

    let container = if is_function_declaration(node) {
        Some(node)
    } else {
        get_container_variable_statement(node)
    };
    let Some(container) = container else {
        return Err(DocsError::InvalidInitializerApi(
            "Initializer API: Could not find container AST node of variable.".to_owned(),
        ));
    };

    let name = name_node.text().to_owned();
    let ty = checker.get_type_at_location(node);

    let mut call_function = extract_function_with_overloads(&name, ty, checker);
    let mut sub_functions = Vec::new();

    if !is_function_declaration(node) {
        let props = checker.get_properties_of_type_exported(ty).to_vec();
        for prop in props {
            let sub_name = prop.name().to_owned();
            let Some(sub_decl) = prop.declarations().first().copied() else {
                return Err(DocsError::InvalidInitializerApi(format!(
                    "Initializer API: Could not resolve declaration of sub-property: {name}.{sub_name}"
                )));
            };
            if sub_decl.kind() != Kind::PropertySignature {
                return Err(DocsError::InvalidInitializerApi(format!(
                    "Initializer API: Could not resolve declaration of sub-property: {name}.{sub_name}"
                )));
            }
            let sub_ty = checker.get_type_at_location(sub_decl);
            sub_functions.push(extract_function_with_overloads(&sub_name, sub_ty, checker));
        }
    }

    let (jsdoc_tags, description, raw_comment) = if is_function_declaration(node) {
        let Some(implementation) = find_implementation_of_function(node, checker) else {
            return Err(DocsError::InvalidInitializerApi(format!(
                "Initializer API: Could not find implementation of function: {name}"
            )));
        };

        let impl_sig = checker.get_signature_from_declaration_exported(implementation);
        let return_type = extract_return_type(impl_sig, checker);
        let impl_tags = extract_jsdoc_tags(implementation);
        let impl_desc = extract_jsdoc_description(implementation);
        let impl_raw = extract_raw_jsdoc(implementation);

        call_function.implementation = Some(FunctionSignatureMetadata {
            name: name.clone(),
            entry_type: EntryType::Function,
            is_new_type: false,
            description: impl_desc.clone(),
            generics: extract_generics(implementation),
            jsdoc_tags: impl_tags.clone(),
            params: extract_all_params(implementation.parameters(), checker),
            raw_comment: impl_raw.clone(),
            return_type,
            return_description: None,
        });

        (impl_tags, impl_desc, impl_raw)
    } else {
        (
            extract_jsdoc_tags(container),
            extract_jsdoc_description(container),
            extract_raw_jsdoc(container),
        )
    };

    let Some(metadata_tag) = jsdoc_tags.iter().find(|t| t.name == INITIALIZER_API_TAG) else {
        return Err(DocsError::InvalidInitializerApi(format!(
            "Initializer API: Detected initializer API function does not have \"@{INITIALIZER_API_TAG}\" tag: {name}"
        )));
    };

    let docs_metadata = if metadata_tag.comment.trim().is_empty() {
        None
    } else {
        Some(
            serde_json::from_str::<InitializerApiDocsMetadata>(&metadata_tag.comment).map_err(
                |e| {
                    DocsError::InvalidInitializerApi(format!(
                        "Could not parse initializer API function metadata: {e}"
                    ))
                },
            )?,
        )
    };

    Ok(InitializerApiFunctionEntry {
        name,
        description,
        jsdoc_tags,
        raw_comment,
        call_function,
        sub_functions,
        docs_metadata,
        aliases: None,
        source: None,
    })
}

fn get_container_variable_statement(node: P<Node>) -> Option<P<Node>> {
    let parent = node.parent()?;
    if !is_variable_declaration_list(parent) {
        return None;
    }
    let grand_parent = parent.parent()?;
    is_variable_statement(grand_parent).then_some(grand_parent)
}

fn extract_function_with_overloads(
    name: &str,
    ty: P<Type>,
    checker: &mut Checker,
) -> FunctionDefinitionEntry {
    FunctionDefinitionEntry {
        name: name.to_owned(),
        signatures: extract_call_signatures(name, checker, ty),
        implementation: None,
    }
}
