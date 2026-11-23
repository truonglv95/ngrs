//! Port of `@angular/compiler/src/template/pipeline/src/phases/var_counting.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/var_counting.ts`

use std::collections::HashMap;

use crate::output::output_ast as o;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::{
    AnyOpRef, CompilationJob, CompilationJobKind,
};

/// Counts the number of variable slots (`vars`) used within each view, assigns `varOffset` on
/// expressions implementing [`ir::UsesVarOffsetTrait`], stores `vars` on each unit, and propagates
/// `vars` to embedded-view template creation ops.
pub fn count_variables(job: &mut (impl CompilationJob + ?Sized)) {
    let is_tmpl = job.kind() == CompilationJobKind::Tmpl;
    let mut view_vars: HashMap<ir::XrefId, usize> = HashMap::new();

    for unit in job.units_mut() {
        let mut var_count = 0usize;

        for op in unit.iter_ops() {
            match op {
                AnyOpRef::Create(create_op) if ir::has_consumes_vars_trait_create_op(create_op) => {
                    var_count += vars_used_by_create_op(create_op);
                }
                AnyOpRef::Update(update_op) if ir::has_consumes_vars_trait_update_op(update_op) => {
                    var_count += vars_used_by_update_op(update_op);
                }
                _ => {}
            }
        }

        let mut arrow_var_offsets: Vec<usize> = Vec::new();
        {
            let mut first_pass = |expr: o::Expression, _flags: ir::VisitorContextFlag| {
                let Some(ir_expr) = ir::as_ir_expression(&expr) else {
                    return expr;
                };
                if matches!(ir_expr, ir::IrExpression::PureFunction(_)) {
                    return expr;
                }

                let mut updated = ir_expr.clone();
                let mut modified = false;
                if let Some(uses_offset) = updated.as_uses_var_offset_mut() {
                    uses_offset.set_var_offset(Some(var_count));
                    if matches!(updated, ir::IrExpression::ArrowFunction(_)) {
                        arrow_var_offsets.push(var_count);
                    }
                    modified = true;
                }
                if ir::has_consumes_vars_trait_ir_expr(&updated) {
                    var_count += vars_used_by_ir_expression(&updated);
                }
                if modified {
                    updated.into_expr()
                } else {
                    expr
                }
            };

            unit.create_mut().for_each_mut(|create_op| {
                ir::transform_expressions_in_create_op(
                    create_op,
                    &mut first_pass,
                    ir::VisitorContextFlag::None,
                );
            });
            unit.update_mut().for_each_mut(|update_op| {
                ir::transform_expressions_in_update_op(
                    update_op,
                    &mut first_pass,
                    ir::VisitorContextFlag::None,
                );
            });
        }

        if !arrow_var_offsets.is_empty() {
            for (func, offset) in unit.functions_mut().iter_mut().zip(arrow_var_offsets) {
                func.var_offset = Some(offset);
            }
        }

        {
            let mut second_pass = |expr: o::Expression, _flags: ir::VisitorContextFlag| {
                let Some(ir::IrExpression::PureFunction(pf)) = ir::as_ir_expression(&expr) else {
                    return expr;
                };
                let mut updated = pf.clone();
                updated.var_offset = Some(var_count);
                var_count += 1 + updated.args.len();
                updated.into_expr()
            };

            unit.create_mut().for_each_mut(|create_op| {
                ir::transform_expressions_in_create_op(
                    create_op,
                    &mut second_pass,
                    ir::VisitorContextFlag::None,
                );
            });
            unit.update_mut().for_each_mut(|update_op| {
                ir::transform_expressions_in_update_op(
                    update_op,
                    &mut second_pass,
                    ir::VisitorContextFlag::None,
                );
            });
        }

        unit.set_vars(Some(var_count));
        view_vars.insert(unit.xref(), var_count);
    }

    if is_tmpl {
        for unit in job.units_mut() {
            unit.create_mut().for_each_mut(|op| match op {
                ir::CreateOp::Template(tpl) => {
                    tpl.vars = view_vars.get(&tpl.xref).copied();
                }
                ir::CreateOp::RepeaterCreate(rep) => {
                    rep.vars = view_vars.get(&rep.xref).copied();
                }
                ir::CreateOp::ConditionalCreate(cond) => {
                    cond.vars = view_vars.get(&cond.xref).copied();
                }
                ir::CreateOp::ConditionalBranchCreate(branch) => {
                    branch.vars = view_vars.get(&branch.xref).copied();
                }
                _ => {}
            });
        }
    }
}

fn vars_used_by_create_op(op: &ir::CreateOp) -> usize {
    match op {
        ir::CreateOp::RepeaterCreate(rep) => usize::from(rep.empty_view.is_some()),
        other => panic!("Unhandled create op: {:?}", ir::Op::kind(other)),
    }
}

fn vars_used_by_update_op(op: &ir::UpdateOp) -> usize {
    match op {
        ir::UpdateOp::Attribute(a) => {
            let mut slots = 1;
            if let ir::BindingExpression::Interpolation(interp) = &a.expression
                && !is_singleton_interpolation(interp)
            {
                slots += interp.expressions.len();
            }
            slots
        }
        ir::UpdateOp::Property(ir::PropertyOp { expression, .. })
        | ir::UpdateOp::DomProperty(ir::DomPropertyOp { expression, .. }) => {
            let mut slots = 1;
            if let ir::BindingExpression::Interpolation(interp) = expression {
                slots += interp.expressions.len();
            }
            slots
        }
        ir::UpdateOp::Control(_) | ir::UpdateOp::ClassProp(_) => 2,
        ir::UpdateOp::StyleProp(ir::StylePropOp { expression, .. })
        | ir::UpdateOp::StyleMap(ir::StyleMapOp { expression, .. })
        | ir::UpdateOp::ClassMap(ir::ClassMapOp { expression, .. }) => {
            let mut slots = 2;
            if let ir::BindingExpression::Interpolation(interp) = expression {
                slots += interp.expressions.len();
            }
            slots
        }
        ir::UpdateOp::InterpolateText(t) => t.interpolation.expressions.len(),
        ir::UpdateOp::TwoWayProperty(_)
        | ir::UpdateOp::I18nExpression(_)
        | ir::UpdateOp::Conditional(_)
        | ir::UpdateOp::Boundary(_)
        | ir::UpdateOp::DeferWhen(_)
        | ir::UpdateOp::StoreLet(_) => 1,
        other => panic!("Unhandled update op: {:?}", ir::Op::kind(other)),
    }
}

fn vars_used_by_ir_expression(expr: &ir::IrExpression) -> usize {
    match expr {
        ir::IrExpression::PureFunction(pf) => 1 + pf.args.len(),
        ir::IrExpression::PipeBinding(pb) => 1 + pb.args.len(),
        ir::IrExpression::PipeBindingVariadic(pbv) => 1 + pbv.num_args,
        ir::IrExpression::StoreLet(_) | ir::IrExpression::ArrowFunction(_) => 1,
        other => panic!(
            "AssertionError: unhandled ConsumesVarsTrait expression {:?}",
            other.kind()
        ),
    }
}

fn is_singleton_interpolation(expr: &ir::Interpolation) -> bool {
    expr.expressions.len() == 1
        && expr.strings.len() == 2
        && expr.strings[0].is_empty()
        && expr.strings[1].is_empty()
}
