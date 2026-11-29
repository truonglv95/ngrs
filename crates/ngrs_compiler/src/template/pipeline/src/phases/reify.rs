//! Port of `@angular/compiler/src/template/pipeline/src/phases/reify.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/reify.ts`

use rustc_hash::FxHashMap;

use crate::constant_pool::ConstantPool;
use crate::output::output_ast as o;
use crate::render3::r3_identifiers::Identifiers;
use crate::render3::util::is_unsafe_object_key;
use crate::render3::view::util::CONTEXT_NAME;

use super::super::super::ir::{self, Op};
use super::super::compilation::{
    CompilationJob, CompilationJobKind, CompilationUnit, ComponentCompilationJob,
    HostBindingCompilationJob, TemplateCompilationMode,
};
use super::super::instruction as ng;
use super::super::util::attributes::is_aria_attribute;

#[derive(Clone, Debug)]
struct ViewMeta {
    fn_name: Option<String>,
    decls: Option<usize>,
    vars: Option<usize>,
    is_parameterized: bool,
}

struct ReifyContext<'a> {
    pool: &'a mut ConstantPool,
    mode: TemplateCompilationMode,
    is_component: bool,
    views: &'a FxHashMap<ir::XrefId, ViewMeta>,
    unit_functions: Vec<ir::ArrowFunctionExpr>,
}

/// Compiles semantic IR operations across all compilation units into Output AST [`o::Statement`]s
/// (`ir::StatementOp`) invoking Ivy runtime instructions.
pub fn reify(job: &mut (impl CompilationJob + ?Sized)) {
    let mode = job.mode();
    let is_component = job.kind() == CompilationJobKind::Tmpl;

    let mut views_meta: FxHashMap<ir::XrefId, ViewMeta> = FxHashMap::default();
    let mut unit_xrefs: Vec<ir::XrefId> = Vec::new();
    for unit in job.units() {
        let decls: usize = unit
            .create()
            .iter()
            .filter_map(|op| op.as_consumes_slot())
            .map(ir::ConsumesSlotOpTrait::num_slots_used)
            .sum();
        let is_parameterized = unit_has_indexed_context_read(unit);
        unit_xrefs.push(unit.xref());
        views_meta.insert(
            unit.xref(),
            ViewMeta {
                fn_name: unit.fn_name().map(str::to_string),
                decls: Some(decls),
                vars: unit.vars(),
                is_parameterized,
            },
        );
    }

    for unit_xref in unit_xrefs {
        let (unit_functions, mut create, mut update) = {
            let unit = job.unit_mut(unit_xref).expect("unit must exist");
            (
                unit.functions().to_vec(),
                std::mem::take(unit.create_mut()),
                std::mem::take(unit.update_mut()),
            )
        };

        {
            let mut ctx = ReifyContext {
                pool: job.pool_mut(),
                mode,
                is_component,
                views: &views_meta,
                unit_functions,
            };
            reify_create_operations(&mut ctx, &mut create);
            reify_update_operations(&mut ctx, &mut update);
        }

        let unit = job.unit_mut(unit_xref).expect("unit must exist");
        *unit.create_mut() = create;
        *unit.update_mut() = update;
    }
}

/// Component-specialized entry point for [`reify`] reading `decls` and `context_variables` directly
/// from [`ComponentCompilationJob::views`].
pub fn reify_component(job: &mut ComponentCompilationJob<'_>) {
    let mode = job.mode;
    let mut views_meta: FxHashMap<ir::XrefId, ViewMeta> =
        FxHashMap::with_capacity_and_hasher(job.views.len(), rustc_hash::FxBuildHasher);
    for (&xref, view) in &job.views {
        views_meta.insert(
            xref,
            ViewMeta {
                fn_name: view.fn_name.clone(),
                decls: view.decls,
                vars: view.vars,
                is_parameterized: !view.context_variables.is_empty(),
            },
        );
    }

    let ComponentCompilationJob { views, pool, .. } = job;
    for view in views.values_mut() {
        let unit_functions = std::mem::take(&mut view.functions);
        let mut ctx = ReifyContext {
            pool,
            mode,
            is_component: true,
            views: &views_meta,
            unit_functions,
        };
        reify_create_operations(&mut ctx, &mut view.create);
        reify_update_operations(&mut ctx, &mut view.update);
    }
}

/// Host-binding entry point for [`reify`].
pub fn reify_host(job: &mut HostBindingCompilationJob<'_>) {
    reify(job);
}

fn unit_has_indexed_context_read(unit: &dyn CompilationUnit) -> bool {
    let mut found = false;
    let check_expr = |expr: &o::Expression, found: &mut bool| {
        if *found {
            return;
        }
        if let o::Expression::ReadKey(rk) = expr {
            let is_ctx = match &*rk.receiver {
                o::Expression::ReadVar(rv) => rv.name == CONTEXT_NAME,
                other => matches!(ir::as_ir_expression(other), Some(ir::IrExpression::Context(_))),
            };
            if is_ctx {
                *found = true;
            }
        }
    };

    for op in unit.create() {
        ir::visit_expressions_in_create_op(op, |e, _| check_expr(e, &mut found));
    }
    for op in unit.update() {
        ir::visit_expressions_in_update_op(op, |e, _| check_expr(e, &mut found));
    }
    found
}

