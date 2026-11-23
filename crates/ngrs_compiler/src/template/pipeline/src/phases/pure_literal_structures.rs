//! Port of `@angular/compiler/src/template/pipeline/src/phases/pure_literal_structures.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/pure_literal_structures.ts`

use crate::output::output_ast as o;

use super::super::super::ir;
use super::super::compilation::CompilationJob;

/// Converts literal array and object map expressions in update operations into memoized
/// [`ir::PureFunctionExpr`]s with non-constant sub-expressions extracted as arguments.
pub fn generate_pure_literal_structures(job: &mut (impl CompilationJob + ?Sized)) {
    for unit in job.units_mut() {
        unit.update_mut().for_each_mut(|op| {
            ir::transform_expressions_in_update_op(
                op,
                &mut |expr, flags| {
                    if flags.contains(ir::VisitorContextFlag::InChildOperation) {
                        return expr;
                    }

                    match expr {
                        o::Expression::LiteralArray(arr) => transform_literal_array(arr),
                        o::Expression::LiteralMap(map) => transform_literal_map(map),
                        other => other,
                    }
                },
                ir::VisitorContextFlag::None,
            );
        });
    }
}

fn transform_literal_array(expr: o::LiteralArrayExpr) -> o::Expression {
    let mut derived_entries: Vec<o::Expression> = Vec::with_capacity(expr.entries.len());
    let mut non_constant_args: Vec<o::Expression> = Vec::new();

    for entry in expr.entries {
        if let o::Expression::SpreadElement(spread) = entry {
            if ir::ir_expr_is_constant(&spread.expression) {
                derived_entries.push(o::Expression::SpreadElement(spread));
            } else {
                let idx = non_constant_args.len();
                non_constant_args.push(*spread.expression);
                derived_entries.push(o::Expression::SpreadElement(o::SpreadElementExpr::new(
                    ir::PureFunctionParameterExpr::new(idx).into_expr(),
                    None,
                )));
            }
            continue;
        }

        if ir::ir_expr_is_constant(&entry) {
            derived_entries.push(entry);
        } else {
            let idx = non_constant_args.len();
            non_constant_args.push(entry);
            derived_entries.push(ir::PureFunctionParameterExpr::new(idx).into_expr());
        }
    }

    ir::PureFunctionExpr::new(Some(o::literal_arr(derived_entries)), non_constant_args).into_expr()
}

fn transform_literal_map(expr: o::LiteralMapExpr) -> o::Expression {
    let mut derived_entries: Vec<o::LiteralMapEntry> = Vec::with_capacity(expr.entries.len());
    let mut non_constant_args: Vec<o::Expression> = Vec::new();

    for entry in expr.entries {
        match entry {
            o::LiteralMapEntry::Spread(spread) => {
                if ir::ir_expr_is_constant(&spread.expression) {
                    derived_entries.push(o::LiteralMapEntry::Spread(spread));
                } else {
                    let idx = non_constant_args.len();
                    non_constant_args.push(spread.expression);
                    derived_entries.push(o::LiteralMapEntry::Spread(
                        o::LiteralMapSpreadAssignment::new(
                            ir::PureFunctionParameterExpr::new(idx).into_expr(),
                        ),
                    ));
                }
            }
            o::LiteralMapEntry::Property(prop) => {
                if ir::ir_expr_is_constant(&prop.value) {
                    derived_entries.push(o::LiteralMapEntry::Property(prop));
                } else {
                    let idx = non_constant_args.len();
                    non_constant_args.push(prop.value);
                    derived_entries.push(o::LiteralMapEntry::Property(
                        o::LiteralMapPropertyAssignment::new(
                            prop.key,
                            ir::PureFunctionParameterExpr::new(idx).into_expr(),
                            prop.quoted,
                        ),
                    ));
                }
            }
        }
    }

    ir::PureFunctionExpr::new(
        Some(o::Expression::LiteralMap(o::LiteralMapExpr::new(
            derived_entries,
            None,
            None,
        ))),
        non_constant_args,
    )
    .into_expr()
}
