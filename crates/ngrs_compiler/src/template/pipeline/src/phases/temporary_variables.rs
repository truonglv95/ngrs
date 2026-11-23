//! Port of `@angular/compiler/src/template/pipeline/src/phases/temporary_variables.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/temporary_variables.ts`

use std::collections::{HashMap, HashSet};

use indexmap::{IndexMap, IndexSet};

use crate::output::output_ast as o;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

/// Finds all assignments and usages of temporary variables, assigns reusable names (`tmp_X_Y`),
/// and prepends `DeclareVarStmt` declarations to the start of each operation list.
pub fn generate_temporary_variables(job: &mut (impl CompilationJob + ?Sized)) {
    for unit in job.units_mut() {
        let create_stmts = generate_temporaries_for_create_list(unit.create_mut());
        unit.create_mut()
            .prepend(create_stmts.into_iter().map(ir::CreateOp::from));

        let update_stmts = generate_temporaries_for_update_list(unit.update_mut());
        unit.update_mut()
            .prepend(update_stmts.into_iter().map(ir::UpdateOp::from));

        for func in unit.functions_mut() {
            let fn_stmts = generate_temporaries_for_update_list(&mut func.ops);
            func.ops
                .prepend(fn_stmts.into_iter().map(ir::UpdateOp::from));
        }
    }
}

fn generate_temporaries_for_create_list(ops: &mut ir::OpList<ir::CreateOp>) -> Vec<ir::StatementOp> {
    let mut op_count = 0usize;
    let mut generated_statements: Vec<ir::StatementOp> = Vec::new();

    ops.for_each_mut(|op| {
        let mut total_reads: HashMap<ir::XrefId, usize> = HashMap::new();
        ir::visit_expressions_in_create_op(op, |expr, flag| {
            if flag.contains(ir::VisitorContextFlag::InChildOperation) {
                return;
            }
            if let Some(ir::IrExpression::ReadTemporary(rt)) = ir::as_ir_expression(expr) {
                *total_reads.entry(rt.xref).or_insert(0) += 1;
            }
        });

        let mut count = 0isize;
        let mut assigned: HashSet<ir::XrefId> = HashSet::new();
        let mut defs: IndexMap<ir::XrefId, String> = IndexMap::new();
        let mut seen_reads: HashMap<ir::XrefId, usize> = HashMap::new();

        ir::transform_expressions_in_create_op(
            op,
            &mut |expr, flag| {
                if let Some(ir::IrExpression::ArrowFunction(arrow)) = ir::as_ir_expression(&expr) {
                    let mut updated = arrow.clone();
                    let fn_stmts = generate_temporaries_for_update_list(&mut updated.ops);
                    updated
                        .ops
                        .prepend(fn_stmts.into_iter().map(ir::UpdateOp::from));
                    return updated.into_expr();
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

        let unique_names: IndexSet<String> = defs.into_values().collect();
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
        op_count += 1;

        match op {
            ir::CreateOp::Listener(l) => {
                let stmts = generate_temporaries_for_update_list(&mut l.handler_ops);
                l.handler_ops
                    .prepend(stmts.into_iter().map(ir::UpdateOp::from));
            }
            ir::CreateOp::Animation(a) => {
                let stmts = generate_temporaries_for_update_list(&mut a.handler_ops);
                a.handler_ops
                    .prepend(stmts.into_iter().map(ir::UpdateOp::from));
            }
            ir::CreateOp::AnimationListener(l) => {
                let stmts = generate_temporaries_for_update_list(&mut l.handler_ops);
                l.handler_ops
                    .prepend(stmts.into_iter().map(ir::UpdateOp::from));
            }
            ir::CreateOp::TwoWayListener(l) => {
                let stmts = generate_temporaries_for_update_list(&mut l.handler_ops);
                l.handler_ops
                    .prepend(stmts.into_iter().map(ir::UpdateOp::from));
            }
            ir::CreateOp::RepeaterCreate(rep) => {
                if let Some(track_ops) = &mut rep.track_by_ops {
                    let stmts = generate_temporaries_for_update_list(track_ops);
                    track_ops.prepend(stmts.into_iter().map(ir::UpdateOp::from));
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

    ops.for_each_mut(|op| {
        let mut total_reads: HashMap<ir::XrefId, usize> = HashMap::new();
        ir::visit_expressions_in_update_op(op, |expr, flag| {
            if flag.contains(ir::VisitorContextFlag::InChildOperation) {
                return;
            }
            if let Some(ir::IrExpression::ReadTemporary(rt)) = ir::as_ir_expression(expr) {
                *total_reads.entry(rt.xref).or_insert(0) += 1;
            }
        });

        let mut count = 0isize;
        let mut assigned: HashSet<ir::XrefId> = HashSet::new();
        let mut defs: IndexMap<ir::XrefId, String> = IndexMap::new();
        let mut seen_reads: HashMap<ir::XrefId, usize> = HashMap::new();

        ir::transform_expressions_in_update_op(
            op,
            &mut |expr, flag| {
                if let Some(ir::IrExpression::ArrowFunction(arrow)) = ir::as_ir_expression(&expr) {
                    let mut updated = arrow.clone();
                    let fn_stmts = generate_temporaries_for_update_list(&mut updated.ops);
                    updated
                        .ops
                        .prepend(fn_stmts.into_iter().map(ir::UpdateOp::from));
                    return updated.into_expr();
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

        let unique_names: IndexSet<String> = defs.into_values().collect();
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
        op_count += 1;
    });

    generated_statements
}

#[allow(clippy::too_many_arguments)]
fn assign_temp_in_expr(
    expr: o::Expression,
    op_count: usize,
    count: &mut isize,
    assigned: &mut HashSet<ir::XrefId>,
    defs: &mut IndexMap<ir::XrefId, String>,
    total_reads: &HashMap<ir::XrefId, usize>,
    seen_reads: &mut HashMap<ir::XrefId, usize>,
) -> o::Expression {
    match ir::as_ir_expression(&expr) {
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
            let mut updated = assign.clone();
            updated.name = Some(name);
            updated.into_expr()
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
            let mut updated = read.clone();
            updated.name = Some(name);
            updated.into_expr()
        }
        _ => expr,
    }
}
