//! Port of `@angular/compiler/src/template/pipeline/src/phases/variable_optimization.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/variable_optimization.ts`

use indexmap::IndexMap;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use smallvec::SmallVec;

use crate::output::output_ast as o;
use crate::render3::view::util::CONTEXT_NAME;
use crate::template::pipeline::ir;
use crate::template::pipeline::ir::Op as _;
use crate::template::pipeline::src::compilation::CompilationJob;

const FENCE_NONE: u8 = 0b000;
const FENCE_VIEW_CONTEXT_READ: u8 = 0b001;
const FENCE_VIEW_CONTEXT_WRITE: u8 = 0b010;
const FENCE_SIDE_EFFECTFUL: u8 = 0b100;

#[derive(Clone, Default)]
struct OpInfo {
    variables_used: SmallVec<[ir::XrefId; 4]>,
    fences: u8,
}

impl OpInfo {
    #[inline]
    fn insert_used(&mut self, xref: ir::XrefId) {
        if !self.variables_used.contains(&xref) {
            self.variables_used.push(xref);
        }
    }

    #[inline]
    fn remove_used(&mut self, xref: ir::XrefId) {
        if let Some(pos) = self.variables_used.iter().position(|&x| x == xref) {
            self.variables_used.swap_remove(pos);
        }
    }
}

type ExpressionPredicate = fn(ir::VisitorContextFlag) -> bool;

fn skip_arrow_function_ops(flags: ir::VisitorContextFlag) -> bool {
    !flags.contains(ir::VisitorContextFlag::InArrowFunctionOperation)
}

/// Optimizes `VariableOp` declarations across all views and nested scopes by inlining
/// `AlwaysInline` variables, pruning unused variables (retaining side-effectful initializers as
/// statements), inlining single-use variables when fence-safe, and eliding redundant
/// `restoreView`/`resetView` pairs.
pub fn optimize_variables(job: &mut (impl CompilationJob + ?Sized)) {
    for unit in job.units_mut() {
        inline_always_inline_create(unit.create_mut());
        inline_always_inline_update(unit.update_mut());

        let has_unit_functions = !unit.functions().is_empty();
        if has_unit_functions {
            for func in unit.functions_mut() {
                inline_always_inline_update(&mut func.ops);
                optimize_variables_in_update_list(&mut func.ops, None);
                optimize_save_restore_view(&mut func.ops);
            }

            // Keep any value-cloned `IrExpression::ArrowFunction` nodes inside `create` / `update`
            // optimized in the same way as `unit.functions`.
            optimize_inline_arrow_functions_in_create(unit.create_mut());
            optimize_inline_arrow_functions_in_update(unit.update_mut());
        }

        unit.create_mut().for_each_mut(|op| match op {
            ir::CreateOp::Listener(l) => {
                inline_always_inline_update(&mut l.handler_ops);
                optimize_variables_in_update_list(
                    &mut l.handler_ops,
                    Some(skip_arrow_function_ops),
                );
                optimize_save_restore_view(&mut l.handler_ops);
            }
            ir::CreateOp::Animation(a) => {
                inline_always_inline_update(&mut a.handler_ops);
                optimize_variables_in_update_list(
                    &mut a.handler_ops,
                    Some(skip_arrow_function_ops),
                );
                optimize_save_restore_view(&mut a.handler_ops);
            }
            ir::CreateOp::AnimationListener(l) => {
                inline_always_inline_update(&mut l.handler_ops);
                optimize_variables_in_update_list(
                    &mut l.handler_ops,
                    Some(skip_arrow_function_ops),
                );
                optimize_save_restore_view(&mut l.handler_ops);
            }
            ir::CreateOp::TwoWayListener(l) => {
                inline_always_inline_update(&mut l.handler_ops);
                optimize_variables_in_update_list(
                    &mut l.handler_ops,
                    Some(skip_arrow_function_ops),
                );
                optimize_save_restore_view(&mut l.handler_ops);
            }
            ir::CreateOp::RepeaterCreate(rep) => {
                if let Some(track_ops) = &mut rep.track_by_ops {
                    inline_always_inline_update(track_ops);
                    optimize_variables_in_update_list(track_ops, Some(skip_arrow_function_ops));
                }
            }
            _ => {}
        });

        optimize_variables_in_create_list(unit.create_mut(), Some(skip_arrow_function_ops));
        optimize_variables_in_update_list(unit.update_mut(), Some(skip_arrow_function_ops));
    }
}

