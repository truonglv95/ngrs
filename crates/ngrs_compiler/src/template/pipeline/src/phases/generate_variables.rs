//! Port of `@angular/compiler/src/template/pipeline/src/phases/generate_variables.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/generate_variables.ts`

use indexmap::IndexMap;
use rustc_hash::FxHashSet;

use crate::output::output_ast as o;

use super::super::super::ir;
use super::super::compilation::{ComponentCompilationJob, ContextVariableValue};
use super::super::instruction as ng;

/// Generates a preamble sequence for each view creation/update block, listener handler, repeater
/// track function, and arrow function declaring variables available in lexical scope.
pub fn generate_variables(job: &mut ComponentCompilationJob<'_>) {
    let root_xref = job.root_xref;
    recursively_process_view(job, root_xref, None);
}

#[derive(Clone)]
struct Reference {
    #[allow(dead_code)]
    name: String,
    target_id: ir::XrefId,
    target_slot: ir::SlotHandle,
    offset: i32,
    variable: ir::SemanticVariable,
}

#[derive(Clone)]
struct LetDeclaration {
    target_id: ir::XrefId,
    target_slot: ir::SlotHandle,
    variable: ir::IdentifierVariable,
}

struct Scope<'a> {
    view: ir::XrefId,
    view_context_variable: ir::SemanticVariable,
    context_var_entries: Vec<(ir::SemanticVariable, ContextVariableValue)>,
    boundary_variables: IndexMap<ir::XrefId, (ir::SemanticVariable, ir::SlotHandle)>,
    references: Vec<Reference>,
    let_declarations: Vec<LetDeclaration>,
    parent: Option<&'a Scope<'a>>,
}

