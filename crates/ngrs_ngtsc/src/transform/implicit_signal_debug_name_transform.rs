//! Implicit `debugName` injection transform for Angular signal primitives (`signal`, `computed`,
//! `linkedSignal`, `input`, `model`, `viewChild`, `viewChildren`, `contentChild`,
//! `contentChildren`, `effect`, `afterRenderEffect`, `resource`, and `httpResource`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/transform/src/implicit_signal_debug_name_transform.ts`.

use std::rc::Rc;

use tsrs_ast::{
    Kind, Node, NodeFactory, NodeFlags, NodeVisitorHooks, SourceFile, TokenFlags,
    is_binary_expression, is_call_expression, is_expression_statement, is_identifier,
    is_object_literal_expression, is_property_access_expression, is_property_assignment,
    is_property_declaration, is_variable_declaration, new_node_visitor,
};
use tsrs_core::P;
use tsrs_printer::EmitContext;

use crate::reflection::ReflectionHost;
use crate::translator::default_translator_emit_context;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SignalPackage {
    Core,
    Common,
}

impl SignalPackage {
    const fn prefix(self) -> &'static str {
        match self {
            Self::Core => "@angular/core",
            Self::Common => "@angular/common",
        }
    }
}

fn lookup_signal_package(fn_name: &str) -> Option<SignalPackage> {
    match fn_name {
        "signal" | "computed" | "linkedSignal" | "input" | "model" | "viewChild"
        | "viewChildren" | "contentChild" | "contentChildren" | "effect" | "afterRenderEffect"
        | "resource" | "rxResource" => Some(SignalPackage::Core),
        "httpResource" => Some(SignalPackage::Common),
        _ => None,
    }
}

fn is_signal_function_identifier(expr: P<Node>) -> bool {
    is_identifier(expr) && lookup_signal_package(expr.text()).is_some()
}

fn is_required_input_function(expr: P<Node>) -> bool {
    if is_property_access_expression(expr) {
        let pa = expr.as_property_access_expression();
        if is_identifier(pa.name()) && is_identifier(pa.expression()) {
            let access_name = pa.name().text();
            let parent_name = pa.expression().text();
            return access_name == "required" && (parent_name == "input" || parent_name == "model");
        }
    }
    false
}

fn is_signal_with_object_only_definition(call_expr: P<Node>) -> bool {
    let callee = call_expr.as_call_expression().expression();
    if !is_identifier(callee) {
        return false;
    }
    let text = callee.text();
    let args = call_expr.as_call_expression().arguments().nodes();
    let is_computation_linked_signal =
        text == "linkedSignal" && args.first().is_some_and(|&a| is_object_literal_expression(a));
    let is_resource = text == "resource" || text == "rxResource";
    is_computation_linked_signal || is_resource
}

fn expression_uses_angular_imported_symbol(
    reflector: &dyn ReflectionHost,
    expr: P<Node>,
) -> bool {
    if !is_identifier(expr) {
        return false;
    }
    let Some(pkg) = lookup_signal_package(expr.text()) else {
        return false;
    };
    let Some(imp) = reflector.get_import_of_identifier(expr) else {
        return false;
    };
    let expected = pkg.prefix();
    imp.from == expected
        || imp
            .from
            .strip_prefix(expected)
            .is_some_and(|rest| rest.starts_with('/'))
}

fn callee_uses_angular_signal_import(reflector: &dyn ReflectionHost, call_expr: P<Node>) -> bool {
    let callee = call_expr.as_call_expression().expression();
    let target = if is_property_access_expression(callee) {
        callee.as_property_access_expression().expression()
    } else {
        callee
    };
    expression_uses_angular_imported_symbol(reflector, target)
}

fn create_ng_dev_mode_conditional(
    factory: &NodeFactory,
    ctx: P<EmitContext>,
    dev_mode_expr: P<Node>,
    prod_mode_expr: P<Node>,
) -> P<Node> {
    crate::translator::typescript_ast_factory::record_synthetic_leading_comment(
        prod_mode_expr,
        Kind::MultiLineCommentTrivia,
        " istanbul ignore next ",
        false,
    );
    ctx.add_synthetic_leading_comment(
        prod_mode_expr,
        Kind::MultiLineCommentTrivia,
        " istanbul ignore next ",
        false,
    );
    let cond = factory.new_conditional_expression(
        factory.new_identifier("ngDevMode"),
        factory.new_token(Kind::QuestionToken),
        dev_mode_expr,
        factory.new_token(Kind::ColonToken),
        prod_mode_expr,
    );
    factory.new_parenthesized_expression(cond)
}

