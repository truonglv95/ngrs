//! Port of `@angular/compiler/src/template/pipeline/src/phases/resolve_defer_deps_fns.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/resolve_defer_deps_fns.ts`

use crate::output::output_ast as o;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

/// Resolves the dependency function of each `@defer` block using the job's [`ConstantPool`].
pub fn resolve_defer_deps_fns(job: &mut (impl CompilationJob + ?Sized)) {
    struct PendingDeferFn {
        unit_idx: usize,
        op_id: ir::OpId,
        own_resolver_fn: o::Expression,
        fn_name: String,
    }

    let mut pending = Vec::new();
    for (unit_idx, unit) in job.units().enumerate() {
        let full_path_name = unit.fn_name().map_or_else(
            || "undefined".to_string(),
            |n| n.replacen("_Template", "", 1),
        );

        for (op_id, op) in unit.create().iter_with_ids() {
            if let ir::CreateOp::Defer(defer_op) = op {
                if defer_op.resolver_fn.is_some() {
                    continue;
                }
                if let Some(own_resolver_fn) = &defer_op.own_resolver_fn {
                    let slot = defer_op.handle.slot().expect(
                        "AssertionError: slot must be assigned before extracting defer deps functions",
                    );
                    pending.push(PendingDeferFn {
                        unit_idx,
                        op_id,
                        own_resolver_fn: own_resolver_fn.clone(),
                        fn_name: format!("{full_path_name}_Defer_{slot}_DepsFn"),
                    });
                }
            }
        }
    }

    if pending.is_empty() {
        return;
    }

    let resolved: Vec<(usize, ir::OpId, o::Expression)> = pending
        .into_iter()
        .map(|item| {
            let shared_ref = job.pool_mut().get_shared_function_reference(
                item.own_resolver_fn,
                &item.fn_name,
                false,
            );
            (item.unit_idx, item.op_id, o::Expression::ReadVar(shared_ref))
        })
        .collect();

    let mut cursor = resolved.into_iter().peekable();
    for (unit_idx, unit) in job.units_mut().enumerate() {
        while cursor
            .peek()
            .is_some_and(|(idx, _, _)| *idx == unit_idx)
        {
            let (_, op_id, resolver_expr) = cursor.next().unwrap();
            if let ir::CreateOp::Defer(defer_op) = &mut unit.create_mut()[op_id] {
                defer_op.resolver_fn = Some(resolver_expr);
            }
        }
    }
}
