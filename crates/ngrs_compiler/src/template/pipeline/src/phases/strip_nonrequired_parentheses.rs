//! Port of `@angular/compiler/src/template/pipeline/src/phases/strip_nonrequired_parentheses.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/strip_nonrequired_parentheses.ts`

use rustc_hash::FxHashSet;

use crate::output::output_ast as o;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

#[inline]
fn take_expr(slot: &mut o::Expression) -> o::Expression {
    std::mem::replace(slot, o::NULL_EXPR)
}

#[inline]
fn strip_slot(slot: &mut o::Expression) {
    if expr_contains_parens(slot) {
        let taken = take_expr(slot);
        *slot = strip_in_expr_known_parens(taken);
    }
}

/// Strips user-added `ParenthesizedExpr` nodes except where parentheses are required for valid
/// JavaScript syntax, operator precedence, or TypeScript printer correctness.
pub fn strip_nonrequired_parentheses(job: &mut (impl CompilationJob + ?Sized)) {
    for unit in job.units_mut() {
        for func in unit.functions_mut() {
            func.ops.for_each_mut(strip_in_update_op);
        }
        unit.create_mut().for_each_mut(strip_in_create_op);
        unit.update_mut().for_each_mut(strip_in_update_op);
    }
}

fn strip_in_create_op(op: &mut ir::CreateOp) {
    match op {
        ir::CreateOp::Statement(s) => strip_in_statement(&mut s.statement),
        ir::CreateOp::Variable(v) => strip_slot(&mut v.initializer),
        ir::CreateOp::AnimationString(a) => strip_in_binding_expr(&mut a.expression),
        ir::CreateOp::Animation(a) => a.handler_ops.for_each_mut(strip_in_update_op),
        ir::CreateOp::AnimationListener(l) => l.handler_ops.for_each_mut(strip_in_update_op),
        ir::CreateOp::Listener(l) => l.handler_ops.for_each_mut(strip_in_update_op),
        ir::CreateOp::TwoWayListener(l) => l.handler_ops.for_each_mut(strip_in_update_op),
        ir::CreateOp::ExtractedAttribute(attr) => {
            if let Some(expr) = &mut attr.expression {
                strip_slot(expr);
            }
            if let Some(tv) = &mut attr.trusted_value_fn {
                strip_slot(tv);
            }
        }
        ir::CreateOp::RepeaterCreate(rep) => {
            if let Some(track_ops) = &mut rep.track_by_ops {
                track_ops.for_each_mut(strip_in_update_op);
            } else {
                strip_slot(&mut rep.track);
            }
            if let Some(track_fn) = &mut rep.track_by_fn {
                strip_slot(track_fn);
            }
        }
        ir::CreateOp::Defer(d) => {
            if let Some(lc) = &mut d.loading_config {
                strip_slot(lc);
            }
            if let Some(pc) = &mut d.placeholder_config {
                strip_slot(pc);
            }
            if let Some(rf) = &mut d.resolver_fn {
                strip_slot(rf);
            }
        }
        ir::CreateOp::I18nMessage(msg) => {
            for (_, expr) in &mut msg.params {
                strip_slot(expr);
            }
            for (_, expr) in &mut msg.postprocessing_params {
                strip_slot(expr);
            }
        }
        ir::CreateOp::ForeignComponent(fc) => {
            for (_, expr) in &mut fc.props {
                strip_slot(expr);
            }
        }
        _ => {}
    }
}