fn optimize_inline_arrow_functions_in_create(ops: &mut ir::OpList<ir::CreateOp>) {
    ops.for_each_mut(|op| {
        if !matches!(
            op,
            ir::CreateOp::Animation(_)
                | ir::CreateOp::AnimationListener(_)
                | ir::CreateOp::Listener(_)
                | ir::CreateOp::TwoWayListener(_)
        ) {
            ir::transform_expressions_in_create_op(
                op,
                &mut |mut expr, _flags| {
                    if let Some(ir::IrExpression::ArrowFunction(arrow)) =
                        ir::as_ir_expression_mut(&mut expr)
                    {
                        inline_always_inline_update(&mut arrow.ops);
                        optimize_variables_in_update_list(&mut arrow.ops, None);
                        optimize_save_restore_view(&mut arrow.ops);
                    }
                    expr
                },
                ir::VisitorContextFlag::None,
            );
        }
    });
}

fn optimize_inline_arrow_functions_in_update(ops: &mut ir::OpList<ir::UpdateOp>) {
    ops.for_each_mut(|op| {
        ir::transform_expressions_in_update_op(
            op,
            &mut |mut expr, _flags| {
                if let Some(ir::IrExpression::ArrowFunction(arrow)) =
                    ir::as_ir_expression_mut(&mut expr)
                {
                    inline_always_inline_update(&mut arrow.ops);
                    optimize_variables_in_update_list(&mut arrow.ops, None);
                    optimize_save_restore_view(&mut arrow.ops);
                }
                expr
            },
            ir::VisitorContextFlag::None,
        );
    });
}

fn inline_always_inline_create(ops: &mut ir::OpList<ir::CreateOp>) {
    if !ops.iter().any(|op| {
        matches!(
            op,
            ir::CreateOp::Variable(v) if v.flags.contains(ir::VariableFlags::AlwaysInline)
        )
    }) {
        return;
    }
    let mut vars: IndexMap<ir::XrefId, (ir::OpId, o::Expression), FxBuildHasher> =
        IndexMap::with_hasher(FxBuildHasher);
    let ids = ops.ids();

    for op_id in ids {
        if !vars.is_empty() {
            ir::transform_expressions_in_create_op(
                &mut ops[op_id],
                &mut |expr, _flags| {
                    if let Some(ir::IrExpression::ReadVariable(rv)) = ir::as_ir_expression(&expr)
                        && let Some((_, init)) = vars.get(&rv.xref)
                    {
                        return init.clone();
                    }
                    expr
                },
                ir::VisitorContextFlag::None,
            );
        }

        if let ir::CreateOp::Variable(v) = &ops[op_id]
            && v.flags.contains(ir::VariableFlags::AlwaysInline)
        {
            ir::visit_expressions_in_create_op(&ops[op_id], |expr, _flags| {
                if let Some(ir_expr) = ir::as_ir_expression(expr)
                    && fences_for_ir_expression(ir_expr) != FENCE_NONE
                {
                    panic!("AssertionError: A context-sensitive variable was marked AlwaysInline");
                }
            });
            vars.insert(v.xref, (op_id, v.initializer.clone()));
        }
    }

    for (_, (op_id, _)) in vars {
        ops.remove(op_id);
    }
}