fn recursively_process_view<'a>(
    job: &mut ComponentCompilationJob<'_>,
    view_xref: ir::XrefId,
    parent_scope: Option<&'a Scope<'a>>,
) {
    let scope = get_scope_for_view(job, view_xref, parent_scope);

    let create_ids = job
        .views
        .get(&view_xref)
        .expect("view must exist")
        .create
        .ids();

    for op_id in create_ids {
        enum Action {
            None,
            Descend(ir::XrefId),
            Projection(Option<ir::XrefId>),
            Repeater {
                xref: ir::XrefId,
                empty_view: Option<ir::XrefId>,
                has_track_by_ops: bool,
            },
            Callback,
        }

        let action = match &job.views[&view_xref].create[op_id] {
            ir::CreateOp::ConditionalCreate(op) => Action::Descend(op.xref),
            ir::CreateOp::ConditionalBranchCreate(op) => Action::Descend(op.xref),
            ir::CreateOp::BoundaryErrorCreate(op) => Action::Descend(op.xref),
            ir::CreateOp::Template(op) => Action::Descend(op.xref),
            ir::CreateOp::Projection(op) => Action::Projection(op.fallback_view),
            ir::CreateOp::RepeaterCreate(op) => Action::Repeater {
                xref: op.xref,
                empty_view: op.empty_view,
                has_track_by_ops: op.track_by_ops.is_some(),
            },
            ir::CreateOp::Animation(_)
            | ir::CreateOp::AnimationListener(_)
            | ir::CreateOp::Listener(_)
            | ir::CreateOp::TwoWayListener(_) => Action::Callback,
            _ => Action::None,
        };

        match action {
            Action::None | Action::Projection(None) => {}
            Action::Descend(child_xref) => {
                recursively_process_view(job, child_xref, Some(&scope));
            }
            Action::Projection(Some(fallback_xref)) => {
                recursively_process_view(job, fallback_xref, Some(&scope));
            }
            Action::Repeater {
                xref,
                empty_view,
                has_track_by_ops,
            } => {
                recursively_process_view(job, xref, Some(&scope));
                if let Some(empty_xref) = empty_view {
                    recursively_process_view(job, empty_xref, Some(&scope));
                }
                if has_track_by_ops {
                    let (has_temp, used) = {
                        let view = &job.views[&view_xref];
                        if let ir::CreateOp::RepeaterCreate(rep) = &view.create[op_id]
                            && let Some(track_ops) = &rep.track_by_ops
                        {
                            collect_used_lexical_names_in_update(job, &scope, track_ops)
                        } else {
                            (false, FxHashSet::default())
                        }
                    };
                    let var_ops = generate_variables_in_scope_for_view(
                        job,
                        view_xref,
                        &scope,
                        false,
                        (!has_temp).then_some(&used),
                    );
                    if let ir::CreateOp::RepeaterCreate(rep) =
                        &mut job.views.get_mut(&view_xref).expect("view must exist").create[op_id]
                        && let Some(track_ops) = &mut rep.track_by_ops
                    {
                        track_ops.prepend(var_ops.into_iter().map(ir::UpdateOp::Variable));
                    }
                }
            }
            Action::Callback => {
                let (has_temp, used) = {
                    let view = &job.views[&view_xref];
                    match &view.create[op_id] {
                        ir::CreateOp::Animation(op) => {
                            collect_used_lexical_names_in_update(job, &scope, &op.handler_ops)
                        }
                        ir::CreateOp::AnimationListener(op) => {
                            collect_used_lexical_names_in_update(job, &scope, &op.handler_ops)
                        }
                        ir::CreateOp::Listener(op) => {
                            collect_used_lexical_names_in_update(job, &scope, &op.handler_ops)
                        }
                        ir::CreateOp::TwoWayListener(op) => {
                            collect_used_lexical_names_in_update(job, &scope, &op.handler_ops)
                        }
                        _ => (false, FxHashSet::default()),
                    }
                };
                let var_ops = generate_variables_in_scope_for_view(
                    job,
                    view_xref,
                    &scope,
                    true,
                    (!has_temp).then_some(&used),
                );
                match &mut job.views.get_mut(&view_xref).expect("view must exist").create[op_id] {
                    ir::CreateOp::Animation(op) => {
                        op.handler_ops
                            .prepend(var_ops.into_iter().map(ir::UpdateOp::Variable));
                    }
                    ir::CreateOp::AnimationListener(op) => {
                        op.handler_ops
                            .prepend(var_ops.into_iter().map(ir::UpdateOp::Variable));
                    }
                    ir::CreateOp::Listener(op) => {
                        op.handler_ops
                            .prepend(var_ops.into_iter().map(ir::UpdateOp::Variable));
                    }
                    ir::CreateOp::TwoWayListener(op) => {
                        op.handler_ops
                            .prepend(var_ops.into_iter().map(ir::UpdateOp::Variable));
                    }
                    _ => unreachable!(),
                }
            }
        }
    }

    let (create_has_exprs, create_has_temp, create_used) =
        collect_used_lexical_names_in_create(job, &scope, view_xref);
    if create_has_exprs {
        let create_vars = generate_variables_in_scope_for_view(
            job,
            view_xref,
            &scope,
            false,
            (!create_has_temp).then_some(&create_used),
        );
        if !create_vars.is_empty() {
            job.views
                .get_mut(&view_xref)
                .expect("view must exist")
                .create
                .prepend(create_vars.into_iter().map(ir::CreateOp::Variable));
        }
    }

    let (update_has_temp, update_used) = {
        let view = &job.views[&view_xref];
        collect_used_lexical_names_in_update(job, &scope, &view.update)
    };
    let update_vars = generate_variables_in_scope_for_view(
        job,
        view_xref,
        &scope,
        false,
        (!update_has_temp).then_some(&update_used),
    );
    if !update_vars.is_empty() {
        job.views
            .get_mut(&view_xref)
            .expect("view must exist")
            .update
            .prepend(update_vars.into_iter().map(ir::UpdateOp::Variable));
    }

    let functions_len = job.views[&view_xref].functions.len();
    let mut inline_fn_var_sets: Vec<Vec<ir::VariableOp>> = Vec::with_capacity(functions_len);
    for fn_idx in 0..functions_len {
        let fn_scope = get_scope_for_view(job, view_xref, parent_scope);
        let (fn_has_temp, fn_used) = {
            let view = &job.views[&view_xref];
            collect_used_lexical_names_in_update(job, &fn_scope, &view.functions[fn_idx].ops)
        };
        let fn_vars = generate_variables_in_scope_for_view(
            job,
            view_xref,
            &fn_scope,
            true,
            (!fn_has_temp).then_some(&fn_used),
        );
        inline_fn_var_sets.push(fn_vars.clone());
        job.views
            .get_mut(&view_xref)
            .expect("view must exist")
            .functions[fn_idx]
            .ops
            .prepend(fn_vars.into_iter().map(ir::UpdateOp::Variable));
    }

    // Keep value-cloned `IrExpression::ArrowFunction` nodes inside `create` / `update` in sync
    // with `view.functions` (matching JS shared object identity).
    if !inline_fn_var_sets.is_empty() {
        let view = job.views.get_mut(&view_xref).expect("view must exist");
        let mut arrow_idx = 0usize;
        let mut sync_arrow = |mut expr: o::Expression, _flags: ir::VisitorContextFlag| {
            if let Some(ir::IrExpression::ArrowFunction(arrow)) = ir::as_ir_expression_mut(&mut expr)
            {
                let cur_idx = arrow_idx;
                arrow_idx += 1;
                if let Some(vars) = inline_fn_var_sets.get(cur_idx) {
                    arrow
                        .ops
                        .prepend(vars.iter().cloned().map(ir::UpdateOp::Variable));
                }
            }
            expr
        };
        view.create.for_each_mut(|op| {
            if !matches!(
                op,
                ir::CreateOp::Animation(_)
                    | ir::CreateOp::AnimationListener(_)
                    | ir::CreateOp::Listener(_)
                    | ir::CreateOp::TwoWayListener(_)
            ) {
                ir::transform_expressions_in_create_op(
                    op,
                    &mut sync_arrow,
                    ir::VisitorContextFlag::None,
                );
            }
        });
        view.update.for_each_mut(|op| {
            ir::transform_expressions_in_update_op(
                op,
                &mut sync_arrow,
                ir::VisitorContextFlag::None,
            );
        });
    }
}