/// Debug sanity check verifying no logical [`ir::IrExpression`]s remain after [`reify`].
#[allow(dead_code)]
pub fn ensure_no_ir_for_debug(job: &mut (impl CompilationJob + ?Sized)) {
    for stmt in &mut job.pool_mut().statements {
        ir::transform_expressions_in_statement(
            stmt,
            &mut |expr, _| {
                if let Some(ir_expr) = ir::as_ir_expression(&expr) {
                    panic!(
                        "AssertionError: IR expression found during reify: {:?}",
                        ir_expr.kind()
                    );
                }
                expr
            },
            ir::VisitorContextFlag::None,
        );
    }

    for unit in job.units() {
        for op in unit.create() {
            ir::visit_expressions_in_create_op(op, |expr, _| {
                if let Some(ir_expr) = ir::as_ir_expression(expr) {
                    panic!(
                        "AssertionError: IR expression found during reify: {:?}",
                        ir_expr.kind()
                    );
                }
            });
        }
        for op in unit.update() {
            ir::visit_expressions_in_update_op(op, |expr, _| {
                if let Some(ir_expr) = ir::as_ir_expression(expr) {
                    panic!(
                        "AssertionError: IR expression found during reify: {:?}",
                        ir_expr.kind()
                    );
                }
            });
        }
    }
}

fn resolve_global_target(event_target: &str, event_name: &str) -> o::ExternalReference {
    match event_target {
        "window" => Identifiers::resolve_window(),
        "document" => Identifiers::resolve_document(),
        "body" => Identifiers::resolve_body(),
        other => panic!(
            "Unexpected global target '{other}' defined for '{event_name}' event. Supported list of global targets: window,document,body."
        ),
    }
}

fn remap_dom_property_name(name: &str) -> &str {
    match name {
        "class" => "className",
        "for" => "htmlFor",
        "formaction" => "formAction",
        "innerHtml" => "innerHTML",
        "readonly" => "readOnly",
        "tabindex" => "tabIndex",
        other => other,
    }
}

fn extract_local_ref_const_index(local_refs: &ir::LocalRefs) -> Option<usize> {
    match local_refs {
        ir::LocalRefs::ConstIndex(idx) => Some(idx.as_usize()),
        ir::LocalRefs::None => None,
        ir::LocalRefs::Refs(_) => {
            panic!("AssertionError: local refs array should have been extracted into a constant");
        }
    }
}

#[inline]
fn create_op_may_have_expressions(op: &ir::CreateOp) -> bool {
    !matches!(
        op,
        ir::CreateOp::Text(_)
            | ir::CreateOp::ElementStart(_)
            | ir::CreateOp::Element(_)
            | ir::CreateOp::ElementEnd(_)
            | ir::CreateOp::ContainerStart(_)
            | ir::CreateOp::Container(_)
            | ir::CreateOp::ContainerEnd(_)
            | ir::CreateOp::Template(_)
            | ir::CreateOp::ConditionalCreate(_)
            | ir::CreateOp::ConditionalBranchCreate(_)
            | ir::CreateOp::Pipe(_)
            | ir::CreateOp::DeclareLet(_)
            | ir::CreateOp::Namespace(_)
            | ir::CreateOp::DisableBindings(_)
            | ir::CreateOp::EnableBindings(_)
            | ir::CreateOp::Projection(_)
            | ir::CreateOp::ProjectionDef(_)
            | ir::CreateOp::I18nStart(_)
            | ir::CreateOp::I18nEnd(_)
            | ir::CreateOp::I18n(_)
            | ir::CreateOp::I18nAttributes(_)
            | ir::CreateOp::SourceLocation(_)
            | ir::CreateOp::ControlCreate(_)
            | ir::CreateOp::BoundaryCreate(_)
            | ir::CreateOp::BoundaryErrorCreate(_)
    )
}

