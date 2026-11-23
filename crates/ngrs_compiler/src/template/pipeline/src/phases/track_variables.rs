//! Port of `@angular/compiler/src/template/pipeline/src/phases/track_variables.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/track_variables.ts`

use crate::output::output_ast as o;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

/// Replaces `$index` and `$implicit` variable reads inside `@for` `track` expressions with ambient
/// `$index` and `$item` output variable reads.
pub fn generate_track_variables(job: &mut (impl CompilationJob + ?Sized)) {
    for unit in job.units_mut() {
        unit.create_mut().for_each_mut(|op| {
            let ir::CreateOp::RepeaterCreate(rep) = op else {
                return;
            };

            let var_names = rep.var_names.clone();
            rep.track = ir::transform_expressions_in_expression(
                rep.track.clone(),
                &mut |expr, _flags| {
                    if let Some(ir::IrExpression::LexicalRead(lex)) = ir::as_ir_expression(&expr) {
                        if var_names.dollar_index.contains(&lex.name) {
                            return o::variable("$index");
                        } else if lex.name == var_names.dollar_implicit {
                            return o::variable("$item");
                        }
                    }
                    expr
                },
                ir::VisitorContextFlag::None,
            );
        });
    }
}