fn get_scope_for_view<'a>(
    job: &mut ComponentCompilationJob<'_>,
    view_xref: ir::XrefId,
    parent: Option<&'a Scope<'a>>,
) -> Scope<'a> {
    let view = job.views.get_mut(&view_xref).expect("view must exist");

    let mut context_var_entries = Vec::with_capacity(view.context_variables.len());
    for (identifier, val) in &view.context_variables {
        context_var_entries.push((
            ir::SemanticVariable::Identifier(ir::IdentifierVariable::new(identifier.clone(), false)),
            val.clone(),
        ));
    }

    let mut references = Vec::new();
    let mut let_declarations = Vec::new();
    let mut boundary_variables = IndexMap::new();
    let mut new_aliases = Vec::new();

    for op in &view.create {
        match op {
            ir::CreateOp::ElementStart(el) => {
                collect_local_refs(&el.local_refs, el.xref, &el.handle, &mut references);
            }
            ir::CreateOp::ConditionalCreate(c) => {
                collect_local_refs(&c.local_refs, c.xref, &c.handle, &mut references);
            }
            ir::CreateOp::ConditionalBranchCreate(c) => {
                collect_local_refs(&c.local_refs, c.xref, &c.handle, &mut references);
            }
            ir::CreateOp::Template(t) => {
                collect_local_refs(&t.local_refs, t.xref, &t.handle, &mut references);
            }
            ir::CreateOp::BoundaryCreate(b) => {
                boundary_variables.insert(
                    b.xref,
                    (
                        ir::SemanticVariable::BoundaryState(ir::BoundaryStateVariable::new(b.xref)),
                        b.handle.clone(),
                    ),
                );
            }
            ir::CreateOp::DeclareLet(d) => {
                let_declarations.push(LetDeclaration {
                    target_id: d.xref,
                    target_slot: d.handle.clone(),
                    variable: ir::IdentifierVariable::new(d.declared_name.clone(), false),
                });
            }
            ir::CreateOp::BoundaryErrorCreate(b) => {
                let boundary_state_expr = ir::BoundaryStateExpr::new(b.boundary_xref).into_expr();
                let error_prop = o::Expression::ReadProp(o::ReadPropExpr::new(
                    boundary_state_expr,
                    "error",
                    None,
                    None,
                ));
                for variable in &b.context_variables {
                    if variable.value == "$error" {
                        new_aliases.push(ir::AliasVariable::new(
                            variable.name.clone(),
                            error_prop.clone(),
                        ));
                    }
                }
            }
            _ => {}
        }
    }

    view.aliases.extend(new_aliases);

    Scope {
        view: view_xref,
        view_context_variable: ir::SemanticVariable::Context(ir::ContextVariable::new(view_xref)),
        context_var_entries,
        boundary_variables,
        references,
        let_declarations,
        parent,
    }
}