fn reify_create_operations(ctx: &mut ReifyContext<'_>, ops: &mut ir::OpList<ir::CreateOp>) {
    ops.for_each_mut(|op_slot| {
        if create_op_may_have_expressions(op_slot) {
            ir::transform_expressions_in_create_op(
                op_slot,
                &mut |expr, _| reify_ir_expression(ctx, expr),
                ir::VisitorContextFlag::None,
            );
        }

        if matches!(op_slot, ir::CreateOp::Statement(_)) {
            return;
        }
        let current_op = std::mem::replace(op_slot, ir::CreateOp::ListEnd(ir::ListEndOp));
        let replacement: Option<ir::CreateOp> = match current_op {
            ir::CreateOp::Text(op) => Some(ng::text(
                op.handle.get().expect("TextOp must have an assigned slot"),
                &op.initial_value,
                op.source_span,
            )),
            ir::CreateOp::ElementStart(op) => {
                let slot = op
                    .handle
                    .get()
                    .expect("ElementStartOp must have an assigned slot");
                let tag = op.tag.as_deref().expect("ElementStartOp must have a tag");
                let attrs = op.attributes.map(ir::ConstIndex::as_usize);
                let refs = extract_local_ref_const_index(&op.local_refs);
                Some(if ctx.mode == TemplateCompilationMode::DomOnly {
                    ng::dom_element_start(slot, tag, attrs, refs, op.start_source_span)
                } else {
                    ng::element_start(slot, tag, attrs, refs, op.start_source_span)
                })
            }
            ir::CreateOp::Element(op) => {
                let slot = op
                    .handle
                    .get()
                    .expect("ElementOp must have an assigned slot");
                let tag = op.tag.as_deref().expect("ElementOp must have a tag");
                let attrs = op.attributes.map(ir::ConstIndex::as_usize);
                let refs = extract_local_ref_const_index(&op.local_refs);
                Some(if ctx.mode == TemplateCompilationMode::DomOnly {
                    ng::dom_element(slot, tag, attrs, refs, op.whole_source_span)
                } else {
                    ng::element(slot, tag, attrs, refs, op.whole_source_span)
                })
            }
            ir::CreateOp::ForeignComponent(op) => {
                let slot = op
                    .handle
                    .get()
                    .expect("ForeignComponentOp must have an assigned slot");
                let props_expr = if !op.props.is_empty() {
                    let entries = op
                        .props
                        .into_iter()
                        .map(|(key, value)| {
                            let quoted = is_unsafe_object_key(&key);
                            o::LiteralMapEntry::property(key, value, quoted)
                        })
                        .collect();
                    let props_map =
                        o::Expression::LiteralMap(o::LiteralMapExpr::new(entries, None, None));
                    Some(o::Expression::ArrowFunction(o::ArrowFunctionExpr::new(
                        Vec::new(),
                        props_map,
                        Some(o::DYNAMIC_TYPE),
                        None,
                    )))
                } else {
                    None
                };
                Some(ng::foreign_component(
                    slot,
                    o::literal(op.const_index.as_usize()),
                    props_expr,
                    op.source_span,
                ))
            }
            ir::CreateOp::ElementEnd(op) => Some(if ctx.mode == TemplateCompilationMode::DomOnly {
                ng::dom_element_end(op.source_span)
            } else {
                ng::element_end(op.source_span)
            }),
            ir::CreateOp::ContainerStart(op) => {
                let slot = op
                    .handle
                    .get()
                    .expect("ContainerStartOp must have an assigned slot");
                let attrs = op.attributes.map(ir::ConstIndex::as_usize);
                let refs = extract_local_ref_const_index(&op.local_refs);
                Some(if ctx.mode == TemplateCompilationMode::DomOnly {
                    ng::dom_element_container_start(slot, attrs, refs, op.start_source_span)
                } else {
                    ng::element_container_start(slot, attrs, refs, op.start_source_span)
                })
            }
            ir::CreateOp::Container(op) => {
                let slot = op
                    .handle
                    .get()
                    .expect("ContainerOp must have an assigned slot");
                let attrs = op.attributes.map(ir::ConstIndex::as_usize);
                let refs = extract_local_ref_const_index(&op.local_refs);
                Some(if ctx.mode == TemplateCompilationMode::DomOnly {
                    ng::dom_element_container(slot, attrs, refs, op.whole_source_span)
                } else {
                    ng::element_container(slot, attrs, refs, op.whole_source_span)
                })
            }
            ir::CreateOp::ContainerEnd(_) => {
                Some(if ctx.mode == TemplateCompilationMode::DomOnly {
                    ng::dom_element_container_end()
                } else {
                    ng::element_container_end()
                })
            }
            ir::CreateOp::I18nStart(op) => Some(ng::i18n_start(
                op.handle
                    .get()
                    .expect("I18nStartOp must have an assigned slot"),
                op.message_index
                    .expect("I18nStartOp must have messageIndex")
                    .as_usize(),
                op.sub_template_index,
                op.source_span,
            )),
            ir::CreateOp::I18nEnd(op) => Some(ng::i18n_end(op.source_span)),
            ir::CreateOp::I18n(op) => Some(ng::i18n(
                op.handle.get().expect("I18nOp must have an assigned slot"),
                op.message_index
                    .expect("I18nOp must have messageIndex")
                    .as_usize(),
                op.sub_template_index,
                op.source_span,
            )),
            ir::CreateOp::I18nAttributes(op) => {
                let Some(cfg) = op.i18n_attributes_config else {
                    panic!("AssertionError: i18nAttributesConfig was not set");
                };
                Some(ng::i18n_attributes(
                    op.handle
                        .get()
                        .expect("I18nAttributesOp must have an assigned slot"),
                    cfg.as_usize(),
                ))
            }
            ir::CreateOp::Template(op) => {
                assert!(
                    ctx.is_component,
                    "AssertionError: must be compiling a component"
                );
                let refs = extract_local_ref_const_index(&op.local_refs);
                let child_view = ctx
                    .views
                    .get(&op.xref)
                    .expect("TemplateOp child view must exist");
                let child_fn_name = child_view
                    .fn_name
                    .as_deref()
                    .expect("TemplateOp child view must be named");
                let child_decls = child_view
                    .decls
                    .expect("TemplateOp child view must have decls");
                let child_vars = child_view
                    .vars
                    .expect("TemplateOp child view must have vars");
                let slot = op
                    .handle
                    .get()
                    .expect("TemplateOp must have an assigned slot");
                let attrs = op.attributes.map(ir::ConstIndex::as_usize);

                Some(
                    if op.template_kind == ir::TemplateKind::Block
                        || ctx.mode == TemplateCompilationMode::DomOnly
                    {
                        ng::dom_template(
                            slot,
                            o::variable(child_fn_name),
                            child_decls,
                            child_vars,
                            op.tag.as_deref(),
                            attrs,
                            refs,
                            op.start_source_span,
                        )
                    } else {
                        ng::template(
                            slot,
                            o::variable(child_fn_name),
                            child_decls,
                            child_vars,
                            op.tag.as_deref(),
                            attrs,
                            refs,
                            op.start_source_span,
                        )
                    },
                )
            }
            ir::CreateOp::DisableBindings(_) => Some(ng::disable_bindings()),
            ir::CreateOp::EnableBindings(_) => Some(ng::enable_bindings()),
            ir::CreateOp::Pipe(op) => Some(ng::pipe(
                op.handle.get().expect("PipeOp must have an assigned slot"),
                &op.name,
            )),
            ir::CreateOp::DeclareLet(op) => Some(ng::declare_let(
                op.handle
                    .get()
                    .expect("DeclareLetOp must have an assigned slot"),
                op.source_span,
            )),
            ir::CreateOp::AnimationString(op) => Some(ng::animation_string(
                op.animation_kind,
                op.expression,
                op.sanitizer,
                op.source_span,
            )),
            ir::CreateOp::Animation(mut op) => {
                let fn_name = op
                    .handler_fn_name
                    .as_deref()
                    .expect("AnimationOp handler must be named");
                let callback_fn = reify_listener_handler(ctx, fn_name, &mut op.handler_ops, false);
                Some(ng::animation(
                    op.animation_kind,
                    callback_fn,
                    op.sanitizer,
                    op.source_span,
                ))
            }
            ir::CreateOp::AnimationListener(mut op) => {
                let fn_name = op
                    .handler_fn_name
                    .as_deref()
                    .expect("AnimationListenerOp handler must be named");
                let listener_fn = reify_listener_handler(
                    ctx,
                    fn_name,
                    &mut op.handler_ops,
                    op.consumes_dollar_event,
                );
                Some(ng::animation_listener(
                    op.animation_kind,
                    listener_fn,
                    None,
                    op.source_span,
                ))
            }
            ir::CreateOp::Listener(mut op) => {
                let fn_name = op
                    .handler_fn_name
                    .as_deref()
                    .expect("ListenerOp handler must be named");
                let listener_fn = reify_listener_handler(
                    ctx,
                    fn_name,
                    &mut op.handler_ops,
                    op.consumes_dollar_event,
                );
                let event_target_resolver = op
                    .event_target
                    .as_deref()
                    .map(|target| resolve_global_target(target, &op.name));

                Some(
                    if ctx.mode == TemplateCompilationMode::DomOnly
                        && !op.host_listener
                        && !op.is_legacy_animation_listener
                    {
                        ng::dom_listener(&op.name, listener_fn, event_target_resolver, op.source_span)
                    } else {
                        ng::listener(
                            &op.name,
                            listener_fn,
                            event_target_resolver,
                            op.host_listener && op.is_legacy_animation_listener,
                            op.source_span,
                        )
                    },
                )
            }
            ir::CreateOp::TwoWayListener(mut op) => {
                let fn_name = op
                    .handler_fn_name
                    .as_deref()
                    .expect("TwoWayListenerOp handler must be named");
                let listener_fn = reify_listener_handler(ctx, fn_name, &mut op.handler_ops, true);
                Some(ng::two_way_listener(&op.name, listener_fn, op.source_span))
            }
            ir::CreateOp::Variable(op) => {
                let Some(var_name) = op.variable.name() else {
                    panic!("AssertionError: unnamed variable {}", op.xref);
                };
                Some(ir::CreateOp::from(ir::create_statement_op(
                    o::Statement::DeclareVar(o::DeclareVarStmt::new(
                        var_name,
                        Some(op.initializer),
                        Some(o::DYNAMIC_TYPE),
                        o::StmtModifier::Final,
                        None,
                        Vec::new(),
                    )),
                )))
            }
            ir::CreateOp::Namespace(op) => Some(match op.active {
                ir::Namespace::HTML => ng::namespace_html(),
                ir::Namespace::SVG => ng::namespace_svg(),
                ir::Namespace::Math => ng::namespace_math(),
            }),
            ir::CreateOp::Defer(op) => {
                let timer_scheduling = op.loading_minimum_time.is_some_and(|t| t != 0.0)
                    || op.loading_after_time.is_some_and(|t| t != 0.0)
                    || op.placeholder_minimum_time.is_some_and(|t| t != 0.0);
                Some(ng::defer(
                    op.handle.get().expect("DeferOp must have an assigned slot"),
                    op.main_slot
                        .get()
                        .expect("DeferOp mainSlot must have an assigned slot"),
                    op.resolver_fn,
                    op.loading_slot.as_ref().and_then(ir::SlotHandle::get),
                    op.placeholder_slot.as_ref().and_then(ir::SlotHandle::get),
                    op.error_slot.as_ref().and_then(ir::SlotHandle::get),
                    op.loading_config,
                    op.placeholder_config,
                    timer_scheduling,
                    Some(op.source_span),
                    op.flags,
                ))
            }
            ir::CreateOp::DeferOn(op) => {
                let trigger_kind = op.trigger.kind();
                let args: Vec<o::Expression> = match op.trigger {
                    ir::DeferTrigger::Never | ir::DeferTrigger::Immediate => Vec::new(),
                    ir::DeferTrigger::Idle { timeout } => match timeout {
                        Some(t) => vec![o::literal(t)],
                        None => Vec::new(),
                    },
                    ir::DeferTrigger::Timer { delay } => vec![o::literal(delay)],
                    ir::DeferTrigger::Viewport { target, options } => {
                        if op.modifier == ir::DeferOpModifierKind::Hydrate {
                            options.into_iter().collect()
                        } else {
                            let mut trigger_args = vec![
                                match target.target_slot.as_ref().and_then(ir::SlotHandle::get) {
                                    Some(slot) => o::literal(slot),
                                    None => o::literal(o::LiteralValue::Null),
                                },
                            ];
                            if target.target_slot_view_steps != Some(0) {
                                trigger_args.push(match target.target_slot_view_steps {
                                    Some(steps) => o::literal(steps as i64),
                                    None => o::literal(o::LiteralValue::Null),
                                });
                            } else if options.is_some() {
                                trigger_args.push(o::literal(o::LiteralValue::Null));
                            }
                            if let Some(opts) = options {
                                trigger_args.push(opts);
                            }
                            trigger_args
                        }
                    }
                    ir::DeferTrigger::Interaction { target }
                    | ir::DeferTrigger::Hover { target } => {
                        if op.modifier == ir::DeferOpModifierKind::Hydrate {
                            Vec::new()
                        } else {
                            let mut trigger_args = vec![
                                match target.target_slot.as_ref().and_then(ir::SlotHandle::get) {
                                    Some(slot) => o::literal(slot),
                                    None => o::literal(o::LiteralValue::Null),
                                },
                            ];
                            if target.target_slot_view_steps != Some(0) {
                                trigger_args.push(match target.target_slot_view_steps {
                                    Some(steps) => o::literal(steps as i64),
                                    None => o::literal(o::LiteralValue::Null),
                                });
                            }
                            trigger_args
                        }
                    }
                };
                Some(ng::defer_on(
                    trigger_kind,
                    args,
                    op.modifier,
                    op.source_span,
                ))
            }
            ir::CreateOp::ProjectionDef(op) => Some(ng::projection_def(op.def)),
            ir::CreateOp::EnableIncrementalHydrationRuntime(op) => {
                Some(ng::enable_incremental_hydration_runtime(op.source_span))
            }
            ir::CreateOp::Projection(op) => {
                let Some(slot) = op.handle.get() else {
                    panic!("No slot was assigned for project instruction");
                };
                let (fallback_fn_name, fallback_decls, fallback_vars) =
                    if let Some(fallback_xref) = op.fallback_view {
                        assert!(
                            ctx.is_component,
                            "AssertionError: must be compiling a component"
                        );
                        let Some(fallback_view) = ctx.views.get(&fallback_xref) else {
                            panic!(
                                "AssertionError: projection had fallback view xref, but fallback view was not found"
                            );
                        };
                        let (Some(fn_name), Some(decls), Some(vars)) = (
                            fallback_view.fn_name.clone(),
                            fallback_view.decls,
                            fallback_view.vars,
                        ) else {
                            panic!(
                                "AssertionError: expected projection fallback view to have been named and counted"
                            );
                        };
                        (Some(fn_name), Some(decls), Some(vars))
                    } else {
                        (None, None, None)
                    };

                Some(ng::projection(
                    slot,
                    op.projection_slot_index,
                    op.attributes,
                    fallback_fn_name.as_deref(),
                    fallback_decls,
                    fallback_vars,
                    op.source_span,
                ))
            }
            ir::CreateOp::ConditionalCreate(op) => {
                assert!(
                    ctx.is_component,
                    "AssertionError: must be compiling a component"
                );
                let refs = extract_local_ref_const_index(&op.local_refs);
                let child_view = ctx
                    .views
                    .get(&op.xref)
                    .expect("ConditionalCreateOp child view must exist");
                Some(ng::conditional_create(
                    op.handle
                        .get()
                        .expect("ConditionalCreateOp must have an assigned slot"),
                    o::variable(
                        child_view
                            .fn_name
                            .as_deref()
                            .expect("ConditionalCreateOp child view must be named"),
                    ),
                    child_view.decls.expect("ConditionalCreateOp decls"),
                    child_view.vars.expect("ConditionalCreateOp vars"),
                    op.tag.as_deref(),
                    op.attributes.map(ir::ConstIndex::as_usize),
                    refs,
                    op.start_source_span,
                ))
            }
            ir::CreateOp::ConditionalBranchCreate(op) => {
                assert!(
                    ctx.is_component,
                    "AssertionError: must be compiling a component"
                );
                let refs = extract_local_ref_const_index(&op.local_refs);
                let child_view = ctx
                    .views
                    .get(&op.xref)
                    .expect("ConditionalBranchCreateOp child view must exist");
                Some(ng::conditional_branch_create(
                    op.handle
                        .get()
                        .expect("ConditionalBranchCreateOp must have an assigned slot"),
                    o::variable(
                        child_view
                            .fn_name
                            .as_deref()
                            .expect("ConditionalBranchCreateOp child view must be named"),
                    ),
                    child_view.decls.expect("ConditionalBranchCreateOp decls"),
                    child_view.vars.expect("ConditionalBranchCreateOp vars"),
                    op.tag.as_deref(),
                    op.attributes.map(ir::ConstIndex::as_usize),
                    refs,
                    op.start_source_span,
                ))
            }
            ir::CreateOp::BoundaryErrorCreate(op) => {
                assert!(
                    ctx.is_component,
                    "AssertionError: must be compiling a component"
                );
                let child_view = ctx
                    .views
                    .get(&op.xref)
                    .expect("BoundaryErrorCreateOp child view must exist");
                Some(ng::conditional_branch_create(
                    op.handle
                        .get()
                        .expect("BoundaryErrorCreateOp must have an assigned slot"),
                    o::variable(
                        child_view
                            .fn_name
                            .as_deref()
                            .expect("BoundaryErrorCreateOp child view must be named"),
                    ),
                    child_view.decls.expect("BoundaryErrorCreateOp decls"),
                    child_view.vars.expect("BoundaryErrorCreateOp vars"),
                    None,
                    None,
                    None,
                    op.start_source_span,
                ))
            }
            ir::CreateOp::BoundaryCreate(op) => {
                assert!(
                    ctx.is_component,
                    "AssertionError: must be compiling a component"
                );
                if let ir::LocalRefs::Refs(refs) = &op.local_refs
                    && !refs.is_empty()
                {
                    panic!(
                        "AssertionError: local refs array should have been extracted into a constant"
                    );
                }
                Some(ng::boundary_create(
                    op.handle
                        .get()
                        .expect("BoundaryCreateOp must have an assigned slot"),
                    op.start_source_span,
                ))
            }
            ir::CreateOp::RepeaterCreate(mut op) => {
                let Some(slot) = op.handle.get() else {
                    panic!("No slot was assigned for repeater instruction");
                };
                assert!(
                    ctx.is_component,
                    "AssertionError: must be compiling a component"
                );
                let repeater_view = ctx
                    .views
                    .get(&op.xref)
                    .expect("RepeaterCreateOp primary view must exist");
                let Some(repeater_fn_name) = repeater_view.fn_name.clone() else {
                    panic!("AssertionError: expected repeater primary view to have been named");
                };

                let (empty_fn_name, empty_decls, empty_vars) =
                    if let Some(empty_xref) = op.empty_view {
                        let Some(empty_view) = ctx.views.get(&empty_xref) else {
                            panic!(
                                "AssertionError: repeater had empty view xref, but empty view was not found"
                            );
                        };
                        let (Some(fn_name), Some(decls), Some(vars)) = (
                            empty_view.fn_name.clone(),
                            empty_view.decls,
                            empty_view.vars,
                        ) else {
                            panic!(
                                "AssertionError: expected repeater empty view to have been named and counted"
                            );
                        };
                        (Some(fn_name), Some(decls), Some(vars))
                    } else {
                        (None, None, None)
                    };

                let track_by_fn = reify_track_by(ctx, &mut op);
                Some(ng::repeater_create(
                    slot,
                    &repeater_fn_name,
                    op.decls.expect("RepeaterCreateOp decls"),
                    op.vars.expect("RepeaterCreateOp vars"),
                    op.tag.as_deref(),
                    op.attributes.map(ir::ConstIndex::as_usize),
                    track_by_fn,
                    op.uses_component_instance,
                    empty_fn_name.as_deref(),
                    empty_decls,
                    empty_vars,
                    op.empty_tag.as_deref(),
                    op.empty_attributes.map(ir::ConstIndex::as_usize),
                    Some(op.whole_source_span),
                ))
            }
            ir::CreateOp::SourceLocation(op) => {
                let entries: Vec<o::Expression> = op
                    .locations
                    .into_iter()
                    .map(|loc| {
                        let Some(slot) = loc.target_slot.get() else {
                            panic!("No slot was assigned for source location");
                        };
                        o::literal_arr(vec![
                            o::literal(slot),
                            o::literal(loc.offset),
                            o::literal(loc.line),
                            o::literal(loc.column),
                        ])
                    })
                    .collect();
                let locations_literal = o::LiteralArrayExpr::new(entries, None, None);
                Some(ng::attach_source_location(
                    &op.template_path,
                    locations_literal,
                ))
            }
            ir::CreateOp::ControlCreate(op) => Some(ng::control_create(Some(op.source_span))),
            ir::CreateOp::Statement(_) => None,
            other => {
                panic!(
                    "AssertionError: Unsupported reification of create op {:?}",
                    other.kind()
                );
            }
        };

        if let Some(new_op) = replacement {
            *op_slot = new_op;
        }
    });
}

