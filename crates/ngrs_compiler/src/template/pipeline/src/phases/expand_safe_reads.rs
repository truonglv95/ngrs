//! Port of `@angular/compiler/src/template/pipeline/src/phases/expand_safe_reads.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/expand_safe_reads.ts`

use std::collections::HashSet;

use crate::output::output_ast as o;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

/// Expands safe read expressions (`a?.b`, `a?.[i]`, `a?.()`) into either native optional chaining
/// or guarded null-safe ternary expressions with temporary variable deduplication.
pub fn expand_safe_reads(job: &mut dyn CompilationJob) {
    let mut extracted_units: Vec<(
        Vec<ir::ArrowFunctionExpr>,
        ir::OpList<ir::CreateOp>,
        ir::OpList<ir::UpdateOp>,
    )> = job
        .units_mut()
        .map(|u| {
            (
                std::mem::take(u.functions_mut()),
                std::mem::take(u.create_mut()),
                std::mem::take(u.update_mut()),
            )
        })
        .collect();

    for (functions, create, update) in &mut extracted_units {
        for func in functions {
            func.ops.for_each_mut(|op| expand_in_update_op(job, op));
        }
        create.for_each_mut(|op| expand_in_create_op(job, op));
        update.for_each_mut(|op| expand_in_update_op(job, op));
    }

    for (unit, (functions, create, update)) in job.units_mut().zip(extracted_units) {
        *unit.functions_mut() = functions;
        *unit.create_mut() = create;
        *unit.update_mut() = update;
    }
}

fn expand_in_create_op(job: &mut dyn CompilationJob, op: &mut ir::CreateOp) {
    ir::transform_expressions_in_create_op(
        op,
        &mut |e, flags| safe_transform(e, job, flags),
        ir::VisitorContextFlag::None,
    );
    ir::transform_expressions_in_create_op(
        op,
        &mut |e, _| ternary_transform(e),
        ir::VisitorContextFlag::None,
    );
}

fn expand_in_update_op(job: &mut dyn CompilationJob, op: &mut ir::UpdateOp) {
    ir::transform_expressions_in_update_op(
        op,
        &mut |e, flags| safe_transform(e, job, flags),
        ir::VisitorContextFlag::None,
    );
    ir::transform_expressions_in_update_op(
        op,
        &mut |e, _| ternary_transform(e),
        ir::VisitorContextFlag::None,
    );
}

fn needs_temporary_in_safe_access(e: &o::Expression) -> bool {
    if let Some(ir_expr) = ir::as_ir_expression(e) {
        return match ir_expr {
            ir::IrExpression::AssignTemporary(assign) => {
                needs_temporary_in_safe_access(&assign.expr)
            }
            ir::IrExpression::SafeNavigationMigration(mig) => {
                needs_temporary_in_safe_access(&mig.expr)
            }
            ir::IrExpression::PipeBinding(_) => true,
            _ => false,
        };
    }

    match e {
        o::Expression::UnaryOperator(u) => needs_temporary_in_safe_access(&u.expr),
        o::Expression::BinaryOperator(b) => {
            needs_temporary_in_safe_access(&b.lhs) || needs_temporary_in_safe_access(&b.rhs)
        }
        o::Expression::Conditional(c) => {
            if let Some(fc) = &c.false_case
                && needs_temporary_in_safe_access(fc)
            {
                return true;
            }
            needs_temporary_in_safe_access(&c.condition)
                || needs_temporary_in_safe_access(&c.true_case)
        }
        o::Expression::Not(n) => needs_temporary_in_safe_access(&n.condition),
        o::Expression::ReadProp(p) => needs_temporary_in_safe_access(&p.receiver),
        o::Expression::ReadKey(k) => {
            needs_temporary_in_safe_access(&k.receiver) || needs_temporary_in_safe_access(&k.index)
        }
        o::Expression::Parenthesized(p) => needs_temporary_in_safe_access(&p.expr),
        o::Expression::InvokeFunction(_)
        | o::Expression::LiteralArray(_)
        | o::Expression::LiteralMap(_) => true,
        _ => false,
    }
}