fn strip_in_update_op(op: &mut ir::UpdateOp) {
    match op {
        ir::UpdateOp::StyleProp(s) => strip_in_binding_expr(&mut s.expression),
        ir::UpdateOp::StyleMap(s) => strip_in_binding_expr(&mut s.expression),
        ir::UpdateOp::ClassProp(c) => strip_slot(&mut c.expression),
        ir::UpdateOp::ClassMap(c) => strip_in_binding_expr(&mut c.expression),
        ir::UpdateOp::AnimationBinding(a) => strip_in_binding_expr(&mut a.expression),
        ir::UpdateOp::Binding(b) => strip_in_binding_expr(&mut b.expression),
        ir::UpdateOp::Property(p) => {
            strip_in_binding_expr(&mut p.expression);
            if let Some(san) = &mut p.sanitizer {
                strip_slot(san);
            }
        }
        ir::UpdateOp::DomProperty(p) => {
            strip_in_binding_expr(&mut p.expression);
            if let Some(san) = &mut p.sanitizer {
                strip_slot(san);
            }
        }
        ir::UpdateOp::Attribute(a) => {
            strip_in_binding_expr(&mut a.expression);
            if let Some(san) = &mut a.sanitizer {
                strip_slot(san);
            }
        }
        ir::UpdateOp::TwoWayProperty(p) => {
            strip_slot(&mut p.expression);
            if let Some(san) = &mut p.sanitizer {
                strip_slot(san);
            }
        }
        ir::UpdateOp::I18nExpression(e) => strip_slot(&mut e.expression),
        ir::UpdateOp::InterpolateText(t) => {
            for expr in &mut t.interpolation.expressions {
                strip_slot(expr);
            }
        }
        ir::UpdateOp::Statement(s) => strip_in_statement(&mut s.statement),
        ir::UpdateOp::Variable(v) => strip_slot(&mut v.initializer),
        ir::UpdateOp::Conditional(c) => {
            for cond in &mut c.conditions {
                if let Some(expr) = &mut cond.expr {
                    strip_slot(expr);
                }
            }
            if let Some(proc_expr) = &mut c.processed {
                strip_slot(proc_expr);
            }
            if let Some(ctx_val) = &mut c.context_value {
                strip_slot(ctx_val);
            }
        }
        ir::UpdateOp::Boundary(b) => {
            for cond in &mut b.conditions {
                if let Some(expr) = &mut cond.expr {
                    strip_slot(expr);
                }
            }
            if let Some(proc_expr) = &mut b.processed {
                strip_slot(proc_expr);
            }
        }
        ir::UpdateOp::Repeater(r) => strip_slot(&mut r.collection),
        ir::UpdateOp::DeferWhen(w) => strip_slot(&mut w.expr),
        ir::UpdateOp::StoreLet(s) => strip_slot(&mut s.value),
        ir::UpdateOp::ListEnd(_)
        | ir::UpdateOp::Advance(_)
        | ir::UpdateOp::I18nApply(_)
        | ir::UpdateOp::Control(_) => {}
    }
}

fn strip_in_binding_expr(binding_expr: &mut ir::BindingExpression) {
    match binding_expr {
        ir::BindingExpression::Interpolation(interp) => {
            for expr in &mut interp.expressions {
                strip_slot(expr);
            }
        }
        ir::BindingExpression::Expression(expr) => {
            strip_slot(expr);
        }
    }
}

fn strip_in_statement(stmt: &mut o::Statement) {
    match stmt {
        o::Statement::Expression(s) => strip_slot(&mut s.expr),
        o::Statement::Return(s) => strip_slot(&mut s.value),
        o::Statement::DeclareVar(s) => {
            if let Some(val) = &mut s.value {
                strip_slot(val);
            }
        }
        o::Statement::DeclareFunction(s) => {
            for inner in &mut s.statements {
                strip_in_statement(inner);
            }
        }
        o::Statement::If(s) => {
            strip_slot(&mut s.condition);
            for case_stmt in &mut s.true_case {
                strip_in_statement(case_stmt);
            }
            for case_stmt in &mut s.false_case {
                strip_in_statement(case_stmt);
            }
        }
    }
}

