//! Port of `@angular/compiler/src/template/pipeline/src/phases/remove_i18n_contexts.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/remove_i18n_contexts.ts`

use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

/// Removes `I18nContext` ops after they are no longer needed, and nulls out references to them to
/// be safe.
pub fn remove_i18n_contexts(job: &mut (impl CompilationJob + ?Sized)) {
    for unit in job.units_mut() {
        let ids = unit.create().ids();
        for op_id in ids {
            match &mut unit.create_mut()[op_id] {
                ir::CreateOp::I18nContext(_) => {
                    unit.create_mut().remove(op_id);
                }
                ir::CreateOp::I18nStart(op) => {
                    op.context = None;
                }
                _ => {}
            }
        }
    }
}
