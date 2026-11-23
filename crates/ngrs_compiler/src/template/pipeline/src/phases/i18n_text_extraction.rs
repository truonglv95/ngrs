//! Port of `@angular/compiler/src/template/pipeline/src/phases/i18n_text_extraction.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/i18n_text_extraction.ts`

use std::collections::VecDeque;

use indexmap::IndexMap;

use super::super::super::ir;
use super::super::compilation::CompilationJob;

/// Removes text nodes within i18n blocks (replacing ICU text nodes with `IcuPlaceholder` ops) and
/// converts text interpolations inside i18n blocks into `I18nExpression` ops.
pub fn convert_i18n_text(job: &mut (impl CompilationJob + ?Sized)) {
    // Pre-count how many `IcuPlaceholderOp` XrefIds will be allocated across all units in exact
    // traversal order so we don't need to borrow `job` twice while mutating `job.units_mut()`.
    let mut num_icu_placeholders = 0usize;
    for unit in job.units() {
        let mut in_i18n = false;
        for op in unit.create() {
            match op {
                ir::CreateOp::I18nStart(_) => in_i18n = true,
                ir::CreateOp::I18nEnd(_) => in_i18n = false,
                ir::CreateOp::Text(text) if in_i18n && text.icu_placeholder.is_some() => {
                    num_icu_placeholders += 1;
                }
                _ => {}
            }
        }
    }

    let mut allocated_xrefs: VecDeque<ir::XrefId> = (0..num_icu_placeholders)
        .map(|_| job.allocate_xref_id())
        .collect();

    for unit in job.units_mut() {
        let mut current_i18n: Option<ir::I18nStartOp> = None;
        let mut current_icu: Option<ir::IcuStartOp> = None;
        let mut text_node_i18n_blocks: IndexMap<ir::XrefId, ir::I18nStartOp> = IndexMap::new();
        let mut text_node_icus: IndexMap<ir::XrefId, Option<ir::IcuStartOp>> = IndexMap::new();
        let mut icu_placeholder_by_text: IndexMap<ir::XrefId, (ir::OpId, ir::XrefId)> =
            IndexMap::new();

        let create_ids = unit.create().ids();
        for op_id in create_ids {
            match &unit.create()[op_id] {
                ir::CreateOp::I18nStart(start) => {
                    assert!(
                        start.context.is_some(),
                        "I18n op should have its context set."
                    );
                    current_i18n = Some(start.clone());
                }
                ir::CreateOp::I18nEnd(_) => {
                    current_i18n = None;
                }
                ir::CreateOp::IcuStart(icu) => {
                    assert!(
                        icu.context.is_some(),
                        "Icu op should have its context set."
                    );
                    current_icu = Some(icu.clone());
                }
                ir::CreateOp::IcuEnd(_) => {
                    current_icu = None;
                }
                ir::CreateOp::Text(text) => {
                    if let Some(i18n_op) = &current_i18n {
                        let text_xref = text.xref;
                        let icu_ph_name = text.icu_placeholder.clone();
                        let initial_val = text.initial_value.clone();
                        text_node_i18n_blocks.insert(text_xref, i18n_op.clone());
                        text_node_icus.insert(text_xref, current_icu.clone());

                        if let Some(ph_name) = icu_ph_name {
                            let ph_xref = allocated_xrefs
                                .pop_front()
                                .expect("pre-allocated XrefId must exist");
                            let icu_placeholder_op =
                                ir::create_icu_placeholder_op(ph_xref, ph_name, vec![initial_val]);
                            unit.create_mut()
                                .replace(op_id, ir::CreateOp::IcuPlaceholder(icu_placeholder_op));
                            icu_placeholder_by_text.insert(text_xref, (op_id, ph_xref));
                        } else {
                            unit.create_mut().remove(op_id);
                        }
                    }
                }
                _ => {}
            }
        }

        let update_ids = unit.update().ids();
        for op_id in update_ids {
            let Some(ir::UpdateOp::InterpolateText(interp_op)) = unit.update().get(op_id) else {
                continue;
            };
            let Some(i18n_op) = text_node_i18n_blocks.get(&interp_op.target) else {
                continue;
            };

            let target = interp_op.target;
            let interpolation = interp_op.interpolation.clone();
            let op_span = interp_op.source_span.clone();

            let icu_op = text_node_icus.get(&target).and_then(|v| v.as_ref());
            let icu_placeholder_entry = icu_placeholder_by_text.get(&target).copied();
            let context_id = if let Some(icu) = icu_op {
                icu.context
            } else {
                i18n_op.context
            }
            .expect("i18n/icu context must be set");
            let resolution_time = if icu_op.is_some() {
                ir::I18nParamResolutionTime::Postproccessing
            } else {
                ir::I18nParamResolutionTime::Creation
            };

            let mut ops = Vec::with_capacity(interpolation.expressions.len());
            for (i, expr) in interpolation.expressions.iter().enumerate() {
                let span = expr.source_span().cloned().unwrap_or_else(|| op_span.clone());
                ops.push(ir::UpdateOp::I18nExpression(ir::create_i18n_expression_op(
                    context_id,
                    i18n_op.xref,
                    i18n_op.xref,
                    i18n_op.handle.clone(),
                    expr.clone(),
                    icu_placeholder_entry.map(|(_, xref)| xref),
                    interpolation.i18n_placeholders.get(i).cloned(),
                    resolution_time,
                    ir::I18nExpressionFor::I18nText,
                    "",
                    span,
                )));
            }

            unit.update_mut().replace_with_many(op_id, ops);

            if let Some((ph_op_id, _)) = icu_placeholder_entry
                && let ir::CreateOp::IcuPlaceholder(ph_op) = &mut unit.create_mut()[ph_op_id]
            {
                ph_op.strings = interpolation.strings;
            }
        }
    }
}