fn expr_contains_parens(expr: &o::Expression) -> bool {
    if let Some(ir_expr) = ir::as_ir_expression(expr) {
        return match ir_expr {
            ir::IrExpression::StoreLet(e) => expr_contains_parens(&e.value),
            ir::IrExpression::RestoreView(e) => match &e.view {
                ir::RestoreViewTarget::Dynamic(d) => expr_contains_parens(d),
                ir::RestoreViewTarget::View(_) => false,
            },
            ir::IrExpression::ResetView(e) => expr_contains_parens(&e.expr),
            ir::IrExpression::TwoWayBindingSet(e) => {
                expr_contains_parens(&e.target) || expr_contains_parens(&e.value)
            }
            ir::IrExpression::PureFunction(e) => {
                e.body.as_deref().is_some_and(expr_contains_parens)
                    || e.fn_ref.as_deref().is_some_and(expr_contains_parens)
                    || e.args.iter().any(expr_contains_parens)
            }
            ir::IrExpression::PipeBinding(e) => e.args.iter().any(expr_contains_parens),
            ir::IrExpression::PipeBindingVariadic(e) => expr_contains_parens(&e.args),
            ir::IrExpression::SafePropertyRead(e) => expr_contains_parens(&e.receiver),
            ir::IrExpression::SafeKeyedRead(e) => {
                expr_contains_parens(&e.receiver) || expr_contains_parens(&e.index)
            }
            ir::IrExpression::SafeNavigationMigration(e) => expr_contains_parens(&e.expr),
            ir::IrExpression::SafeTernary(e) => {
                expr_contains_parens(&e.guard) || expr_contains_parens(&e.expr)
            }
            ir::IrExpression::AssignTemporary(e) => expr_contains_parens(&e.expr),
            ir::IrExpression::ConditionalCase(e) => {
                e.expr.as_deref().is_some_and(expr_contains_parens)
            }
            ir::IrExpression::ConstCollected(e) => expr_contains_parens(&e.expr),
            ir::IrExpression::ArrowFunction(_) => true,
            _ => false,
        };
    }

    match expr {
        o::Expression::Parenthesized(_) => true,
        o::Expression::BinaryOperator(b) => {
            expr_contains_parens(&b.lhs) || expr_contains_parens(&b.rhs)
        }
        o::Expression::UnaryOperator(u) => expr_contains_parens(&u.expr),
        o::Expression::ReadProp(p) => expr_contains_parens(&p.receiver),
        o::Expression::ReadKey(k) => {
            expr_contains_parens(&k.receiver) || expr_contains_parens(&k.index)
        }
        o::Expression::WriteVar(w) => expr_contains_parens(&w.value),
        o::Expression::WriteProp(w) => {
            expr_contains_parens(&w.receiver) || expr_contains_parens(&w.value)
        }
        o::Expression::WriteKey(w) => {
            expr_contains_parens(&w.receiver)
                || expr_contains_parens(&w.index)
                || expr_contains_parens(&w.value)
        }
        o::Expression::InvokeFunction(call) => {
            expr_contains_parens(&call.fn_expr) || call.args.iter().any(expr_contains_parens)
        }
        o::Expression::Instantiate(inst) => {
            expr_contains_parens(&inst.class_expr) || inst.args.iter().any(expr_contains_parens)
        }
        o::Expression::LiteralArray(arr) => arr.entries.iter().any(expr_contains_parens),
        o::Expression::LiteralMap(map) => map.entries.iter().any(|entry| match entry {
            o::LiteralMapEntry::Spread(s) => expr_contains_parens(&s.expression),
            o::LiteralMapEntry::Property(p) => expr_contains_parens(&p.value),
        }),
        o::Expression::Conditional(c) => {
            expr_contains_parens(&c.condition)
                || expr_contains_parens(&c.true_case)
                || c.false_case.as_deref().is_some_and(expr_contains_parens)
        }
        o::Expression::Typeof(t) => expr_contains_parens(&t.expr),
        o::Expression::Void(v) => expr_contains_parens(&v.expr),
        o::Expression::Localized(loc) => loc.expressions.iter().any(expr_contains_parens),
        o::Expression::Not(n) => expr_contains_parens(&n.condition),
        o::Expression::TaggedTemplateLiteral(t) => {
            expr_contains_parens(&t.tag) || t.template.expressions.iter().any(expr_contains_parens)
        }
        o::Expression::ArrowFunction(arrow) => match &arrow.body {
            o::ArrowFunctionBody::Statements(stmts) => stmts.iter().any(stmt_contains_parens),
            o::ArrowFunctionBody::Expr(body) => expr_contains_parens(body),
        },
        o::Expression::TemplateLiteral(tpl) => tpl.expressions.iter().any(expr_contains_parens),
        o::Expression::SpreadElement(s) => expr_contains_parens(&s.expression),
        o::Expression::Comma(c) => c.parts.iter().any(expr_contains_parens),
        o::Expression::DynamicImport(d) => match &d.url {
            o::DynamicImportUrl::Expr(url_expr) => expr_contains_parens(url_expr),
            o::DynamicImportUrl::String(_) => false,
        },
        o::Expression::Function(f) => f.statements.iter().any(stmt_contains_parens),
        o::Expression::ReadVar(_)
        | o::Expression::External(_)
        | o::Expression::Literal(_)
        | o::Expression::RegularExpressionLiteral(_)
        | o::Expression::TemplateLiteralElement(_)
        | o::Expression::WrappedNode(_)
        | o::Expression::Fixup(_) => false,
    }
}

fn stmt_contains_parens(stmt: &o::Statement) -> bool {
    match stmt {
        o::Statement::Expression(s) => expr_contains_parens(&s.expr),
        o::Statement::Return(s) => expr_contains_parens(&s.value),
        o::Statement::DeclareVar(s) => s.value.as_ref().is_some_and(expr_contains_parens),
        o::Statement::DeclareFunction(s) => s.statements.iter().any(stmt_contains_parens),
        o::Statement::If(s) => {
            expr_contains_parens(&s.condition)
                || s.true_case.iter().any(stmt_contains_parens)
                || s.false_case.iter().any(stmt_contains_parens)
        }
    }
}

fn strip_in_expr_known_parens(expr: o::Expression) -> o::Expression {
    let mut next_id = 0usize;
    let mut required = FxHashSet::default();
    collect_required_parens(&expr, &mut next_id, &mut required);

    let mut cur_id = 0usize;
    rewrite_parens(expr, &mut cur_id, &required)
}