fn insert_debug_name_into_call_expression(
    factory: &NodeFactory,
    ctx: P<EmitContext>,
    call_node: P<Node>,
    debug_name: &str,
) -> P<Node> {
    let call = call_node.as_call_expression();
    let callee = call.expression();
    let args = call.arguments().nodes();
    if args.last().is_some_and(|&a| tsrs_ast::is_spread_element(a)) {
        return call_node;
    }
    let is_required_input = is_required_input_function(callee);
    let has_no_args = args.is_empty();
    let config_position = usize::from(
        !(has_no_args || is_signal_with_object_only_definition(call_node) || is_required_input),
    );
    let existing_arg = args.get(config_position).copied();

    if let Some(existing) = existing_arg {
        if !is_object_literal_expression(existing) {
            return call_node;
        }
        let already_has_debug_name = existing
            .as_object_literal_expression()
            .properties()
            .nodes()
            .iter()
            .any(|&prop| {
                (is_property_assignment(prop)
                    && prop
                        .name()
                        .is_some_and(|n| is_identifier(n) && n.text() == "debugName"))
                    || (tsrs_ast::is_spread_assignment(prop)
                        && tsrs_ast::is_parenthesized_expression(
                            prop.as_spread_assignment().expression(),
                        )
                        && tsrs_ast::is_conditional_expression(
                            prop.as_spread_assignment()
                                .expression()
                                .as_parenthesized_expression()
                                .expression(),
                        ))
            });
        if already_has_debug_name {
            return call_node;
        }
    }

    let debug_name_prop = factory.new_property_assignment(
        None,
        factory.new_identifier("debugName"),
        None,
        None,
        factory.new_string_literal(factory.alloc_text(debug_name), TokenFlags::None),
    );

    let new_args: Vec<P<Node>> = if let Some(existing) = existing_arg {
        let dev_obj =
            factory.new_object_literal_expression(factory.new_node_list(vec![debug_name_prop]), false);
        let prod_obj =
            factory.new_object_literal_expression(factory.new_node_list(Vec::new()), false);
        let spread = factory
            .new_spread_assignment(create_ng_dev_mode_conditional(factory, ctx, dev_obj, prod_obj));
        let mut props = Vec::with_capacity(
            1 + existing
                .as_object_literal_expression()
                .properties()
                .nodes()
                .len(),
        );
        props.push(spread);
        props.extend_from_slice(existing.as_object_literal_expression().properties().nodes());
        let transformed_arg =
            factory.new_object_literal_expression(factory.new_node_list(props), false);
        args.iter()
            .map(|&arg| if arg == existing { transformed_arg } else { arg })
            .collect()
    } else {
        let mut spread_args = Vec::with_capacity(2);
        if has_no_args && !is_required_input {
            spread_args.push(factory.new_identifier("undefined"));
        }
        spread_args.push(
            factory.new_object_literal_expression(factory.new_node_list(vec![debug_name_prop]), false),
        );
        let dev_arr =
            factory.new_array_literal_expression(factory.new_node_list(spread_args), false);
        let prod_arr =
            factory.new_array_literal_expression(factory.new_node_list(Vec::new()), false);
        let spread = factory
            .new_spread_element(create_ng_dev_mode_conditional(factory, ctx, dev_arr, prod_arr));
        crate::translator::typescript_ast_factory::record_synthetic_leading_comment(
            spread,
            Kind::MultiLineCommentTrivia,
            " @ts-ignore ",
            true,
        );
        ctx.add_synthetic_leading_comment(
            spread,
            Kind::MultiLineCommentTrivia,
            " @ts-ignore ",
            true,
        );

        let mut combined = Vec::with_capacity(args.len() + 1);
        combined.extend_from_slice(args);
        combined.push(spread);
        combined
    };

    factory.update_call_expression(
        call_node,
        callee,
        call.question_dot_token(),
        call.type_arguments(),
        factory.new_node_list(new_args),
        NodeFlags::None,
    )
}

fn has_signal_call_shape(call_node: P<Node>) -> bool {
    if !is_call_expression(call_node) {
        return false;
    }
    let mut expr = call_node.as_call_expression().expression();
    if is_property_access_expression(expr) {
        expr = expr.as_property_access_expression().expression();
    }
    is_signal_function_identifier(expr)
}

fn declaration_name_text(name_node: P<Node>) -> Option<&'static str> {
    if is_identifier(name_node) || tsrs_ast::is_private_identifier(name_node) {
        Some(name_node.text())
    } else {
        None
    }
}

