//! Port of `@angular/compiler/src/template/pipeline/src/phases/remove_illegal_track_references.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/remove_illegal_track_references.ts`

use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

/// Replaces references inside tracking functions that would break at runtime (`ReadVariableExpr`)
/// with `InvalidExpr` placeholders.
pub fn remove_illegal_track_references(job: &mut (impl CompilationJob + ?Sized)) {
    for unit in job.units_mut() {
        unit.create_mut().for_each_mut(|op| {
            if let ir::CreateOp::RepeaterCreate(rep) = op {
                rep.track = ir::transform_expressions_in_expression(
                    rep.track.clone(),
                    &mut |expr, _flags| {
                        if let Some(ir::IrExpression::ReadVariable(read_var)) =
                            ir::as_ir_expression(&expr)
                        {
                            let span = read_var
                                .source_span
                                .clone()
                                .or_else(|| expr.source_span().cloned());
                            ir::InvalidExpr::new(span).into_expr()
                        } else {
                            expr
                        }
                    },
                    ir::VisitorContextFlag::None,
                );
            }
        });
    }
}