/// Walks `expr` in post-order, returning `Some(paren_id)` if `expr` itself is a
/// `ParenthesizedExpr`, and recording required `paren_id`s in `required` prior to any stripping.
fn collect_required_parens(
    expr: &o::Expression,
    next_id: &mut usize,
    required: &mut FxHashSet<usize>,
) -> Option<usize> {
    if let Some(ir_expr) = ir::as_ir_expression(expr) {
        collect_in_ir_expr(ir_expr, next_id, required);
        return None;
    }

    match expr {
        o::Expression::BinaryOperator(b) => {
            let lhs_id = collect_required_parens(&b.lhs, next_id, required);
            let rhs_id = collect_required_parens(&b.rhs, next_id, required);

            check_arrow_function_operand_parens(b, lhs_id, rhs_id, required);
            match b.operator {
                o::BinaryOperator::Exponentiation => {
                    check_exponentiation_parens(b, lhs_id, required);
                }
                o::BinaryOperator::NullishCoalesce => {
                    check_nullish_coalescing_parens(b, lhs_id, rhs_id, required);
                }
                o::BinaryOperator::And | o::BinaryOperator::Or => {
                    check_and_or_parens(b, lhs_id, required);
                }
                _ => {}
            }
            None
        }
        o::Expression::UnaryOperator(u) => {
            collect_required_parens(&u.expr, next_id, required);
            None
        }
        o::Expression::ReadProp(p) => {
            let recv_id = collect_required_parens(&p.receiver, next_id, required);
            check_target_parens(&p.receiver, recv_id, required);
            None
        }
        o::Expression::ReadKey(k) => {
            let recv_id = collect_required_parens(&k.receiver, next_id, required);
            collect_required_parens(&k.index, next_id, required);
            check_target_parens(&k.receiver, recv_id, required);
            None
        }
        o::Expression::WriteVar(w) => {
            collect_required_parens(&w.value, next_id, required);
            None
        }
        o::Expression::WriteProp(w) => {
            collect_required_parens(&w.receiver, next_id, required);
            collect_required_parens(&w.value, next_id, required);
            None
        }
        o::Expression::WriteKey(w) => {
            collect_required_parens(&w.receiver, next_id, required);
            collect_required_parens(&w.index, next_id, required);
            collect_required_parens(&w.value, next_id, required);
            None
        }
        o::Expression::InvokeFunction(call) => {
            let fn_id = collect_required_parens(&call.fn_expr, next_id, required);
            for arg in &call.args {
                collect_required_parens(arg, next_id, required);
            }
            check_target_parens(&call.fn_expr, fn_id, required);
            None
        }
        o::Expression::Instantiate(inst) => {
            collect_required_parens(&inst.class_expr, next_id, required);
            for arg in &inst.args {
                collect_required_parens(arg, next_id, required);
            }
            None
        }
        o::Expression::LiteralArray(arr) => {
            for entry in &arr.entries {
                collect_required_parens(entry, next_id, required);
            }
            None
        }
        o::Expression::LiteralMap(map) => {
            for entry in &map.entries {
                match entry {
                    o::LiteralMapEntry::Spread(s) => {
                        collect_required_parens(&s.expression, next_id, required);
                    }
                    o::LiteralMapEntry::Property(p) => {
                        collect_required_parens(&p.value, next_id, required);
                    }
                }
            }
            None
        }
        o::Expression::Conditional(c) => {
            collect_required_parens(&c.condition, next_id, required);
            collect_required_parens(&c.true_case, next_id, required);
            if let Some(fc) = &c.false_case {
                collect_required_parens(fc, next_id, required);
            }
            None
        }
        o::Expression::Typeof(t) => {
            collect_required_parens(&t.expr, next_id, required);
            None
        }
        o::Expression::Void(v) => {
            collect_required_parens(&v.expr, next_id, required);
            None
        }
        o::Expression::Localized(loc) => {
            for e in &loc.expressions {
                collect_required_parens(e, next_id, required);
            }
            None
        }
        o::Expression::Not(n) => {
            collect_required_parens(&n.condition, next_id, required);
            None
        }
        o::Expression::TaggedTemplateLiteral(t) => {
            let tag_id = collect_required_parens(&t.tag, next_id, required);
            for e in &t.template.expressions {
                collect_required_parens(e, next_id, required);
            }
            check_target_parens(&t.tag, tag_id, required);
            None
        }
        o::Expression::ArrowFunction(arrow) => {
            match &arrow.body {
                o::ArrowFunctionBody::Statements(stmts) => {
                    for stmt in stmts {
                        collect_in_statement(stmt, next_id, required);
                    }
                }
                o::ArrowFunctionBody::Expr(body) => {
                    collect_required_parens(body, next_id, required);
                }
            }
            None
        }
        o::Expression::TemplateLiteral(tpl) => {
            for e in &tpl.expressions {
                collect_required_parens(e, next_id, required);
            }
            None
        }
        o::Expression::Parenthesized(p) => {
            collect_required_parens(&p.expr, next_id, required);
            let id = *next_id;
            *next_id += 1;
            Some(id)
        }
        o::Expression::SpreadElement(s) => {
            collect_required_parens(&s.expression, next_id, required);
            None
        }
        o::Expression::Comma(c) => {
            for part in &c.parts {
                collect_required_parens(part, next_id, required);
            }
            None
        }
        o::Expression::DynamicImport(d) => {
            if let o::DynamicImportUrl::Expr(url_expr) = &d.url {
                collect_required_parens(url_expr, next_id, required);
            }
            None
        }
        o::Expression::Function(f) => {
            for stmt in &f.statements {
                collect_in_statement(stmt, next_id, required);
            }
            None
        }
        o::Expression::ReadVar(_)
        | o::Expression::External(_)
        | o::Expression::Literal(_)
        | o::Expression::RegularExpressionLiteral(_)
        | o::Expression::TemplateLiteralElement(_)
        | o::Expression::WrappedNode(_)
        | o::Expression::Fixup(_) => None,
    }
}