fn reify_update_operations(ctx: &mut ReifyContext<'_>, ops: &mut ir::OpList<ir::UpdateOp>) {
    ops.for_each_mut(|op_slot| {
        ir::transform_expressions_in_update_op(
            op_slot,
            &mut |expr, _| reify_ir_expression(ctx, expr),
            ir::VisitorContextFlag::None,
        );

        if matches!(op_slot, ir::UpdateOp::Statement(_)) {
            return;
        }
        let current_op = std::mem::replace(op_slot, ir::UpdateOp::ListEnd(ir::ListEndOp));
        let replacement: Option<ir::UpdateOp> = match current_op {
            ir::UpdateOp::Advance(op) => Some(ng::advance(op.delta, op.source_span)),
            ir::UpdateOp::Property(op) => Some(
                if ctx.mode == TemplateCompilationMode::DomOnly
                    && op.binding_kind != ir::BindingKind::LegacyAnimation
                    && op.binding_kind != ir::BindingKind::Animation
                {
                    reify_dom_property(&op.name, op.expression, op.sanitizer, op.source_span)
                } else {
                    reify_property(op)
                },
            ),
            ir::UpdateOp::Control(op) => Some(reify_control(op)),
            ir::UpdateOp::TwoWayProperty(op) => Some(ng::two_way_property(
                &op.name,
                op.expression,
                op.sanitizer,
                op.source_span,
            )),
            ir::UpdateOp::StyleProp(op) => Some(ng::style_prop(
                &op.name,
                op.expression,
                op.unit.as_deref(),
                op.source_span,
            )),
            ir::UpdateOp::ClassProp(op) => {
                Some(ng::class_prop(&op.name, op.expression, op.source_span))
            }
            ir::UpdateOp::StyleMap(op) => Some(ng::style_map(op.expression, op.source_span)),
            ir::UpdateOp::ClassMap(op) => Some(ng::class_map(op.expression, op.source_span)),
            ir::UpdateOp::I18nExpression(op) => {
                Some(ng::i18n_exp(op.expression, Some(op.source_span)))
            }
            ir::UpdateOp::I18nApply(op) => Some(ng::i18n_apply(
                op.handle
                    .get()
                    .expect("I18nApplyOp must have an assigned slot"),
                Some(op.source_span),
            )),
            ir::UpdateOp::InterpolateText(op) => Some(ng::text_interpolate(
                &op.interpolation.strings,
                &op.interpolation.expressions,
                op.source_span,
            )),
            ir::UpdateOp::Attribute(op) => Some(ng::attribute(
                &op.name,
                op.expression,
                op.sanitizer,
                op.namespace.as_deref(),
                op.source_span,
            )),
            ir::UpdateOp::DomProperty(op) => match op.expression {
                ir::BindingExpression::Interpolation(_) => panic!("not yet handled"),
                ir::BindingExpression::Expression(expr) => {
                    if op.binding_kind == ir::BindingKind::LegacyAnimation
                        || op.binding_kind == ir::BindingKind::Animation
                    {
                        Some(ng::synthetic_host_property(
                            &op.name,
                            expr,
                            Some(op.source_span),
                        ))
                    } else {
                        Some(reify_dom_property(
                            &op.name,
                            ir::BindingExpression::Expression(expr),
                            op.sanitizer,
                            op.source_span,
                        ))
                    }
                }
            },
            ir::UpdateOp::Variable(op) => {
                let Some(var_name) = op.variable.name() else {
                    panic!("AssertionError: unnamed variable {}", op.xref);
                };
                Some(ir::UpdateOp::from(ir::create_statement_op(
                    o::Statement::DeclareVar(o::DeclareVarStmt::new(
                        var_name,
                        Some(op.initializer),
                        Some(o::DYNAMIC_TYPE),
                        o::StmtModifier::Final,
                        None,
                        Vec::new(),
                    )),
                )))
            }
            ir::UpdateOp::Conditional(op) => {
                let Some(processed) = op.processed else {
                    panic!("Conditional test was not set.");
                };
                Some(ng::conditional(
                    processed,
                    op.context_value,
                    Some(op.source_span),
                ))
            }
            ir::UpdateOp::Boundary(op) => {
                let Some(processed) = op.processed else {
                    panic!("Boundary test was not set.");
                };
                let Some(boundary_slot) = op.target_slot.get() else {
                    panic!("AssertionError: Boundary target slot not found");
                };
                let Some(primary_slot) = op.guarded.target_slot.get() else {
                    panic!("AssertionError: Primary slot not found for boundary");
                };
                Some(ng::boundary(
                    o::literal(boundary_slot),
                    processed,
                    o::literal(primary_slot),
                    Some(op.source_span),
                ))
            }
            ir::UpdateOp::Repeater(op) => Some(ng::repeater(op.collection, Some(op.source_span))),
            ir::UpdateOp::DeferWhen(op) => {
                Some(ng::defer_when(op.modifier, op.expr, Some(op.source_span)))
            }
            ir::UpdateOp::StoreLet(op) => {
                panic!("AssertionError: unexpected storeLet {}", op.declared_name);
            }
            ir::UpdateOp::Statement(_) => None,
            other => {
                panic!(
                    "AssertionError: Unsupported reification of update op {:?}",
                    other.kind()
                );
            }
        };

        if let Some(new_op) = replacement {
            *op_slot = new_op;
        }
    });
}

