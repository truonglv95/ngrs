//! Port of `@angular/compiler/src/template/pipeline/src/phases/apply_i18n_expressions.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/apply_i18n_expressions.ts`

use std::sync::Arc;

use indexmap::IndexMap;

use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;
use crate::util::{ParseLocation, ParseSourceFile, ParseSourceSpan};

/// Adds apply operations after i18n expressions.
pub fn apply_i18n_expressions(job: &mut dyn CompilationJob) {
    let mut i18n_contexts: IndexMap<ir::XrefId, ir::I18nContextOp> = IndexMap::new();
    for unit in job.units() {
        for op in unit.create() {
            if let ir::CreateOp::I18nContext(ctx) = op {
                i18n_contexts.insert(ctx.xref, ctx.clone());
            }
        }
    }

    for unit in job.units_mut() {
        let ids = unit.update().ids();
        for op_id in ids {
            let maybe_apply = {
                let list = unit.update();
                if let ir::UpdateOp::I18nExpression(op) = &list[op_id] {
                    let next_expr = list.next_id(op_id).and_then(|next_id| match &list[next_id] {
                        ir::UpdateOp::I18nExpression(next_op) => Some(next_op),
                        _ => None,
                    });
                    if needs_application(&i18n_contexts, op, next_expr) {
                        Some((op.i18n_owner, op.handle.clone()))
                    } else {
                        None
                    }
                } else {
                    None
                }
            };

            if let Some((owner, handle)) = maybe_apply {
                unit.update_mut().insert_after(
                    op_id,
                    ir::create_i18n_apply_op(owner, handle, empty_source_span()),
                );
            }
        }
    }
}

/// Checks whether the given expression op needs to be followed with an apply op.
fn needs_application(
    i18n_contexts: &IndexMap<ir::XrefId, ir::I18nContextOp>,
    op: &ir::I18nExpressionOp,
    next_op: Option<&ir::I18nExpressionOp>,
) -> bool {
    // If the next op is not another expression, we need to apply.
    let Some(next_op) = next_op else {
        return true;
    };

    let context = i18n_contexts.get(&op.context).unwrap_or_else(|| {
        panic!("AssertionError: expected an I18nContextOp to exist for the I18nExpressionOp's context")
    });
    let next_context = i18n_contexts.get(&next_op.context).unwrap_or_else(|| {
        panic!("AssertionError: expected an I18nContextOp to exist for the next I18nExpressionOp's context")
    });

    // If the next op is an expression targeting a different i18n block (or different element, in the
    // case of i18n attributes), we need to apply.

    // First, handle the case of i18n blocks.
    if context.i18n_block.is_some() {
        return context.i18n_block != next_context.i18n_block;
    }

    // Second, handle the case of i18n attributes.
    op.i18n_owner != next_op.i18n_owner
}

fn empty_source_span() -> ParseSourceSpan {
    let file = Arc::new(ParseSourceFile::new(String::new(), String::new()));
    let loc = ParseLocation::new(file, 0, 0, 0);
    ParseSourceSpan::new(loc.clone(), loc)
}