fn collect_in_statement(stmt: &o::Statement, next_id: &mut usize, required: &mut FxHashSet<usize>) {
    match stmt {
        o::Statement::Expression(s) => {
            collect_required_parens(&s.expr, next_id, required);
        }
        o::Statement::Return(s) => {
            collect_required_parens(&s.value, next_id, required);
        }
        o::Statement::DeclareVar(s) => {
            if let Some(val) = &s.value {
                collect_required_parens(val, next_id, required);
            }
        }
        o::Statement::DeclareFunction(s) => {
            for inner in &s.statements {
                collect_in_statement(inner, next_id, required);
            }
        }
        o::Statement::If(s) => {
            collect_required_parens(&s.condition, next_id, required);
            for case_stmt in &s.true_case {
                collect_in_statement(case_stmt, next_id, required);
            }
            for case_stmt in &s.false_case {
                collect_in_statement(case_stmt, next_id, required);
            }
        }
    }
}

fn collect_in_ir_expr(
    ir_expr: &ir::IrExpression,
    next_id: &mut usize,
    required: &mut FxHashSet<usize>,
) {
    match ir_expr {
        ir::IrExpression::StoreLet(e) => {
            collect_required_parens(&e.value, next_id, required);
        }
        ir::IrExpression::RestoreView(e) => {
            if let ir::RestoreViewTarget::Dynamic(expr) = &e.view {
                collect_required_parens(expr, next_id, required);
            }
        }
        ir::IrExpression::ResetView(e) => {
            collect_required_parens(&e.expr, next_id, required);
        }
        ir::IrExpression::TwoWayBindingSet(e) => {
            collect_required_parens(&e.target, next_id, required);
            collect_required_parens(&e.value, next_id, required);
        }
        ir::IrExpression::PureFunction(e) => {
            if let Some(body) = &e.body {
                collect_required_parens(body, next_id, required);
            } else if let Some(fn_ref) = &e.fn_ref {
                collect_required_parens(fn_ref, next_id, required);
            }
            for arg in &e.args {
                collect_required_parens(arg, next_id, required);
            }
        }
        ir::IrExpression::PipeBinding(e) => {
            for arg in &e.args {
                collect_required_parens(arg, next_id, required);
            }
        }
        ir::IrExpression::PipeBindingVariadic(e) => {
            collect_required_parens(&e.args, next_id, required);
        }
        ir::IrExpression::SafePropertyRead(e) => {
            collect_required_parens(&e.receiver, next_id, required);
        }
        ir::IrExpression::SafeKeyedRead(e) => {
            collect_required_parens(&e.receiver, next_id, required);
            collect_required_parens(&e.index, next_id, required);
        }
        ir::IrExpression::SafeNavigationMigration(e) => {
            collect_required_parens(&e.expr, next_id, required);
        }
        ir::IrExpression::SafeTernary(e) => {
            collect_required_parens(&e.guard, next_id, required);
            collect_required_parens(&e.expr, next_id, required);
        }
        ir::IrExpression::AssignTemporary(e) => {
            collect_required_parens(&e.expr, next_id, required);
        }
        ir::IrExpression::ConditionalCase(e) => {
            if let Some(case_expr) = &e.expr {
                collect_required_parens(case_expr, next_id, required);
            }
        }
        ir::IrExpression::ConstCollected(e) => {
            collect_required_parens(&e.expr, next_id, required);
        }
        _ => {}
    }
}