/// Fast substring scan returning `false` when `source_text` cannot contain any Angular signal
/// primitive identifier (`signal`, `computed`, `linkedSignal`, `input`, `model`, `viewChild`,
/// `viewChildren`, `contentChild`, `contentChildren`, `effect`, `afterRenderEffect`, `resource`,
/// `httpResource`).
#[inline]
pub fn may_contain_angular_signal_call(source_text: &str) -> bool {
    const KEYWORDS: &[&str] = &[
        "signal",
        "computed",
        "linkedSignal",
        "input",
        "model",
        "viewChild",
        "contentChild",
        "effect",
        "afterRenderEffect",
        "resource",
        "rxResource",
        "httpResource",
    ];
    KEYWORDS.iter().any(|kw| source_text.contains(kw))
}

fn try_callee_uses_angular_signal_import_parallel(call_expr: P<Node>) -> Option<bool> {
    let callee = call_expr.as_call_expression().expression();
    let target = if is_property_access_expression(callee) {
        callee.as_property_access_expression().expression()
    } else {
        callee
    };
    if !is_identifier(target) {
        return Some(false);
    }
    let Some(pkg) = lookup_signal_package(target.text()) else {
        return Some(false);
    };
    let imp_opt = crate::reflection::typescript::try_bound_direct_import_lookup(target, false)?;
    let Some(imp) = imp_opt else {
        return Some(false);
    };
    let expected = pkg.prefix();
    Some(
        imp.from == expected
            || imp
                .from
                .strip_prefix(expected)
                .is_some_and(|rest| rest.starts_with('/')),
    )
}

/// Worker-safe lock-free counterpart of [`collect_verified_angular_signal_calls`] over an
/// already-bound non-`.d.ts` [`SourceFile`]. Returns `None` only if the file requires
/// `ReflectionHost` / `Checker` resolution (e.g. ambient `declare module` in a `.ts` file).
pub fn try_collect_verified_angular_signal_calls_parallel(
    root_node: P<SourceFile>,
) -> Option<rustc_hash::FxHashSet<P<Node>>> {
    if !may_contain_angular_signal_call(root_node.text()) {
        return Some(rustc_hash::FxHashSet::default());
    }
    if root_node.is_declaration_file()
        || root_node.symbol().is_none()
        || root_node
            .statements()
            .nodes()
            .iter()
            .any(|&s| crate::reflection::typescript::is_non_global_module_decl(s))
    {
        return None;
    }

    let mut verified = rustc_hash::FxHashSet::default();
    let mut bailed = false;

    fn walk(
        node: P<Node>,
        out: &mut rustc_hash::FxHashSet<P<Node>>,
        bailed: &mut bool,
    ) {
        if *bailed {
            return;
        }
        if is_variable_declaration(node)
            && let Some(init) = node.as_variable_declaration().initializer()
            && has_signal_call_shape(init)
            && node.name().and_then(declaration_name_text).is_some()
        {
            match try_callee_uses_angular_signal_import_parallel(init) {
                Some(true) => {
                    out.insert(init);
                }
                Some(false) => {}
                None => {
                    *bailed = true;
                    return;
                }
            }
        } else if is_expression_statement(node) {
            let expr = node.as_expression_statement().expression();
            if is_binary_expression(expr) {
                let bin = expr.as_binary_expression();
                if bin.operator_token().kind() == Kind::EqualsToken
                    && is_property_access_expression(bin.left())
                    && is_identifier(bin.left().as_property_access_expression().name())
                    && has_signal_call_shape(bin.right())
                {
                    match try_callee_uses_angular_signal_import_parallel(bin.right()) {
                        Some(true) => {
                            out.insert(bin.right());
                        }
                        Some(false) => {}
                        None => {
                            *bailed = true;
                            return;
                        }
                    }
                }
            }
        } else if is_property_declaration(node)
            && let Some(init) = node.as_property_declaration().initializer()
            && has_signal_call_shape(init)
            && node.name().and_then(declaration_name_text).is_some()
        {
            match try_callee_uses_angular_signal_import_parallel(init) {
                Some(true) => {
                    out.insert(init);
                }
                Some(false) => {}
                None => {
                    *bailed = true;
                    return;
                }
            }
        }

        node.for_each_child(&mut |child| {
            walk(child, out, bailed);
            *bailed
        });
    }

    walk(root_node.as_node(), &mut verified, &mut bailed);
    (!bailed).then_some(verified)
}

