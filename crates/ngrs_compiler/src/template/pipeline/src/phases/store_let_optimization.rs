//! Port of `@angular/compiler/src/template/pipeline/src/phases/store_let_optimization.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/store_let_optimization.ts`

use std::collections::HashSet;

use crate::output::output_ast as o;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::{AnyOpRef, CompilationJob};

/// Removes any `storeLet` calls (and pipe-free `declareLet` ops) that aren't referenced outside of
/// the current view.
pub fn optimize_store_let(job: &mut (impl CompilationJob + ?Sized)) {
    let mut let_used_externally: HashSet<ir::XrefId> = HashSet::new();

    for unit in job.units() {
        for op in unit.iter_ops() {
            match op {
                AnyOpRef::Create(create_op) => {
                    ir::visit_expressions_in_create_op(create_op, |expr, _flags| {
                        if let Some(ir::IrExpression::ContextLetReference(ctx_let)) =
                            ir::as_ir_expression(expr)
                        {
                            let_used_externally.insert(ctx_let.target);
                        }
                    });
                }
                AnyOpRef::Update(update_op) => {
                    ir::visit_expressions_in_update_op(update_op, |expr, _flags| {
                        if let Some(ir::IrExpression::ContextLetReference(ctx_let)) =
                            ir::as_ir_expression(expr)
                        {
                            let_used_externally.insert(ctx_let.target);
                        }
                    });
                }
            }
        }
    }

    let mut declare_lets_to_remove: HashSet<ir::XrefId> = HashSet::new();

    for unit in job.units_mut() {
        unit.update_mut().for_each_mut(|op| {
            ir::transform_expressions_in_update_op(
                op,
                &mut |expr, _flags| {
                    if let Some(ir::IrExpression::StoreLet(store_let)) =
                        ir::as_ir_expression(&expr)
                        && !let_used_externally.contains(&store_let.target)
                    {
                        if !has_pipe(&store_let.value) {
                            declare_lets_to_remove.insert(store_let.target);
                        }
                        return (*store_let.value).clone();
                    }
                    expr
                },
                ir::VisitorContextFlag::None,
            );
        });
    }

    if !declare_lets_to_remove.is_empty() {
        for unit in job.units_mut() {
            let ids = unit.create().ids();
            for op_id in ids {
                if let ir::CreateOp::DeclareLet(dl) = &unit.create()[op_id]
                    && declare_lets_to_remove.contains(&dl.xref)
                {
                    unit.create_mut().remove(op_id);
                }
            }
        }
    }
}

fn has_pipe(root: &o::Expression) -> bool {
    let mut found = false;
    ir::transform_expressions_in_expression(
        root.clone(),
        &mut |expr, _flags| {
            if matches!(
                ir::as_ir_expression(&expr),
                Some(ir::IrExpression::PipeBinding(_) | ir::IrExpression::PipeBindingVariadic(_))
            ) {
                found = true;
            }
            expr
        },
        ir::VisitorContextFlag::None,
    );
    found
}
