//! Port of `@angular/compiler/src/template/pipeline/src/phases/boundary_conditions.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/boundary_conditions.ts`

use indexmap::IndexMap;

use crate::output::output_ast as o;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::ComponentCompilationJob;

/// Resolves conditions for boundary operations, generating an expression that
/// determines which branch to render based on the boundary state.
pub fn generate_boundary_conditions(job: &mut ComponentCompilationJob<'_>) {
    for unit in job.views.values_mut() {
        let mut error_vars_by_branch: IndexMap<ir::XrefId, Vec<String>> = IndexMap::new();
        for create_op in &unit.create {
            if let ir::CreateOp::BoundaryErrorCreate(err_op) = create_op {
                let var_names: Vec<String> = err_op
                    .context_variables
                    .iter()
                    .filter(|v| v.value == "$error")
                    .map(|v| v.name.clone())
                    .collect();
                error_vars_by_branch.insert(err_op.xref, var_names);
            }
        }

        unit.update.for_each_mut(|update_op| {
            let ir::UpdateOp::Boundary(op) = update_op else {
                return;
            };

            let boundary_xref = op.target;

            // Generate an expression like: `bnd_0.error === null ? primarySlot : errorSlot`
            let boundary_state_expr = ir::BoundaryStateExpr::new(boundary_xref).into_expr();
            let error_prop = boundary_state_expr.prop("error");
            let condition = error_prop.clone().identical(o::NULL_EXPR);

            let fallback_branch = op.conditions.iter().find(|c| c.expr.is_none());
            let mut error_result_expr: o::Expression = match fallback_branch {
                Some(fb) => ir::SlotLiteralExpr::new(fb.target_slot.clone()).into_expr(),
                None => o::literal(-1),
            };

            // Iterate in reverse order over error branches WITH conditions.
            let conditional_branches: Vec<&ir::ConditionalCaseExpr> =
                op.conditions.iter().filter(|c| c.expr.is_some()).collect();

            for branch in conditional_branches.into_iter().rev() {
                let mut condition_expr = (**branch.expr.as_ref().unwrap()).clone();

                if let Some(error_var_names) = error_vars_by_branch.get(&branch.target)
                    && !error_var_names.is_empty()
                {
                    condition_expr = ir::transform_expressions_in_expression(
                        condition_expr,
                        &mut |expr, _| {
                            if let Some(ir::IrExpression::LexicalRead(lex)) =
                                ir::as_ir_expression(&expr)
                                && error_var_names.iter().any(|n| n == &lex.name)
                            {
                                return error_prop.clone();
                            }
                            expr
                        },
                        ir::VisitorContextFlag::None,
                    );
                }

                error_result_expr = condition_expr.conditional(
                    ir::SlotLiteralExpr::new(branch.target_slot.clone()).into_expr(),
                    Some(error_result_expr),
                );
            }

            op.processed = Some(condition.conditional(
                ir::SlotLiteralExpr::new(op.guarded.target_slot.clone()).into_expr(),
                Some(error_result_expr),
            ));
        });
    }
}
