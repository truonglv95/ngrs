//! Port of `@angular/compiler/src/template/pipeline/src/instruction.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/instruction.ts`

use crate::output::output_ast as o;
use crate::render3::r3_identifiers::Identifiers;
use crate::util::ParseSourceSpan;

use super::super::ir;

#[inline]
fn opt_int_literal(val: Option<usize>) -> o::Expression {
    match val {
        Some(v) => o::literal(v),
        None => o::literal(o::LiteralValue::Null),
    }
}

#[inline]
fn opt_str_literal(val: Option<&str>) -> o::Expression {
    match val {
        Some(s) => o::literal(s),
        None => o::literal(o::LiteralValue::Null),
    }
}

#[inline]
fn call_op<OpT: From<ir::StatementOp>>(
    instruction: o::ExternalReference,
    args: Vec<o::Expression>,
    source_span: Option<ParseSourceSpan>,
) -> OpT {
    let expr = o::import_expr(instruction).call_fn_with_options(
        args,
        source_span.clone(),
        false,
        Vec::new(),
    );
    OpT::from(ir::create_statement_op(o::Statement::Expression(
        o::ExpressionStmt::new(expr, source_span, Vec::new()),
    )))
}

fn element_or_container_base(
    instruction: o::ExternalReference,
    slot: usize,
    tag: Option<&str>,
    const_index: Option<usize>,
    local_ref_index: Option<usize>,
    source_span: ParseSourceSpan,
) -> ir::CreateOp {
    let mut args: Vec<o::Expression> = vec![o::literal(slot)];
    if let Some(tag) = tag {
        args.push(o::literal(tag));
    }
    if let Some(local_ref_idx) = local_ref_index {
        args.push(opt_int_literal(const_index));
        args.push(o::literal(local_ref_idx));
    } else if let Some(const_idx) = const_index {
        args.push(o::literal(const_idx));
    }
    call_op(instruction, args, Some(source_span))
}

#[allow(clippy::too_many_arguments)]
fn template_base(
    instruction: o::ExternalReference,
    slot: usize,
    template_fn_ref: o::Expression,
    decls: usize,
    vars: usize,
    tag: Option<&str>,
    const_index: Option<usize>,
    local_refs: Option<usize>,
    source_span: ParseSourceSpan,
) -> ir::CreateOp {
    let mut args = vec![
        o::literal(slot),
        template_fn_ref,
        o::literal(decls),
        o::literal(vars),
        opt_str_literal(tag),
        opt_int_literal(const_index),
    ];
    if let Some(local_refs_idx) = local_refs {
        args.push(o::literal(local_refs_idx));
        args.push(o::import_expr(Identifiers::template_ref_extractor()));
    }
    while args.last().is_some_and(o::is_null) {
        args.pop();
    }
    call_op(instruction, args, Some(source_span))
}

fn property_base(
    instruction: o::ExternalReference,
    name: &str,
    expression: ir::BindingExpression,
    sanitizer: Option<o::Expression>,
    source_span: ParseSourceSpan,
) -> ir::UpdateOp {
    let mut args = vec![o::literal(name)];
    match expression {
        ir::BindingExpression::Interpolation(interp) => {
            args.push(interpolation_to_expression(&interp, Some(source_span.clone())));
        }
        ir::BindingExpression::Expression(expr) => {
            args.push(expr);
        }
    }
    if let Some(sanitizer) = sanitizer {
        args.push(sanitizer);
    }
    call_op(instruction, args, Some(source_span))
}

// ============================================================================
// Creation & Update Ivy Instruction Builders
// ============================================================================

pub fn element(
    slot: usize,
    tag: &str,
    const_index: Option<usize>,
    local_ref_index: Option<usize>,
    source_span: ParseSourceSpan,
) -> ir::CreateOp {
    element_or_container_base(
        Identifiers::element(),
        slot,
        Some(tag),
        const_index,
        local_ref_index,
        source_span,
    )
}

pub fn element_start(
    slot: usize,
    tag: &str,
    const_index: Option<usize>,
    local_ref_index: Option<usize>,
    source_span: ParseSourceSpan,
) -> ir::CreateOp {
    element_or_container_base(
        Identifiers::element_start(),
        slot,
        Some(tag),
        const_index,
        local_ref_index,
        source_span,
    )
}

pub fn foreign_component(
    slot: usize,
    foreign_component_ref: o::Expression,
    props: Option<o::Expression>,
    source_span: Option<ParseSourceSpan>,
) -> ir::CreateOp {
    let mut args = vec![o::literal(slot), foreign_component_ref];
    if let Some(props) = props {
        args.push(props);
    }
    call_op(Identifiers::foreign_component(), args, source_span)
}

pub fn foreign_content(
    slot: usize,
    foreign_component_index: usize,
    parameterized: bool,
) -> o::Expression {
    let fn_ref = if parameterized {
        Identifiers::foreign_content_fn()
    } else {
        Identifiers::foreign_content()
    };
    o::import_expr(fn_ref).call_fn(vec![o::literal(slot), o::literal(foreign_component_index)])
}

