//! Template IR pipeline transformation driver and Output AST function emitters.
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/emit.ts`

use crate::constant_pool::ConstantPool;
use crate::output::output_ast as o;
use crate::render3::view::util::{CONTEXT_NAME, RENDER_FLAGS};

use super::super::ir::{self, Op};
use super::compilation::{
    CompilationJobKind as Kind, ComponentCompilationJob, HostBindingCompilationJob,
    TemplateJobFeatures, ViewCompilationUnit,
};
use super::phases::{
    any_cast::delete_any_casts,
    apply_i18n_expressions::apply_i18n_expressions,
    assign_i18n_slot_dependencies::assign_i18n_slot_dependencies,
    attach_source_locations::attach_source_locations,
    attribute_extraction::extract_attributes,
    binding_specialization::specialize_bindings,
    boundary_conditions::generate_boundary_conditions,
    chaining::chain,
    collapse_singleton_interpolations::collapse_singleton_interpolations,
    conditionals::generate_conditional_expressions,
    const_collection::{collect_element_consts_for_component, collect_element_consts_for_host},
    control_directives::specialize_control_properties,
    convert_animations::convert_animations,
    convert_i18n_bindings::convert_i18n_bindings,
    create_i18n_contexts::create_i18n_contexts,
    deduplicate_text_bindings::deduplicate_text_bindings,
    defer_configs::configure_defer_instructions,
    defer_resolve_targets::resolve_defer_target_names,
    empty_elements::collapse_empty_instructions,
    expand_safe_reads::expand_safe_reads,
    extract_i18n_messages::extract_i18n_messages,
    generate_advance::generate_advance,
    generate_arrow_functions::generate_arrow_functions,
    generate_local_let_references::generate_local_let_references,
    generate_projection_def::generate_projection_defs,
    generate_variables::generate_variables,
    has_const_expression_collection::collect_const_expressions,
    host_style_property_parsing::parse_host_style_properties,
    i18n_const_collection::collect_i18n_consts,
    i18n_text_extraction::convert_i18n_text,
    insert_incremental_hydration_runtime::insert_incremental_hydration_runtime,
    local_refs::lift_local_refs,
    namespace::emit_namespace_changes,
    naming::name_functions_and_variables,
    next_context_merging::merge_next_context_expressions,
    ng_container::generate_ng_container_ops,
    nonbindable::disable_bindings,
    ordering::order_ops,
    parse_extracted_styles::parse_extracted_styles,
    phase_remove_content_selectors::remove_content_selectors,
    pipe_creation::create_pipes,
    pipe_variadic::create_variadic_pipes,
    propagate_i18n_blocks::propagate_i18n_blocks,
    pure_function_extraction::extract_pure_functions,
    pure_literal_structures::generate_pure_literal_structures,
    regular_expression_optimization::optimize_regular_expressions,
    reify::{reify_component, reify_host},
    remove_empty_bindings::remove_empty_bindings,
    remove_i18n_contexts::remove_i18n_contexts,
    remove_illegal_let_references::remove_illegal_let_references,
    remove_illegal_track_references::remove_illegal_track_references,
    remove_unused_i18n_attrs::remove_unused_i18n_attributes_ops,
    resolve_boundaries::resolve_boundaries,
    resolve_contexts::resolve_contexts,
    resolve_defer_deps_fns::resolve_defer_deps_fns,
    resolve_dollar_event::resolve_dollar_event,
    resolve_foreign_content::resolve_foreign_content,
    resolve_i18n_attr_sanitizers::resolve_i18n_attr_sanitizers,
    resolve_i18n_element_placeholders::resolve_i18n_element_placeholders,
    resolve_i18n_expression_placeholders::resolve_i18n_expression_placeholders,
    resolve_names::resolve_names,
    resolve_sanitizers::resolve_sanitizers,
    safe_navigation_migration::remove_safe_navigation_migration,
    save_restore_view::save_and_restore_view,
    slot_allocation::allocate_slots,
    store_let_optimization::optimize_store_let,
    strip_nonrequired_parentheses::strip_nonrequired_parentheses,
    style_binding_specialization::specialize_style_bindings,
    temporary_variables::generate_temporary_variables,
    track_fn_optimization::optimize_track_fns,
    track_variables::generate_track_variables,
    transform_two_way_binding_set::transform_two_way_binding_set,
    var_counting::count_variables,
    variable_optimization::optimize_variables,
    wrap_icus::wrap_i18n_icus,
};

#[derive(Clone, Copy)]
enum PhaseRunner {
    Both {
        comp: fn(&mut ComponentCompilationJob<'_>),
        host: fn(&mut HostBindingCompilationJob<'_>),
    },
    Tmpl(fn(&mut ComponentCompilationJob<'_>)),
    Host(fn(&mut HostBindingCompilationJob<'_>)),
}

#[derive(Clone, Copy)]
enum PhaseGate {
    Always,
    I18n,
    Defer,
    Let,
    Boundary,
    ForeignComponent,
    NgContent,
    NonHtmlNamespace,
    Animations,
    NonBindable,
    TwoWay,
    Pipes,
    VariadicPipes,
    Regex,
    ArrowFn,
    AnyCast,
    SafeNavMigration,
    SafeReads,
    DebugLocations,
}

impl PhaseGate {
    #[inline]
    fn enabled_for_component(self, f: &TemplateJobFeatures, enable_debug_locations: bool) -> bool {
        match self {
            Self::Always => true,
            Self::I18n => f.has_i18n,
            Self::Defer => f.has_defer,
            Self::Let => f.has_let,
            Self::Boundary => f.has_boundary,
            Self::ForeignComponent => f.has_foreign_component,
            Self::NgContent => f.has_ng_content,
            Self::NonHtmlNamespace => f.has_non_html_namespace,
            Self::Animations => f.has_animations,
            Self::NonBindable => f.has_non_bindable,
            Self::TwoWay => f.has_two_way,
            Self::Pipes => f.has_pipes,
            Self::VariadicPipes => f.has_variadic_pipes,
            Self::Regex => f.has_regex,
            Self::ArrowFn => f.has_arrow_fn,
            Self::AnyCast => f.has_any_cast,
            Self::SafeNavMigration => f.has_safe_nav_migration,
            Self::SafeReads => f.has_safe_reads,
            Self::DebugLocations => enable_debug_locations,
        }
    }

    #[inline]
    fn enabled_for_host(self, f: &TemplateJobFeatures) -> bool {
        self.enabled_for_component(f, false)
    }
}

#[derive(Clone, Copy)]
struct Phase {
    kind: Kind,
    gate: PhaseGate,
    runner: PhaseRunner,
}

macro_rules! phase_both {
    ($fn_name:ident) => {
        Phase {
            kind: Kind::Both,
            gate: PhaseGate::Always,
            runner: PhaseRunner::Both {
                comp: |job| $fn_name(job),
                host: |job| $fn_name(job),
            },
        }
    };
    ($gate:ident : $fn_name:ident) => {
        Phase {
            kind: Kind::Both,
            gate: PhaseGate::$gate,
            runner: PhaseRunner::Both {
                comp: |job| $fn_name(job),
                host: |job| $fn_name(job),
            },
        }
    };
    ($comp_fn:ident, $host_fn:ident) => {
        Phase {
            kind: Kind::Both,
            gate: PhaseGate::Always,
            runner: PhaseRunner::Both {
                comp: |job| $comp_fn(job),
                host: |job| $host_fn(job),
            },
        }
    };
}

macro_rules! phase_tmpl {
    ($fn_name:ident) => {
        Phase {
            kind: Kind::Tmpl,
            gate: PhaseGate::Always,
            runner: PhaseRunner::Tmpl(|job| $fn_name(job)),
        }
    };
    ($gate:ident : $fn_name:ident) => {
        Phase {
            kind: Kind::Tmpl,
            gate: PhaseGate::$gate,
            runner: PhaseRunner::Tmpl(|job| $fn_name(job)),
        }
    };
}

macro_rules! phase_host {
    ($fn_name:ident) => {
        Phase {
            kind: Kind::Host,
            gate: PhaseGate::Always,
            runner: PhaseRunner::Host(|job| $fn_name(job)),
        }
    };
}

/// Ordered 75-phase transformation pipeline matching `emit.ts` lines 113-189.
const PHASES: &[Phase; 75] = &[
    phase_tmpl!(ForeignComponent: resolve_foreign_content),
    phase_tmpl!(NgContent: remove_content_selectors),
    phase_both!(Regex: optimize_regular_expressions),
    phase_host!(parse_host_style_properties),
    phase_tmpl!(NonHtmlNamespace: emit_namespace_changes),
    phase_tmpl!(I18n: propagate_i18n_blocks),
    phase_tmpl!(I18n: wrap_i18n_icus),
    phase_both!(deduplicate_text_bindings),
    phase_both!(specialize_style_bindings),
    phase_both!(specialize_bindings),
    phase_tmpl!(specialize_control_properties),
    phase_both!(Animations: convert_animations),
    phase_both!(extract_attributes),
    phase_tmpl!(I18n: create_i18n_contexts),
    phase_both!(parse_extracted_styles),
    phase_tmpl!(remove_empty_bindings),
    phase_both!(collapse_singleton_interpolations),
    phase_both!(order_ops),
    phase_tmpl!(generate_conditional_expressions),
    phase_tmpl!(Boundary: generate_boundary_conditions),
    phase_tmpl!(Pipes: create_pipes),
    phase_tmpl!(Defer: configure_defer_instructions),
    phase_tmpl!(Defer: insert_incremental_hydration_runtime),
    phase_tmpl!(VariadicPipes: create_variadic_pipes),
    phase_both!(ArrowFn: generate_arrow_functions),
    phase_both!(generate_pure_literal_structures),
    phase_tmpl!(NgContent: generate_projection_defs),
    phase_tmpl!(Let: generate_local_let_references),
    phase_tmpl!(generate_variables),
    phase_tmpl!(Boundary: resolve_boundaries),
    phase_tmpl!(save_and_restore_view),
    phase_both!(AnyCast: delete_any_casts),
    phase_both!(SafeNavMigration: remove_safe_navigation_migration),
    phase_both!(resolve_dollar_event),
    phase_tmpl!(generate_track_variables),
    phase_tmpl!(Let: remove_illegal_let_references),
    phase_both!(resolve_names),
    phase_tmpl!(remove_illegal_track_references),
    phase_tmpl!(Defer: resolve_defer_target_names),
    phase_tmpl!(TwoWay: transform_two_way_binding_set),
    phase_tmpl!(optimize_track_fns),
    phase_both!(resolve_contexts),
    phase_both!(resolve_sanitizers),
    phase_tmpl!(lift_local_refs),
    phase_both!(SafeReads: expand_safe_reads),
    phase_both!(strip_nonrequired_parentheses),
    phase_both!(generate_temporary_variables),
    phase_both!(optimize_variables),
    phase_both!(Let: optimize_store_let),
    phase_tmpl!(I18n: convert_i18n_text),
    phase_tmpl!(I18n: convert_i18n_bindings),
    phase_tmpl!(I18n: remove_unused_i18n_attributes_ops),
    phase_tmpl!(I18n: assign_i18n_slot_dependencies),
    phase_tmpl!(I18n: apply_i18n_expressions),
    phase_tmpl!(allocate_slots),
    phase_tmpl!(I18n: resolve_i18n_element_placeholders),
    phase_tmpl!(I18n: resolve_i18n_expression_placeholders),
    phase_tmpl!(I18n: extract_i18n_messages),
    phase_tmpl!(I18n: collect_i18n_consts),
    phase_tmpl!(I18n: resolve_i18n_attr_sanitizers),
    phase_tmpl!(collect_const_expressions),
    phase_both!(
        collect_element_consts_for_component,
        collect_element_consts_for_host
    ),
    phase_tmpl!(I18n: remove_i18n_contexts),
    phase_both!(count_variables),
    phase_tmpl!(generate_advance),
    phase_both!(name_functions_and_variables),
    phase_tmpl!(Defer: resolve_defer_deps_fns),
    phase_tmpl!(merge_next_context_expressions),
    phase_tmpl!(generate_ng_container_ops),
    phase_tmpl!(collapse_empty_instructions),
    phase_tmpl!(DebugLocations: attach_source_locations),
    phase_tmpl!(NonBindable: disable_bindings),
    phase_both!(extract_pure_functions),
    phase_both!(reify_component, reify_host),
    phase_both!(chain),
];

/// Trait implemented by compilation jobs that can be processed by [`transform`].
pub trait TransformJob {
    fn run_phases(&mut self, kind: Kind);
}

impl TransformJob for ComponentCompilationJob<'_> {
    fn run_phases(&mut self, kind: Kind) {
        for phase in PHASES {
            if (phase.kind == kind || phase.kind == Kind::Both)
                && phase
                    .gate
                    .enabled_for_component(&self.features, self.enable_debug_locations)
            {
                match phase.runner {
                    PhaseRunner::Both { comp, .. } | PhaseRunner::Tmpl(comp) => comp(self),
                    PhaseRunner::Host(_) => {
                        panic!("AssertionError: host-only phase invoked on ComponentCompilationJob")
                    }
                }
            }
        }
    }
}

impl TransformJob for HostBindingCompilationJob<'_> {
    fn run_phases(&mut self, kind: Kind) {
        for phase in PHASES {
            if (phase.kind == kind || phase.kind == Kind::Both)
                && phase.gate.enabled_for_host(&self.features)
            {
                match phase.runner {
                    PhaseRunner::Both { host, .. } | PhaseRunner::Host(host) => host(self),
                    PhaseRunner::Tmpl(_) => {
                        panic!(
                            "AssertionError: template-only phase invoked on HostBindingCompilationJob"
                        )
                    }
                }
            }
        }
    }
}

/// Runs all transformation phases in the canonical order against a compilation job, filtering by
/// `kind` (`Kind::Tmpl` or `Kind::Host`).
pub fn transform<J: TransformJob>(job: &mut J, kind: Kind) {
    job.run_phases(kind);
}

/// Compiles all views in `tpl` into the root template [`o::FunctionExpr`], pushing any embedded
/// child view function declarations into `tpl.pool` by draining reified statements in place.
pub fn emit_template_fn(tpl: &mut ComponentCompilationJob<'_>) -> o::FunctionExpr {
    let root_xref = tpl.root_xref;
    let root_fn = emit_view_mut(tpl.view_mut(root_xref).expect("root view must exist"));
    let mut child_stmts = Vec::new();
    let parent_children: Vec<(Option<ir::XrefId>, ir::XrefId)> = tpl
        .views
        .values()
        .map(|u| (u.parent, u.xref))
        .collect();
    collect_child_view_decls_mut(tpl, &parent_children, root_xref, &mut child_stmts);
    tpl.pool.statements.extend(child_stmts);
    root_fn
}

/// Compiles all views in `tpl` into the root template [`o::FunctionExpr`], pushing embedded child
/// view function declarations into the provided `pool`.
pub fn emit_template_fn_with_pool(
    tpl: &ComponentCompilationJob<'_>,
    pool: &mut ConstantPool,
) -> o::FunctionExpr {
    let root_fn = emit_view(tpl.root());
    let mut child_stmts = Vec::new();
    collect_child_view_decls(tpl, tpl.root_xref, &mut child_stmts);
    pool.statements.extend(child_stmts);
    root_fn
}

fn collect_child_view_decls_mut(
    tpl: &mut ComponentCompilationJob<'_>,
    parent_children: &[(Option<ir::XrefId>, ir::XrefId)],
    parent_xref: ir::XrefId,
    out: &mut Vec<o::Statement>,
) {
    for &(parent, child_xref) in parent_children {
        if parent != Some(parent_xref) {
            continue;
        }
        collect_child_view_decls_mut(tpl, parent_children, child_xref, out);
        let mut view_fn = emit_view_mut(tpl.view_mut(child_xref).expect("child view must exist"));
        let name = view_fn
            .name
            .take()
            .expect("AssertionError: child view function must be named");
        out.push(o::Statement::DeclareFunction(
            view_fn.into_decl_stmt(name, o::StmtModifier::None),
        ));
    }
}

fn emit_view_mut(view: &mut ViewCompilationUnit) -> o::FunctionExpr {
    let fn_name = view
        .fn_name
        .take()
        .unwrap_or_else(|| panic!("AssertionError: view {:?} is unnamed", view.xref));

    let mut create_statements: Vec<o::Statement> = Vec::with_capacity(view.create.len());
    for op in view.create.drain_items() {
        match op {
            ir::CreateOp::Statement(stmt_op) => create_statements.push(stmt_op.statement),
            other => panic!(
                "AssertionError: expected all create ops to have been compiled, but got {:?}",
                other.kind()
            ),
        }
    }

    let mut update_statements: Vec<o::Statement> = Vec::with_capacity(view.update.len());
    for op in view.update.drain_items() {
        match op {
            ir::UpdateOp::Statement(stmt_op) => update_statements.push(stmt_op.statement),
            other => panic!(
                "AssertionError: expected all update ops to have been compiled, but got {:?}",
                other.kind()
            ),
        }
    }

    let create_cond = maybe_generate_rf_block(1, create_statements);
    let update_cond = maybe_generate_rf_block(2, update_statements);
    let mut body = create_cond;
    body.extend(update_cond);

    o::FunctionExpr::new(
        vec![
            o::FnParam::new(RENDER_FLAGS, Some(o::NUMBER_TYPE)),
            o::FnParam::new(CONTEXT_NAME, Some(o::DYNAMIC_TYPE)),
        ],
        body,
        Some(o::DYNAMIC_TYPE),
        None,
        Some(fn_name),
        Vec::new(),
    )
}

fn collect_child_view_decls(
    tpl: &ComponentCompilationJob<'_>,
    parent_xref: ir::XrefId,
    out: &mut Vec<o::Statement>,
) {
    for unit in tpl.views.values() {
        if unit.parent != Some(parent_xref) {
            continue;
        }

        // Child views are emitted depth-first.
        collect_child_view_decls(tpl, unit.xref, out);

        let view_fn = emit_view(unit);
        let name = view_fn
            .name
            .clone()
            .expect("AssertionError: child view function must be named");
        out.push(o::Statement::DeclareFunction(
            view_fn.to_decl_stmt(name, o::StmtModifier::None),
        ));
    }
}

/// Emits a template function for an individual [`ViewCompilationUnit`] (root or embedded).
fn emit_view(view: &ViewCompilationUnit) -> o::FunctionExpr {
    let fn_name = view
        .fn_name
        .clone()
        .unwrap_or_else(|| panic!("AssertionError: view {:?} is unnamed", view.xref));

    let mut create_statements: Vec<o::Statement> = Vec::new();
    for op in &view.create {
        match op {
            ir::CreateOp::Statement(stmt_op) => create_statements.push(stmt_op.statement.clone()),
            other => panic!(
                "AssertionError: expected all create ops to have been compiled, but got {:?}",
                other.kind()
            ),
        }
    }

    let mut update_statements: Vec<o::Statement> = Vec::new();
    for op in &view.update {
        match op {
            ir::UpdateOp::Statement(stmt_op) => update_statements.push(stmt_op.statement.clone()),
            other => panic!(
                "AssertionError: expected all update ops to have been compiled, but got {:?}",
                other.kind()
            ),
        }
    }

    let create_cond = maybe_generate_rf_block(1, create_statements);
    let update_cond = maybe_generate_rf_block(2, update_statements);
    let mut body = create_cond;
    body.extend(update_cond);

    o::FunctionExpr::new(
        vec![
            o::FnParam::new(RENDER_FLAGS, Some(o::NUMBER_TYPE)),
            o::FnParam::new(CONTEXT_NAME, Some(o::DYNAMIC_TYPE)),
        ],
        body,
        Some(o::DYNAMIC_TYPE),
        None,
        Some(fn_name),
        Vec::new(),
    )
}

fn maybe_generate_rf_block(flag: i64, statements: Vec<o::Statement>) -> Vec<o::Statement> {
    if statements.is_empty() {
        return Vec::new();
    }

    vec![o::if_stmt(
        o::Expression::BinaryOperator(o::BinaryOperatorExpr::new(
            o::BinaryOperator::BitwiseAnd,
            o::variable(RENDER_FLAGS),
            o::literal(flag),
            None,
            None,
            Vec::new(),
        )),
        statements,
        Vec::new(),
    )]
}

/// Emits the host binding [`o::FunctionExpr`] for `job`, or `None` if both create and update blocks
/// are empty.
pub fn emit_host_binding_function(job: &HostBindingCompilationJob<'_>) -> Option<o::FunctionExpr> {
    let fn_name = job
        .root
        .fn_name
        .clone()
        .expect("AssertionError: host binding function is unnamed");

    let mut create_statements: Vec<o::Statement> = Vec::new();
    for op in &job.root.create {
        match op {
            ir::CreateOp::Statement(stmt_op) => create_statements.push(stmt_op.statement.clone()),
            other => panic!(
                "AssertionError: expected all create ops to have been compiled, but got {:?}",
                other.kind()
            ),
        }
    }

    let mut update_statements: Vec<o::Statement> = Vec::new();
    for op in &job.root.update {
        match op {
            ir::UpdateOp::Statement(stmt_op) => update_statements.push(stmt_op.statement.clone()),
            other => panic!(
                "AssertionError: expected all update ops to have been compiled, but got {:?}",
                other.kind()
            ),
        }
    }

    if create_statements.is_empty() && update_statements.is_empty() {
        return None;
    }

    let create_cond = maybe_generate_rf_block(1, create_statements);
    let update_cond = maybe_generate_rf_block(2, update_statements);
    let mut body = create_cond;
    body.extend(update_cond);

    Some(o::FunctionExpr::new(
        vec![
            o::FnParam::new(RENDER_FLAGS, Some(o::NUMBER_TYPE)),
            o::FnParam::new(CONTEXT_NAME, Some(o::DYNAMIC_TYPE)),
        ],
        body,
        Some(o::DYNAMIC_TYPE),
        None,
        Some(fn_name),
        Vec::new(),
    ))
}