fn rewrite_parens(
    mut expr: o::Expression,
    cur_id: &mut usize,
    required: &FxHashSet<usize>,
) -> o::Expression {
    if let Some(ir_expr) = ir::as_ir_expression_mut(&mut expr) {
        rewrite_in_ir_expr(ir_expr, cur_id, required);
        return expr;
    }

    match &mut expr {
        o::Expression::BinaryOperator(b) => {
            *b.lhs = rewrite_parens(take_expr(&mut b.lhs), cur_id, required);
            *b.rhs = rewrite_parens(take_expr(&mut b.rhs), cur_id, required);
        }
        o::Expression::UnaryOperator(u) => {
            *u.expr = rewrite_parens(take_expr(&mut u.expr), cur_id, required);
        }
        o::Expression::ReadProp(p) => {
            *p.receiver = rewrite_parens(take_expr(&mut p.receiver), cur_id, required);
        }
        o::Expression::ReadKey(k) => {
            *k.receiver = rewrite_parens(take_expr(&mut k.receiver), cur_id, required);
            *k.index = rewrite_parens(take_expr(&mut k.index), cur_id, required);
        }
        o::Expression::WriteVar(w) => {
            *w.value = rewrite_parens(take_expr(&mut w.value), cur_id, required);
        }
        o::Expression::WriteProp(w) => {
            *w.receiver = rewrite_parens(take_expr(&mut w.receiver), cur_id, required);
            *w.value = rewrite_parens(take_expr(&mut w.value), cur_id, required);
        }
        o::Expression::WriteKey(w) => {
            *w.receiver = rewrite_parens(take_expr(&mut w.receiver), cur_id, required);
            *w.index = rewrite_parens(take_expr(&mut k_or_w(&mut w.index)), cur_id, required);
            *w.value = rewrite_parens(take_expr(&mut w.value), cur_id, required);
        }
        o::Expression::InvokeFunction(call) => {
            *call.fn_expr = rewrite_parens(take_expr(&mut call.fn_expr), cur_id, required);
            for arg in &mut call.args {
                *arg = rewrite_parens(take_expr(arg), cur_id, required);
            }
        }
        o::Expression::Instantiate(inst) => {
            *inst.class_expr = rewrite_parens(take_expr(&mut inst.class_expr), cur_id, required);
            for arg in &mut inst.args {
                *arg = rewrite_parens(take_expr(arg), cur_id, required);
            }
        }
        o::Expression::LiteralArray(arr) => {
            for entry in &mut arr.entries {
                *entry = rewrite_parens(take_expr(entry), cur_id, required);
            }
        }
        o::Expression::LiteralMap(map) => {
            for entry in &mut map.entries {
                match entry {
                    o::LiteralMapEntry::Spread(s) => {
                        s.expression = rewrite_parens(take_expr(&mut s.expression), cur_id, required);
                    }
                    o::LiteralMapEntry::Property(p) => {
                        p.value = rewrite_parens(take_expr(&mut p.value), cur_id, required);
                    }
                }
            }
        }
        o::Expression::Conditional(c) => {
            *c.condition = rewrite_parens(take_expr(&mut c.condition), cur_id, required);
            *c.true_case = rewrite_parens(take_expr(&mut c.true_case), cur_id, required);
            if let Some(fc) = &mut c.false_case {
                **fc = rewrite_parens(take_expr(fc), cur_id, required);
            }
        }
        o::Expression::Typeof(t) => {
            *t.expr = rewrite_parens(take_expr(&mut t.expr), cur_id, required);
        }
        o::Expression::Void(v) => {
            *v.expr = rewrite_parens(take_expr(&mut v.expr), cur_id, required);
        }
        o::Expression::Localized(loc) => {
            for e in &mut loc.expressions {
                *e = rewrite_parens(take_expr(e), cur_id, required);
            }
        }
        o::Expression::Not(n) => {
            *n.condition = rewrite_parens(take_expr(&mut n.condition), cur_id, required);
        }
        o::Expression::TaggedTemplateLiteral(t) => {
            *t.tag = rewrite_parens(take_expr(&mut t.tag), cur_id, required);
            for e in &mut t.template.expressions {
                *e = rewrite_parens(take_expr(e), cur_id, required);
            }
        }
        o::Expression::ArrowFunction(arrow) => match &mut arrow.body {
            o::ArrowFunctionBody::Statements(stmts) => {
                for stmt in stmts {
                    rewrite_in_statement(stmt, cur_id, required);
                }
            }
            o::ArrowFunctionBody::Expr(body) => {
                **body = rewrite_parens(take_expr(body), cur_id, required);
            }
        },
        o::Expression::TemplateLiteral(tpl) => {
            for e in &mut tpl.expressions {
                *e = rewrite_parens(take_expr(e), cur_id, required);
            }
        }
        o::Expression::Parenthesized(p) => {
            let inner = rewrite_parens(take_expr(&mut p.expr), cur_id, required);
            let id = *cur_id;
            *cur_id += 1;
            if required.contains(&id) {
                *p.expr = inner;
                return expr;
            }
            return inner;
        }
        o::Expression::SpreadElement(s) => {
            *s.expression = rewrite_parens(take_expr(&mut s.expression), cur_id, required);
        }
        o::Expression::Comma(c) => {
            for part in &mut c.parts {
                *part = rewrite_parens(take_expr(part), cur_id, required);
            }
        }
        o::Expression::DynamicImport(d) => {
            if let o::DynamicImportUrl::Expr(url_expr) = &mut d.url {
                **url_expr = rewrite_parens(take_expr(url_expr), cur_id, required);
            }
        }
        o::Expression::Function(f) => {
            for stmt in &mut f.statements {
                rewrite_in_statement(stmt, cur_id, required);
            }
        }
        o::Expression::ReadVar(_)
        | o::Expression::External(_)
        | o::Expression::Literal(_)
        | o::Expression::RegularExpressionLiteral(_)
        | o::Expression::TemplateLiteralElement(_)
        | o::Expression::WrappedNode(_)
        | o::Expression::Fixup(_) => {}
    }

    expr
}

