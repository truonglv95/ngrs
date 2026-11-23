//! Port of `@angular/compiler/src/template/pipeline/src/phases/assign_i18n_slot_dependencies.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/assign_i18n_slot_dependencies.ts`

use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

#[derive(Debug, Clone, Copy)]
struct BlockState {
    block_xref: ir::XrefId,
    last_slot_consumer: ir::XrefId,
}

/// Updates i18n expression ops to target the last slot in their owning i18n block, and moves them
/// after the last update instruction that depends on that slot.
pub fn assign_i18n_slot_dependencies(job: &mut dyn CompilationJob) {
    for unit in job.units_mut() {
        // Cursor into `unit.update()` (`None` represents `unit.update().tail()`).
        let mut update_cursor: Option<ir::OpId> = unit.update().first_id();

        // I18n expressions currently being moved during the iteration.
        let mut i18n_expressions_in_progress: Vec<ir::I18nExpressionOp> = Vec::new();

        // Non-None while we are iterating through an i18nStart/i18nEnd pair.
        let mut state: Option<BlockState> = None;

        let create_ops: Vec<(ir::OpKind, Option<ir::XrefId>, Option<ir::XrefId>)> = unit
            .create()
            .iter()
            .map(|op| {
                let start_xref = match op {
                    ir::CreateOp::I18nStart(s) => Some(s.xref),
                    _ => None,
                };
                let slot_xref = op.as_consumes_slot().map(ir::ConsumesSlotOpTrait::xref);
                (ir::Op::kind(op), start_xref, slot_xref)
            })
            .collect();

        for (create_kind, start_xref, slot_xref) in create_ops {
            if create_kind == ir::OpKind::I18nStart {
                let xref = start_xref.expect("I18nStart must have xref");
                state = Some(BlockState {
                    block_xref: xref,
                    last_slot_consumer: xref,
                });
            } else if create_kind == ir::OpKind::I18nEnd {
                let block_state = state.expect("AssertionError: I18nEnd without active I18nStart");
                let insert_target = update_cursor.unwrap_or_else(|| unit.update().tail());
                for mut expr_op in i18n_expressions_in_progress.drain(..) {
                    expr_op.target = block_state.last_slot_consumer;
                    unit.update_mut()
                        .insert_before(insert_target, ir::UpdateOp::I18nExpression(expr_op));
                }
                state = None;
            }

            if let Some(create_xref) = slot_xref {
                if let Some(ref mut s) = state {
                    s.last_slot_consumer = create_xref;
                }

                while let Some(curr_id) = update_cursor {
                    let is_movable_i18n_expr = if let Some(s) = state
                        && let ir::UpdateOp::I18nExpression(expr_op) = &unit.update()[curr_id]
                        && expr_op.usage == ir::I18nExpressionFor::I18nText
                        && expr_op.i18n_owner == s.block_xref
                    {
                        true
                    } else {
                        false
                    };

                    if is_movable_i18n_expr {
                        let next_id = unit.update().next_id(curr_id);
                        let removed = unit.update_mut().remove(curr_id);
                        if let ir::UpdateOp::I18nExpression(expr_op) = removed {
                            i18n_expressions_in_progress.push(expr_op);
                        }
                        update_cursor = next_id;
                        continue;
                    }

                    let mut has_different_target = false;
                    {
                        let update_op = &unit.update()[curr_id];
                        if let Some(dep) = update_op.as_depends_on_slot_context() {
                            if dep.target() != create_xref {
                                has_different_target = true;
                            }
                        } else if matches!(
                            update_op,
                            ir::UpdateOp::Statement(_) | ir::UpdateOp::Variable(_)
                        ) {
                            // Some expressions may consume slots as well (e.g. `storeLet`).
                            ir::visit_expressions_in_update_op(update_op, |expr, _| {
                                if !has_different_target
                                    && let Some(ir_expr) = ir::as_ir_expression(expr)
                                    && let Some(dep) = ir_expr.as_depends_on_slot_context()
                                    && dep.target() != create_xref
                                {
                                    has_different_target = true;
                                }
                            });
                        }
                    }

                    if has_different_target {
                        break;
                    }

                    update_cursor = unit.update().next_id(curr_id);
                }
            }
        }
    }
}
