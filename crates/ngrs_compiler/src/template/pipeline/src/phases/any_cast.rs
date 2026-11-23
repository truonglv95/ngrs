//! Port of `@angular/compiler/src/template/pipeline/src/phases/any_cast.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/any_cast.ts`

use crate::output::output_ast as o;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

/// Find any function calls to `$any`, excluding `this.$any`, and delete them, since they have no
/// runtime effects.
pub fn delete_any_casts(job: &mut dyn CompilationJob) {
    for unit in job.units_mut() {
        for func in unit.functions_mut() {
            func.ops.for_each_mut(|op| {
                ir::transform_expressions_in_update_op(
                    op,
                    &mut remove_anys,
                    ir::VisitorContextFlag::None,
                );
            });
        }
        unit.create_mut().for_each_mut(|op| {
            ir::transform_expressions_in_create_op(
                op,
                &mut remove_anys,
                ir::VisitorContextFlag::None,
            );
        });
        unit.update_mut().for_each_mut(|op| {
            ir::transform_expressions_in_update_op(
                op,
                &mut remove_anys,
                ir::VisitorContextFlag::None,
            );
        });
    }
}

fn remove_anys(e: o::Expression, _flags: ir::VisitorContextFlag) -> o::Expression {
    if let o::Expression::InvokeFunction(ref call) = e
        && let Some(ir::IrExpression::LexicalRead(lex)) = ir::as_ir_expression(&call.fn_expr)
        && lex.name == "$any"
    {
        assert_eq!(
            call.args.len(),
            1,
            "The $any builtin function expects exactly one argument."
        );
        let o::Expression::InvokeFunction(mut call) = e else {
            unreachable!()
        };
        return call.args.remove(0);
    }
    e
}
