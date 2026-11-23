//! Port of `@angular/compiler/src/template/pipeline/src/phases/strip_nonrequired_parentheses.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/strip_nonrequired_parentheses.ts`

use std::collections::HashSet;

use crate::output::output_ast as o;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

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
        ir::CreateOp::Variable(v) => v.initializer = strip_in_expr(v.initializer.clone()),
        ir::CreateOp::AnimationString(a) => strip_in_binding_expr(&mut a.expression),
        ir::CreateOp::Animation(a) => a.handler_ops.for_each_mut(strip_in_update_op),
        ir::CreateOp::AnimationListener(l) => l.handler_ops.for_each_mut(strip_in_update_op),
        ir::CreateOp::Listener(l) => l.handler_ops.for_each_mut(strip_in_update_op),
        ir::CreateOp::TwoWayListener(l) => l.handler_ops.for_each_mut(strip_in_update_op),
        ir::CreateOp::ExtractedAttribute(attr) => {
            if let Some(expr) = &mut attr.expression {
                *expr = strip_in_expr(expr.clone());
            }
            if let Some(tv) = &mut attr.trusted_value_fn {
                *tv = strip_in_expr(tv.clone());
            }
        }
        ir::CreateOp::RepeaterCreate(rep) => {
            if let Some(track_ops) = &mut rep.track_by_ops {
                track_ops.for_each_mut(strip_in_update_op);
            } else {
                rep.track = strip_in_expr(rep.track.clone());
            }
            if let Some(track_fn) = &mut rep.track_by_fn {
                *track_fn = strip_in_expr(track_fn.clone());
            }
        }
        ir::CreateOp::Defer(d) => {
            if let Some(lc) = &mut d.loading_config {
                *lc = strip_in_expr(lc.clone());
            }
            if let Some(pc) = &mut d.placeholder_config {
                *pc = strip_in_expr(pc.clone());
            }
            if let Some(rf) = &mut d.resolver_fn {
                *rf = strip_in_expr(rf.clone());
            }
        }
        ir::CreateOp::I18nMessage(msg) => {
            for (_, expr) in &mut msg.params {
                *expr = strip_in_expr(expr.clone());
            }
            for (_, expr) in &mut msg.postprocessing_params {
                *expr = strip_in_expr(expr.clone());
            }
        }
        ir::CreateOp::ForeignComponent(fc) => {
            for (_, expr) in &mut fc.props {
                *expr = strip_in_expr(expr.clone());
            }
        }
        _ => {}
    }
}

