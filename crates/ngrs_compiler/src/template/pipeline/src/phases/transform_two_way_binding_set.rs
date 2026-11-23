//! Port of `@angular/compiler/src/template/pipeline/src/phases/transform_two_way_binding_set.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/transform_two_way_binding_set.ts`

use crate::output::output_ast as o;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;
use crate::template::pipeline::src::instruction as ng;

/// Transforms `TwoWayBindingSetExpr` into `ɵɵtwoWayBindingSet(target, value) || (target = value)`
/// (or `ɵɵtwoWayBindingSet(target, value)` when targeting a `ReadVariableExpr`).
pub fn transform_two_way_binding_set(job: &mut (impl CompilationJob + ?Sized)) {
    for unit in job.units_mut() {
        unit.create_mut().for_each_mut(|op| {
            if let ir::CreateOp::TwoWayListener(_) = op {
                ir::transform_expressions_in_create_op(
                    op,
                    &mut |expr, _flags| {
                        let Some(ir::IrExpression::TwoWayBindingSet(twb)) =
                            ir::as_ir_expression(&expr)
                        else {
                            return expr;
                        };

                        let target = (*twb.target).clone();
                        let value = (*twb.value).clone();

                        match &target {
                            o::Expression::ReadProp(prop) => ng::two_way_binding_set(
                                target.clone(),
                                value.clone(),
                            )
                            .or(o::Expression::BinaryOperator(prop.set(value))),
                            o::Expression::ReadKey(key) => ng::two_way_binding_set(
                                target.clone(),
                                value.clone(),
                            )
                            .or(o::Expression::BinaryOperator(key.set(value))),
                            _ if matches!(
                                ir::as_ir_expression(&target),
                                Some(ir::IrExpression::ReadVariable(_))
                            ) =>
                            {
                                ng::two_way_binding_set(target, value)
                            }
                            _ => panic!("Unsupported expression in two-way action binding."),
                        }
                    },
                    ir::VisitorContextFlag::InChildOperation,
                );
            }
        });
    }
}