/// Collects all `CallExpression` `P<Node>`s in `root_node` that match an Angular signal primitive
/// declaration/assignment shape AND resolve via `reflector` to `@angular/core` or `@angular/common`.
///
/// Runs on the main thread so subsequent [`signal_metadata_transform_preverified`] execution on
/// worker threads requires zero `ReflectionHost` access.
pub fn collect_verified_angular_signal_calls(
    root_node: P<SourceFile>,
    reflector: &dyn ReflectionHost,
) -> rustc_hash::FxHashSet<P<Node>> {
    if !may_contain_angular_signal_call(root_node.text()) {
        return rustc_hash::FxHashSet::default();
    }

    let mut verified = rustc_hash::FxHashSet::default();
    fn walk(
        node: P<Node>,
        reflector: &dyn ReflectionHost,
        out: &mut rustc_hash::FxHashSet<P<Node>>,
    ) {
        if is_variable_declaration(node)
            && let Some(init) = node.as_variable_declaration().initializer()
            && has_signal_call_shape(init)
            && node.name().and_then(declaration_name_text).is_some()
            && callee_uses_angular_signal_import(reflector, init)
        {
            out.insert(init);
        } else if is_expression_statement(node) {
            let expr = node.as_expression_statement().expression();
            if is_binary_expression(expr) {
                let bin = expr.as_binary_expression();
                if bin.operator_token().kind() == Kind::EqualsToken
                    && is_property_access_expression(bin.left())
                    && is_identifier(bin.left().as_property_access_expression().name())
                    && has_signal_call_shape(bin.right())
                    && callee_uses_angular_signal_import(reflector, bin.right())
                {
                    out.insert(bin.right());
                }
            }
        } else if is_property_declaration(node)
            && let Some(init) = node.as_property_declaration().initializer()
            && has_signal_call_shape(init)
            && node.name().and_then(declaration_name_text).is_some()
            && callee_uses_angular_signal_import(reflector, init)
        {
            out.insert(init);
        }

        node.for_each_child(&mut |child| {
            walk(child, reflector, out);
            false
        });
    }

    walk(root_node.as_node(), reflector, &mut verified);
    verified
}

/// Thread-safe variant of [`signal_metadata_transform`] consuming pre-verified `CallExpression`
/// nodes collected by [`collect_verified_angular_signal_calls`].
pub fn signal_metadata_transform_preverified(
    root_node: P<SourceFile>,
    verified_calls: &rustc_hash::FxHashSet<P<Node>>,
    emit_context: Option<P<EmitContext>>,
) -> P<SourceFile> {
    if verified_calls.is_empty() {
        return root_node;
    }

    let ctx = emit_context.unwrap_or_else(default_translator_emit_context);
    let factory = ctx.factory.as_node_factory().clone();
    let factory_cb = factory.clone();

    // SAFETY: `node_visitor` is dropped before this function returns, so `verified_calls` strictly
    // outlives all visitor callbacks.
    let verified_static: &'static rustc_hash::FxHashSet<P<Node>> =
        unsafe { std::mem::transmute(verified_calls) };

    let is_verified = move |call_node: P<Node>| -> bool {
        let orig = ctx.most_original(Some(call_node)).unwrap_or(call_node);
        verified_static.contains(&call_node) || verified_static.contains(&orig)
    };

    let visit_fn: tsrs_ast::VisitFn = Rc::new(move |ts_visitor, node| {
        if is_variable_declaration(node)
            && let Some(init) = node.as_variable_declaration().initializer()
            && has_signal_call_shape(init)
            && is_verified(init)
            && let Some(name_node) = node.name()
            && let Some(debug_name) = declaration_name_text(name_node)
        {
            let vd = node.as_variable_declaration();
            let updated_init =
                insert_debug_name_into_call_expression(&factory_cb, ctx, init, debug_name);
            return Some(factory_cb.update_variable_declaration(
                node,
                vd.name(),
                vd.exclamation_token(),
                vd.type_(),
                Some(updated_init),
            ));
        }

        if is_expression_statement(node) {
            let expr = node.as_expression_statement().expression();
            if is_binary_expression(expr) {
                let bin = expr.as_binary_expression();
                if bin.operator_token().kind() == Kind::EqualsToken
                    && is_property_access_expression(bin.left())
                    && has_signal_call_shape(bin.right())
                    && is_verified(bin.right())
                {
                    let prop_name = bin.left().as_property_access_expression().name();
                    if is_identifier(prop_name) {
                        let updated_call = insert_debug_name_into_call_expression(
                            &factory_cb,
                            ctx,
                            bin.right(),
                            prop_name.text(),
                        );
                        let updated_bin = factory_cb.new_binary_expression(
                            None,
                            bin.left(),
                            None,
                            bin.operator_token(),
                            updated_call,
                        );
                        return Some(factory_cb.update_expression_statement(node, updated_bin));
                    }
                }
            }
        }

        if is_property_declaration(node)
            && let Some(init) = node.as_property_declaration().initializer()
            && has_signal_call_shape(init)
            && is_verified(init)
            && let Some(name_node) = node.name()
            && let Some(debug_name) = declaration_name_text(name_node)
        {
            let pd = node.as_property_declaration();
            let updated_init =
                insert_debug_name_into_call_expression(&factory_cb, ctx, init, debug_name);
            return Some(factory_cb.update_property_declaration(
                node,
                node.modifiers(),
                pd.name(),
                pd.postfix_token(),
                pd.type_(),
                Some(updated_init),
            ));
        }

        ts_visitor.visit_each_child(Some(node))
    });

    let mut node_visitor =
        new_node_visitor(Some(visit_fn), Some(factory), NodeVisitorHooks::default());
    node_visitor
        .visit_node(Some(root_node.as_node()))
        .map_or(root_node, |n| n.as_source_file_p())
}