fn strip_in_update_op(op: &mut ir::UpdateOp) {
    match op {
        ir::UpdateOp::StyleProp(s) => strip_in_binding_expr(&mut s.expression),
        ir::UpdateOp::StyleMap(s) => strip_in_binding_expr(&mut s.expression),
        ir::UpdateOp::ClassProp(c) => c.expression = strip_in_expr(c.expression.clone()),
        ir::UpdateOp::ClassMap(c) => strip_in_binding_expr(&mut c.expression),
        ir::UpdateOp::AnimationBinding(a) => strip_in_binding_expr(&mut a.expression),
        ir::UpdateOp::Binding(b) => strip_in_binding_expr(&mut b.expression),
        ir::UpdateOp::Property(p) => {
            strip_in_binding_expr(&mut p.expression);
            if let Some(san) = &mut p.sanitizer {
                *san = strip_in_expr(san.clone());
            }
        }
        ir::UpdateOp::DomProperty(p) => {
            strip_in_binding_expr(&mut p.expression);
            if let Some(san) = &mut p.sanitizer {
                *san = strip_in_expr(san.clone());
            }
        }
        ir::UpdateOp::Attribute(a) => {
            strip_in_binding_expr(&mut a.expression);
            if let Some(san) = &mut a.sanitizer {
                *san = strip_in_expr(san.clone());
            }
        }
        ir::UpdateOp::TwoWayProperty(p) => {
            p.expression = strip_in_expr(p.expression.clone());
            if let Some(san) = &mut p.sanitizer {
                *san = strip_in_expr(san.clone());
            }
        }
        ir::UpdateOp::I18nExpression(e) => e.expression = strip_in_expr(e.expression.clone()),
        ir::UpdateOp::InterpolateText(t) => {
            for expr in &mut t.interpolation.expressions {
                *expr = strip_in_expr(expr.clone());
            }
        }
        ir::UpdateOp::Statement(s) => strip_in_statement(&mut s.statement),
        ir::UpdateOp::Variable(v) => v.initializer = strip_in_expr(v.initializer.clone()),
        ir::UpdateOp::Conditional(c) => {
            for cond in &mut c.conditions {
                if let Some(expr) = &mut cond.expr {
                    **expr = strip_in_expr((**expr).clone());
                }
            }
            if let Some(proc_expr) = &mut c.processed {
                *proc_expr = strip_in_expr(proc_expr.clone());
            }
            if let Some(ctx_val) = &mut c.context_value {
                *ctx_val = strip_in_expr(ctx_val.clone());
            }
        }
        ir::UpdateOp::Boundary(b) => {
            for cond in &mut b.conditions {
                if let Some(expr) = &mut cond.expr {
                    **expr = strip_in_expr((**expr).clone());
                }
            }
            if let Some(proc_expr) = &mut b.processed {
                *proc_expr = strip_in_expr(proc_expr.clone());
            }
        }
        ir::UpdateOp::Repeater(r) => r.collection = strip_in_expr(r.collection.clone()),
        ir::UpdateOp::DeferWhen(w) => w.expr = strip_in_expr(w.expr.clone()),
        ir::UpdateOp::StoreLet(s) => s.value = strip_in_expr(s.value.clone()),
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
                *expr = strip_in_expr(expr.clone());
            }
        }
        ir::BindingExpression::Expression(expr) => {
            *expr = strip_in_expr(expr.clone());
        }
    }
}

fn strip_in_statement(stmt: &mut o::Statement) {
    match stmt {
        o::Statement::Expression(s) => s.expr = strip_in_expr(s.expr.clone()),
        o::Statement::Return(s) => s.value = strip_in_expr(s.value.clone()),
        o::Statement::DeclareVar(s) => {
            if let Some(val) = &mut s.value {
                *val = strip_in_expr(val.clone());
            }
        }
        o::Statement::DeclareFunction(s) => {
            for inner in &mut s.statements {
                strip_in_statement(inner);
            }
        }
        o::Statement::If(s) => {
            s.condition = strip_in_expr(s.condition.clone());
            for case_stmt in &mut s.true_case {
                strip_in_statement(case_stmt);
            }
            for case_stmt in &mut s.false_case {
                strip_in_statement(case_stmt);
            }
        }
    }
}

fn strip_in_expr(expr: o::Expression) -> o::Expression {
    let mut next_id = 0usize;
    let mut required = HashSet::new();
    collect_required_parens(&expr, &mut next_id, &mut required);

    let mut cur_id = 0usize;
    rewrite_parens(expr, &mut cur_id, &required)
}

