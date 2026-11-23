//! Port of `@angular/compiler/src/typecheck/type_check_block.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/type_check_block.ts`

use crate::render3::r3_identifiers::Identifiers as R3Identifiers;
use crate::render3::util::is_unsafe_object_key;

use crate::typecheck::api::{
    TcbComponentMetadata, TcbEnvironment, TcbTypeCheckBlockMetadata, TcbTypeParameter,
    TypeCtorMetadata,
};
use crate::typecheck::host_bindings::create_host_bindings_block_guard;
use crate::typecheck::oob::OutOfBandDiagnosticRecorder;
use crate::typecheck::ops::codegen::{TcbExpr, get_statements_block};
use crate::typecheck::ops::context::Context;
use crate::typecheck::ops::scope::{Scope, TcbScopedNode};
use crate::typecheck::schema::DomSchemaChecker;

/// Composes a TypeScript Type Check Block (`function <name>(this: ...) { ... }`) for a component's
/// template and/or host bindings.
pub fn generate_type_check_block(
    env: &mut dyn TcbEnvironment,
    component: &TcbComponentMetadata,
    name: &str,
    meta: &TcbTypeCheckBlockMetadata<'_>,
    dom_schema_checker: &mut dyn DomSchemaChecker,
    oob_recorder: &mut dyn OutOfBandDiagnosticRecorder,
) -> String {
    let ctx_raw_type = env.reference_tcb_value(&component.r#ref);
    let use_context_generic_type = env.config().use_context_generic_type;

    let type_params_str = match (use_context_generic_type, component.type_parameters.as_deref()) {
        (false, _) | (_, None | Some([])) => String::new(),
        (true, Some(params)) => {
            let joined = params
                .iter()
                .map(|p| p.representation.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            format!("<{joined}>")
        }
    };

    let type_args_str = match component.type_arguments.as_deref() {
        None | Some([]) => String::new(),
        Some(args) => format!("<{}>", args.join(", ")),
    };

    let this_param_str = format!("this: {}{type_args_str}", ctx_raw_type.print());

    let mut tcb = Context::new(
        env,
        dom_schema_checker,
        oob_recorder,
        meta.id.clone(),
        meta.bound_target,
        meta.pipes.as_ref(),
        &meta.schemas,
        meta.is_standalone,
        meta.preserve_whitespaces,
    );

    let mut statements: Vec<String> = Vec::new();

    let template_nodes = tcb.bound_target.target().template.clone();
    if let Some(tpl_nodes) = &template_nodes {
        let template_scope = Scope::for_nodes(&mut tcb, None, None, Some(tpl_nodes), None);
        statements.push(render_block_statements(&mut tcb, template_scope, "true"));
    }

    let host_node = tcb.bound_target.target().host.as_ref().map(|h| h.node.clone());
    if let Some(host_el) = host_node {
        let host_scope = Scope::for_nodes(
            &mut tcb,
            None,
            Some(TcbScopedNode::HostElement(host_el)),
            None,
            None,
        );
        let guard = create_host_bindings_block_guard();
        statements.push(render_block_statements(&mut tcb, host_scope, &guard));
    }

    let body_str = format!("{{\n{}\n}}", statements.join("\n"));
    let func_decl_str = format!("function {name}{type_params_str}({this_param_str}) {body_str}");

    format!("/*{}*/\n{func_decl_str}", meta.id)
}

fn render_block_statements(
    tcb: &mut Context<'_>,
    scope: Scope,
    wrapper_expression: &str,
) -> String {
    let scope_statements = scope.render(tcb);
    let mut all_statements = tcb.env.get_prelude_statements();
    all_statements.extend(scope_statements);
    let statements = get_statements_block(&all_statements, false);
    format!("if ({wrapper_expression}) {{\n{statements}\n}}")
}

/// Generates a non-inline type constructor declaration or constant expression for a generic
/// directive (`const _ctor1: <T = any>(init: Pick<Dir<T>, ...>) => Dir<T> = null!` or
/// `declare function _ctor1...`).
pub fn generate_type_ctor_declaration_fn(
    env: &mut dyn TcbEnvironment,
    meta: &TypeCtorMetadata,
    node_type_ref: &TcbExpr,
    type_params: Option<&[TcbTypeParameter]>,
) -> TcbExpr {
    let type_ref = node_type_ref.print();
    let type_ref_with_generics = match type_params {
        None | Some([]) => type_ref.clone(),
        Some(params) => {
            let names = params
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            format!("{type_ref}<{names}>")
        }
    };
    let type_params_with_defaults = match type_params {
        None | Some([]) => String::new(),
        Some(params) => {
            let reps = params
                .iter()
                .map(|p| p.representation_with_default.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            format!("<{reps}>")
        }
    };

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

    let mut init_type: Option<String> = None;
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

    let init_param = format!("init: {}", init_type.as_deref().unwrap_or("{}"));
    let source = if meta.body {
        format!(
            "const {}: {type_params_with_defaults}({init_param}) => {type_ref_with_generics} = null!",
            meta.fn_name
        )
    } else {
        format!(
            "declare function {}{type_params_with_defaults}({init_param}): {type_ref_with_generics}",
            meta.fn_name
        )
    };
    TcbExpr::new(source)
}
