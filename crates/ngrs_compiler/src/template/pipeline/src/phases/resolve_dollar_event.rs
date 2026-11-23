//! Port of `@angular/compiler/src/template/pipeline/src/phases/resolve_dollar_event.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/resolve_dollar_event.ts`

use crate::output::output_ast as o;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

/// Transforms any `$event` lexical read inside a listener into a direct `ReadVarExpr("$event")`,
/// marking the listener as consuming `$event` when applicable.
pub fn resolve_dollar_event(job: &mut (impl CompilationJob + ?Sized)) {
    for unit in job.units_mut() {
        transform_dollar_event_in_create(unit.create_mut());
    }
}

fn transform_dollar_event_in_create(ops: &mut ir::OpList<ir::CreateOp>) {
    ops.for_each_mut(|op| match op {
        ir::CreateOp::Listener(listener) => {
            let mut consumed = false;
            listener.handler_ops.for_each_mut(|handler_op| {
                ir::transform_expressions_in_update_op(
                    handler_op,
                    &mut |expr, _flags| {
                        if let Some(ir::IrExpression::LexicalRead(lex)) =
                            ir::as_ir_expression(&expr)
                            && lex.name == "$event"
                        {
                            consumed = true;
                            return o::Expression::ReadVar(o::ReadVarExpr::new(&lex.name));
                        }
                        expr
                    },
                    ir::VisitorContextFlag::InChildOperation,
                );
            });
            if consumed {
                listener.consumes_dollar_event = true;
            }
        }
        ir::CreateOp::AnimationListener(listener) => {
            let mut consumed = false;
            listener.handler_ops.for_each_mut(|handler_op| {
                ir::transform_expressions_in_update_op(
                    handler_op,
                    &mut |expr, _flags| {
                        if let Some(ir::IrExpression::LexicalRead(lex)) =
                            ir::as_ir_expression(&expr)
                            && lex.name == "$event"
                        {
                            consumed = true;
                            return o::Expression::ReadVar(o::ReadVarExpr::new(&lex.name));
                        }
                        expr
                    },
                    ir::VisitorContextFlag::InChildOperation,
                );
            });
            if consumed {
                listener.consumes_dollar_event = true;
            }
        }
        ir::CreateOp::TwoWayListener(listener) => {
            listener.handler_ops.for_each_mut(|handler_op| {
                ir::transform_expressions_in_update_op(
                    handler_op,
                    &mut |expr, _flags| {
                        if let Some(ir::IrExpression::LexicalRead(lex)) =
                            ir::as_ir_expression(&expr)
                            && lex.name == "$event"
                        {
                            return o::Expression::ReadVar(o::ReadVarExpr::new(&lex.name));
                        }
                        expr
                    },
                    ir::VisitorContextFlag::InChildOperation,
                );
            });
        }
        _ => {}
    });
}
