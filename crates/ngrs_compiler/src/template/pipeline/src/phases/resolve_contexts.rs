//! Port of `@angular/compiler/src/template/pipeline/src/phases/resolve_contexts.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/resolve_contexts.ts`

use indexmap::IndexMap;

use crate::output::output_ast as o;
use crate::render3::view::util::CONTEXT_NAME;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

/// Resolves `ir::ContextExpr` expressions (which represent embedded view or component contexts) to
/// either the `ctx` parameter to component functions (for the current view context) or to variables
/// that store those contexts (for contexts accessed via the `nextContext()` instruction).
pub fn resolve_contexts(job: &mut (impl CompilationJob + ?Sized)) {
    let root_xref = job.root_xref();
    for unit in job.units_mut() {
        let view_xref = unit.xref();
        let is_root = view_xref == root_xref;

        for func in unit.functions_mut() {
            process_update_lexical_scope(view_xref, is_root, &mut func.ops);
        }
        process_create_lexical_scope(view_xref, is_root, unit.create_mut());
        process_update_lexical_scope(view_xref, is_root, unit.update_mut());
    }
}

fn process_create_lexical_scope(
    view_xref: ir::XrefId,
    is_root: bool,
    ops: &mut ir::OpList<ir::CreateOp>,
) {
    let mut scope: IndexMap<ir::XrefId, o::Expression> = IndexMap::new();
    scope.insert(view_xref, o::variable(CONTEXT_NAME));

    ops.for_each_mut(|op| match op {
        ir::CreateOp::Variable(v) => {
            if let ir::SemanticVariable::Context(ctx) = &v.variable {
                scope.insert(ctx.view, ir::ReadVariableExpr::new(v.xref).into_expr());
            }
        }
        ir::CreateOp::Animation(a) => {
            process_update_lexical_scope(view_xref, is_root, &mut a.handler_ops);
        }
        ir::CreateOp::AnimationListener(l) => {
            process_update_lexical_scope(view_xref, is_root, &mut l.handler_ops);
        }
        ir::CreateOp::Listener(l) => {
            process_update_lexical_scope(view_xref, is_root, &mut l.handler_ops);
        }
        ir::CreateOp::TwoWayListener(l) => {
            process_update_lexical_scope(view_xref, is_root, &mut l.handler_ops);
        }
        ir::CreateOp::RepeaterCreate(r) => {
            if let Some(track_ops) = &mut r.track_by_ops {
                process_update_lexical_scope(view_xref, is_root, track_ops);
            }
        }
        _ => {}
    });

    if is_root {
        scope.insert(view_xref, o::variable(CONTEXT_NAME));
    }

    ops.for_each_mut(|op| {
        ir::transform_expressions_in_create_op(
            op,
            &mut |expr, flags| resolve_context_expr(view_xref, is_root, &scope, expr, flags),
            ir::VisitorContextFlag::None,
        );
    });
}

fn process_update_lexical_scope(
    view_xref: ir::XrefId,
    is_root: bool,
    ops: &mut ir::OpList<ir::UpdateOp>,
) {
    let mut scope: IndexMap<ir::XrefId, o::Expression> = IndexMap::new();
    scope.insert(view_xref, o::variable(CONTEXT_NAME));

    for op in ops.iter() {
        if let ir::UpdateOp::Variable(v) = op
            && let ir::SemanticVariable::Context(ctx) = &v.variable
        {
            scope.insert(ctx.view, ir::ReadVariableExpr::new(v.xref).into_expr());
        }
    }

    if is_root {
        scope.insert(view_xref, o::variable(CONTEXT_NAME));
    }

    ops.for_each_mut(|op| {
        ir::transform_expressions_in_update_op(
            op,
            &mut |expr, flags| resolve_context_expr(view_xref, is_root, &scope, expr, flags),
            ir::VisitorContextFlag::None,
        );
    });
}

fn resolve_context_expr(
    view_xref: ir::XrefId,
    is_root: bool,
    scope: &IndexMap<ir::XrefId, o::Expression>,
    expr: o::Expression,
    flags: ir::VisitorContextFlag,
) -> o::Expression {
    if let Some(ir::IrExpression::ArrowFunction(arrow)) = ir::as_ir_expression(&expr) {
        let mut updated = arrow.clone();
        process_update_lexical_scope(view_xref, is_root, &mut updated.ops);
        return updated.into_expr();
    }
    if flags.contains(ir::VisitorContextFlag::InArrowFunctionOperation) {
        return expr;
    }
    if let Some(ir::IrExpression::Context(ctx)) = ir::as_ir_expression(&expr) {
        return scope.get(&ctx.view).cloned().unwrap_or_else(|| {
            panic!(
                "No context found for reference to view {} from view {}",
                ctx.view, view_xref
            )
        });
    }
    expr
}