fn temporaries_in(e: &o::Expression) -> HashSet<ir::XrefId> {
    let mut temporaries = HashSet::new();
    collect_temporaries(e, &mut temporaries);
    temporaries
}

fn collect_temporaries(e: &o::Expression, temporaries: &mut HashSet<ir::XrefId>) {
    let _ = ir::transform_expressions_in_expression(
        e.clone(),
        &mut |expr, _| {
            if let Some(ir_expr) = ir::as_ir_expression(&expr) {
                match ir_expr {
                    ir::IrExpression::AssignTemporary(assign) => {
                        temporaries.insert(assign.xref);
                        collect_temporaries(&assign.expr, temporaries);
                    }
                    ir::IrExpression::SafeTernary(st) => {
                        collect_temporaries(&st.guard, temporaries);
                        collect_temporaries(&st.expr, temporaries);
                    }
                    _ => {}
                }
            }
            expr
        },
        ir::VisitorContextFlag::None,
    );
}

fn eliminate_temporary_assignments(e: o::Expression, tmps: &HashSet<ir::XrefId>) -> o::Expression {
    if tmps.is_empty() {
        return e;
    }
    ir::transform_expressions_in_expression(
        e,
        &mut |expr, _| {
            if let Some(ir_expr) = ir::as_ir_expression(&expr) {
                match ir_expr {
                    ir::IrExpression::AssignTemporary(assign) if tmps.contains(&assign.xref) => {
                        let read = ir::ReadTemporaryExpr::new(assign.xref);
                        return ir::AssignTemporaryExpr::new(read.into_expr(), assign.xref)
                            .into_expr();
                    }
                    ir::IrExpression::SafeTernary(st) => {
                        let new_guard = eliminate_temporary_assignments((*st.guard).clone(), tmps);
                        let new_expr = eliminate_temporary_assignments((*st.expr).clone(), tmps);
                        return ir::SafeTernaryExpr::new(new_guard, new_expr).into_expr();
                    }
                    _ => {}
                }
            }
            expr
        },
        ir::VisitorContextFlag::None,
    )
}

fn safe_ternary_with_temporary(
    guard: o::Expression,
    body: impl FnOnce(o::Expression) -> o::Expression,
    job: &mut dyn CompilationJob,
) -> ir::SafeTernaryExpr {
    let (guard_expr, body_input) = if needs_temporary_in_safe_access(&guard) {
        let xref = job.allocate_xref_id();
        (
            ir::AssignTemporaryExpr::new(guard, xref).into_expr(),
            ir::ReadTemporaryExpr::new(xref).into_expr(),
        )
    } else {
        let tmps = temporaries_in(&guard);
        let cloned = eliminate_temporary_assignments(guard.clone(), &tmps);
        (guard, cloned)
    };
    ir::SafeTernaryExpr::new(guard_expr, body(body_input))
}

fn map_deepest_safe_ternary(
    st: &ir::SafeTernaryExpr,
    f: impl FnOnce(o::Expression) -> o::Expression,
) -> o::Expression {
    let new_expr =
        if let Some(ir::IrExpression::SafeTernary(inner)) = ir::as_ir_expression(&st.expr) {
            map_deepest_safe_ternary(inner, f)
        } else {
            f((*st.expr).clone())
        };
    let mut updated = st.clone();
    *updated.expr = new_expr;
    updated.into_expr()
}

