//! Port of `@angular/compiler/src/template/pipeline/src/phases/generate_advance.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/generate_advance.ts`

use std::collections::HashMap;

use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;
use crate::util::ParseSourceSpan;

/// Generate [`ir::AdvanceOp`]s in between [`ir::UpdateOp`]s that ensure the runtime's implicit
/// slot context will be advanced correctly.
pub fn generate_advance(job: &mut dyn CompilationJob) {
    for unit in job.units_mut() {
        // First build a map of all of the declarations in the view that have assigned slots.
        let mut slot_map: HashMap<ir::XrefId, usize> = HashMap::new();
        for op in unit.create() {
            let Some(slot_op) = op.as_consumes_slot() else {
                continue;
            };
            let slot = slot_op.handle().slot().unwrap_or_else(|| {
                panic!("AssertionError: expected slots to have been allocated before generating advance() calls")
            });
            slot_map.insert(slot_op.xref(), slot);
        }

        // Next, step through the update operations and generate `ir::AdvanceOp`s as required to
        // ensure the runtime's implicit slot counter will be set to the correct slot before
        // executing each update operation which depends on it.
        let mut slot_context: usize = 0;
        let update_ids = unit.update().ids();

        for op_id in update_ids {
            let mut consumer: Option<(ir::XrefId, ParseSourceSpan)> = None;
            {
                let op = &unit.update()[op_id];
                if let Some(dep) = op.as_depends_on_slot_context() {
                    consumer = Some((dep.target(), dep.source_span().clone()));
                } else {
                    ir::visit_expressions_in_update_op(op, |expr, _| {
                        if consumer.is_none()
                            && let Some(ir_expr) = ir::as_ir_expression(expr)
                            && let Some(dep) = ir_expr.as_depends_on_slot_context()
                        {
                            consumer = Some((dep.target(), dep.source_span().clone()));
                        }
                    });
                }
            }

            let Some((target, source_span)) = consumer else {
                continue;
            };

            let Some(&slot) = slot_map.get(&target) else {
                panic!("AssertionError: reference to unknown slot for target {target}");
            };

            if slot_context != slot {
                assert!(
                    slot >= slot_context,
                    "AssertionError: slot counter should never need to move backwards"
                );
                let delta = slot - slot_context;
                unit.update_mut()
                    .insert_before(op_id, ir::create_advance_op(delta, source_span));
                slot_context = slot;
            }
        }
    }
}
