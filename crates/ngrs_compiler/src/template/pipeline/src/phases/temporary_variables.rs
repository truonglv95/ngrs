//! Port of `@angular/compiler/src/template/pipeline/src/phases/temporary_variables.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/temporary_variables.ts`

use indexmap::{IndexMap, IndexSet};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::output::output_ast as o;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

/// Finds all assignments and usages of temporary variables, assigns reusable names (`tmp_X_Y`),
/// and prepends `DeclareVarStmt` declarations to the start of each operation list.
pub fn generate_temporary_variables(job: &mut (impl CompilationJob + ?Sized)) {
    for unit in job.units_mut() {
        let create_stmts = generate_temporaries_for_create_list(unit.create_mut());
        if !create_stmts.is_empty() {
            unit.create_mut()
                .prepend(create_stmts.into_iter().map(ir::CreateOp::from));
        }

        let update_stmts = generate_temporaries_for_update_list(unit.update_mut());
        if !update_stmts.is_empty() {
            unit.update_mut()
                .prepend(update_stmts.into_iter().map(ir::UpdateOp::from));
        }

        for func in unit.functions_mut() {
            let fn_stmts = generate_temporaries_for_update_list(&mut func.ops);
            if !fn_stmts.is_empty() {
                func.ops
                    .prepend(fn_stmts.into_iter().map(ir::UpdateOp::from));
            }
        }
    }
}

fn generate_temporaries_for_create_list(ops: &mut ir::OpList<ir::CreateOp>) -> Vec<ir::StatementOp> {
    let mut op_count = 0usize;
    let mut generated_statements: Vec<ir::StatementOp> = Vec::new();
    let mut total_reads: FxHashMap<ir::XrefId, usize> = FxHashMap::default();
    let mut assigned: FxHashSet<ir::XrefId> = FxHashSet::default();
    let mut defs: IndexMap<ir::XrefId, String> = IndexMap::new();
    let mut seen_reads: FxHashMap<ir::XrefId, usize> = FxHashMap::default();

    ops.for_each_mut(|op| {
        total_reads.clear();
        let mut has_temp_or_arrow = false;
        ir::visit_expressions_in_create_op(op, |expr, flag| {
            let Some(ir_expr) = ir::as_ir_expression(expr) else {
                return;
            };
            if matches!(ir_expr, ir::IrExpression::ArrowFunction(_)) {
                has_temp_or_arrow = true;
            }
            if flag.contains(ir::VisitorContextFlag::InChildOperation) {
                return;
            }
            match ir_expr {
                ir::IrExpression::ReadTemporary(rt) => {
                    has_temp_or_arrow = true;
                    *total_reads.entry(rt.xref).or_insert(0) += 1;
                }
                ir::IrExpression::AssignTemporary(_) => {
                    has_temp_or_arrow = true;
                }
                _ => {}
            }
        });

        if has_temp_or_arrow {
            let mut count = 0isize;
            assigned.clear();
            defs.clear();
            seen_reads.clear();

            ir::transform_expressions_in_create_op(
                op,
                &mut |mut expr, flag| {
                    if let Some(ir::IrExpression::ArrowFunction(arrow)) =
                        ir::as_ir_expression_mut(&mut expr)
                    {
                        let fn_stmts = generate_temporaries_for_update_list(&mut arrow.ops);
                        if !fn_stmts.is_empty() {
                            arrow
                                .ops
                                .prepend(fn_stmts.into_iter().map(ir::UpdateOp::from));
                        }
                        return expr;
                    }
                    if flag.contains(ir::VisitorContextFlag::InChildOperation) {
                        return expr;
                    }
                    assign_temp_in_expr(
                        expr,
                        op_count,
                        &mut count,
                        &mut assigned,
                        &mut defs,
                        &total_reads,
                        &mut seen_reads,
                    )
                },
                ir::VisitorContextFlag::None,
            );

            if !defs.is_empty() {
                let unique_names: IndexSet<String> = defs.drain(..).map(|(_, v)| v).collect();
                for name in unique_names {
                    generated_statements.push(ir::create_statement_op(o::Statement::DeclareVar(
                        o::DeclareVarStmt::new(
                            name,
                            None,
                            None,
                            o::StmtModifier::None,
                            None,
                            Vec::new(),
                        ),
                    )));
                }
            }
        }
        op_count += 1;

        match op {
            ir::CreateOp::Listener(l) => {
                let stmts = generate_temporaries_for_update_list(&mut l.handler_ops);
                if !stmts.is_empty() {
                    l.handler_ops
                        .prepend(stmts.into_iter().map(ir::UpdateOp::from));
                }
            }
            ir::CreateOp::Animation(a) => {
                let stmts = generate_temporaries_for_update_list(&mut a.handler_ops);
                if !stmts.is_empty() {
                    a.handler_ops
                        .prepend(stmts.into_iter().map(ir::UpdateOp::from));
                }
            }
            ir::CreateOp::AnimationListener(l) => {
                let stmts = generate_temporaries_for_update_list(&mut l.handler_ops);
                if !stmts.is_empty() {
                    l.handler_ops
                        .prepend(stmts.into_iter().map(ir::UpdateOp::from));
                }
            }
            ir::CreateOp::TwoWayListener(l) => {
                let stmts = generate_temporaries_for_update_list(&mut l.handler_ops);
                if !stmts.is_empty() {
                    l.handler_ops
                        .prepend(stmts.into_iter().map(ir::UpdateOp::from));
                }
            }
            ir::CreateOp::RepeaterCreate(rep) => {
                if let Some(track_ops) = &mut rep.track_by_ops {
                    let stmts = generate_temporaries_for_update_list(track_ops);
                    if !stmts.is_empty() {
                        track_ops.prepend(stmts.into_iter().map(ir::UpdateOp::from));
                    }
                }
            }
            _ => {}
        }
    });

    generated_statements
}

