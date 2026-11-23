//! Port of `@angular/compiler/src/template/pipeline/src/phases/remove_unused_i18n_attrs.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/remove_unused_i18n_attrs.ts`

use std::collections::HashSet;

use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

/// Removes `I18nAttributes` ops that have no corresponding dynamic `I18nExpression` ops.
pub fn remove_unused_i18n_attributes_ops(job: &mut (impl CompilationJob + ?Sized)) {
    for unit in job.units_mut() {
        let mut owners_with_i18n_expressions = HashSet::new();

        for op in unit.update() {
            if let ir::UpdateOp::I18nExpression(expr_op) = op {
                owners_with_i18n_expressions.insert(expr_op.i18n_owner);
            }
        }

        let ids = unit.create().ids();
        for op_id in ids {
            if let ir::CreateOp::I18nAttributes(attrs_op) = &unit.create()[op_id]
                && !owners_with_i18n_expressions.contains(&attrs_op.xref)
            {
                unit.create_mut().remove(op_id);
            }
        }
    }
}
