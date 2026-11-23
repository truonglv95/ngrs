//! Port of `@angular/compiler/src/template/pipeline/src/phases/generate_local_let_references.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/generate_local_let_references.ts`

use super::super::super::ir;
use super::super::compilation::ComponentCompilationJob;

/// Replaces `StoreLet` update ops with `VariableOp`s that can be used to reference the value
/// within the same view.
pub fn generate_local_let_references(job: &mut ComponentCompilationJob<'_>) {
    let view_xrefs: Vec<ir::XrefId> = job.views.keys().copied().collect();

    for view_xref in view_xrefs {
        let op_ids = job
            .views
            .get(&view_xref)
            .expect("view must exist")
            .update
            .ids();

        for op_id in op_ids {
            let is_store_let = matches!(
                job.views[&view_xref].update.get(op_id),
                Some(ir::UpdateOp::StoreLet(_))
            );
            if !is_store_let {
                continue;
            }

            let var_xref = job.allocate_xref_id();
            let unit = job.views.get_mut(&view_xref).expect("view must exist");
            let store_let = match &unit.update[op_id] {
                ir::UpdateOp::StoreLet(op) => op.clone(),
                _ => unreachable!(),
            };

            let variable = ir::SemanticVariable::Identifier(ir::IdentifierVariable::new(
                store_let.declared_name,
                true,
            ));
            let var_op = ir::create_variable_op(
                var_xref,
                variable,
                ir::StoreLetExpr::new(store_let.target, store_let.value, store_let.source_span)
                    .into_expr(),
                ir::VariableFlags::None,
            );
            unit.update.replace(op_id, ir::UpdateOp::Variable(var_op));
        }
    }
}