fn reify_dom_property(
    name: &str,
    expression: ir::BindingExpression,
    sanitizer: Option<o::Expression>,
    source_span: crate::util::ParseSourceSpan,
) -> ir::UpdateOp {
    ng::dom_property(
        remap_dom_property_name(name),
        expression,
        sanitizer,
        source_span,
    )
}

fn reify_property(op: ir::PropertyOp) -> ir::UpdateOp {
    if is_aria_attribute(&op.name) {
        ng::aria_property(&op.name, op.expression, op.source_span)
    } else {
        ng::property(&op.name, op.expression, op.sanitizer, op.source_span)
    }
}

fn reify_control(op: ir::ControlOp) -> ir::UpdateOp {
    ng::control(Some(op.source_span))
}

fn reify_ir_expression(ctx: &mut ReifyContext<'_>, expr: o::Expression) -> o::Expression {
    let ir_expr = match ir::unwrap_ir_expression(expr) {
        Ok(ir_expr) => ir_expr,
        Err(expr) => return expr,
    };

    match ir_expr {
        ir::IrExpression::NextContext(e) => ng::next_context(e.steps),
        ir::IrExpression::Reference(e) => {
            let base_slot = e
                .target_slot
                .get()
                .expect("ReferenceExpr targetSlot must be assigned");
            let slot = (base_slot as isize + 1 + e.offset as isize) as usize;
            ng::reference(slot)
        }
        ir::IrExpression::ForeignContent(e) => {
            assert!(
                ctx.is_component,
                "AssertionError: must be compiling a component"
            );
            let parameterized = ctx
                .views
                .get(&e.children_view_xref)
                .expect("ForeignContentExpr childrenView must exist")
                .is_parameterized;
            ng::foreign_content(
                e.children_view_handle
                    .get()
                    .expect("ForeignContentExpr handle must be assigned"),
                e.foreign_component_const_index.as_usize(),
                parameterized,
            )
        }
        ir::IrExpression::LexicalRead(e) => {
            panic!("AssertionError: unresolved LexicalRead of {}", e.name);
        }
        ir::IrExpression::TwoWayBindingSet(_) => {
            panic!("AssertionError: unresolved TwoWayBindingSet");
        }
        ir::IrExpression::RestoreView(e) => match e.view {
            ir::RestoreViewTarget::View(_) => panic!("AssertionError: unresolved RestoreView"),
            ir::RestoreViewTarget::Dynamic(dyn_expr) => ng::restore_view(*dyn_expr),
        },
        ir::IrExpression::ResetView(e) => ng::reset_view(*e.expr),
        ir::IrExpression::GetCurrentView(_) => ng::get_current_view(),
        ir::IrExpression::ReadVariable(e) => {
            let Some(name) = e.name else {
                panic!("Read of unnamed variable {}", e.xref);
            };
            o::variable(name)
        }
        ir::IrExpression::ReadTemporary(e) => {
            let Some(name) = e.name else {
                panic!("Read of unnamed temporary {}", e.xref);
            };
            o::variable(name)
        }
        ir::IrExpression::AssignTemporary(e) => {
            let Some(name) = e.name else {
                panic!("Assign of unnamed temporary {}", e.xref);
            };
            o::Expression::BinaryOperator(o::ReadVarExpr::new(name).set(*e.expr))
        }
        ir::IrExpression::PureFunction(e) => {
            let Some(fn_ref) = e.fn_ref else {
                panic!("AssertionError: expected PureFunctions to have been extracted");
            };
            ng::pure_function(
                e.var_offset
                    .expect("PureFunctionExpr varOffset must be assigned"),
                *fn_ref,
                e.args,
            )
        }
        ir::IrExpression::PureFunctionParameter(_) => {
            panic!("AssertionError: expected PureFunctionParameterExpr to have been extracted");
        }
        ir::IrExpression::PipeBinding(e) => ng::pipe_bind(
            e.target_slot
                .get()
                .expect("PipeBindingExpr targetSlot must be assigned"),
            e.var_offset
                .expect("PipeBindingExpr varOffset must be assigned"),
            e.args,
        ),
        ir::IrExpression::PipeBindingVariadic(e) => ng::pipe_bind_v(
            e.target_slot
                .get()
                .expect("PipeBindingVariadicExpr targetSlot must be assigned"),
            e.var_offset
                .expect("PipeBindingVariadicExpr varOffset must be assigned"),
            *e.args,
        ),
        ir::IrExpression::SlotLiteral(e) => o::literal(
            e.slot
                .get()
                .expect("SlotLiteralExpr slot must be assigned"),
        ),
        ir::IrExpression::ContextLetReference(e) => ng::read_context_let(
            e.target_slot
                .get()
                .expect("ContextLetReferenceExpr targetSlot must be assigned"),
        ),
        ir::IrExpression::StoreLet(e) => ng::store_let(*e.value, e.source_span),
        ir::IrExpression::TrackContext(_) => o::variable("this"),
        ir::IrExpression::ArrowFunction(mut e) => {
            let Some(var_offset) = e.var_offset else {
                panic!("AssertionError: variable offset was not assigned to arrow function");
            };
            if let Some(pos) = ctx
                .unit_functions
                .iter()
                .position(|f| f.var_offset == Some(var_offset))
            {
                e = ctx.unit_functions.remove(pos);
            }
            let factory = get_arrow_function_factory(ctx, &mut e);
            let shared_ref = o::Expression::ReadVar(ctx.pool.get_shared_function_reference(
                factory, "arrowFn", true,
            ));
            ng::arrow_function(var_offset, shared_ref, o::variable(CONTEXT_NAME))
        }
        ir::IrExpression::Invalid(e) => ng::invalid(e.source_span),
        other => panic!(
            "AssertionError: Unsupported reification of ir.Expression kind: {:?}",
            other.kind()
        ),
    }
}