fn generate_temporaries_for_update_list(ops: &mut ir::OpList<ir::UpdateOp>) -> Vec<ir::StatementOp> {
    let mut op_count = 0usize;
    let mut generated_statements: Vec<ir::StatementOp> = Vec::new();
    let mut total_reads: FxHashMap<ir::XrefId, usize> = FxHashMap::default();
    let mut assigned: FxHashSet<ir::XrefId> = FxHashSet::default();
    let mut defs: IndexMap<ir::XrefId, String> = IndexMap::new();
    let mut seen_reads: FxHashMap<ir::XrefId, usize> = FxHashMap::default();

    ops.for_each_mut(|op| {
        total_reads.clear();
        let mut has_temp_or_arrow = false;
        ir::visit_expressions_in_update_op(op, |expr, flag| {
            let Some(ir_expr) = ir::as_ir_expression(expr) else {
                return;
            };
            if matches!(ir_expr, ir::IrExpression::ArrowFunction(_)) {
                has_temp_or_arrow = true;
            }
            if flag.contains(ir::VisitorContextFlag::InChildOperation) {
                return;
            }
            match ir_expr {
                ir::IrExpression::ReadTemporary(rt) => {
                    has_temp_or_arrow = true;
                    *total_reads.entry(rt.xref).or_insert(0) += 1;
                }
                ir::IrExpression::AssignTemporary(_) => {
                    has_temp_or_arrow = true;
                }
                _ => {}
            }
        });

        if has_temp_or_arrow {
            let mut count = 0isize;
            assigned.clear();
            defs.clear();
            seen_reads.clear();

            ir::transform_expressions_in_update_op(
                op,
                &mut |mut expr, flag| {
                    if let Some(ir::IrExpression::ArrowFunction(arrow)) =
                        ir::as_ir_expression_mut(&mut expr)
                    {
                        let fn_stmts = generate_temporaries_for_update_list(&mut arrow.ops);
                        if !fn_stmts.is_empty() {
                            arrow
                                .ops
                                .prepend(fn_stmts.into_iter().map(ir::UpdateOp::from));
                        }
                        return expr;
                    }
                    if flag.contains(ir::VisitorContextFlag::InChildOperation) {
                        return expr;
                    }
                    assign_temp_in_expr(
                        expr,
                        op_count,
                        &mut count,
                        &mut assigned,
                        &mut defs,
                        &total_reads,
                        &mut seen_reads,
                    )
                },
                ir::VisitorContextFlag::None,
            );

            if !defs.is_empty() {
                let unique_names: IndexSet<String> = defs.drain(..).map(|(_, v)| v).collect();
                for name in unique_names {
                    generated_statements.push(ir::create_statement_op(o::Statement::DeclareVar(
                        o::DeclareVarStmt::new(
                            name,
                            None,
                            None,
                            o::StmtModifier::None,
                            None,
                            Vec::new(),
                        ),
                    )));
                }
            }
        }
        op_count += 1;
    });

    generated_statements
}

#[allow(clippy::too_many_arguments)]
fn assign_temp_in_expr(
    mut expr: o::Expression,
    op_count: usize,
    count: &mut isize,
    assigned: &mut FxHashSet<ir::XrefId>,
    defs: &mut IndexMap<ir::XrefId, String>,
    total_reads: &FxHashMap<ir::XrefId, usize>,
    seen_reads: &mut FxHashMap<ir::XrefId, usize>,
) -> o::Expression {
    match ir::as_ir_expression_mut(&mut expr) {
        Some(ir::IrExpression::AssignTemporary(assign)) => {
            if !assigned.contains(&assign.xref) {
                assigned.insert(assign.xref);
                defs.insert(assign.xref, format!("tmp_{op_count}_{}", *count));
                *count += 1;
            }
            let name = defs
                .get(&assign.xref)
                .unwrap_or_else(|| panic!("Found xref with unassigned name: {}", assign.xref))
                .clone();
            assign.name = Some(name);
            expr
        }
        Some(ir::IrExpression::ReadTemporary(read)) => {
            let seen = seen_reads.entry(read.xref).or_insert(0);
            *seen += 1;
            if total_reads.get(&read.xref).copied() == Some(*seen) {
                *count -= 1;
            }
            let name = defs
                .get(&read.xref)
                .unwrap_or_else(|| panic!("Found xref with unassigned name: {}", read.xref))
                .clone();
            read.name = Some(name);
            expr
        }
        _ => expr,
    }
}