fn safe_transform(
    e: o::Expression,
    job: &mut dyn CompilationJob,
    flags: ir::VisitorContextFlag,
) -> o::Expression {
    if let Some(ir::IrExpression::SafeNavigationMigration(mig)) = ir::as_ir_expression(&e) {
        return (*mig.expr).clone();
    }

    let use_null_semantics = job.legacy_optional_chaining()
        || flags.contains(ir::VisitorContextFlag::InSafeNavigationMigration);

    if !use_null_semantics {
        if let Some(ir_expr) = ir::as_ir_expression(&e) {
            match ir_expr {
                ir::IrExpression::SafePropertyRead(s) => {
                    let mut prop = o::ReadPropExpr::new(
                        (*s.receiver).clone(),
                        s.name.clone(),
                        None,
                        s.source_span.clone(),
                    );
                    prop.is_optional = true;
                    return o::Expression::ReadProp(prop);
                }
                ir::IrExpression::SafeKeyedRead(s) => {
                    let mut key = o::ReadKeyExpr::new(
                        (*s.receiver).clone(),
                        (*s.index).clone(),
                        None,
                        s.source_span.clone(),
                    );
                    key.is_optional = true;
                    return o::Expression::ReadKey(key);
                }
                _ => {}
            }
        }
        return e;
    }

    if let Some(ir_expr) = ir::as_ir_expression(&e) {
        match ir_expr {
            ir::IrExpression::SafePropertyRead(s) => {
                let name = s.name.clone();
                if let Some(ir::IrExpression::SafeTernary(st)) = ir::as_ir_expression(&s.receiver)
                {
                    return map_deepest_safe_ternary(st, |d_expr| {
                        safe_ternary_with_temporary(d_expr, |r| r.prop(name), job).into_expr()
                    });
                }
                return safe_ternary_with_temporary((*s.receiver).clone(), |r| r.prop(name), job)
                    .into_expr();
            }
            ir::IrExpression::SafeKeyedRead(s) => {
                let index = (*s.index).clone();
                if let Some(ir::IrExpression::SafeTernary(st)) = ir::as_ir_expression(&s.receiver)
                {
                    return map_deepest_safe_ternary(st, |d_expr| {
                        safe_ternary_with_temporary(d_expr, |r| r.key(index), job).into_expr()
                    });
                }
                return safe_ternary_with_temporary((*s.receiver).clone(), |r| r.key(index), job)
                    .into_expr();
            }
            _ => return e,
        }
    }

    match &e {
        o::Expression::InvokeFunction(call) => {
            let args = call.args.clone();
            let is_optional = call.is_optional;
            if let Some(ir::IrExpression::SafeTernary(st)) = ir::as_ir_expression(&call.fn_expr) {
                if !is_optional {
                    return map_deepest_safe_ternary(st, |d_expr| d_expr.call_fn(args));
                }
                return map_deepest_safe_ternary(st, |d_expr| {
                    safe_ternary_with_temporary(d_expr, |r| r.call_fn(args), job).into_expr()
                });
            } else if is_optional {
                return safe_ternary_with_temporary(
                    (*call.fn_expr).clone(),
                    |r| r.call_fn(args),
                    job,
                )
                .into_expr();
            }
        }
        o::Expression::ReadProp(prop)
            if !flags.contains(ir::VisitorContextFlag::InAssignmentTarget) =>
        {
            if let Some(ir::IrExpression::SafeTernary(st)) = ir::as_ir_expression(&prop.receiver) {
                let name = prop.name.clone();
                return map_deepest_safe_ternary(st, |d_expr| d_expr.prop(name));
            }
        }
        o::Expression::ReadKey(key)
            if !flags.contains(ir::VisitorContextFlag::InAssignmentTarget) =>
        {
            if let Some(ir::IrExpression::SafeTernary(st)) = ir::as_ir_expression(&key.receiver) {
                let index = (*key.index).clone();
                return map_deepest_safe_ternary(st, |d_expr| d_expr.key(index));
            }
        }
        _ => {}
    }

    e
}

fn ternary_transform(e: o::Expression) -> o::Expression {
    let Some(ir::IrExpression::SafeTernary(st)) = ir::as_ir_expression(&e) else {
        return e;
    };
    let guard = ir::transform_expressions_in_expression(
        (*st.guard).clone(),
        &mut |inner, _| ternary_transform(inner),
        ir::VisitorContextFlag::None,
    );
    let expr = ir::transform_expressions_in_expression(
        (*st.expr).clone(),
        &mut |inner, _| ternary_transform(inner),
        ir::VisitorContextFlag::None,
    );
    o::Expression::Parenthesized(o::ParenthesizedExpr::new(
        guard
            .equals(o::NULL_EXPR)
            .conditional(o::NULL_EXPR, Some(expr)),
    ))
}