fn inline_always_inline_update(ops: &mut ir::OpList<ir::UpdateOp>) {
    if !ops.iter().any(|op| {
        matches!(
            op,
            ir::UpdateOp::Variable(v) if v.flags.contains(ir::VariableFlags::AlwaysInline)
        )
    }) {
        return;
    }
    let mut vars: IndexMap<ir::XrefId, (ir::OpId, o::Expression), FxBuildHasher> =
        IndexMap::with_hasher(FxBuildHasher);
    let ids = ops.ids();

    for op_id in ids {
        if !vars.is_empty() {
            ir::transform_expressions_in_update_op(
                &mut ops[op_id],
                &mut |expr, _flags| {
                    if let Some(ir::IrExpression::ReadVariable(rv)) = ir::as_ir_expression(&expr)
                        && let Some((_, init)) = vars.get(&rv.xref)
                    {
                        return init.clone();
                    }
                    expr
                },
                ir::VisitorContextFlag::None,
            );
        }

        if let ir::UpdateOp::Variable(v) = &ops[op_id]
            && v.flags.contains(ir::VariableFlags::AlwaysInline)
        {
            ir::visit_expressions_in_update_op(&ops[op_id], |expr, _flags| {
                if let Some(ir_expr) = ir::as_ir_expression(expr)
                    && fences_for_ir_expression(ir_expr) != FENCE_NONE
                {
                    panic!("AssertionError: A context-sensitive variable was marked AlwaysInline");
                }
            });
            vars.insert(v.xref, (op_id, v.initializer.clone()));
        }
    }

    for (_, (op_id, _)) in vars {
        ops.remove(op_id);
    }
}

