//! Declared (`_ctor1`) and inline (`static ngTypeCtor`) directive type constructors.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/src/type_constructor.ts`.

use ngrs_compiler::render3::r3_identifiers::Identifiers as R3Identifiers;
use ngrs_compiler::render3::util::is_unsafe_object_key;
use ngrs_compiler::typecheck::api::{TcbTypeParameter, TypeCtorMetadata};
use ngrs_compiler::typecheck::ops::codegen::TcbExpr;
use tsrs_ast::{Node, get_source_file_of_node};
use tsrs_core::P;

use crate::imports::Reference;
use crate::reflection::{ClassDeclaration, ReflectionHost};

use super::reference_emit_environment::ReferenceEmitEnvironment;
use super::tcb_util::{check_if_generic_type_bounds_can_be_emitted, generate_tcb_type_parameters};

/// Generates a non-inline type constructor declaration (`const _ctor1: ... = null!` or
/// `declare function _ctor1...`) for `meta`.
///
/// Mirrors `generateTypeCtorDeclarationFn` in
/// `@angular/compiler-cli/src/ngtsc/typecheck/src/type_constructor.ts`.
pub fn generate_type_ctor_declaration_fn(
    env: &mut ReferenceEmitEnvironment<'_>,
    meta: &TypeCtorMetadata,
    node_type_ref: &TcbExpr,
    type_params: Option<&[TcbTypeParameter]>,
) -> TcbExpr {
    let type_ref = node_type_ref.print();
    let type_args = generate_generic_args(type_params);
    let type_ref_with_generics = format!("{type_ref}{type_args}");
    let init_param =
        construct_type_ctor_parameter(env, meta, &type_ref, &type_ref_with_generics);
    let type_parameters = type_parameters_with_default_types(type_params);

    let source = if meta.body {
        format!(
            "const {}: {type_parameters}({init_param}) => {type_ref_with_generics} = null!",
            meta.fn_name
        )
    } else {
        format!(
            "declare function {}{type_parameters}({init_param}): {type_ref_with_generics}",
            meta.fn_name
        )
    };

    TcbExpr::new(source)
}

/// Generates an inline `static ngTypeCtor` method string to be spliced into `node`.
///
/// Mirrors `generateInlineTypeCtor` in
/// `@angular/compiler-cli/src/ngtsc/typecheck/src/type_constructor.ts`.
pub fn generate_inline_type_ctor(
    env: &mut ReferenceEmitEnvironment<'_>,
    node: &ClassDeclaration,
    meta: &TypeCtorMetadata,
) -> String {
    let type_ref = &node.name;
    let source_file = get_source_file_of_node(node.node);
    let class_like = node.class_like_node().unwrap_or(node.node);
    let tcb_type_params = class_like
        .type_parameter_list()
        .map(|l| l.nodes())
        .filter(|params| !params.is_empty())
        .map(|params| generate_tcb_type_parameters(params, source_file));

    let type_ref_with_generics = format!(
        "{type_ref}{}",
        generate_generic_args(tcb_type_params.as_deref())
    );
    let init_param =
        construct_type_ctor_parameter(env, meta, type_ref, &type_ref_with_generics);
    let type_params = type_parameters_with_default_types(tcb_type_params.as_deref());

    if meta.body {
        format!(
            "static {}{type_params}({init_param}): {type_ref_with_generics} {{ return null!; }}",
            meta.fn_name
        )
    } else {
        format!(
            "static {}{type_params}({init_param}): {type_ref_with_generics};",
            meta.fn_name
        )
    }
}

/// Returns `true` if `node` has bounded generic type parameters whose bounds cannot be emitted
/// into an external `.ngtypecheck.ts` shim, requiring an inline `static ngTypeCtor`.
pub fn requires_inline_type_ctor(
    node: &ClassDeclaration,
    host: &dyn ReflectionHost,
    can_reference_type: impl FnMut(&Reference<P<Node>>) -> bool,
) -> bool {
    !check_if_generic_type_bounds_can_be_emitted(node, host, can_reference_type)
}

fn construct_type_ctor_parameter(
    env: &mut ReferenceEmitEnvironment<'_>,
    meta: &TypeCtorMetadata,
    type_ref: &str,
    type_ref_with_generics: &str,
) -> String {
    let mut init_type: Option<String> = None;
    let mut plain_keys: Vec<String> = Vec::new();
    let mut coerced_keys: Vec<String> = Vec::new();
    let mut signal_input_keys: Vec<String> = Vec::new();

    for entry in &meta.fields.inputs {
        let class_prop = &entry.class_property_name;
        if entry.is_signal {
            signal_input_keys.push(TcbExpr::quote_and_escape(class_prop));
        } else if !meta.coerced_input_fields.contains(class_prop) {
            plain_keys.push(TcbExpr::quote_and_escape(class_prop));
        } else {
            let prop_name = format!("ngAcceptInputType_{class_prop}");
            let is_unsafe = is_unsafe_object_key(class_prop);
            let access = if is_unsafe {
                format!("[{}]", TcbExpr::quote_and_escape(&prop_name))
            } else {
                format!(".{prop_name}")
            };
            let coercion_type = entry
                .transform_type
                .clone()
                .unwrap_or_else(|| format!("typeof {type_ref}{access}"));
            let key = if is_unsafe {
                TcbExpr::quote_and_escape(class_prop)
            } else {
                class_prop.clone()
            };
            coerced_keys.push(format!("{key}: {coercion_type}"));
        }
    }

    if !plain_keys.is_empty() {
        init_type = Some(format!(
            "Pick<{type_ref_with_generics}, {}>",
            plain_keys.join(" | ")
        ));
    }
    if !coerced_keys.is_empty() {
        let mut coerced_literal = String::from("{\n");
        for key in &coerced_keys {
            coerced_literal.push_str(key);
            coerced_literal.push_str(";\n");
        }
        coerced_literal.push('}');
        init_type = Some(match init_type {
            Some(prev) => format!("{prev} & {coerced_literal}"),
            None => coerced_literal,
        });
    }
    if !signal_input_keys.is_empty() {
        let unwrap_ext = R3Identifiers::unwrap_directive_signal_inputs();
        let unwrap_ref = env.reference_external_symbol(
            unwrap_ext.module_name.as_deref().unwrap_or("@angular/core"),
            unwrap_ext
                .name
                .as_deref()
                .unwrap_or("ɵUnwrapDirectiveSignalInputs"),
        );
        let unwrap_expr = format!(
            "{}<{type_ref_with_generics}, {}>",
            unwrap_ref.print(),
            signal_input_keys.join(" | ")
        );
        init_type = Some(match init_type {
            Some(prev) => format!("{prev} & {unwrap_expr}"),
            None => unwrap_expr,
        });
    }

    format!("init: {}", init_type.as_deref().unwrap_or("{}"))
}

fn generate_generic_args(type_parameters: Option<&[TcbTypeParameter]>) -> String {
    match type_parameters {
        None | Some([]) => String::new(),
        Some(params) => {
            let names = params
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            format!("<{names}>")
        }
    }
}

fn type_parameters_with_default_types(params: Option<&[TcbTypeParameter]>) -> String {
    match params {
        None | Some([]) => String::new(),
        Some(params) => {
            let reps = params
                .iter()
                .map(|p| p.representation_with_default.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            format!("<{reps}>")
        }
    }
}
