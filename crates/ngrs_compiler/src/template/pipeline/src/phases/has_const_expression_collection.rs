//! Port of `@angular/compiler/src/template/pipeline/src/phases/has_const_expression_collection.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/has_const_expression_collection.ts`

use crate::output::output_ast as o;

use super::super::super::ir;
use super::super::compilation::ComponentCompilationJob;

/// Lifts any [`ir::ConstCollectedExpr`] in the IR into the component `consts` array and replaces
/// each occurrence with a literal index into `consts`.
pub fn collect_const_expressions(job: &mut ComponentCompilationJob<'_>) {
    let mut views = std::mem::take(&mut job.views);

    for unit in views.values_mut() {
        for func in &mut unit.functions {
            func.ops.for_each_mut(|op| {
                ir::transform_expressions_in_update_op(
                    op,
                    &mut |expr, _| lift_const_collected(job, expr),
                    ir::VisitorContextFlag::None,
                );
            });
        }

        unit.create.for_each_mut(|op| {
            ir::transform_expressions_in_create_op(
                op,
                &mut |expr, _| lift_const_collected(job, expr),
                ir::VisitorContextFlag::None,
            );
        });

        unit.update.for_each_mut(|op| {
            ir::transform_expressions_in_update_op(
                op,
                &mut |expr, _| lift_const_collected(job, expr),
                ir::VisitorContextFlag::None,
            );
        });
    }

    job.views = views;
}

fn lift_const_collected(job: &mut ComponentCompilationJob<'_>, expr: o::Expression) -> o::Expression {
    let Some(ir::IrExpression::ConstCollected(collected)) = ir::as_ir_expression(&expr) else {
        return expr;
    };
    let const_idx = job.add_const((*collected.expr).clone(), None);
    o::literal(const_idx.as_usize())
}
