//! Port of `@angular/compiler/src/template/pipeline/src/phases/pipe_creation.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/pipe_creation.ts`

use super::super::super::ir::{self, Op};
use super::super::compilation::{CompilationJob, CompilationUnit};

/// Generates `Pipe` creation instructions in each view's creation block based on `PipeBindingExpr`s
/// encountered in the update block.
pub fn create_pipes(job: &mut (impl CompilationJob + ?Sized)) {
    for unit in job.units_mut() {
        process_pipe_bindings_in_view(unit);
    }
}

fn update_op_target(op: &ir::UpdateOp) -> Option<ir::XrefId> {
    if let Some(dep) = op.as_depends_on_slot_context() {
        return Some(dep.target());
    }
    match op {
        ir::UpdateOp::AnimationBinding(a) => Some(a.target),
        _ => None,
    }
}

fn process_pipe_bindings_in_view(unit: &mut dyn CompilationUnit) {
    let mut pipes_to_add: Vec<(ir::XrefId, ir::PipeBindingExpr)> = Vec::new();

    for update_op in unit.update() {
        let target_xref = update_op_target(update_op);
        ir::visit_expressions_in_update_op(update_op, |expr, flags| {
            let Some(ir::IrExpression::PipeBinding(pipe_binding)) = ir::as_ir_expression(expr) else {
                return;
            };

            assert!(
                !flags.contains(ir::VisitorContextFlag::InChildOperation),
                "AssertionError: pipe bindings should not appear in child expressions"
            );

            let Some(after_target_xref) = target_xref else {
                panic!("AssertionError: expected slot handle to be assigned for pipe creation");
            };

            pipes_to_add.push((after_target_xref, pipe_binding.clone()));
        });
    }

    for (after_target_xref, binding) in pipes_to_add {
        add_pipe_to_creation_block(unit, after_target_xref, binding);
    }
}

fn add_pipe_to_creation_block(
    unit: &mut dyn CompilationUnit,
    after_target_xref: ir::XrefId,
    binding: ir::PipeBindingExpr,
) {
    let mut cur_opt = unit.create().first_id();
    while let Some(op_id) = cur_opt {
        let matches_target = unit.create()[op_id]
            .as_consumes_slot()
            .is_some_and(|s| s.xref() == after_target_xref);

        if matches_target {
            let mut cursor = op_id;
            while let Some(next_id) = unit.create().next_id(cursor) {
                if unit.create()[next_id].kind() == ir::OpKind::Pipe {
                    cursor = next_id;
                } else {
                    break;
                }
            }

            let pipe = ir::create_pipe_op(binding.target, binding.target_slot, binding.name);
            unit.create_mut().insert_after(cursor, pipe);
            return;
        }

        cur_opt = unit.create().next_id(op_id);
    }

    panic!(
        "AssertionError: unable to find insertion point for pipe {}",
        binding.name
    );
}