fn collect_local_refs(
    local_refs: &ir::LocalRefs,
    xref: ir::XrefId,
    handle: &ir::SlotHandle,
    out: &mut Vec<Reference>,
) {
    let Some(refs) = local_refs.as_refs() else {
        panic!("AssertionError: expected localRefs to be an array");
    };
    for (offset, local_ref) in refs.iter().enumerate() {
        out.push(Reference {
            name: local_ref.name.clone(),
            target_id: xref,
            target_slot: handle.clone(),
            offset: offset as i32,
            variable: ir::SemanticVariable::Identifier(ir::IdentifierVariable::new(
                local_ref.name.clone(),
                false,
            )),
        });
    }
}

fn collect_alias_lexical_names(
    job: &ComponentCompilationJob<'_>,
    scope: &Scope<'_>,
    has_temp: &mut bool,
    used: &mut FxHashSet<String>,
) {
    let mut cur = Some(scope);
    while let Some(s) = cur {
        for alias in &job.views[&s.view].aliases {
            ir::visit_expressions_in_expression(
                &alias.expression,
                &mut |expr, flags| {
                    let Some(ir_expr) = ir::as_ir_expression(expr) else {
                        return;
                    };
                    if matches!(
                        ir_expr,
                        ir::IrExpression::AssignTemporary(_) | ir::IrExpression::ReadTemporary(_)
                    ) {
                        *has_temp = true;
                    }
                    if !flags.contains(ir::VisitorContextFlag::InArrowFunctionOperation)
                        && let ir::IrExpression::LexicalRead(lex) = ir_expr
                    {
                        used.insert(lex.name.clone());
                    }
                },
                ir::VisitorContextFlag::None,
            );
        }
        cur = s.parent;
    }
}

fn collect_used_lexical_names_in_update(
    job: &ComponentCompilationJob<'_>,
    scope: &Scope<'_>,
    ops: &ir::OpList<ir::UpdateOp>,
) -> (bool, FxHashSet<String>) {
    let mut has_temp = false;
    let mut used = FxHashSet::default();
    for op in ops {
        ir::visit_expressions_in_update_op(op, |expr, flags| {
            let Some(ir_expr) = ir::as_ir_expression(expr) else {
                return;
            };
            if matches!(
                ir_expr,
                ir::IrExpression::AssignTemporary(_) | ir::IrExpression::ReadTemporary(_)
            ) {
                has_temp = true;
            }
            if !flags.contains(ir::VisitorContextFlag::InArrowFunctionOperation)
                && let ir::IrExpression::LexicalRead(lex) = ir_expr
            {
                used.insert(lex.name.clone());
            }
        });
    }
    if !used.is_empty() {
        collect_alias_lexical_names(job, scope, &mut has_temp, &mut used);
    }
    (has_temp, used)
}

fn collect_used_lexical_names_in_create(
    job: &ComponentCompilationJob<'_>,
    scope: &Scope<'_>,
    view_xref: ir::XrefId,
) -> (bool, bool, FxHashSet<String>) {
    let view = &job.views[&view_xref];
    let mut has_exprs = false;
    let mut has_temp = false;
    let mut used = FxHashSet::default();
    for op in &view.create {
        if matches!(
            op,
            ir::CreateOp::Listener(_)
                | ir::CreateOp::TwoWayListener(_)
                | ir::CreateOp::Animation(_)
                | ir::CreateOp::AnimationListener(_)
        ) {
            continue;
        }
        if let ir::CreateOp::RepeaterCreate(rep) = op
            && rep.track_by_ops.is_some()
        {
            if let Some(track_fn) = &rep.track_by_fn {
                has_exprs = true;
                ir::visit_expressions_in_expression(
                    track_fn,
                    &mut |expr, flags| {
                        let Some(ir_expr) = ir::as_ir_expression(expr) else {
                            return;
                        };
                        if matches!(
                            ir_expr,
                            ir::IrExpression::AssignTemporary(_)
                                | ir::IrExpression::ReadTemporary(_)
                        ) {
                            has_temp = true;
                        }
                        if !flags.contains(ir::VisitorContextFlag::InArrowFunctionOperation)
                            && let ir::IrExpression::LexicalRead(lex) = ir_expr
                        {
                            used.insert(lex.name.clone());
                        }
                    },
                    ir::VisitorContextFlag::None,
                );
            }
            continue;
        }
        ir::visit_expressions_in_create_op(op, |expr, flags| {
            has_exprs = true;
            let Some(ir_expr) = ir::as_ir_expression(expr) else {
                return;
            };
            if matches!(
                ir_expr,
                ir::IrExpression::AssignTemporary(_) | ir::IrExpression::ReadTemporary(_)
            ) {
                has_temp = true;
            }
            if !flags.contains(ir::VisitorContextFlag::InArrowFunctionOperation)
                && let ir::IrExpression::LexicalRead(lex) = ir_expr
            {
                used.insert(lex.name.clone());
            }
        });
    }
    if !used.is_empty() {
        collect_alias_lexical_names(job, scope, &mut has_temp, &mut used);
    }
    (has_exprs, has_temp, used)
}

