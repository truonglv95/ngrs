//! Port of `@angular/compiler/src/template/pipeline/src/phases/resolve_names.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/resolve_names.ts`

use indexmap::IndexMap;

use crate::output::output_ast as o;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

#[derive(Clone, Copy)]
struct SavedView {
    view: ir::XrefId,
    variable: ir::XrefId,
}

/// Resolves lexical references in views (`ir::LexicalReadExpr`) to either a target variable or to
/// property reads on the top-level component context, and matches `ir::RestoreViewExpr`
/// expressions with the variables of their corresponding saved views.
pub fn resolve_names(job: &mut (impl CompilationJob + ?Sized)) {
    let root_xref = job.root_xref();
    for unit in job.units_mut() {
        let unit_xref = unit.xref();
        for func in unit.functions_mut() {
            process_update_lexical_scope(root_xref, unit_xref, &mut func.ops, None);
        }
        process_create_lexical_scope(root_xref, unit_xref, unit.create_mut(), None);
        process_update_lexical_scope(root_xref, unit_xref, unit.update_mut(), None);
    }
}

fn process_create_lexical_scope(
    root_xref: ir::XrefId,
    unit_xref: ir::XrefId,
    ops: &mut ir::OpList<ir::CreateOp>,
    mut saved_view: Option<SavedView>,
) {
    let mut scope: IndexMap<String, ir::XrefId> = IndexMap::new();
    let mut local_definitions: IndexMap<String, ir::XrefId> = IndexMap::new();

    ops.for_each_mut(|op| match op {
        ir::CreateOp::Variable(v) => {
            record_variable_in_scope(v, &mut scope, &mut local_definitions, &mut saved_view);
        }
        ir::CreateOp::Animation(a) => {
            process_update_lexical_scope(root_xref, unit_xref, &mut a.handler_ops, saved_view);
        }
        ir::CreateOp::AnimationListener(l) => {
            process_update_lexical_scope(root_xref, unit_xref, &mut l.handler_ops, saved_view);
        }
        ir::CreateOp::Listener(l) => {
            process_update_lexical_scope(root_xref, unit_xref, &mut l.handler_ops, saved_view);
        }
        ir::CreateOp::TwoWayListener(l) => {
            process_update_lexical_scope(root_xref, unit_xref, &mut l.handler_ops, saved_view);
        }
        ir::CreateOp::RepeaterCreate(r) => {
            if let Some(track_ops) = &mut r.track_by_ops {
                process_update_lexical_scope(root_xref, unit_xref, track_ops, saved_view);
            }
        }
        _ => {}
    });

    ops.for_each_mut(|op| {
        if matches!(
            op,
            ir::CreateOp::Listener(_)
                | ir::CreateOp::TwoWayListener(_)
                | ir::CreateOp::Animation(_)
                | ir::CreateOp::AnimationListener(_)
        ) {
            return;
        }
        ir::transform_expressions_in_create_op(
            op,
            &mut |expr, flags| {
                transform_name_or_restore(
                    root_xref,
                    unit_xref,
                    &scope,
                    &local_definitions,
                    saved_view,
                    expr,
                    flags,
                )
            },
            ir::VisitorContextFlag::None,
        );
    });

    for op in ops.iter() {
        ir::visit_expressions_in_create_op(op, |expr, _flags| {
            if let Some(ir::IrExpression::LexicalRead(lex)) = ir::as_ir_expression(expr) {
                panic!(
                    "AssertionError: no lexical reads should remain, but found read of {}",
                    lex.name
                );
            }
        });
    }
}

