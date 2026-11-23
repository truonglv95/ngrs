//! Port of `@angular/compiler/src/template/pipeline/src/phases/remove_illegal_let_references.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/remove_illegal_let_references.ts`

use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

/// Detects illegal forward references to `@let` declarations before they have been defined (or
/// within their own initializer) and replaces them with `ir::InvalidExpr` placeholders.
pub fn remove_illegal_let_references(job: &mut (impl CompilationJob + ?Sized)) {
    for unit in job.units_mut() {
        let ids = unit.update().ids();
        for op_id in ids {
            let maybe_name = match &unit.update()[op_id] {
                ir::UpdateOp::Variable(var_op) => match &var_op.variable {
                    ir::SemanticVariable::Identifier(ident)
                        if matches!(
                            ir::as_ir_expression(&var_op.initializer),
                            Some(ir::IrExpression::StoreLet(_))
                        ) =>
                    {
                        Some(ident.identifier.clone())
                    }
                    _ => None,
                },
                _ => None,
            };

            let Some(name) = maybe_name else {
                continue;
            };

            let mut current = Some(op_id);
            while let Some(cur_id) = current {
                let prev = unit.update().prev_id(cur_id);
                ir::transform_expressions_in_update_op(
                    &mut unit.update_mut()[cur_id],
                    &mut |expr, _flags| {
                        if let Some(ir::IrExpression::LexicalRead(lex)) =
                            ir::as_ir_expression(&expr)
                            && lex.name == name
                        {
                            let span = lex
                                .source_span
                                .clone()
                                .or_else(|| expr.source_span().cloned());
                            return ir::InvalidExpr::new(span).into_expr();
                        }
                        expr
                    },
                    ir::VisitorContextFlag::None,
                );
                current = prev;
            }
        }
    }
}