fn generate_variables_in_scope_for_view(
    job: &mut ComponentCompilationJob<'_>,
    view_xref: ir::XrefId,
    scope: &Scope<'_>,
    is_callback: bool,
    used_names: Option<&FxHashSet<String>>,
) -> Vec<ir::VariableOp> {
    let mut new_ops = Vec::new();

    if scope.view != view_xref {
        let var_xref = job.allocate_xref_id();
        new_ops.push(ir::create_variable_op(
            var_xref,
            scope.view_context_variable.clone(),
            ir::NextContextExpr::new().into_expr(),
            ir::VariableFlags::None,
        ));
    }

    for (sem_var, value) in &scope.context_var_entries {
        if let Some(used) = used_names
            && let ir::SemanticVariable::Identifier(ident) = sem_var
            && !used.contains(&ident.identifier)
        {
            continue;
        }
        let context = ir::ContextExpr::new(scope.view).into_expr();
        let variable_expr = match value {
            ContextVariableValue::Property(prop) if prop == ir::CTX_REF => context,
            ContextVariableValue::Index(idx) => {
                o::Expression::ReadKey(o::ReadKeyExpr::new(context, o::literal(*idx), None, None))
            }
            ContextVariableValue::Property(prop) => {
                o::Expression::ReadProp(o::ReadPropExpr::new(context, prop.clone(), None, None))
            }
        };
        let var_xref = job.allocate_xref_id();
        new_ops.push(ir::create_variable_op(
            var_xref,
            sem_var.clone(),
            variable_expr,
            ir::VariableFlags::None,
        ));
    }

    let aliases_len = job.views[&scope.view].aliases.len();
    for idx in 0..aliases_len {
        if let Some(used) = used_names
            && !used.contains(&job.views[&scope.view].aliases[idx].identifier)
        {
            continue;
        }
        let alias = job.views[&scope.view].aliases[idx].clone();
        let expr = alias.expression.clone();
        let var_xref = job.allocate_xref_id();
        new_ops.push(ir::create_variable_op(
            var_xref,
            ir::SemanticVariable::Alias(alias),
            expr,
            ir::VariableFlags::AlwaysInline,
        ));
    }

    for (variable, handle) in scope.boundary_variables.values() {
        let var_xref = job.allocate_xref_id();
        new_ops.push(ir::create_variable_op(
            var_xref,
            variable.clone(),
            ng::get_boundary(ir::SlotLiteralExpr::new(handle.clone()).into_expr()),
            ir::VariableFlags::None,
        ));
    }

    for ref_item in &scope.references {
        if let Some(used) = used_names
            && !used.contains(&ref_item.name)
        {
            continue;
        }
        let var_xref = job.allocate_xref_id();
        new_ops.push(ir::create_variable_op(
            var_xref,
            ref_item.variable.clone(),
            ir::ReferenceExpr::new(
                ref_item.target_id,
                ref_item.target_slot.clone(),
                ref_item.offset,
            )
            .into_expr(),
            ir::VariableFlags::None,
        ));
    }

    if scope.view != view_xref || is_callback {
        for decl in &scope.let_declarations {
            if let Some(used) = used_names
                && !used.contains(&decl.variable.identifier)
            {
                continue;
            }
            let var_xref = job.allocate_xref_id();
            new_ops.push(ir::create_variable_op(
                var_xref,
                ir::SemanticVariable::Identifier(decl.variable.clone()),
                ir::ContextLetReferenceExpr::new(decl.target_id, decl.target_slot.clone())
                    .into_expr(),
                ir::VariableFlags::None,
            ));
        }
    }

    if let Some(parent) = scope.parent {
        new_ops.extend(generate_variables_in_scope_for_view(
            job, view_xref, parent, false, used_names,
        ));
    }

    new_ops
}
