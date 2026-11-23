//! Port of `@angular/compiler/src/template/pipeline/src/phases/insert_incremental_hydration_runtime.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/insert_incremental_hydration_runtime.ts`

use super::super::super::ir;
use super::super::compilation::ComponentCompilationJob;

/// For each view that contains at least one `@defer` block with hydrate triggers, inserts a single
/// `EnableIncrementalHydrationRuntime` op before the first such `Defer` op.
pub fn insert_incremental_hydration_runtime(job: &mut ComponentCompilationJob<'_>) {
    for unit in job.views.values_mut() {
        let first_hydrating_defer = unit.create.iter_with_ids().find_map(|(op_id, op)| {
            if let ir::CreateOp::Defer(defer_op) = op
                && let Some(flags) = defer_op.flags
                && flags.contains(ir::TDeferDetailsFlags::HasHydrateTriggers)
            {
                Some((op_id, defer_op.source_span.clone()))
            } else {
                None
            }
        });

        if let Some((op_id, source_span)) = first_hydrating_defer {
            unit.create.insert_before(
                op_id,
                ir::create_enable_incremental_hydration_runtime_op(Some(source_span)),
            );
        }
    }
}
