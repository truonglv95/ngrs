//! Port of `@angular/compiler/src/template/pipeline/src/phases/resolve_i18n_expression_placeholders.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/resolve_i18n_expression_placeholders.ts`

use std::collections::HashMap;

use indexmap::IndexMap;

use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

/// Resolves the i18n expression placeholders in i18n messages.
pub fn resolve_i18n_expression_placeholders(job: &mut (impl CompilationJob + ?Sized)) {
    let mut sub_template_indices: HashMap<ir::XrefId, Option<usize>> = HashMap::new();
    let mut i18n_contexts: IndexMap<ir::XrefId, ir::I18nContextOp> = IndexMap::new();
    let mut icu_placeholders: IndexMap<ir::XrefId, ir::IcuPlaceholderOp> = IndexMap::new();

    for unit in job.units() {
        for op in unit.create() {
            match op {
                ir::CreateOp::I18nStart(start_op) => {
                    sub_template_indices.insert(start_op.xref, start_op.sub_template_index);
                }
                ir::CreateOp::I18nContext(ctx) => {
                    i18n_contexts.insert(ctx.xref, ctx.clone());
                }
                ir::CreateOp::IcuPlaceholder(icu) => {
                    icu_placeholders.insert(icu.xref, icu.clone());
                }
                _ => {}
            }
        }
    }

    if i18n_contexts.is_empty() && icu_placeholders.is_empty() {
        return;
    }

    let mut expression_indices: HashMap<ir::XrefId, usize> = HashMap::new();

    for unit in job.units() {
        for op in unit.update() {
            if let ir::UpdateOp::I18nExpression(expr_op) = op {
                let ref_idx = if expr_op.usage == ir::I18nExpressionFor::I18nText {
                    expr_op.i18n_owner
                } else {
                    expr_op.context
                };
                let index = expression_indices.get(&ref_idx).copied().unwrap_or(0);
                let sub_template_index = sub_template_indices
                    .get(&expr_op.i18n_owner)
                    .copied()
                    .flatten();
                let value = ir::I18nParamValue {
                    value: ir::I18nParamValueContent::Slot(index),
                    sub_template_index,
                    flags: ir::I18nParamValueFlags::ExpressionIndex,
                };
                update_placeholder(expr_op, value, &mut i18n_contexts, &mut icu_placeholders);
                expression_indices.insert(ref_idx, index + 1);
            }
        }
    }

    for unit in job.units_mut() {
        unit.create_mut().for_each_mut(|op| match op {
            ir::CreateOp::I18nContext(ctx) => {
                if let Some(updated) = i18n_contexts.swap_remove(&ctx.xref) {
                    *ctx = updated;
                }
            }
            ir::CreateOp::IcuPlaceholder(icu) => {
                if let Some(updated) = icu_placeholders.swap_remove(&icu.xref) {
                    *icu = updated;
                }
            }
            _ => {}
        });
    }
}

fn update_placeholder(
    op: &ir::I18nExpressionOp,
    value: ir::I18nParamValue,
    i18n_contexts: &mut IndexMap<ir::XrefId, ir::I18nContextOp>,
    icu_placeholders: &mut IndexMap<ir::XrefId, ir::IcuPlaceholderOp>,
) {
    if let Some(placeholder) = &op.i18n_placeholder {
        let i18n_context = i18n_contexts
            .get_mut(&op.context)
            .expect("i18n context must exist");
        let params = if op.resolution_time == ir::I18nParamResolutionTime::Creation {
            &mut i18n_context.params
        } else {
            &mut i18n_context.postprocessing_params
        };
        params
            .entry(placeholder.clone())
            .or_default()
            .push(value.clone());
    }
    if let Some(icu_xref) = op.icu_placeholder
        && let Some(icu_placeholder_op) = icu_placeholders.get_mut(&icu_xref)
    {
        icu_placeholder_op.expression_placeholders.push(value);
    }
}