pub fn element_end(source_span: Option<ParseSourceSpan>) -> ir::CreateOp {
    call_op(Identifiers::element_end(), Vec::new(), source_span)
}

pub fn element_container_start(
    slot: usize,
    const_index: Option<usize>,
    local_ref_index: Option<usize>,
    source_span: ParseSourceSpan,
) -> ir::CreateOp {
    element_or_container_base(
        Identifiers::element_container_start(),
        slot,
        None,
        const_index,
        local_ref_index,
        source_span,
    )
}

pub fn element_container(
    slot: usize,
    const_index: Option<usize>,
    local_ref_index: Option<usize>,
    source_span: ParseSourceSpan,
) -> ir::CreateOp {
    element_or_container_base(
        Identifiers::element_container(),
        slot,
        None,
        const_index,
        local_ref_index,
        source_span,
    )
}

pub fn element_container_end() -> ir::CreateOp {
    call_op(Identifiers::element_container_end(), Vec::new(), None)
}

#[allow(clippy::too_many_arguments)]
pub fn template(
    slot: usize,
    template_fn_ref: o::Expression,
    decls: usize,
    vars: usize,
    tag: Option<&str>,
    const_index: Option<usize>,
    local_refs: Option<usize>,
    source_span: ParseSourceSpan,
) -> ir::CreateOp {
    template_base(
        Identifiers::template_create(),
        slot,
        template_fn_ref,
        decls,
        vars,
        tag,
        const_index,
        local_refs,
        source_span,
    )
}

pub fn disable_bindings() -> ir::CreateOp {
    call_op(Identifiers::disable_bindings(), Vec::new(), None)
}

pub fn enable_bindings() -> ir::CreateOp {
    call_op(Identifiers::enable_bindings(), Vec::new(), None)
}

pub fn listener(
    name: &str,
    handler_fn: o::Expression,
    event_target_resolver: Option<o::ExternalReference>,
    synthetic_host: bool,
    source_span: ParseSourceSpan,
) -> ir::CreateOp {
    let mut args = vec![o::literal(name), handler_fn];
    if let Some(resolver) = event_target_resolver {
        args.push(o::import_expr(resolver));
    }
    let id = if synthetic_host {
        Identifiers::synthetic_host_listener()
    } else {
        Identifiers::listener()
    };
    call_op(id, args, Some(source_span))
}

pub fn two_way_binding_set(target: o::Expression, value: o::Expression) -> o::Expression {
    o::import_expr(Identifiers::two_way_binding_set()).call_fn(vec![target, value])
}

pub fn two_way_listener(
    name: &str,
    handler_fn: o::Expression,
    source_span: ParseSourceSpan,
) -> ir::CreateOp {
    call_op(
        Identifiers::two_way_listener(),
        vec![o::literal(name), handler_fn],
        Some(source_span),
    )
}

pub fn pipe(slot: usize, name: &str) -> ir::CreateOp {
    call_op(
        Identifiers::pipe(),
        vec![o::literal(slot), o::literal(name)],
        None,
    )
}

pub fn namespace_html() -> ir::CreateOp {
    call_op(Identifiers::namespace_html(), Vec::new(), None)
}

pub fn namespace_svg() -> ir::CreateOp {
    call_op(Identifiers::namespace_svg(), Vec::new(), None)
}

pub fn namespace_math() -> ir::CreateOp {
    call_op(Identifiers::namespace_math_ml(), Vec::new(), None)
}

pub fn advance(delta: usize, source_span: ParseSourceSpan) -> ir::UpdateOp {
    let args = if delta > 1 {
        vec![o::literal(delta)]
    } else {
        Vec::new()
    };
    call_op(Identifiers::advance(), args, Some(source_span))
}

pub fn reference(slot: usize) -> o::Expression {
    o::import_expr(Identifiers::reference()).call_fn(vec![o::literal(slot)])
}

pub fn next_context(steps: usize) -> o::Expression {
    let args = if steps == 1 {
        Vec::new()
    } else {
        vec![o::literal(steps)]
    };
    o::import_expr(Identifiers::next_context()).call_fn(args)
}

pub fn get_current_view() -> o::Expression {
    o::import_expr(Identifiers::get_current_view()).call_fn(Vec::new())
}

pub fn restore_view(saved_view: o::Expression) -> o::Expression {
    o::import_expr(Identifiers::restore_view()).call_fn(vec![saved_view])
}

pub fn reset_view(return_value: o::Expression) -> o::Expression {
    o::import_expr(Identifiers::reset_view()).call_fn(vec![return_value])
}

pub fn invalid(source_span: Option<ParseSourceSpan>) -> o::Expression {
    o::import_expr(Identifiers::invalid()).call_fn_with_options(
        Vec::new(),
        source_span,
        false,
        Vec::new(),
    )
}

