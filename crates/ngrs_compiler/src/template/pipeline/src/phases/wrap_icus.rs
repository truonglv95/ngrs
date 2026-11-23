//! Port of `@angular/compiler/src/template/pipeline/src/phases/wrap_icus.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/wrap_icus.ts`

use std::collections::VecDeque;

use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

/// Wraps ICUs that do not already belong to an i18n block in a new `I18nStart`/`I18nEnd` block.
pub fn wrap_i18n_icus(job: &mut (impl CompilationJob + ?Sized)) {
    let mut unwrapped_icu_count = 0usize;
    for unit in job.units() {
        let mut in_i18n = false;
        for op in unit.create() {
            match op {
                ir::CreateOp::I18nStart(_) => in_i18n = true,
                ir::CreateOp::I18nEnd(_) => in_i18n = false,
                ir::CreateOp::IcuStart(_) if !in_i18n => unwrapped_icu_count += 1,
                _ => {}
            }
        }
    }

    if unwrapped_icu_count == 0 {
        return;
    }

    let mut xrefs: VecDeque<ir::XrefId> = (0..unwrapped_icu_count)
        .map(|_| job.allocate_xref_id())
        .collect();

    for unit in job.units_mut() {
        let mut in_i18n = false;
        let mut added_i18n_id: Option<ir::XrefId> = None;

        let ids = unit.create().ids();
        for op_id in ids {
            match &unit.create()[op_id] {
                ir::CreateOp::I18nStart(_) => {
                    in_i18n = true;
                }
                ir::CreateOp::I18nEnd(_) => {
                    in_i18n = false;
                }
                ir::CreateOp::IcuStart(icu_start) => {
                    if !in_i18n {
                        let id = xrefs
                            .pop_front()
                            .expect("pre-allocated XrefId for unwrapped ICU must exist");
                        added_i18n_id = Some(id);
                        let start_op =
                            ir::create_i18n_start_op(id, icu_start.message.clone(), None, None);
                        unit.create_mut()
                            .insert_before(op_id, ir::CreateOp::from(start_op));
                    }
                }
                ir::CreateOp::IcuEnd(_) => {
                    if let Some(id) = added_i18n_id.take() {
                        let end_op = ir::create_i18n_end_op(id, None);
                        unit.create_mut()
                            .insert_after(op_id, ir::CreateOp::from(end_op));
                    }
                }
                _ => {}
            }
        }
    }
}
