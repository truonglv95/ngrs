//! Port of `@angular/compiler/src/template/pipeline/src/phases/next_context_merging.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/next_context_merging.ts`

use crate::output::output_ast as o;

use super::super::super::ir;
use super::super::compilation::CompilationJob;

/// Merges logically sequential `NextContextExpr` operations when the first is an unstored
/// expression statement and no intervening operation depends on the implicit view context.
pub fn merge_next_context_expressions(job: &mut (impl CompilationJob + ?Sized)) {
    for unit in job.units_mut() {
        for expr in unit.functions_mut() {
            merge_next_contexts_in_update_ops(&mut expr.ops);
        }

        unit.create_mut().for_each_mut(|op| match op {
            ir::CreateOp::Listener(l) => merge_next_contexts_in_update_ops(&mut l.handler_ops),
            ir::CreateOp::Animation(a) => merge_next_contexts_in_update_ops(&mut a.handler_ops),
            ir::CreateOp::AnimationListener(l) => {
                merge_next_contexts_in_update_ops(&mut l.handler_ops);
            }
            ir::CreateOp::TwoWayListener(l) => {
                merge_next_contexts_in_update_ops(&mut l.handler_ops);
            }
            _ => {}
        });

        merge_next_contexts_in_create_ops(unit.create_mut());
        merge_next_contexts_in_update_ops(unit.update_mut());
    }
}

fn extract_standalone_next_context_steps(stmt: &o::Statement) -> Option<usize> {
    let o::Statement::Expression(expr_stmt) = stmt else {
        return None;
    };
    let Some(ir::IrExpression::NextContext(nc)) = ir::as_ir_expression(&expr_stmt.expr) else {
        return None;
    };
    Some(nc.steps)
}

fn try_merge_into_expression(
    expr: o::Expression,
    flags: ir::VisitorContextFlag,
    merge_steps: usize,
    try_to_merge: &mut bool,
    merged: &mut bool,
) -> o::Expression {
    let Some(ir_expr) = ir::as_ir_expression(&expr) else {
        return expr;
    };
    if !*try_to_merge {
        return expr;
    }
    if flags.contains(ir::VisitorContextFlag::InChildOperation) {
        return expr;
    }

    match ir_expr {
        ir::IrExpression::NextContext(nc) => {
            let mut updated = nc.clone();
            updated.steps += merge_steps;
            *merged = true;
            *try_to_merge = false;
            updated.into_expr()
        }
        ir::IrExpression::GetCurrentView(_)
        | ir::IrExpression::Reference(_)
        | ir::IrExpression::ContextLetReference(_) => {
            *try_to_merge = false;
            expr
        }
        _ => expr,
    }
}

fn merge_next_contexts_in_create_ops(ops: &mut ir::OpList<ir::CreateOp>) {
    let op_ids = ops.ids();
    for op_id in op_ids {
        let Some(ir::CreateOp::Statement(stmt_op)) = ops.get(op_id) else {
            continue;
        };
        let Some(merge_steps) = extract_standalone_next_context_steps(&stmt_op.statement) else {
            continue;
        };

        let mut try_to_merge = true;
        let mut merged = false;
        let mut cand_opt = ops.next_id(op_id);
        while let Some(cand_id) = cand_opt {
            if !try_to_merge {
                break;
            }
            let next_cand = ops.next_id(cand_id);
            ir::transform_expressions_in_create_op(
                &mut ops[cand_id],
                &mut |expr, flags| {
                    try_merge_into_expression(expr, flags, merge_steps, &mut try_to_merge, &mut merged)
                },
                ir::VisitorContextFlag::None,
            );
            cand_opt = next_cand;
        }

        if merged {
            ops.remove(op_id);
        }
    }
}

fn merge_next_contexts_in_update_ops(ops: &mut ir::OpList<ir::UpdateOp>) {
    let op_ids = ops.ids();
    for op_id in op_ids {
        let Some(ir::UpdateOp::Statement(stmt_op)) = ops.get(op_id) else {
            continue;
        };
        let Some(merge_steps) = extract_standalone_next_context_steps(&stmt_op.statement) else {
            continue;
        };

        let mut try_to_merge = true;
        let mut merged = false;
        let mut cand_opt = ops.next_id(op_id);
        while let Some(cand_id) = cand_opt {
            if !try_to_merge {
                break;
            }
            let next_cand = ops.next_id(cand_id);
            ir::transform_expressions_in_update_op(
                &mut ops[cand_id],
                &mut |expr, flags| {
                    try_merge_into_expression(expr, flags, merge_steps, &mut try_to_merge, &mut merged)
                },
                ir::VisitorContextFlag::None,
            );
            cand_opt = next_cand;
        }

        if merged {
            ops.remove(op_id);
        }
    }
}
