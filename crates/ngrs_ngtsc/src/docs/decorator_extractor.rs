//! Documentation extractor for Angular decorator constants (`makeDecorator`, `makePropDecorator`,
//! `makeParamDecorator`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/docs/src/decorator_extractor.ts`.

use tsrs_ast::{
    Node, get_source_file_of_node, is_call_signature_declaration, is_interface_declaration,
    is_variable_statement,
};
use tsrs_checker::{Checker, TypeFlags};
use tsrs_core::P;
use tsrs_printer::{PrintHandlers, PrinterOptions, new_emit_context, new_printer, new_text_writer};

use super::entities::{
    DecoratorEntry, DecoratorSignatureEntry, DecoratorType, DocsError, MemberEntry, ParameterEntry,
    PropertyEntry,
};
use super::filters::{declaration_name_text, node_full_text, node_text};
use super::interface_extractor::extract_interface;
use super::jsdoc_extractor::{extract_jsdoc_description, extract_jsdoc_tags, extract_raw_jsdoc};

/// Extracts a [`DecoratorEntry`] for an Angular decorator `VariableDeclaration`.
pub fn extract_decorator(
    declaration: P<Node>,
    checker: &mut Checker,
) -> Result<DecoratorEntry, DocsError> {
    let name = declaration_name_text(declaration).unwrap_or_default();
    let Some(decorator_type) = get_decorator_type(declaration) else {
        return Err(DocsError::InvalidDecorator(format!(
            "\"{name} is not a decorator.\""
        )));
    };

    let documented_node = get_decorator_jsdoc_node(declaration, checker)?;
    let members = get_decorator_properties(declaration, documented_node, checker);

    let signatures = if members.is_none() {
        let decorator_interface = get_decorator_declaration(declaration, checker)?;
        let call_signatures: Vec<P<Node>> = decorator_interface
            .members()
            .iter()
            .copied()
            .filter(|&m| is_call_signature_declaration(m))
            .collect();
        get_decorator_signatures(&call_signatures, checker)
    } else {
        Vec::new()
    };

    Ok(DecoratorEntry {
        name,
        decorator_type,
        raw_comment: extract_raw_jsdoc(documented_node),
        description: extract_jsdoc_description(documented_node),
        jsdoc_tags: extract_jsdoc_tags(documented_node),
        members,
        signatures,
        aliases: None,
        source: None,
    })
}

/// Returns `true` if `declaration` is a `VariableDeclaration` initialized with `makeDecorator`,
/// `makePropDecorator`, or `makeParamDecorator`.
pub fn is_decorator_declaration(declaration: P<Node>) -> bool {
    get_decorator_type(declaration).is_some()
}

/// Returns `true` if `declaration` is the companion options `InterfaceDeclaration` for a decorator
/// constant declared in the same `SourceFile`.
pub fn is_decorator_options_interface(declaration: P<Node>) -> bool {
    let Some(sf) = get_source_file_of_node(declaration) else {
        return false;
    };
    let Some(iface_name) = declaration_name_text(declaration) else {
        return false;
    };

    sf.statements.nodes().iter().any(|&stmt| {
        is_variable_statement(stmt) && {
            let list = stmt.as_variable_statement().declaration_list();
            list.as_variable_declaration_list()
                .declarations
                .nodes()
                .iter()
                .any(|&d| {
                    is_decorator_declaration(d)
                        && declaration_name_text(d).as_deref() == Some(iface_name.as_str())
                })
        }
    })
}

fn get_decorator_type(declaration: P<Node>) -> Option<DecoratorType> {
    let init = declaration.as_variable_declaration().initializer()?;
    let text = node_full_text(init);
    if text.contains("makeDecorator") {
        Some(DecoratorType::Class)
    } else if text.contains("makePropDecorator") {
        Some(DecoratorType::Member)
    } else if text.contains("makeParamDecorator") {
        Some(DecoratorType::Parameter)
    } else {
        None
    }
}

fn get_decorator_declaration(declaration: P<Node>, checker: &mut Checker) -> Result<P<Node>, DocsError> {
    let decorator_name = declaration_name_text(declaration).unwrap_or_default();
    let decorator_type = checker.get_type_at_location(declaration);
    let decl = decorator_type
        .symbol()
        .and_then(|s| s.declarations().first().copied())
        .filter(|&d| is_interface_declaration(d))
        .ok_or_else(|| {
            DocsError::InvalidDecorator(format!(
                "No decorator interface found for \"{decorator_name}\"."
            ))
        })?;
    Ok(decl)
}

fn get_decorator_interface(declaration: P<Node>, checker: &mut Checker) -> Result<P<Node>, DocsError> {
    let name = declaration_name_text(declaration).unwrap_or_default();
    let name_node = declaration.name().ok_or_else(|| {
        DocsError::InvalidDecorator(format!("No decorator interface found for \"{name}\"."))
    })?;
    let symbol = checker
        .get_symbol_at_location_exported(name_node)
        .or_else(|| declaration.symbol())
        .ok_or_else(|| {
            DocsError::InvalidDecorator(format!("No decorator interface found for \"{name}\"."))
        })?;
    let val_decl = symbol.value_declaration().or(Some(declaration));
    let decorator_type = checker
        .get_type_of_symbol_at_location(symbol, val_decl)
        .unwrap_or_else(|| checker.get_type_at_location(declaration));

    decorator_type
        .symbol()
        .and_then(|s| s.declarations().first().copied())
        .filter(|&d| is_interface_declaration(d))
        .ok_or_else(|| {
            DocsError::InvalidDecorator(format!("No decorator interface found for \"{name}\"."))
        })
}