#[inline]
fn k_or_w(e: &mut Box<o::Expression>) -> &mut o::Expression {
    e
}

fn rewrite_in_statement(stmt: &mut o::Statement, cur_id: &mut usize, required: &FxHashSet<usize>) {
    match stmt {
        o::Statement::Expression(s) => s.expr = rewrite_parens(take_expr(&mut s.expr), cur_id, required),
        o::Statement::Return(s) => s.value = rewrite_parens(take_expr(&mut s.value), cur_id, required),
        o::Statement::DeclareVar(s) => {
            if let Some(val) = &mut s.value {
                *val = rewrite_parens(take_expr(val), cur_id, required);
            }
        }
        o::Statement::DeclareFunction(s) => {
            for inner in &mut s.statements {
                rewrite_in_statement(inner, cur_id, required);
            }
        }
        o::Statement::If(s) => {
            s.condition = rewrite_parens(take_expr(&mut s.condition), cur_id, required);
            for case_stmt in &mut s.true_case {
                rewrite_in_statement(case_stmt, cur_id, required);
            }
            for case_stmt in &mut s.false_case {
                rewrite_in_statement(case_stmt, cur_id, required);
            }
        }
    }
}

fn rewrite_in_ir_expr(
    ir_expr: &mut ir::IrExpression,
    cur_id: &mut usize,
    required: &FxHashSet<usize>,
) {
    match ir_expr {
        ir::IrExpression::StoreLet(e) => {
            *e.value = rewrite_parens(take_expr(&mut e.value), cur_id, required);
        }
        ir::IrExpression::RestoreView(e) => {
            if let ir::RestoreViewTarget::Dynamic(expr) = &mut e.view {
                **expr = rewrite_parens(take_expr(expr), cur_id, required);
            }
        }
        ir::IrExpression::ResetView(e) => {
            *e.expr = rewrite_parens(take_expr(&mut e.expr), cur_id, required);
        }
        ir::IrExpression::TwoWayBindingSet(e) => {
            *e.target = rewrite_parens(take_expr(&mut e.target), cur_id, required);
            *e.value = rewrite_parens(take_expr(&mut e.value), cur_id, required);
        }
        ir::IrExpression::PureFunction(e) => {
            if let Some(body) = &mut e.body {
                **body = rewrite_parens(take_expr(body), cur_id, required);
            } else if let Some(fn_ref) = &mut e.fn_ref {
                **fn_ref = rewrite_parens(take_expr(fn_ref), cur_id, required);
            }
            for arg in &mut e.args {
                *arg = rewrite_parens(take_expr(arg), cur_id, required);
            }
        }
        ir::IrExpression::PipeBinding(e) => {
            for arg in &mut e.args {
                *arg = rewrite_parens(take_expr(arg), cur_id, required);
            }
        }
        ir::IrExpression::PipeBindingVariadic(e) => {
            *e.args = rewrite_parens(take_expr(&mut e.args), cur_id, required);
        }
        ir::IrExpression::SafePropertyRead(e) => {
            *e.receiver = rewrite_parens(take_expr(&mut e.receiver), cur_id, required);
        }
        ir::IrExpression::SafeKeyedRead(e) => {
            *e.receiver = rewrite_parens(take_expr(&mut e.receiver), cur_id, required);
            *e.index = rewrite_parens(take_expr(&mut e.index), cur_id, required);
        }
        ir::IrExpression::SafeNavigationMigration(e) => {
            *e.expr = rewrite_parens(take_expr(&mut e.expr), cur_id, required);
        }
        ir::IrExpression::SafeTernary(e) => {
            *e.guard = rewrite_parens(take_expr(&mut e.guard), cur_id, required);
            *e.expr = rewrite_parens(take_expr(&mut e.expr), cur_id, required);
        }
        ir::IrExpression::AssignTemporary(e) => {
            *e.expr = rewrite_parens(take_expr(&mut e.expr), cur_id, required);
        }
        ir::IrExpression::ConditionalCase(e) => {
            if let Some(case_expr) = &mut e.expr {
                **case_expr = rewrite_parens(take_expr(case_expr), cur_id, required);
            }
        }
        ir::IrExpression::ConstCollected(e) => {
            *e.expr = rewrite_parens(take_expr(&mut e.expr), cur_id, required);
        }
        ir::IrExpression::ArrowFunction(e) => {
            e.ops.for_each_mut(strip_in_update_op);
        }
        _ => {}
    }
}