pub fn text(
    slot: usize,
    initial_value: &str,
    source_span: Option<ParseSourceSpan>,
) -> ir::CreateOp {
    let mut args = vec![o::literal(slot)];
    if !initial_value.is_empty() {
        args.push(o::literal(initial_value));
    }
    call_op(Identifiers::text(), args, source_span)
}

#[allow(clippy::too_many_arguments)]
pub fn defer(
    self_slot: usize,
    primary_slot: usize,
    dependency_resolver_fn: Option<o::Expression>,
    loading_slot: Option<usize>,
    placeholder_slot: Option<usize>,
    error_slot: Option<usize>,
    loading_config: Option<o::Expression>,
    placeholder_config: Option<o::Expression>,
    enable_timer_scheduling: bool,
    source_span: Option<ParseSourceSpan>,
    flags: Option<ir::TDeferDetailsFlags>,
) -> ir::CreateOp {
    let null_lit = || o::literal(o::LiteralValue::Null);
    let mut args: Vec<o::Expression> = vec![
        o::literal(self_slot),
        o::literal(primary_slot),
        dependency_resolver_fn.unwrap_or_else(null_lit),
        opt_int_literal(loading_slot),
        opt_int_literal(placeholder_slot),
        opt_int_literal(error_slot),
        loading_config.unwrap_or_else(null_lit),
        placeholder_config.unwrap_or_else(null_lit),
        if enable_timer_scheduling {
            o::import_expr(Identifiers::defer_enable_timer_scheduling())
        } else {
            null_lit()
        },
        match flags {
            Some(f) => o::literal(i64::from(f.bits())),
            None => null_lit(),
        },
    ];

    while args.last().is_some_and(o::is_null) {
        args.pop();
    }

    call_op(Identifiers::defer(), args, source_span)
}

pub fn enable_incremental_hydration_runtime(source_span: Option<ParseSourceSpan>) -> ir::CreateOp {
    call_op(
        Identifiers::enable_incremental_hydration_runtime(),
        Vec::new(),
        source_span,
    )
}

pub fn defer_on(
    trigger: ir::DeferTriggerKind,
    args: Vec<o::Expression>,
    modifier: ir::DeferOpModifierKind,
    source_span: Option<ParseSourceSpan>,
) -> ir::CreateOp {
    let instruction_to_call = match (trigger, modifier) {
        (ir::DeferTriggerKind::Idle, ir::DeferOpModifierKind::None) => Identifiers::defer_on_idle(),
        (ir::DeferTriggerKind::Idle, ir::DeferOpModifierKind::Prefetch) => {
            Identifiers::defer_prefetch_on_idle()
        }
        (ir::DeferTriggerKind::Idle, ir::DeferOpModifierKind::Hydrate) => {
            Identifiers::defer_hydrate_on_idle()
        }
        (ir::DeferTriggerKind::Immediate, ir::DeferOpModifierKind::None) => {
            Identifiers::defer_on_immediate()
        }
        (ir::DeferTriggerKind::Immediate, ir::DeferOpModifierKind::Prefetch) => {
            Identifiers::defer_prefetch_on_immediate()
        }
        (ir::DeferTriggerKind::Immediate, ir::DeferOpModifierKind::Hydrate) => {
            Identifiers::defer_hydrate_on_immediate()
        }
        (ir::DeferTriggerKind::Timer, ir::DeferOpModifierKind::None) => {
            Identifiers::defer_on_timer()
        }
        (ir::DeferTriggerKind::Timer, ir::DeferOpModifierKind::Prefetch) => {
            Identifiers::defer_prefetch_on_timer()
        }
        (ir::DeferTriggerKind::Timer, ir::DeferOpModifierKind::Hydrate) => {
            Identifiers::defer_hydrate_on_timer()
        }
        (ir::DeferTriggerKind::Hover, ir::DeferOpModifierKind::None) => {
            Identifiers::defer_on_hover()
        }
        (ir::DeferTriggerKind::Hover, ir::DeferOpModifierKind::Prefetch) => {
            Identifiers::defer_prefetch_on_hover()
        }
        (ir::DeferTriggerKind::Hover, ir::DeferOpModifierKind::Hydrate) => {
            Identifiers::defer_hydrate_on_hover()
        }
        (ir::DeferTriggerKind::Interaction, ir::DeferOpModifierKind::None) => {
            Identifiers::defer_on_interaction()
        }
        (ir::DeferTriggerKind::Interaction, ir::DeferOpModifierKind::Prefetch) => {
            Identifiers::defer_prefetch_on_interaction()
        }
        (ir::DeferTriggerKind::Interaction, ir::DeferOpModifierKind::Hydrate) => {
            Identifiers::defer_hydrate_on_interaction()
        }
        (ir::DeferTriggerKind::Viewport, ir::DeferOpModifierKind::None) => {
            Identifiers::defer_on_viewport()
        }
        (ir::DeferTriggerKind::Viewport, ir::DeferOpModifierKind::Prefetch) => {
            Identifiers::defer_prefetch_on_viewport()
        }
        (ir::DeferTriggerKind::Viewport, ir::DeferOpModifierKind::Hydrate) => {
            Identifiers::defer_hydrate_on_viewport()
        }
        (ir::DeferTriggerKind::Never, _) => Identifiers::defer_hydrate_never(),
    };
    call_op(instruction_to_call, args, source_span)
}

