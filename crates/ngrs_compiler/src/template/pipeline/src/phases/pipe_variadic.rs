//! Port of `@angular/compiler/src/template/pipeline/src/phases/pipe_variadic.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/pipe_variadic.ts`

use crate::output::output_ast as o;

use super::super::super::ir;
use super::super::compilation::CompilationJob;

/// Converts [`ir::PipeBindingExpr`]s with more than 4 arguments into [`ir::PipeBindingVariadicExpr`]s.
pub fn create_variadic_pipes(job: &mut (impl CompilationJob + ?Sized)) {
    for unit in job.units_mut() {
        unit.update_mut().for_each_mut(|op| {
            ir::transform_expressions_in_update_op(
                op,
                &mut |expr, _| {
                    let Some(ir::IrExpression::PipeBinding(pipe_expr)) =
                        ir::as_ir_expression(&expr)
                    else {
                        return expr;
                    };

                    if pipe_expr.args.len() <= 4 {
                        return expr;
                    }

                    let num_args = pipe_expr.args.len();
                    ir::PipeBindingVariadicExpr::new(
                        pipe_expr.target,
                        pipe_expr.target_slot.clone(),
                        pipe_expr.name.clone(),
                        o::literal_arr(pipe_expr.args.clone()),
                        num_args,
                    )
                    .into_expr()
                },
                ir::VisitorContextFlag::None,
            );
        });
    }
}