fn reify_listener_handler(
    ctx: &mut ReifyContext<'_>,
    name: &str,
    handler_ops: &mut ir::OpList<ir::UpdateOp>,
    consumes_dollar_event: bool,
) -> o::Expression {
    reify_update_operations(ctx, handler_ops);

    let mut handler_stmts = Vec::with_capacity(handler_ops.len());
    for op in handler_ops.drain_items() {
        let ir::UpdateOp::Statement(stmt_op) = op else {
            panic!(
                "AssertionError: expected reified statements, but found op {:?}",
                op.kind()
            );
        };
        handler_stmts.push(stmt_op.statement);
    }

    let mut params = Vec::new();
    if consumes_dollar_event {
        params.push(o::FnParam::new("$event", Some(o::DYNAMIC_TYPE)));
    }

    o::fn_expr_full(
        params,
        handler_stmts,
        Some(o::DYNAMIC_TYPE),
        None,
        Some(name.to_string()),
    )
}

fn reify_track_by(ctx: &mut ReifyContext<'_>, op: &mut ir::RepeaterCreateOp) -> o::Expression {
    if let Some(existing) = &op.track_by_fn {
        return existing.clone();
    }

    let params = vec![
        o::FnParam::new("$index", Some(o::NUMBER_TYPE)),
        o::FnParam::new("$item", Some(o::DYNAMIC_TYPE)),
    ];

    let fn_expr: o::Expression = if let Some(track_by_ops) = &mut op.track_by_ops {
        reify_update_operations(ctx, track_by_ops);

        let mut statements = Vec::with_capacity(track_by_ops.len());
        for track_op in track_by_ops.drain_items() {
            let ir::UpdateOp::Statement(stmt_op) = track_op else {
                panic!(
                    "AssertionError: expected reified statements, but found op {:?}",
                    track_op.kind()
                );
            };
            statements.push(stmt_op.statement);
        }

        if !op.uses_component_instance
            && statements.len() == 1
            && let o::Statement::Return(ret) = &statements[0]
        {
            o::Expression::ArrowFunction(o::ArrowFunctionExpr::new(
                params,
                ret.value.clone(),
                Some(o::DYNAMIC_TYPE),
                None,
            ))
        } else {
            o::fn_expr_full(params, statements, Some(o::DYNAMIC_TYPE), None, None)
        }
    } else if op.uses_component_instance {
        o::fn_expr_full(
            params,
            vec![o::Statement::Return(o::ReturnStmt::new(
                op.track.clone(),
                None,
                Vec::new(),
            ))],
            Some(o::DYNAMIC_TYPE),
            None,
            None,
        )
    } else {
        o::Expression::ArrowFunction(o::ArrowFunctionExpr::new(
            params,
            op.track.clone(),
            Some(o::DYNAMIC_TYPE),
            None,
        ))
    };

    let shared = o::Expression::ReadVar(ctx.pool.get_shared_function_reference(
        fn_expr,
        "_forTrack",
        true,
    ));
    op.track_by_fn = Some(shared.clone());
    shared
}

