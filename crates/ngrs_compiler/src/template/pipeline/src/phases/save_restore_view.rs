//! Port of `@angular/compiler/src/template/pipeline/src/phases/save_restore_view.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/save_restore_view.ts`

use std::collections::VecDeque;

use crate::output::output_ast as o;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

/// Eagerly generates `SavedView` variables in every view and `RestoreView`/`ResetView` operations
/// in listeners and arrow functions that need access to enclosing views.
pub fn save_and_restore_view(job: &mut (impl CompilationJob + ?Sized)) {
    let root_xref = job.root_xref();

    let mut total_xrefs_needed = 0usize;
    let mut unit_plans: Vec<(Vec<bool>, Vec<bool>)> = Vec::new();

    for unit in job.units() {
        let is_embedded = unit.xref() != root_xref;
        let mut fn_needs = Vec::with_capacity(unit.functions().len());
        for func in unit.functions() {
            let needs = needs_restore_view(is_embedded, &func.ops);
            if needs {
                total_xrefs_needed += 1;
            }
            fn_needs.push(needs);
        }

        // One `SavedView` variable prepended to `unit.create`
        total_xrefs_needed += 1;

        let mut listener_needs = Vec::new();
        for op in unit.create() {
            let handler_ops = match op {
                ir::CreateOp::Listener(l) => Some(&l.handler_ops),
                ir::CreateOp::TwoWayListener(l) => Some(&l.handler_ops),
                ir::CreateOp::Animation(a) => Some(&a.handler_ops),
                ir::CreateOp::AnimationListener(l) => Some(&l.handler_ops),
                _ => None,
            };
            if let Some(ops) = handler_ops {
                let needs = needs_restore_view(is_embedded, ops);
                if needs {
                    total_xrefs_needed += 1;
                }
                listener_needs.push(needs);
            }
        }

        unit_plans.push((fn_needs, listener_needs));
    }

    let mut xrefs: VecDeque<ir::XrefId> = (0..total_xrefs_needed)
        .map(|_| job.allocate_xref_id())
        .collect();

    for (unit, (fn_needs, listener_needs)) in job.units_mut().zip(unit_plans) {
        let unit_xref = unit.xref();
        let mut inline_arrow_updates: Vec<(usize, ir::XrefId)> = Vec::new();

        for (idx, (func, needs)) in unit.functions_mut().iter_mut().zip(fn_needs).enumerate() {
            if needs {
                let var_xref = xrefs.pop_front().unwrap();
                add_save_restore_view_operation(
                    var_xref,
                    unit_xref,
                    &mut func.ops,
                    ir::RestoreViewTarget::Dynamic(Box::new(o::variable(func.current_view_name))),
                );
                inline_arrow_updates.push((idx, var_xref));
            }
        }

        // Keep any value-cloned `IrExpression::ArrowFunction` nodes inside `create` / `update` in sync.
        if !inline_arrow_updates.is_empty() {
            let mut arrow_idx = 0usize;
            let mut sync_arrow = |expr: o::Expression, _flags: ir::VisitorContextFlag| {
                if let Some(ir::IrExpression::ArrowFunction(arrow)) = ir::as_ir_expression(&expr) {
                    let cur_idx = arrow_idx;
                    arrow_idx += 1;
                    if let Some(&(_, var_xref)) =
                        inline_arrow_updates.iter().find(|&&(i, _)| i == cur_idx)
                    {
                        let mut updated = arrow.clone();
                        add_save_restore_view_operation(
                            var_xref,
                            unit_xref,
                            &mut updated.ops,
                            ir::RestoreViewTarget::Dynamic(Box::new(o::variable(
                                updated.current_view_name,
                            ))),
                        );
                        return updated.into_expr();
                    }
                }
                expr
            };

            unit.create_mut().for_each_mut(|op| {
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
            unit.update_mut().for_each_mut(|op| {
                ir::transform_expressions_in_update_op(
                    op,
                    &mut sync_arrow,
                    ir::VisitorContextFlag::None,
                );
            });
        }

        let saved_view_xref = xrefs.pop_front().unwrap();
        unit.create_mut()
            .prepend([ir::CreateOp::from(ir::create_variable_op(
                saved_view_xref,
                ir::SemanticVariable::SavedView(ir::SavedViewVariable::new(unit_xref)),
                ir::GetCurrentViewExpr::new().into_expr(),
                ir::VariableFlags::None,
            ))]);

        let mut listener_iter = listener_needs.into_iter();
        unit.create_mut().for_each_mut(|op| {
            let handler_ops = match op {
                ir::CreateOp::Listener(l) => Some(&mut l.handler_ops),
                ir::CreateOp::TwoWayListener(l) => Some(&mut l.handler_ops),
                ir::CreateOp::Animation(a) => Some(&mut a.handler_ops),
                ir::CreateOp::AnimationListener(l) => Some(&mut l.handler_ops),
                _ => None,
            };
            if let Some(ops) = handler_ops
                && listener_iter.next().unwrap_or(false)
            {
                let var_xref = xrefs.pop_front().unwrap();
                add_save_restore_view_operation(
                    var_xref,
                    unit_xref,
                    ops,
                    ir::RestoreViewTarget::View(unit_xref),
                );
            }
        });
    }
}

fn needs_restore_view(is_embedded: bool, op_list: &ir::OpList<ir::UpdateOp>) -> bool {
    if is_embedded {
        return true;
    }
    let mut result = false;
    for inner_op in op_list {
        ir::visit_expressions_in_update_op(inner_op, |expr, _flags| {
            if matches!(
                ir::as_ir_expression(expr),
                Some(ir::IrExpression::Reference(_) | ir::IrExpression::ContextLetReference(_))
            ) {
                result = true;
            }
        });
        if result {
            break;
        }
    }
    result
}

fn add_save_restore_view_operation(
    var_xref: ir::XrefId,
    unit_xref: ir::XrefId,
    op_list: &mut ir::OpList<ir::UpdateOp>,
    restore_view_target: ir::RestoreViewTarget,
) {
    op_list.prepend([ir::UpdateOp::from(ir::create_variable_op(
        var_xref,
        ir::SemanticVariable::Context(ir::ContextVariable::new(unit_xref)),
        ir::RestoreViewExpr::new(restore_view_target).into_expr(),
        ir::VariableFlags::None,
    ))]);

    op_list.for_each_mut(|handler_op| {
        if let ir::UpdateOp::Statement(stmt_op) = handler_op
            && let o::Statement::Return(ret_stmt) = &mut stmt_op.statement
        {
            ret_stmt.value = ir::ResetViewExpr::new(ret_stmt.value.clone()).into_expr();
        }
    });
}
