//! Port of `@angular/compiler/src/template/pipeline/src/phases/generate_arrow_functions.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/generate_arrow_functions.ts`

use crate::output::output_ast as o;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

/// Finds arrow functions written by the user and converts them into pipeline-specific expressions.
pub fn generate_arrow_functions(job: &mut dyn CompilationJob) {
    for unit in job.units_mut() {
        let mut collected_functions: Vec<ir::ArrowFunctionExpr> = Vec::new();

        unit.create_mut().for_each_mut(|op| {
            // Preserve arrow functions in listeners in place, because:
            // 1. They need to be able to access `$event`.
            // 2. We don't need to store them.
            if !matches!(
                ir::Op::kind(op),
                ir::OpKind::Animation
                    | ir::OpKind::AnimationListener
                    | ir::OpKind::Listener
                    | ir::OpKind::TwoWayListener
                    | ir::OpKind::RepeaterCreate
            ) {
                ir::transform_expressions_in_create_op(
                    op,
                    &mut |expr, flags| convert_arrow_fn(expr, flags, &mut collected_functions),
                    ir::VisitorContextFlag::None,
                );
            }
        });

        unit.update_mut().for_each_mut(|op| {
            ir::transform_expressions_in_update_op(
                op,
                &mut |expr, flags| convert_arrow_fn(expr, flags, &mut collected_functions),
                ir::VisitorContextFlag::None,
            );
        });

        unit.functions_mut().extend(collected_functions);
    }
}

fn convert_arrow_fn(
    expr: o::Expression,
    flags: ir::VisitorContextFlag,
    collected_functions: &mut Vec<ir::ArrowFunctionExpr>,
) -> o::Expression {
    let o::Expression::ArrowFunction(ref arrow) = expr else {
        return expr;
    };
    // Keep nested arrow functions as is.
    if flags.contains(ir::VisitorContextFlag::InChildOperation) {
        return expr;
    }

    let body = match &arrow.body {
        o::ArrowFunctionBody::Statements(_) => {
            // The expression syntax doesn't support multi-line arrow functions, but the output AST
            // does. We don't need to handle them here if the user isn't able to write one.
            panic!("AssertionError: unexpected multi-line arrow function");
        }
        o::ArrowFunctionBody::Expr(body_expr) => (**body_expr).clone(),
    };

    let arrow_function = ir::ArrowFunctionExpr::new(arrow.params.clone(), body);
    collected_functions.push(arrow_function.clone());
    arrow_function.into_expr()
}
