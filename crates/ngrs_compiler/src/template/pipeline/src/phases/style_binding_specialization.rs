//! Port of `@angular/compiler/src/template/pipeline/src/phases/style_binding_specialization.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/style_binding_specialization.ts`

use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

/// Transforms special-case `BindingOp`s with `style` or `class` in their names or kinds before the
/// main binding specialization pass.
pub fn specialize_style_bindings(job: &mut (impl CompilationJob + ?Sized)) {
    for unit in job.units_mut() {
        let ids = unit.update().ids();
        for op_id in ids {
            let replacement = match &unit.update()[op_id] {
                ir::UpdateOp::Binding(op) => match op.binding_kind {
                    ir::BindingKind::ClassName => match &op.expression {
                        ir::BindingExpression::Interpolation(_) => {
                            panic!("Unexpected interpolation in ClassName binding");
                        }
                        ir::BindingExpression::Expression(expr) => Some(ir::UpdateOp::from(
                            ir::create_class_prop_op(
                                op.target,
                                op.name.clone(),
                                expr.clone(),
                                op.source_span.clone(),
                            ),
                        )),
                    },
                    ir::BindingKind::StyleProperty => Some(ir::UpdateOp::from(
                        ir::create_style_prop_op(
                            op.target,
                            op.name.clone(),
                            op.expression.clone(),
                            op.unit.clone(),
                            op.source_span.clone(),
                        ),
                    )),
                    ir::BindingKind::Property | ir::BindingKind::Template => {
                        if op.name == "style" {
                            Some(ir::UpdateOp::from(ir::create_style_map_op(
                                op.target,
                                op.expression.clone(),
                                op.source_span.clone(),
                            )))
                        } else if op.name == "class" {
                            Some(ir::UpdateOp::from(ir::create_class_map_op(
                                op.target,
                                op.expression.clone(),
                                op.source_span.clone(),
                            )))
                        } else {
                            None
                        }
                    }
                    _ => None,
                },
                _ => None,
            };

            if let Some(new_op) = replacement {
                unit.update_mut().replace(op_id, new_op);
            }
        }
    }
}
