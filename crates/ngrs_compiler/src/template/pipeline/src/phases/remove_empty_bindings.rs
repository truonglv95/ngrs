//! Port of `@angular/compiler/src/template/pipeline/src/phases/remove_empty_bindings.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/remove_empty_bindings.ts`

use crate::output::output_ast as o;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

fn is_empty_expr(expr: &o::Expression) -> bool {
    matches!(ir::as_ir_expression(expr), Some(ir::IrExpression::Empty(_)))
}

fn is_empty_binding_expr(expr: &ir::BindingExpression) -> bool {
    matches!(expr, ir::BindingExpression::Expression(e) if is_empty_expr(e))
}

/// Bindings with no content (`ir::EmptyExpr`) can be safely deleted.
pub fn remove_empty_bindings(job: &mut (impl CompilationJob + ?Sized)) {
    for unit in job.units_mut() {
        let ids = unit.update().ids();
        for op_id in ids {
            let should_remove = match &unit.update()[op_id] {
                ir::UpdateOp::Attribute(op) => is_empty_binding_expr(&op.expression),
                ir::UpdateOp::Binding(op) => is_empty_binding_expr(&op.expression),
                ir::UpdateOp::ClassProp(op) => is_empty_expr(&op.expression),
                ir::UpdateOp::ClassMap(op) => is_empty_binding_expr(&op.expression),
                ir::UpdateOp::Property(op) => is_empty_binding_expr(&op.expression),
                ir::UpdateOp::StyleProp(op) => is_empty_binding_expr(&op.expression),
                ir::UpdateOp::StyleMap(op) => is_empty_binding_expr(&op.expression),
                _ => false,
            };
            if should_remove {
                unit.update_mut().remove(op_id);
            }
        }
    }
}