fn process_update_lexical_scope(
    root_xref: ir::XrefId,
    unit_xref: ir::XrefId,
    ops: &mut ir::OpList<ir::UpdateOp>,
    mut saved_view: Option<SavedView>,
) {
    let mut scope: IndexMap<String, ir::XrefId> = IndexMap::new();
    let mut local_definitions: IndexMap<String, ir::XrefId> = IndexMap::new();

    for op in ops.iter() {
        if let ir::UpdateOp::Variable(v) = op {
            record_variable_in_scope(v, &mut scope, &mut local_definitions, &mut saved_view);
        }
    }

    ops.for_each_mut(|op| {
        ir::transform_expressions_in_update_op(
            op,
            &mut |expr, flags| {
                transform_name_or_restore(
                    root_xref,
                    unit_xref,
                    &scope,
                    &local_definitions,
                    saved_view,
                    expr,
                    flags,
                )
            },
            ir::VisitorContextFlag::None,
        );
    });

    for op in ops.iter() {
        ir::visit_expressions_in_update_op(op, |expr, _flags| {
            if let Some(ir::IrExpression::LexicalRead(lex)) = ir::as_ir_expression(expr) {
                panic!(
                    "AssertionError: no lexical reads should remain, but found read of {}",
                    lex.name
                );
            }
        });
    }
}

fn record_variable_in_scope(
    v: &ir::VariableOp,
    scope: &mut IndexMap<String, ir::XrefId>,
    local_definitions: &mut IndexMap<String, ir::XrefId>,
    saved_view: &mut Option<SavedView>,
) {
    match &v.variable {
        ir::SemanticVariable::Identifier(ident) => {
            if ident.local {
                if local_definitions.contains_key(&ident.identifier) {
                    return;
                }
                local_definitions.insert(ident.identifier.clone(), v.xref);
            } else if scope.contains_key(&ident.identifier) {
                return;
            }
            scope.insert(ident.identifier.clone(), v.xref);
        }
        ir::SemanticVariable::Alias(alias) => {
            if scope.contains_key(&alias.identifier) {
                return;
            }
            scope.insert(alias.identifier.clone(), v.xref);
        }
        ir::SemanticVariable::SavedView(sv) => {
            *saved_view = Some(SavedView {
                view: sv.view,
                variable: v.xref,
            });
        }
        ir::SemanticVariable::Context(_) | ir::SemanticVariable::BoundaryState(_) => {}
    }
}

fn transform_name_or_restore(
    root_xref: ir::XrefId,
    unit_xref: ir::XrefId,
    scope: &IndexMap<String, ir::XrefId>,
    local_definitions: &IndexMap<String, ir::XrefId>,
    saved_view: Option<SavedView>,
    expr: o::Expression,
    flags: ir::VisitorContextFlag,
) -> o::Expression {
    if let Some(ir::IrExpression::ArrowFunction(arrow)) = ir::as_ir_expression(&expr) {
        let mut updated = arrow.clone();
        process_update_lexical_scope(root_xref, unit_xref, &mut updated.ops, None);
        return updated.into_expr();
    }
    if flags.contains(ir::VisitorContextFlag::InArrowFunctionOperation) {
        return expr;
    }

    match ir::as_ir_expression(&expr) {
        Some(ir::IrExpression::LexicalRead(lex)) => {
            if let Some(&xref) = local_definitions.get(&lex.name) {
                ir::ReadVariableExpr::new(xref).into_expr()
            } else if let Some(&xref) = scope.get(&lex.name) {
                ir::ReadVariableExpr::new(xref).into_expr()
            } else {
                o::Expression::ReadProp(o::ReadPropExpr::new(
                    ir::ContextExpr::new(root_xref).into_expr(),
                    lex.name.clone(),
                    None,
                    None,
                ))
            }
        }
        Some(ir::IrExpression::RestoreView(rv)) => {
            if let ir::RestoreViewTarget::View(target_view) = rv.view {
                let sv = saved_view
                    .filter(|sv| sv.view == target_view)
                    .unwrap_or_else(|| {
                        panic!("AssertionError: no saved view {target_view} from view {unit_xref}")
                    });
                ir::RestoreViewExpr {
                    view: ir::RestoreViewTarget::Dynamic(Box::new(
                        ir::ReadVariableExpr::new(sv.variable).into_expr(),
                    )),
                    source_span: rv.source_span.clone(),
                }
                .into_expr()
            } else {
                expr
            }
        }
        _ => expr,
    }
}
