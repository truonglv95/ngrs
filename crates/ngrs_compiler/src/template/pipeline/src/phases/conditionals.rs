//! Port of `@angular/compiler/src/template/pipeline/src/phases/conditionals.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/conditionals.ts`

use crate::output::output_ast as o;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::ComponentCompilationJob;

/// Collapse the various conditions of conditional ops (`@if`, `@switch`) into a single test
/// expression.
pub fn generate_conditional_expressions(job: &mut ComponentCompilationJob<'_>) {
    let view_xrefs: Vec<ir::XrefId> = job.views.keys().copied().collect();

    for view_xref in view_xrefs {
        let (mut functions, mut create, mut update) = {
            let view = job.view_mut(view_xref).expect("view must exist");
            (
                std::mem::take(&mut view.functions),
                std::mem::take(&mut view.create),
                std::mem::take(&mut view.update),
            )
        };

        for func in &mut functions {
            process_update_list(job, &mut func.ops);
        }
        create.for_each_mut(|op| match op {
            ir::CreateOp::Listener(l) => process_update_list(job, &mut l.handler_ops),
            ir::CreateOp::Animation(a) => process_update_list(job, &mut a.handler_ops),
            ir::CreateOp::AnimationListener(l) => process_update_list(job, &mut l.handler_ops),
            ir::CreateOp::TwoWayListener(l) => process_update_list(job, &mut l.handler_ops),
            ir::CreateOp::RepeaterCreate(r) => {
                if let Some(track_ops) = &mut r.track_by_ops {
                    process_update_list(job, track_ops);
                }
            }
            _ => {}
        });
        process_update_list(job, &mut update);

        let view = job.view_mut(view_xref).expect("view must exist");
        view.functions = functions;
        view.create = create;
        view.update = update;
    }
}

fn process_update_list(
    job: &mut ComponentCompilationJob<'_>,
    list: &mut ir::OpList<ir::UpdateOp>,
) {
    list.for_each_mut(|update_op| {
        let ir::UpdateOp::Conditional(op) = update_op else {
            return;
        };

        // Any case with a `None` condition is `default`. If one exists, default to it instead.
        let mut test: o::Expression =
            if let Some(default_idx) = op.conditions.iter().position(|cond| cond.expr.is_none()) {
                let slot = op.conditions.remove(default_idx).target_slot;
                ir::SlotLiteralExpr::new(slot).into_expr()
            } else {
                // By default, a switch evaluates to `-1`, causing no template to be displayed.
                o::literal(-1)
            };

        // Switch expressions assign their main test to a temporary, to avoid re-executing it.
        let tmp = op
            .test
            .as_ref()
            .map(|test_expr| (test_expr.clone(), job.allocate_xref_id()));
        let mut case_expression_temporary_xref: Option<ir::XrefId> = None;

        // For each remaining condition, test whether the temporary satisfies the check. (If no temp
        // is present, just check each expression directly.)
        for i in (0..op.conditions.len()).rev() {
            let Some(case_box) = op.conditions[i].expr.clone() else {
                continue;
            };
            let mut case_expr = *case_box;

            if let Some((ref tmp_expr, tmp_xref)) = tmp {
                let use_tmp = if i == 0 {
                    ir::AssignTemporaryExpr::new(tmp_expr.clone(), tmp_xref).into_expr()
                } else {
                    ir::ReadTemporaryExpr::new(tmp_xref).into_expr()
                };
                case_expr = use_tmp.identical(case_expr);
                op.conditions[i].expr = Some(Box::new(case_expr.clone()));
            } else if op.conditions[i].alias.is_some() {
                // Since we can only pass one variable into the conditional instruction,
                // reuse the same variable to store the result of the expressions.
                let xref = *case_expression_temporary_xref
                    .get_or_insert_with(|| job.allocate_xref_id());
                case_expr = ir::AssignTemporaryExpr::new(case_expr, xref).into_expr();
                op.conditions[i].expr = Some(Box::new(case_expr.clone()));
                op.context_value = Some(ir::ReadTemporaryExpr::new(xref).into_expr());
            }

            let slot_expr =
                ir::SlotLiteralExpr::new(op.conditions[i].target_slot.clone()).into_expr();
            test = case_expr.conditional(slot_expr, Some(test));
        }

        // Save the resulting aggregate expression.
        op.processed = Some(test);

        // Clear the original conditions array, since we no longer need it, and don't want it to
        // affect subsequent phases (e.g. pipe creation).
        op.conditions.clear();
    });
}