fn get_decorator_jsdoc_node(declaration: P<Node>, checker: &mut Checker) -> Result<P<Node>, DocsError> {
    let name = declaration_name_text(declaration).unwrap_or_default();
    let decorator_interface = get_decorator_interface(declaration, checker)?;

    let mut call_sigs: Vec<(usize, P<Node>)> = decorator_interface
        .members()
        .iter()
        .copied()
        .filter_map(|node| {
            if is_call_signature_declaration(node) {
                let raw = extract_raw_jsdoc(node);
                if !raw.is_empty() {
                    return Some((raw.len(), node));
                }
            }
            None
        })
        .collect();

    call_sigs.sort_by(|(len_a, _), (len_b, _)| len_b.cmp(len_a));

    call_sigs
        .first()
        .map(|&(_, sig)| sig)
        .ok_or_else(|| {
            DocsError::InvalidDecorator(format!(
                "No call signature with JsDoc on \"{name}Decorator\""
            ))
        })
}

fn get_decorator_properties(
    declaration: P<Node>,
    decorator_call_sig: P<Node>,
    checker: &mut Checker,
) -> Option<Vec<PropertyEntry>> {
    let _ = declaration;
    let &first_param = decorator_call_sig.parameters().first()?;

    let first_param_type = checker.get_type_at_location(first_param);
    let first_param_decl = if first_param_type.flags().intersects(TypeFlags::Union) {
        first_param_type
            .as_union_type()
            .types()
            .iter()
            .copied()
            .find(|&t| !t.flags().intersects(TypeFlags::Undefined))
            .and_then(|t| t.symbol())
            .and_then(|s| s.declarations().first().copied())
    } else {
        first_param_type
            .symbol()
            .and_then(|s| s.declarations().first().copied())
    };

    let iface_decl = first_param_decl.filter(|&d| is_interface_declaration(d))?;

    let iface_entry = extract_interface(iface_decl, checker);
    let props: Vec<PropertyEntry> = iface_entry
        .members
        .into_iter()
        .filter_map(|m| match m {
            MemberEntry::Property(p) | MemberEntry::Getter(p) | MemberEntry::Setter(p) => Some(p),
            _ => None,
        })
        .collect();

    Some(props)
}

fn get_decorator_signatures(
    call_signatures: &[P<Node>],
    checker: &mut Checker,
) -> Vec<DecoratorSignatureEntry> {
    call_signatures
        .iter()
        .map(|&sig_decl| DecoratorSignatureEntry {
            parameters: extract_decorator_params(sig_decl.parameters(), checker),
            jsdoc_tags: extract_jsdoc_tags(sig_decl),
        })
        .collect()
}

fn extract_decorator_params(params: &[P<Node>], checker: &mut Checker) -> Vec<ParameterEntry> {
    params
        .iter()
        .map(|&param| {
            let pd = param.as_parameter_declaration();
            ParameterEntry {
                name: node_text(pd.name()),
                description: extract_jsdoc_description(param),
                r#type: get_param_type_string(param, checker),
                is_optional: pd.question_token().is_some() || pd.initializer().is_some(),
                is_rest_param: pd.dot_dot_dot_token().is_some(),
            }
        })
        .collect()
}

fn get_param_type_string(param_node: P<Node>, checker: &mut Checker) -> String {
    let ty = checker.get_type_at_location(param_node);
    let sf = get_source_file_of_node(param_node);

    let mut replacements: Vec<(String, String)> = Vec::new();
    if ty.flags().intersects(TypeFlags::Union) {
        for &sub_type in ty.as_union_type().types() {
            if let Some(sym) = sub_type.symbol()
                && let Some(&decl) = sym.declarations().first()
                && is_interface_declaration(decl)
                && declaration_name_text(decl).as_deref() != Some("Function")
            {
                replacements.push((sym.name().to_owned(), expand_interface_type(decl)));
            }
        }
    }

    let printed_param = print_node_no_comments(param_node, sf);
    let param_name = node_text(param_node.as_parameter_declaration().name());

    let stripped = printed_param
        .strip_prefix(&format!("...{param_name}?: "))
        .or_else(|| printed_param.strip_prefix(&format!("...{param_name}: ")))
        .or_else(|| printed_param.strip_prefix(&format!("{param_name}?: ")))
        .or_else(|| printed_param.strip_prefix(&format!("{param_name}: ")))
        .unwrap_or(&printed_param);

    let mut result = collapse_whitespace(stripped);
    for (initial, replaced_with) in replacements {
        result = result.replacen(&initial, &replaced_with, 1);
    }
    result
}

fn expand_interface_type(decl: P<Node>) -> String {
    let sf = get_source_file_of_node(decl);
    let props: Vec<String> = decl
        .members()
        .iter()
        .map(|&member| print_node_no_comments(member, sf))
        .collect();
    let joined = collapse_whitespace(&props.join(" "));
    format!("{{{joined}}}")
}

fn print_node_no_comments(node: P<Node>, sf: Option<P<tsrs_ast::SourceFile>>) -> String {
    let emit_ctx = new_emit_context();
    let mut writer = new_text_writer("\n", 0);
    let mut printer = new_printer(
        PrinterOptions {
            remove_comments: true,
            ..Default::default()
        },
        PrintHandlers::default(),
        Some(emit_ctx),
    );
    printer.write(node, sf, &mut *writer, None);
    writer.string()
}

fn collapse_whitespace(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}