macro_rules! impl_optimize_variables_in_list {
    ($fn_name:ident, $op_ty:ident, $visit_fn:path, $transform_fn:path) => {
        fn $fn_name(ops: &mut ir::OpList<ir::$op_ty>, predicate: Option<ExpressionPredicate>) {
            if !ops.iter().any(|op| matches!(op, ir::$op_ty::Variable(_))) {
                return;
            }
            let mut var_decls: FxHashMap<ir::XrefId, ir::OpId> = FxHashMap::default();
            let mut var_usages: IndexMap<ir::XrefId, usize, FxBuildHasher> =
                IndexMap::with_hasher(FxBuildHasher);
            let mut var_remote_usages: FxHashSet<ir::XrefId> = FxHashSet::default();
            let mut op_map: Vec<OpInfo> = vec![OpInfo::default(); ops.nodes_len()];

            let ids = ops.ids();
            for &op_id in &ids {
                if let ir::$op_ty::Variable(v) = &ops[op_id] {
                    assert!(
                        !var_decls.contains_key(&v.xref) && !var_usages.contains_key(&v.xref),
                        "Should not see two declarations of the same variable: {}",
                        v.xref
                    );
                    var_decls.insert(v.xref, op_id);
                    var_usages.insert(v.xref, 0);
                }

                let mut info = OpInfo::default();
                $visit_fn(&ops[op_id], |expr, flags| {
                    let Some(ir_expr) = ir::as_ir_expression(expr) else {
                        return;
                    };
                    if let Some(pred) = predicate
                        && !pred(flags)
                    {
                        return;
                    }
                    if let ir::IrExpression::ReadVariable(rv) = ir_expr {
                        info.insert_used(rv.xref);
                        if let Some(count) = var_usages.get_mut(&rv.xref) {
                            *count += 1;
                            if flags.contains(ir::VisitorContextFlag::InChildOperation) {
                                var_remote_usages.insert(rv.xref);
                            }
                        }
                    } else if !flags.contains(ir::VisitorContextFlag::InChildOperation) {
                        info.fences |= fences_for_ir_expression(ir_expr);
                    }
                });
                op_map[op_id.index()] = info;
            }

            let mut context_is_used = false;
            for &op_id in ids.iter().rev() {
                let fences = op_map[op_id.index()].fences;

                let is_unused_var = matches!(
                    &ops[op_id],
                    ir::$op_ty::Variable(v) if var_usages.get(&v.xref).copied() == Some(0)
                );

                if is_unused_var {
                    let xref = match &ops[op_id] {
                        ir::$op_ty::Variable(v) => v.xref,
                        _ => unreachable!(),
                    };
                    if (context_is_used && (fences & FENCE_VIEW_CONTEXT_WRITE) != 0)
                        || (fences & FENCE_SIDE_EFFECTFUL) != 0
                    {
                        let initializer = match &mut ops[op_id] {
                            ir::$op_ty::Variable(v) => {
                                std::mem::replace(&mut v.initializer, o::NULL_EXPR)
                            }
                            _ => unreachable!(),
                        };
                        let stmt_op =
                            ir::$op_ty::from(ir::create_statement_op(initializer.to_stmt()));
                        ops[op_id] = stmt_op;
                    } else {
                        $visit_fn(&ops[op_id], |expr, _flags| {
                            if let Some(ir::IrExpression::ReadVariable(rv)) =
                                ir::as_ir_expression(expr)
                                && let Some(count) = var_usages.get_mut(&rv.xref)
                            {
                                assert!(
                                    *count > 0,
                                    "Inaccurate variable count: {} - found another read but count is already 0",
                                    rv.xref
                                );
                                *count -= 1;
                            }
                        });
                        ops.remove(op_id);
                        op_map[op_id.index()] = OpInfo::default();
                    }

                    var_decls.remove(&xref);
                    var_usages.shift_remove(&xref);
                    continue;
                }

                if (fences & FENCE_VIEW_CONTEXT_READ) != 0 {
                    context_is_used = true;
                }
            }

            let mut to_inline: Vec<ir::XrefId> = Vec::new();
            for (&id, &count) in &var_usages {
                let decl_id = var_decls[&id];
                let ir::$op_ty::Variable(decl) = &ops[decl_id] else {
                    unreachable!("var_decls must point to VariableOp");
                };
                let is_always_inline = decl.flags.contains(ir::VariableFlags::AlwaysInline);
                if count != 1 || is_always_inline {
                    continue;
                }
                if var_remote_usages.contains(&id) {
                    continue;
                }
                to_inline.push(id);
            }

            while let Some(candidate) = to_inline.pop() {
                let decl_id = var_decls[&candidate];
                let var_info = op_map[decl_id.index()].clone();
                if let ir::$op_ty::Variable(decl) = &ops[decl_id] {
                    assert!(
                        !decl.flags.contains(ir::VariableFlags::AlwaysInline),
                        "AssertionError: Found an 'AlwaysInline' variable after the always inlining pass."
                    );
                } else {
                    unreachable!("var_decls must point to VariableOp");
                }

                let mut cursor = ops.next_id(decl_id);
                while let Some(target_id) = cursor {
                    let target_fences = op_map[target_id.index()].fences;
                    let uses_candidate =
                        op_map[target_id.index()].variables_used.contains(&candidate);

                    if uses_candidate {
                        let target_kind = ops[target_id].kind();
                        let allowed = match &ops[decl_id] {
                            ir::$op_ty::Variable(decl) => {
                                allow_conservative_inlining(decl, target_kind)
                            }
                            _ => unreachable!(),
                        };
                        if !allowed {
                            break;
                        }

                        let initializer = match &ops[decl_id] {
                            ir::$op_ty::Variable(decl) => decl.initializer.clone(),
                            _ => unreachable!(),
                        };

                        let mut inlined = false;
                        let mut inlining_allowed = true;
                        let mut opt_init = Some(initializer);

                        $transform_fn(
                            &mut ops[target_id],
                            &mut |expr, flags| {
                                let Some(ir_expr) = ir::as_ir_expression(&expr) else {
                                    return expr;
                                };
                                if inlined || !inlining_allowed {
                                    return expr;
                                };
                                if flags.contains(ir::VisitorContextFlag::InChildOperation)
                                    && (var_info.fences & FENCE_VIEW_CONTEXT_READ) != 0
                                {
                                    return expr;
                                }

                                match ir_expr {
                                    ir::IrExpression::ReadVariable(rv) => {
                                        if rv.xref == candidate {
                                            inlined = true;
                                            return opt_init.take().unwrap();
                                        }
                                    }
                                    other => {
                                        let expr_fences = fences_for_ir_expression(other);
                                        inlining_allowed = inlining_allowed
                                            && safe_to_inline_past_fences(
                                                expr_fences,
                                                var_info.fences,
                                            );
                                    }
                                }
                                expr
                            },
                            ir::VisitorContextFlag::None,
                        );

                        if inlined {
                            let updated_target_info = &mut op_map[target_id.index()];
                            updated_target_info.remove_used(candidate);
                            for &v_xref in &var_info.variables_used {
                                updated_target_info.insert_used(v_xref);
                            }
                            updated_target_info.fences |= var_info.fences;

                            var_decls.remove(&candidate);
                            var_usages.shift_remove(&candidate);
                            op_map[decl_id.index()] = OpInfo::default();
                            ops.remove(decl_id);
                        }

                        break;
                    }

                    if !safe_to_inline_past_fences(target_fences, var_info.fences) {
                        break;
                    }

                    cursor = ops.next_id(target_id);
                }
            }
        }
    };
}