pub fn projection_def(def: Option<o::Expression>) -> ir::CreateOp {
    call_op(
        Identifiers::projection_def(),
        def.into_iter().collect(),
        None,
    )
}

pub fn projection(
    slot: usize,
    projection_slot_index: usize,
    attributes: Option<o::Expression>,
    fallback_fn_name: Option<&str>,
    fallback_decls: Option<usize>,
    fallback_vars: Option<usize>,
    source_span: ParseSourceSpan,
) -> ir::CreateOp {
    let mut args: Vec<o::Expression> = vec![o::literal(slot)];
    if projection_slot_index != 0 || attributes.is_some() || fallback_fn_name.is_some() {
        args.push(o::literal(projection_slot_index));
        let had_attributes = attributes.is_some();
        if let Some(attrs) = attributes {
            args.push(attrs);
        }
        if let Some(fn_name) = fallback_fn_name {
            if !had_attributes {
                args.push(o::literal(o::LiteralValue::Null));
            }
            args.push(o::variable(fn_name));
            args.push(opt_int_literal(fallback_decls));
            args.push(opt_int_literal(fallback_vars));
        }
    }
    call_op(Identifiers::projection(), args, Some(source_span))
}

pub fn i18n_start(
    slot: usize,
    const_index: usize,
    sub_template_index: Option<usize>,
    source_span: Option<ParseSourceSpan>,
) -> ir::CreateOp {
    let mut args = vec![o::literal(slot), o::literal(const_index)];
    if let Some(sub_idx) = sub_template_index {
        args.push(o::literal(sub_idx));
    }
    call_op(Identifiers::i18n_start(), args, source_span)
}

