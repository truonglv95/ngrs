//! Port of `@angular/compiler/src/template/pipeline/src/phases/slot_allocation.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/slot_allocation.ts`

use std::collections::HashMap;

use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::ComponentCompilationJob;

/// Assigns data slots for all operations implementing [`ir::ConsumesSlotOpTrait`], records the
/// total slot count (`decls`) on each view, and propagates `decls` into embedded-view template
/// creation operations.
pub fn allocate_slots(job: &mut ComponentCompilationJob<'_>) {
    let mut view_decls: HashMap<ir::XrefId, usize> = HashMap::with_capacity(job.views.len());

    for unit in job.views.values_mut() {
        let mut slot_count = 0usize;

        for op in &unit.create {
            let Some(slot_op) = op.as_consumes_slot() else {
                continue;
            };

            slot_op.handle().set(Some(slot_count));
            slot_count += slot_op.num_slots_used();
        }

        unit.decls = Some(slot_count);
        view_decls.insert(unit.xref, slot_count);
    }

    for unit in job.views.values_mut() {
        unit.create.for_each_mut(|op| match op {
            ir::CreateOp::Template(tpl) => {
                tpl.decls = view_decls.get(&tpl.xref).copied();
            }
            ir::CreateOp::ConditionalCreate(cond) => {
                cond.decls = view_decls.get(&cond.xref).copied();
            }
            ir::CreateOp::ConditionalBranchCreate(branch) => {
                branch.decls = view_decls.get(&branch.xref).copied();
            }
            ir::CreateOp::RepeaterCreate(rep) => {
                rep.decls = view_decls.get(&rep.xref).copied();
            }
            _ => {}
        });
    }
}