fn check_exponentiation_parens(
    expr: &o::BinaryOperatorExpr,
    lhs_id: Option<usize>,
    required: &mut FxHashSet<usize>,
) {
    if let (Some(id), o::Expression::Parenthesized(lhs)) = (lhs_id, &*expr.lhs)
        && (matches!(&*lhs.expr, o::Expression::UnaryOperator(_)) || is_unary_like_expr(&lhs.expr))
    {
        required.insert(id);
    }
}

fn check_nullish_coalescing_parens(
    expr: &o::BinaryOperatorExpr,
    lhs_id: Option<usize>,
    rhs_id: Option<usize>,
    required: &mut FxHashSet<usize>,
) {
    if let (Some(id), o::Expression::Parenthesized(lhs)) = (lhs_id, &*expr.lhs)
        && (is_logical_and_or(&lhs.expr) || matches!(&*lhs.expr, o::Expression::Conditional(_)))
    {
        required.insert(id);
    }
    if let (Some(id), o::Expression::Parenthesized(rhs)) = (rhs_id, &*expr.rhs)
        && (is_logical_and_or(&rhs.expr) || matches!(&*rhs.expr, o::Expression::Conditional(_)))
    {
        required.insert(id);
    }
}

fn check_and_or_parens(
    expr: &o::BinaryOperatorExpr,
    lhs_id: Option<usize>,
    required: &mut FxHashSet<usize>,
) {
    if let (Some(id), o::Expression::Parenthesized(lhs)) = (lhs_id, &*expr.lhs)
        && matches!(
            &*lhs.expr,
            o::Expression::BinaryOperator(b) if b.operator == o::BinaryOperator::NullishCoalesce
        )
    {
        required.insert(id);
    }
}

fn is_logical_and_or(expr: &o::Expression) -> bool {
    matches!(
        expr,
        o::Expression::BinaryOperator(b)
            if matches!(b.operator, o::BinaryOperator::And | o::BinaryOperator::Or)
    )
}

fn check_target_parens(
    target: &o::Expression,
    target_id: Option<usize>,
    required: &mut FxHashSet<usize>,
) {
    if let (Some(id), o::Expression::Parenthesized(paren)) = (target_id, target)
        && (is_unary_like_expr(&paren.expr)
            || is_any_arrow_function(&paren.expr)
            || matches!(
                &*paren.expr,
                o::Expression::Literal(lit)
                    if matches!(lit.value, o::LiteralValue::Int(_) | o::LiteralValue::Number(_))
            ))
    {
        required.insert(id);
    }
}

fn check_arrow_function_operand_parens(
    expr: &o::BinaryOperatorExpr,
    lhs_id: Option<usize>,
    rhs_id: Option<usize>,
    required: &mut FxHashSet<usize>,
) {
    if let (Some(id), o::Expression::Parenthesized(lhs)) = (lhs_id, &*expr.lhs)
        && is_any_arrow_function(&lhs.expr)
    {
        required.insert(id);
    }
    if !expr.is_assignment()
        && let (Some(id), o::Expression::Parenthesized(rhs)) = (rhs_id, &*expr.rhs)
        && is_any_arrow_function(&rhs.expr)
    {
        required.insert(id);
    }
}

fn is_any_arrow_function(expr: &o::Expression) -> bool {
    matches!(expr, o::Expression::ArrowFunction(_))
        || matches!(
            ir::as_ir_expression(expr),
            Some(ir::IrExpression::ArrowFunction(_))
        )
}

fn is_unary_like_expr(expr: &o::Expression) -> bool {
    matches!(
        expr,
        o::Expression::Not(_) | o::Expression::Typeof(_) | o::Expression::Void(_)
    )
}