#[allow(clippy::too_many_arguments)]
pub fn conditional_create(
    slot: usize,
    template_fn_ref: o::Expression,
    decls: usize,
    vars: usize,
    tag: Option<&str>,
    const_index: Option<usize>,
    local_refs: Option<usize>,
    source_span: ParseSourceSpan,
) -> ir::CreateOp {
    template_base(
        Identifiers::conditional_create(),
        slot,
        template_fn_ref,
        decls,
        vars,
        tag,
        const_index,
        local_refs,
        source_span,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn conditional_branch_create(
    slot: usize,
    template_fn_ref: o::Expression,
    decls: usize,
    vars: usize,
    tag: Option<&str>,
    const_index: Option<usize>,
    local_refs: Option<usize>,
    source_span: ParseSourceSpan,
) -> ir::CreateOp {
    template_base(
        Identifiers::conditional_branch_create(),
        slot,
        template_fn_ref,
        decls,
        vars,
        tag,
        const_index,
        local_refs,
        source_span,
    )
}

pub fn boundary_create(slot: usize, source_span: ParseSourceSpan) -> ir::CreateOp {
    call_op(
        Identifiers::boundary_create(),
        vec![o::literal(slot)],
        Some(source_span),
    )
}

pub fn get_boundary(slot: o::Expression) -> o::Expression {
    o::import_expr(Identifiers::get_boundary()).call_fn(vec![slot])
}

pub fn boundary(
    slot: o::Expression,
    processed_expr: o::Expression,
    primary_slot: o::Expression,
    source_span: Option<ParseSourceSpan>,
) -> ir::UpdateOp {
    call_op(
        Identifiers::boundary_update(),
        vec![slot, processed_expr, primary_slot],
        source_span,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn repeater_create(
    slot: usize,
    view_fn_name: &str,
    decls: usize,
    vars: usize,
    tag: Option<&str>,
    const_index: Option<usize>,
    track_by_fn: o::Expression,
    track_by_uses_component_instance: bool,
    empty_view_fn_name: Option<&str>,
    empty_decls: Option<usize>,
    empty_vars: Option<usize>,
    empty_tag: Option<&str>,
    empty_const_index: Option<usize>,
    source_span: Option<ParseSourceSpan>,
) -> ir::CreateOp {
    let mut args = vec![
        o::literal(slot),
        o::variable(view_fn_name),
        o::literal(decls),
        o::literal(vars),
        opt_str_literal(tag),
        opt_int_literal(const_index),
        track_by_fn,
    ];
    if track_by_uses_component_instance || empty_view_fn_name.is_some() {
        args.push(o::literal(track_by_uses_component_instance));
        if let Some(empty_fn) = empty_view_fn_name {
            args.push(o::variable(empty_fn));
            args.push(opt_int_literal(empty_decls));
            args.push(opt_int_literal(empty_vars));
            if empty_tag.is_some() || empty_const_index.is_some() {
                args.push(opt_str_literal(empty_tag));
            }
            if let Some(empty_const) = empty_const_index {
                args.push(o::literal(empty_const));
            }
        }
    }
    call_op(Identifiers::repeater_create(), args, source_span)
}

pub fn repeater(
    collection: o::Expression,
    source_span: Option<ParseSourceSpan>,
) -> ir::UpdateOp {
    call_op(Identifiers::repeater(), vec![collection], source_span)
}

pub fn defer_when(
    modifier: ir::DeferOpModifierKind,
    expr: o::Expression,
    source_span: Option<ParseSourceSpan>,
) -> ir::UpdateOp {
    let id = match modifier {
        ir::DeferOpModifierKind::Prefetch => Identifiers::defer_prefetch_when(),
        ir::DeferOpModifierKind::Hydrate => Identifiers::defer_hydrate_when(),
        ir::DeferOpModifierKind::None => Identifiers::defer_when(),
    };
    call_op(id, vec![expr], source_span)
}

pub fn declare_let(slot: usize, source_span: ParseSourceSpan) -> ir::CreateOp {
    call_op(
        Identifiers::declare_let(),
        vec![o::literal(slot)],
        Some(source_span),
    )
}

pub fn store_let(value: o::Expression, source_span: ParseSourceSpan) -> o::Expression {
    o::import_expr(Identifiers::store_let()).call_fn_with_options(
        vec![value],
        Some(source_span),
        false,
        Vec::new(),
    )
}

pub fn read_context_let(slot: usize) -> o::Expression {
    o::import_expr(Identifiers::read_context_let()).call_fn(vec![o::literal(slot)])
}

pub fn i18n(
    slot: usize,
    const_index: usize,
    sub_template_index: Option<usize>,
    source_span: Option<ParseSourceSpan>,
) -> ir::CreateOp {
    let mut args = vec![o::literal(slot), o::literal(const_index)];
    if let Some(sub_idx) = sub_template_index
        && sub_idx != 0
    {
        args.push(o::literal(sub_idx));
    }
    call_op(Identifiers::i18n(), args, source_span)
}

pub fn i18n_end(end_source_span: Option<ParseSourceSpan>) -> ir::CreateOp {
    call_op(Identifiers::i18n_end(), Vec::new(), end_source_span)
}

pub fn i18n_attributes(slot: usize, i18n_attributes_config: usize) -> ir::CreateOp {
    call_op(
        Identifiers::i18n_attributes(),
        vec![o::literal(slot), o::literal(i18n_attributes_config)],
        None,
    )
}

pub fn aria_property(
    name: &str,
    expression: impl Into<ir::BindingExpression>,
    source_span: ParseSourceSpan,
) -> ir::UpdateOp {
    property_base(
        Identifiers::aria_property(),
        name,
        expression.into(),
        None,
        source_span,
    )
}

pub fn property(
    name: &str,
    expression: impl Into<ir::BindingExpression>,
    sanitizer: Option<o::Expression>,
    source_span: ParseSourceSpan,
) -> ir::UpdateOp {
    property_base(
        Identifiers::property(),
        name,
        expression.into(),
        sanitizer,
        source_span,
    )
}

pub fn control(source_span: Option<ParseSourceSpan>) -> ir::UpdateOp {
    call_op(Identifiers::control(), Vec::new(), source_span)
}

pub fn control_create(source_span: Option<ParseSourceSpan>) -> ir::CreateOp {
    call_op(Identifiers::control_create(), Vec::new(), source_span)
}

pub fn two_way_property(
    name: &str,
    expression: o::Expression,
    sanitizer: Option<o::Expression>,
    source_span: ParseSourceSpan,
) -> ir::UpdateOp {
    let mut args = vec![o::literal(name), expression];
    if let Some(sanitizer) = sanitizer {
        args.push(sanitizer);
    }
    call_op(Identifiers::two_way_property(), args, Some(source_span))
}

pub fn attribute(
    name: &str,
    expression: impl Into<ir::BindingExpression>,
    sanitizer: Option<o::Expression>,
    namespace: Option<&str>,
    source_span: ParseSourceSpan,
) -> ir::UpdateOp {
    let mut args = vec![o::literal(name)];
    match expression.into() {
        ir::BindingExpression::Interpolation(interp) => {
            args.push(interpolation_to_expression(&interp, Some(source_span)));
        }
        ir::BindingExpression::Expression(expr) => {
            args.push(expr);
        }
    }
    if sanitizer.is_some() || namespace.is_some() {
        args.push(sanitizer.unwrap_or_else(|| o::literal(o::LiteralValue::Null)));
    }
    if let Some(ns) = namespace {
        args.push(o::literal(ns));
    }
    call_op(Identifiers::attribute(), args, None)
}

pub fn style_prop(
    name: &str,
    expression: impl Into<ir::BindingExpression>,
    unit: Option<&str>,
    source_span: ParseSourceSpan,
) -> ir::UpdateOp {
    let mut args = vec![o::literal(name)];
    match expression.into() {
        ir::BindingExpression::Interpolation(interp) => {
            args.push(interpolation_to_expression(&interp, Some(source_span.clone())));
        }
        ir::BindingExpression::Expression(expr) => {
            args.push(expr);
        }
    }
    if let Some(u) = unit {
        args.push(o::literal(u));
    }
    call_op(Identifiers::style_prop(), args, Some(source_span))
}

pub fn class_prop(
    name: &str,
    expression: o::Expression,
    source_span: ParseSourceSpan,
) -> ir::UpdateOp {
    call_op(
        Identifiers::class_prop(),
        vec![o::literal(name), expression],
        Some(source_span),
    )
}

pub fn style_map(
    expression: impl Into<ir::BindingExpression>,
    source_span: ParseSourceSpan,
) -> ir::UpdateOp {
    let value = match expression.into() {
        ir::BindingExpression::Interpolation(interp) => {
            interpolation_to_expression(&interp, Some(source_span.clone()))
        }
        ir::BindingExpression::Expression(expr) => expr,
    };
    call_op(Identifiers::style_map(), vec![value], Some(source_span))
}

pub fn class_map(
    expression: impl Into<ir::BindingExpression>,
    source_span: ParseSourceSpan,
) -> ir::UpdateOp {
    let value = match expression.into() {
        ir::BindingExpression::Interpolation(interp) => {
            interpolation_to_expression(&interp, Some(source_span.clone()))
        }
        ir::BindingExpression::Expression(expr) => expr,
    };
    call_op(Identifiers::class_map(), vec![value], Some(source_span))
}

pub fn dom_element(
    slot: usize,
    tag: &str,
    const_index: Option<usize>,
    local_ref_index: Option<usize>,
    source_span: ParseSourceSpan,
) -> ir::CreateOp {
    element_or_container_base(
        Identifiers::dom_element(),
        slot,
        Some(tag),
        const_index,
        local_ref_index,
        source_span,
    )
}

pub fn dom_element_start(
    slot: usize,
    tag: &str,
    const_index: Option<usize>,
    local_ref_index: Option<usize>,
    source_span: ParseSourceSpan,
) -> ir::CreateOp {
    element_or_container_base(
        Identifiers::dom_element_start(),
        slot,
        Some(tag),
        const_index,
        local_ref_index,
        source_span,
    )
}

pub fn dom_element_end(source_span: Option<ParseSourceSpan>) -> ir::CreateOp {
    call_op(Identifiers::dom_element_end(), Vec::new(), source_span)
}

pub fn dom_element_container_start(
    slot: usize,
    const_index: Option<usize>,
    local_ref_index: Option<usize>,
    source_span: ParseSourceSpan,
) -> ir::CreateOp {
    element_or_container_base(
        Identifiers::dom_element_container_start(),
        slot,
        None,
        const_index,
        local_ref_index,
        source_span,
    )
}

pub fn dom_element_container(
    slot: usize,
    const_index: Option<usize>,
    local_ref_index: Option<usize>,
    source_span: ParseSourceSpan,
) -> ir::CreateOp {
    element_or_container_base(
        Identifiers::dom_element_container(),
        slot,
        None,
        const_index,
        local_ref_index,
        source_span,
    )
}

pub fn dom_element_container_end() -> ir::CreateOp {
    call_op(Identifiers::dom_element_container_end(), Vec::new(), None)
}

pub fn dom_listener(
    name: &str,
    handler_fn: o::Expression,
    event_target_resolver: Option<o::ExternalReference>,
    source_span: ParseSourceSpan,
) -> ir::CreateOp {
    let mut args = vec![o::literal(name), handler_fn];
    if let Some(resolver) = event_target_resolver {
        args.push(o::import_expr(resolver));
    }
    call_op(Identifiers::dom_listener(), args, Some(source_span))
}

#[allow(clippy::too_many_arguments)]
pub fn dom_template(
    slot: usize,
    template_fn_ref: o::Expression,
    decls: usize,
    vars: usize,
    tag: Option<&str>,
    const_index: Option<usize>,
    local_refs: Option<usize>,
    source_span: ParseSourceSpan,
) -> ir::CreateOp {
    template_base(
        Identifiers::dom_template(),
        slot,
        template_fn_ref,
        decls,
        vars,
        tag,
        const_index,
        local_refs,
        source_span,
    )
}

pub fn pipe_bind(slot: usize, var_offset: usize, args: Vec<o::Expression>) -> o::Expression {
    let instruction = match args.len() {
        1 => Identifiers::pipe_bind1(),
        2 => Identifiers::pipe_bind2(),
        3 => Identifiers::pipe_bind3(),
        4 => Identifiers::pipe_bind4(),
        _ => panic!("pipeBind() argument count out of bounds"),
    };
    let mut call_args = Vec::with_capacity(args.len() + 2);
    call_args.push(o::literal(slot));
    call_args.push(o::literal(var_offset));
    call_args.extend(args);
    o::import_expr(instruction).call_fn(call_args)
}

pub fn pipe_bind_v(slot: usize, var_offset: usize, args: o::Expression) -> o::Expression {
    o::import_expr(Identifiers::pipe_bind_v()).call_fn(vec![
        o::literal(slot),
        o::literal(var_offset),
        args,
    ])
}

pub fn text_interpolate(
    strings: &[String],
    expressions: &[o::Expression],
    source_span: ParseSourceSpan,
) -> ir::UpdateOp {
    let interpolation_args = collate_interpolation_args(strings, expressions);
    call_variadic_instruction(
        &text_interpolate_config(),
        Vec::new(),
        interpolation_args,
        Some(source_span),
    )
}

pub fn i18n_exp(expr: o::Expression, source_span: Option<ParseSourceSpan>) -> ir::UpdateOp {
    call_op(Identifiers::i18n_exp(), vec![expr], source_span)
}

pub fn i18n_apply(slot: usize, source_span: Option<ParseSourceSpan>) -> ir::UpdateOp {
    call_op(
        Identifiers::i18n_apply(),
        vec![o::literal(slot)],
        source_span,
    )
}

pub fn dom_property(
    name: &str,
    expression: impl Into<ir::BindingExpression>,
    sanitizer: Option<o::Expression>,
    source_span: ParseSourceSpan,
) -> ir::UpdateOp {
    property_base(
        Identifiers::dom_property(),
        name,
        expression.into(),
        sanitizer,
        source_span,
    )
}

pub fn animation(
    animation_kind: ir::AnimationKind,
    handler_fn: o::Expression,
    sanitizer: Option<o::Expression>,
    source_span: ParseSourceSpan,
) -> ir::CreateOp {
    let mut args = vec![handler_fn];
    if let Some(sanitizer) = sanitizer {
        args.push(sanitizer);
    }
    let id = match animation_kind {
        ir::AnimationKind::Enter => Identifiers::animation_enter(),
        ir::AnimationKind::Leave => Identifiers::animation_leave(),
    };
    call_op(id, args, Some(source_span))
}

pub fn animation_string(
    animation_kind: ir::AnimationKind,
    expression: impl Into<ir::BindingExpression>,
    sanitizer: Option<o::Expression>,
    source_span: ParseSourceSpan,
) -> ir::CreateOp {
    let value = match expression.into() {
        ir::BindingExpression::Interpolation(interp) => {
            interpolation_to_expression(&interp, Some(source_span.clone()))
        }
        ir::BindingExpression::Expression(expr) => expr,
    };
    let mut args = vec![value];
    if let Some(sanitizer) = sanitizer {
        args.push(sanitizer);
    }
    let id = match animation_kind {
        ir::AnimationKind::Enter => Identifiers::animation_enter(),
        ir::AnimationKind::Leave => Identifiers::animation_leave(),
    };
    call_op(id, args, Some(source_span))
}

pub fn animation_listener(
    animation_kind: ir::AnimationKind,
    handler_fn: o::Expression,
    event_target_resolver: Option<o::ExternalReference>,
    source_span: ParseSourceSpan,
) -> ir::CreateOp {
    let mut args = vec![handler_fn];
    if let Some(resolver) = event_target_resolver {
        args.push(o::import_expr(resolver));
    }
    let id = match animation_kind {
        ir::AnimationKind::Enter => Identifiers::animation_enter_listener(),
        ir::AnimationKind::Leave => Identifiers::animation_leave_listener(),
    };
    call_op(id, args, Some(source_span))
}

pub fn synthetic_host_property(
    name: &str,
    expression: o::Expression,
    source_span: Option<ParseSourceSpan>,
) -> ir::UpdateOp {
    call_op(
        Identifiers::synthetic_host_property(),
        vec![o::literal(name), expression],
        source_span,
    )
}

pub fn pure_function(
    var_offset: usize,
    fn_ref: o::Expression,
    args: Vec<o::Expression>,
) -> o::Expression {
    call_variadic_instruction_expr(
        &pure_function_config(),
        vec![o::literal(var_offset), fn_ref],
        args,
        None,
    )
}

pub fn attach_source_location(
    template_path: &str,
    locations: o::LiteralArrayExpr,
) -> ir::CreateOp {
    call_op(
        Identifiers::attach_source_locations(),
        vec![o::literal(template_path), o::Expression::LiteralArray(locations)],
        None,
    )
}

pub fn arrow_function(
    slot_offset: usize,
    factory: o::Expression,
    context_ref: o::Expression,
) -> o::Expression {
    o::import_expr(Identifiers::arrow_function()).call_fn(vec![
        o::literal(slot_offset),
        factory,
        context_ref,
    ])
}

pub fn conditional(
    condition: o::Expression,
    context_value: Option<o::Expression>,
    source_span: Option<ParseSourceSpan>,
) -> ir::UpdateOp {
    let mut args = vec![condition];
    if let Some(ctx_val) = context_value {
        args.push(ctx_val);
    }
    call_op(Identifiers::conditional(), args, source_span)
}

// ============================================================================
// Variadic & Interpolation Helpers
// ============================================================================

fn collate_interpolation_args(
    strings: &[String],
    expressions: &[o::Expression],
) -> Vec<o::Expression> {
    assert!(
        !strings.is_empty() && expressions.len() == strings.len() - 1,
        "AssertionError: expected specific shape of args for strings/expressions in interpolation"
    );
    let mut interpolation_args = Vec::new();
    if expressions.len() == 1 && strings[0].is_empty() && strings[1].is_empty() {
        interpolation_args.push(expressions[0].clone());
    } else {
        for (idx, expr) in expressions.iter().enumerate() {
            interpolation_args.push(o::literal(strings[idx].as_str()));
            interpolation_args.push(expr.clone());
        }
        interpolation_args.push(o::literal(strings[expressions.len()].as_str()));
    }
    interpolation_args
}

fn interpolation_to_expression(
    interpolation: &ir::Interpolation,
    source_span: Option<ParseSourceSpan>,
) -> o::Expression {
    let interpolation_args =
        collate_interpolation_args(&interpolation.strings, &interpolation.expressions);
    call_variadic_instruction_expr(
        &value_interpolate_config(),
        Vec::new(),
        interpolation_args,
        source_span,
    )
}

struct VariadicInstructionConfig {
    constant: [o::ExternalReference; 9],
    variable: Option<o::ExternalReference>,
    mapping: fn(usize) -> usize,
}

fn odd_arg_mapping(n: usize) -> usize {
    assert!(n % 2 == 1, "Expected odd number of arguments");
    (n - 1) / 2
}

fn identity_mapping(n: usize) -> usize {
    n
}

fn text_interpolate_config() -> VariadicInstructionConfig {
    VariadicInstructionConfig {
        constant: [
            Identifiers::text_interpolate(),
            Identifiers::text_interpolate1(),
            Identifiers::text_interpolate2(),
            Identifiers::text_interpolate3(),
            Identifiers::text_interpolate4(),
            Identifiers::text_interpolate5(),
            Identifiers::text_interpolate6(),
            Identifiers::text_interpolate7(),
            Identifiers::text_interpolate8(),
        ],
        variable: Some(Identifiers::text_interpolate_v()),
        mapping: odd_arg_mapping,
    }
}

fn value_interpolate_config() -> VariadicInstructionConfig {
    VariadicInstructionConfig {
        constant: [
            Identifiers::interpolate(),
            Identifiers::interpolate1(),
            Identifiers::interpolate2(),
            Identifiers::interpolate3(),
            Identifiers::interpolate4(),
            Identifiers::interpolate5(),
            Identifiers::interpolate6(),
            Identifiers::interpolate7(),
            Identifiers::interpolate8(),
        ],
        variable: Some(Identifiers::interpolate_v()),
        mapping: odd_arg_mapping,
    }
}

fn pure_function_config() -> VariadicInstructionConfig {
    VariadicInstructionConfig {
        constant: [
            Identifiers::pure_function0(),
            Identifiers::pure_function1(),
            Identifiers::pure_function2(),
            Identifiers::pure_function3(),
            Identifiers::pure_function4(),
            Identifiers::pure_function5(),
            Identifiers::pure_function6(),
            Identifiers::pure_function7(),
            Identifiers::pure_function8(),
        ],
        variable: Some(Identifiers::pure_function_v()),
        mapping: identity_mapping,
    }
}

fn call_variadic_instruction_expr(
    config: &VariadicInstructionConfig,
    mut base_args: Vec<o::Expression>,
    mut interpolation_args: Vec<o::Expression>,
    source_span: Option<ParseSourceSpan>,
) -> o::Expression {
    let n = (config.mapping)(interpolation_args.len());

    if interpolation_args.len() > 1
        && matches!(
            interpolation_args.last(),
            Some(o::Expression::Literal(lit)) if matches!(&lit.value, o::LiteralValue::String(s) if s.is_empty())
        )
    {
        interpolation_args.pop();
    }

    if n < config.constant.len() {
        base_args.extend(interpolation_args);
        o::import_expr(config.constant[n].clone()).call_fn_with_options(
            base_args,
            source_span,
            false,
            Vec::new(),
        )
    } else if let Some(var_ref) = &config.variable {
        base_args.push(o::literal_arr(interpolation_args));
        o::import_expr(var_ref.clone()).call_fn_with_options(
            base_args,
            source_span,
            false,
            Vec::new(),
        )
    } else {
        panic!("AssertionError: unable to call variadic function");
    }
}

fn call_variadic_instruction(
    config: &VariadicInstructionConfig,
    base_args: Vec<o::Expression>,
    interpolation_args: Vec<o::Expression>,
    source_span: Option<ParseSourceSpan>,
) -> ir::UpdateOp {
    ir::UpdateOp::from(ir::create_statement_op(
        call_variadic_instruction_expr(config, base_args, interpolation_args, source_span)
            .to_stmt(),
    ))
}