/// Walks `expr` in post-order, returning `Some(paren_id)` if `expr` itself is a
/// `ParenthesizedExpr`, and recording required `paren_id`s in `required` prior to any stripping.
fn collect_required_parens(
    expr: &o::Expression,
    next_id: &mut usize,
    required: &mut HashSet<usize>,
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

fn collect_in_statement(stmt: &o::Statement, next_id: &mut usize, required: &mut HashSet<usize>) {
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
    required: &mut HashSet<usize>,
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
    required: &HashSet<usize>,
) -> o::Expression {
    if let Some(ir_expr) = ir::as_ir_expression(&expr) {
        let mut updated = ir_expr.clone();
        rewrite_in_ir_expr(&mut updated, cur_id, required);
        return updated.into_expr();
    }

    match &mut expr {
        o::Expression::BinaryOperator(b) => {
            *b.lhs = rewrite_parens((*b.lhs).clone(), cur_id, required);
            *b.rhs = rewrite_parens((*b.rhs).clone(), cur_id, required);
        }
        o::Expression::UnaryOperator(u) => {
            *u.expr = rewrite_parens((*u.expr).clone(), cur_id, required);
        }
        o::Expression::ReadProp(p) => {
            *p.receiver = rewrite_parens((*p.receiver).clone(), cur_id, required);
        }
        o::Expression::ReadKey(k) => {
            *k.receiver = rewrite_parens((*k.receiver).clone(), cur_id, required);
            *k.index = rewrite_parens((*k.index).clone(), cur_id, required);
        }
        o::Expression::WriteVar(w) => {
            *w.value = rewrite_parens((*w.value).clone(), cur_id, required);
        }
        o::Expression::WriteProp(w) => {
            *w.receiver = rewrite_parens((*w.receiver).clone(), cur_id, required);
            *w.value = rewrite_parens((*w.value).clone(), cur_id, required);
        }
        o::Expression::WriteKey(w) => {
            *w.receiver = rewrite_parens((*w.receiver).clone(), cur_id, required);
            *w.index = rewrite_parens((*w.index).clone(), cur_id, required);
            *w.value = rewrite_parens((*w.value).clone(), cur_id, required);
        }
        o::Expression::InvokeFunction(call) => {
            *call.fn_expr = rewrite_parens((*call.fn_expr).clone(), cur_id, required);
            for arg in &mut call.args {
                *arg = rewrite_parens(arg.clone(), cur_id, required);
            }
        }
        o::Expression::Instantiate(inst) => {
            *inst.class_expr = rewrite_parens((*inst.class_expr).clone(), cur_id, required);
            for arg in &mut inst.args {
                *arg = rewrite_parens(arg.clone(), cur_id, required);
            }
        }
        o::Expression::LiteralArray(arr) => {
            for entry in &mut arr.entries {
                *entry = rewrite_parens(entry.clone(), cur_id, required);
            }
        }
        o::Expression::LiteralMap(map) => {
            for entry in &mut map.entries {
                match entry {
                    o::LiteralMapEntry::Spread(s) => {
                        s.expression = rewrite_parens(s.expression.clone(), cur_id, required);
                    }
                    o::LiteralMapEntry::Property(p) => {
                        p.value = rewrite_parens(p.value.clone(), cur_id, required);
                    }
                }
            }
        }
        o::Expression::Conditional(c) => {
            *c.condition = rewrite_parens((*c.condition).clone(), cur_id, required);
            *c.true_case = rewrite_parens((*c.true_case).clone(), cur_id, required);
            if let Some(fc) = &mut c.false_case {
                **fc = rewrite_parens((**fc).clone(), cur_id, required);
            }
        }
        o::Expression::Typeof(t) => {
            *t.expr = rewrite_parens((*t.expr).clone(), cur_id, required);
        }
        o::Expression::Void(v) => {
            *v.expr = rewrite_parens((*v.expr).clone(), cur_id, required);
        }
        o::Expression::Localized(loc) => {
            for e in &mut loc.expressions {
                *e = rewrite_parens(e.clone(), cur_id, required);
            }
        }
        o::Expression::Not(n) => {
            *n.condition = rewrite_parens((*n.condition).clone(), cur_id, required);
        }
        o::Expression::TaggedTemplateLiteral(t) => {
            *t.tag = rewrite_parens((*t.tag).clone(), cur_id, required);
            for e in &mut t.template.expressions {
                *e = rewrite_parens(e.clone(), cur_id, required);
            }
        }
        o::Expression::ArrowFunction(arrow) => match &mut arrow.body {
            o::ArrowFunctionBody::Statements(stmts) => {
                for stmt in stmts {
                    rewrite_in_statement(stmt, cur_id, required);
                }
            }
            o::ArrowFunctionBody::Expr(body) => {
                **body = rewrite_parens((**body).clone(), cur_id, required);
            }
        },
        o::Expression::TemplateLiteral(tpl) => {
            for e in &mut tpl.expressions {
                *e = rewrite_parens(e.clone(), cur_id, required);
            }
        }
        o::Expression::Parenthesized(p) => {
            let inner = rewrite_parens((*p.expr).clone(), cur_id, required);
            let id = *cur_id;
            *cur_id += 1;
            if required.contains(&id) {
                *p.expr = inner;
                return expr;
            }
            return inner;
        }
        o::Expression::SpreadElement(s) => {
            *s.expression = rewrite_parens((*s.expression).clone(), cur_id, required);
        }
        o::Expression::Comma(c) => {
            for part in &mut c.parts {
                *part = rewrite_parens(part.clone(), cur_id, required);
            }
        }
        o::Expression::DynamicImport(d) => {
            if let o::DynamicImportUrl::Expr(url_expr) = &mut d.url {
                **url_expr = rewrite_parens((**url_expr).clone(), cur_id, required);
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

fn rewrite_in_statement(stmt: &mut o::Statement, cur_id: &mut usize, required: &HashSet<usize>) {
    match stmt {
        o::Statement::Expression(s) => s.expr = rewrite_parens(s.expr.clone(), cur_id, required),
        o::Statement::Return(s) => s.value = rewrite_parens(s.value.clone(), cur_id, required),
        o::Statement::DeclareVar(s) => {
            if let Some(val) = &mut s.value {
                *val = rewrite_parens(val.clone(), cur_id, required);
            }
        }
        o::Statement::DeclareFunction(s) => {
            for inner in &mut s.statements {
                rewrite_in_statement(inner, cur_id, required);
            }
        }
        o::Statement::If(s) => {
            s.condition = rewrite_parens(s.condition.clone(), cur_id, required);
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
    required: &HashSet<usize>,
) {
    match ir_expr {
        ir::IrExpression::StoreLet(e) => {
            *e.value = rewrite_parens((*e.value).clone(), cur_id, required);
        }
        ir::IrExpression::RestoreView(e) => {
            if let ir::RestoreViewTarget::Dynamic(expr) = &mut e.view {
                **expr = rewrite_parens((**expr).clone(), cur_id, required);
            }
        }
        ir::IrExpression::ResetView(e) => {
            *e.expr = rewrite_parens((*e.expr).clone(), cur_id, required);
        }
        ir::IrExpression::TwoWayBindingSet(e) => {
            *e.target = rewrite_parens((*e.target).clone(), cur_id, required);
            *e.value = rewrite_parens((*e.value).clone(), cur_id, required);
        }
        ir::IrExpression::PureFunction(e) => {
            if let Some(body) = &mut e.body {
                **body = rewrite_parens((**body).clone(), cur_id, required);
            } else if let Some(fn_ref) = &mut e.fn_ref {
                **fn_ref = rewrite_parens((**fn_ref).clone(), cur_id, required);
            }
            for arg in &mut e.args {
                *arg = rewrite_parens(arg.clone(), cur_id, required);
            }
        }
        ir::IrExpression::PipeBinding(e) => {
            for arg in &mut e.args {
                *arg = rewrite_parens(arg.clone(), cur_id, required);
            }
        }
        ir::IrExpression::PipeBindingVariadic(e) => {
            *e.args = rewrite_parens((*e.args).clone(), cur_id, required);
        }
        ir::IrExpression::SafePropertyRead(e) => {
            *e.receiver = rewrite_parens((*e.receiver).clone(), cur_id, required);
        }
        ir::IrExpression::SafeKeyedRead(e) => {
            *e.receiver = rewrite_parens((*e.receiver).clone(), cur_id, required);
            *e.index = rewrite_parens((*e.index).clone(), cur_id, required);
        }
        ir::IrExpression::SafeNavigationMigration(e) => {
            *e.expr = rewrite_parens((*e.expr).clone(), cur_id, required);
        }
        ir::IrExpression::SafeTernary(e) => {
            *e.guard = rewrite_parens((*e.guard).clone(), cur_id, required);
            *e.expr = rewrite_parens((*e.expr).clone(), cur_id, required);
        }
        ir::IrExpression::AssignTemporary(e) => {
            *e.expr = rewrite_parens((*e.expr).clone(), cur_id, required);
        }
        ir::IrExpression::ConditionalCase(e) => {
            if let Some(case_expr) = &mut e.expr {
                **case_expr = rewrite_parens((**case_expr).clone(), cur_id, required);
            }
        }
        ir::IrExpression::ConstCollected(e) => {
            *e.expr = rewrite_parens((*e.expr).clone(), cur_id, required);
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
    required: &mut HashSet<usize>,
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
    required: &mut HashSet<usize>,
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
    required: &mut HashSet<usize>,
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
    required: &mut HashSet<usize>,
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
    required: &mut HashSet<usize>,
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