/// Transforms `root_node` by injecting `ngDevMode`-guarded `{ debugName: "..." }` options into
/// Angular signal primitive calls in variable declarations, class property declarations, and
/// `this.<prop> = signal(...)` assignments.
///
/// Mirrors `signalMetadataTransform` in
/// `@angular/compiler-cli/src/ngtsc/transform/src/implicit_signal_debug_name_transform.ts`.
pub fn signal_metadata_transform(
    root_node: P<SourceFile>,
    reflector: &dyn ReflectionHost,
    emit_context: Option<P<EmitContext>>,
) -> P<SourceFile> {
    if !may_contain_angular_signal_call(root_node.text()) {
        return root_node;
    }
    let ctx = emit_context.unwrap_or_else(default_translator_emit_context);
    let factory = ctx.factory.as_node_factory().clone();
    let factory_cb = factory.clone();

    // SAFETY: `node_visitor` is dropped before this function returns, so `reflector` strictly
    // outlives all visitor callbacks.
    let reflector_static: &'static dyn ReflectionHost = unsafe { std::mem::transmute(reflector) };

    let visit_fn: tsrs_ast::VisitFn = Rc::new(move |ts_visitor, node| {
        if is_variable_declaration(node)
            && let Some(init) = node.as_variable_declaration().initializer()
            && has_signal_call_shape(init)
            && callee_uses_angular_signal_import(reflector_static, init)
            && let Some(name_node) = node.name()
            && let Some(debug_name) = declaration_name_text(name_node)
        {
            let vd = node.as_variable_declaration();
            let updated_init =
                insert_debug_name_into_call_expression(&factory_cb, ctx, init, debug_name);
            return Some(factory_cb.update_variable_declaration(
                node,
                vd.name(),
                vd.exclamation_token(),
                vd.type_(),
                Some(updated_init),
            ));
        }

        if is_expression_statement(node) {
            let expr = node.as_expression_statement().expression();
            if is_binary_expression(expr) {
                let bin = expr.as_binary_expression();
                if bin.operator_token().kind() == Kind::EqualsToken
                    && is_property_access_expression(bin.left())
                    && has_signal_call_shape(bin.right())
                    && callee_uses_angular_signal_import(reflector_static, bin.right())
                {
                    let prop_name = bin.left().as_property_access_expression().name();
                    if is_identifier(prop_name) {
                        let updated_call = insert_debug_name_into_call_expression(
                            &factory_cb,
                            ctx,
                            bin.right(),
                            prop_name.text(),
                        );
                        let updated_bin = factory_cb.new_binary_expression(
                            None,
                            bin.left(),
                            None,
                            bin.operator_token(),
                            updated_call,
                        );
                        return Some(factory_cb.update_expression_statement(node, updated_bin));
                    }
                }
            }
        }

        if is_property_declaration(node)
            && let Some(init) = node.as_property_declaration().initializer()
            && has_signal_call_shape(init)
            && callee_uses_angular_signal_import(reflector_static, init)
            && let Some(name_node) = node.name()
            && let Some(debug_name) = declaration_name_text(name_node)
        {
            let pd = node.as_property_declaration();
            let updated_init =
                insert_debug_name_into_call_expression(&factory_cb, ctx, init, debug_name);
            return Some(factory_cb.update_property_declaration(
                node,
                node.modifiers(),
                pd.name(),
                pd.postfix_token(),
                pd.type_(),
                Some(updated_init),
            ));
        }

        ts_visitor.visit_each_child(Some(node))
    });

    let mut node_visitor =
        new_node_visitor(Some(visit_fn), Some(factory), NodeVisitorHooks::default());
    node_visitor
        .visit_node(Some(root_node.as_node()))
        .map_or(root_node, |n| n.as_source_file_p())
}