fn get_arrow_function_factory(
    ctx: &mut ReifyContext<'_>,
    expr: &mut ir::ArrowFunctionExpr,
) -> o::Expression {
    reify_update_operations(ctx, &mut expr.ops);

    let mut statements = Vec::with_capacity(expr.ops.len());
    for op in expr.ops.drain_items() {
        let ir::UpdateOp::Statement(stmt_op) = op else {
            panic!(
                "AssertionError: expected reified statements, but found op {:?}",
                op.kind()
            );
        };
        statements.push(stmt_op.statement);
    }

    let inner_body: o::ArrowFunctionBody = if statements.len() == 1
        && let o::Statement::Return(ret) = &statements[0]
    {
        o::ArrowFunctionBody::Expr(Box::new(ret.value.clone()))
    } else {
        o::ArrowFunctionBody::Statements(statements)
    };

    let inner_arrow = o::Expression::ArrowFunction(o::ArrowFunctionExpr::new(
        expr.parameters.clone(),
        inner_body,
        Some(o::DYNAMIC_TYPE),
        None,
    ));

    o::Expression::ArrowFunction(o::ArrowFunctionExpr::new(
        vec![
            o::FnParam::new(expr.context_name, Some(o::DYNAMIC_TYPE)),
            o::FnParam::new(expr.current_view_name, Some(o::DYNAMIC_TYPE)),
        ],
        inner_arrow,
        Some(o::DYNAMIC_TYPE),
        None,
    ))
}
