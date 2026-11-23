//! Port of `@angular/compiler/src/template/pipeline/src/phases/defer_configs.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/defer_configs.ts`

use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::ComponentCompilationJob;
use crate::template::pipeline::src::conversion::{LiteralType, literal_or_array_literal};

/// Defer instructions take a configuration array, which should be collected into the component
/// consts. This phase finds the config options, and creates the corresponding const array.
pub fn configure_defer_instructions(job: &mut ComponentCompilationJob<'_>) {
    for unit in job.views.values_mut() {
        unit.create.for_each_mut(|create_op| {
            let ir::CreateOp::Defer(op) = create_op else {
                return;
            };

            if let Some(placeholder_min) = op.placeholder_minimum_time {
                op.placeholder_config = Some(
                    ir::ConstCollectedExpr::new(literal_or_array_literal(LiteralType::Array(
                        vec![LiteralType::Number(placeholder_min)],
                    )))
                    .into_expr(),
                );
            }

            if op.loading_minimum_time.is_some() || op.loading_after_time.is_some() {
                let min_lit = op
                    .loading_minimum_time
                    .map_or(LiteralType::Null, LiteralType::Number);
                let after_lit = op
                    .loading_after_time
                    .map_or(LiteralType::Null, LiteralType::Number);
                op.loading_config = Some(
                    ir::ConstCollectedExpr::new(literal_or_array_literal(LiteralType::Array(
                        vec![min_lit, after_lit],
                    )))
                    .into_expr(),
                );
            }
        });
    }
}