impl_optimize_variables_in_list!(
    optimize_variables_in_create_list,
    CreateOp,
    ir::visit_expressions_in_create_op,
    ir::transform_expressions_in_create_op
);

impl_optimize_variables_in_list!(
    optimize_variables_in_update_list,
    UpdateOp,
    ir::visit_expressions_in_update_op,
    ir::transform_expressions_in_update_op
);

fn fences_for_ir_expression(expr: &ir::IrExpression) -> u8 {
    match expr {
        ir::IrExpression::NextContext(_) => FENCE_VIEW_CONTEXT_READ | FENCE_VIEW_CONTEXT_WRITE,
        ir::IrExpression::RestoreView(_) => {
            FENCE_VIEW_CONTEXT_READ | FENCE_VIEW_CONTEXT_WRITE | FENCE_SIDE_EFFECTFUL
        }
        ir::IrExpression::StoreLet(_) => FENCE_SIDE_EFFECTFUL,
        ir::IrExpression::Reference(_) | ir::IrExpression::ContextLetReference(_) => {
            FENCE_VIEW_CONTEXT_READ
        }
        _ => FENCE_NONE,
    }
}

fn safe_to_inline_past_fences(fences: u8, decl_fences: u8) -> bool {
    if (fences & FENCE_VIEW_CONTEXT_WRITE) != 0 {
        if (decl_fences & FENCE_VIEW_CONTEXT_READ) != 0 {
            return false;
        }
    } else if (fences & FENCE_VIEW_CONTEXT_READ) != 0
        && (decl_fences & FENCE_VIEW_CONTEXT_WRITE) != 0
    {
        return false;
    }
    true
}

fn allow_conservative_inlining(decl: &ir::VariableOp, target_kind: ir::OpKind) -> bool {
    match &decl.variable {
        ir::SemanticVariable::Identifier(_) => {
            matches!(&decl.initializer, o::Expression::ReadVar(v) if v.name == CONTEXT_NAME)
        }
        ir::SemanticVariable::Context(_) => target_kind == ir::OpKind::Variable,
        _ => true,
    }
}

fn optimize_save_restore_view(ops: &mut ir::OpList<ir::UpdateOp>) {
    let (Some(head_id), Some(tail_id)) = (ops.first_id(), ops.last_id()) else {
        return;
    };
    if ops.next_id(head_id) != Some(tail_id) {
        return;
    }

    let is_head_restore = matches!(
        &ops[head_id],
        ir::UpdateOp::Statement(s)
            if matches!(
                &s.statement,
                o::Statement::Expression(es)
                    if matches!(ir::as_ir_expression(&es.expr), Some(ir::IrExpression::RestoreView(_)))
            )
    );
    if !is_head_restore {
        return;
    }

    let reset_inner = match &ops[tail_id] {
        ir::UpdateOp::Statement(s) => match &s.statement {
            o::Statement::Return(rs) => match ir::as_ir_expression(&rs.value) {
                Some(ir::IrExpression::ResetView(rv)) => Some((*rv.expr).clone()),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    };

    if let Some(inner_expr) = reset_inner {
        ops.remove(head_id);
        if let ir::UpdateOp::Statement(s) = &mut ops[tail_id]
            && let o::Statement::Return(rs) = &mut s.statement
        {
            rs.value = inner_expr;
        }
    }
}
