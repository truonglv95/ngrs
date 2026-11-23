//! Port of `@angular/compiler/src/template/pipeline/src/phases/safe_navigation_migration.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/safe_navigation_migration.ts`

use crate::output::output_ast as o;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

/// Finds any function calls to `$safeNavigationMigration` and replaces them with
/// `ir::SafeNavigationMigrationExpr` so the argument uses legacy null-returning safe navigation
/// semantics.
pub fn remove_safe_navigation_migration(job: &mut (impl CompilationJob + ?Sized)) {
    for unit in job.units_mut() {
        for func in unit.functions_mut() {
            func.ops.for_each_mut(|op| {
                ir::transform_expressions_in_update_op(
                    op,
                    &mut |e, _flags| convert_safe_navigation_migration_call(e),
                    ir::VisitorContextFlag::None,
                );
            });
        }

        unit.create_mut().for_each_mut(|op| {
            ir::transform_expressions_in_create_op(
                op,
                &mut |e, _flags| convert_safe_navigation_migration_call(e),
                ir::VisitorContextFlag::None,
            );
        });

        unit.update_mut().for_each_mut(|op| {
            ir::transform_expressions_in_update_op(
                op,
                &mut |e, _flags| convert_safe_navigation_migration_call(e),
                ir::VisitorContextFlag::None,
            );
        });
    }
}

fn convert_safe_navigation_migration_call(e: o::Expression) -> o::Expression {
    if let o::Expression::InvokeFunction(call) = &e
        && let Some(ir::IrExpression::LexicalRead(lex)) = ir::as_ir_expression(&call.fn_expr)
        && lex.name == "$safeNavigationMigration"
    {
        assert_eq!(
            call.args.len(),
            1,
            "The $safeNavigationMigration builtin function expects exactly one argument."
        );
        return ir::SafeNavigationMigrationExpr::new(call.args[0].clone()).into_expr();
    }
    e
}
