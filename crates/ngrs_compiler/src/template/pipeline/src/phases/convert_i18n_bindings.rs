//! Port of `@angular/compiler/src/template/pipeline/src/phases/convert_i18n_bindings.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/convert_i18n_bindings.ts`

use indexmap::IndexMap;

use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

/// Some binding instructions in the update block may actually correspond to i18n bindings. In that
/// case, they should be replaced with `i18nExp` instructions for the dynamic portions.
pub fn convert_i18n_bindings(job: &mut dyn CompilationJob) {
    let mut i18n_attributes_by_elem: IndexMap<ir::XrefId, ir::I18nAttributesOp> = IndexMap::new();

    for unit in job.units_mut() {
        for op in unit.create() {
            if let ir::CreateOp::I18nAttributes(attrs_op) = op {
                i18n_attributes_by_elem.insert(attrs_op.target, attrs_op.clone());
            }
        }

        let update_ids = unit.update().ids();
        for op_id in update_ids {
            let replacement = match &unit.update()[op_id] {
                ir::UpdateOp::Property(op) => build_i18n_expr_ops(
                    op.i18n_context,
                    op.target,
                    &op.name,
                    &op.expression,
                    &op.source_span,
                    &i18n_attributes_by_elem,
                ),
                ir::UpdateOp::Attribute(op) => build_i18n_expr_ops(
                    op.i18n_context,
                    op.target,
                    &op.name,
                    &op.expression,
                    &op.source_span,
                    &i18n_attributes_by_elem,
                ),
                _ => None,
            };

            if let Some(ops) = replacement {
                unit.update_mut().replace_with_many(op_id, ops);
            }
        }
    }
}

fn build_i18n_expr_ops(
    i18n_context: Option<ir::XrefId>,
    target: ir::XrefId,
    name: &str,
    expression: &ir::BindingExpression,
    source_span: &crate::util::ParseSourceSpan,
    i18n_attributes_by_elem: &IndexMap<ir::XrefId, ir::I18nAttributesOp>,
) -> Option<Vec<ir::UpdateOp>> {
    let i18n_context = i18n_context?;
    let ir::BindingExpression::Interpolation(interp) = expression else {
        return None;
    };

    let i18n_attrs_for_elem = i18n_attributes_by_elem.get(&target).unwrap_or_else(|| {
        panic!("AssertionError: An i18n attribute binding instruction requires the owning element to have an I18nAttributes create instruction")
    });

    assert_eq!(
        i18n_attrs_for_elem.target, target,
        "AssertionError: Expected i18nAttributes target element to match binding target element"
    );

    let mut ops = Vec::with_capacity(interp.expressions.len());
    for (i, expr) in interp.expressions.iter().enumerate() {
        assert_eq!(
            interp.i18n_placeholders.len(),
            interp.expressions.len(),
            "AssertionError: An i18n attribute binding instruction requires the same number of expressions and placeholders, but found {} placeholders and {} expressions",
            interp.i18n_placeholders.len(),
            interp.expressions.len()
        );

        ops.push(ir::UpdateOp::I18nExpression(ir::create_i18n_expression_op(
            i18n_context,
            i18n_attrs_for_elem.target,
            i18n_attrs_for_elem.xref,
            i18n_attrs_for_elem.handle.clone(),
            expr.clone(),
            None,
            Some(interp.i18n_placeholders[i].clone()),
            ir::I18nParamResolutionTime::Creation,
            ir::I18nExpressionFor::I18nAttribute,
            name.to_string(),
            source_span.clone(),
        )));
    }

    Some(ops)
}
