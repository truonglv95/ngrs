//! Port of `@angular/compiler/src/template/pipeline/src/phases/track_fn_optimization.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/track_fn_optimization.ts`

use crate::output::output_ast as o;
use crate::render3::r3_identifiers::Identifiers;
use crate::render3::util::ts_ignore_comment;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

/// Optimizes `@for` repeater `track` expressions into inline runtime helpers or direct method
/// references when possible, or wraps general expressions into `trackByOps`.
pub fn optimize_track_fns(job: &mut (impl CompilationJob + ?Sized)) {
    let root_xref = job.root_xref();

    for unit in job.units_mut() {
        let unit_xref = unit.xref();
        unit.create_mut().for_each_mut(|op| {
            let ir::CreateOp::RepeaterCreate(rep) = op else {
                return;
            };

            if matches!(&rep.track, o::Expression::ReadVar(v) if v.name == "$index") {
                rep.track_by_fn = Some(o::import_expr(Identifiers::repeater_track_by_index()));
            } else if matches!(&rep.track, o::Expression::ReadVar(v) if v.name == "$item") {
                rep.track_by_fn = Some(o::import_expr(Identifiers::repeater_track_by_identity()));
            } else if let Some((receiver_prop, ctx_view)) =
                as_track_by_function_call(root_xref, &rep.track)
            {
                rep.uses_component_instance = true;

                if ctx_view == unit_xref {
                    rep.track_by_fn = Some(o::Expression::ReadProp(receiver_prop));
                } else {
                    let fn_expr = o::import_expr(Identifiers::component_instance())
                        .call_fn(Vec::new())
                        .prop(receiver_prop.name);
                    rep.track_by_fn = Some(fn_expr.clone());
                    rep.track = fn_expr;
                }
            } else {
                let mut uses_component = rep.uses_component_instance;
                rep.track = ir::transform_expressions_in_expression(
                    rep.track.clone(),
                    &mut |expr, _flags| match ir::as_ir_expression(&expr) {
                        Some(
                            ir::IrExpression::PipeBinding(_)
                            | ir::IrExpression::PipeBindingVariadic(_),
                        ) => {
                            panic!("Illegal State: Pipes are not allowed in this context");
                        }
                        Some(ir::IrExpression::Context(ctx)) => {
                            uses_component = true;
                            ir::TrackContextExpr::new(ctx.view).into_expr()
                        }
                        _ => expr,
                    },
                    ir::VisitorContextFlag::None,
                );
                rep.uses_component_instance = uses_component;

                let mut track_op_list = ir::OpList::new();
                let source_span = rep.track.source_span().cloned();
                track_op_list.push(ir::UpdateOp::from(ir::create_statement_op(
                    o::Statement::Return(o::ReturnStmt::new(
                        rep.track.clone(),
                        source_span,
                        vec![ts_ignore_comment()],
                    )),
                )));
                rep.track_by_ops = Some(track_op_list);
            }
        });
    }
}

fn as_track_by_function_call(
    root_view: ir::XrefId,
    expr: &o::Expression,
) -> Option<(o::ReadPropExpr, ir::XrefId)> {
    let o::Expression::InvokeFunction(call) = expr else {
        return None;
    };
    if call.is_optional || call.args.is_empty() || call.args.len() > 2 {
        return None;
    }

    let o::Expression::ReadProp(prop) = &*call.fn_expr else {
        return None;
    };
    if prop.is_optional {
        return None;
    }

    let Some(ir::IrExpression::Context(ctx)) = ir::as_ir_expression(&prop.receiver) else {
        return None;
    };
    if ctx.view != root_view {
        return None;
    }

    let o::Expression::ReadVar(arg0) = &call.args[0] else {
        return None;
    };
    if arg0.name != "$index" {
        return None;
    }
    if call.args.len() == 1 {
        return Some((prop.clone(), ctx.view));
    }

    let o::Expression::ReadVar(arg1) = &call.args[1] else {
        return None;
    };
    if arg1.name != "$item" {
        return None;
    }

    Some((prop.clone(), ctx.view))
}
