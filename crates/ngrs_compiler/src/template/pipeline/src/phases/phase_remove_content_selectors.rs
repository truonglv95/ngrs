//! Port of `@angular/compiler/src/template/pipeline/src/phases/phase_remove_content_selectors.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/phase_remove_content_selectors.ts`

use super::super::super::ir::{self, Op};
use super::super::compilation::CompilationJob;
use super::super::util::elements::create_op_xref_map;

/// Removes `select` attribute bindings targeting `ng-content` (`ProjectionOp`), because `select`
/// configures content projection matching rather than emitting a DOM attribute.
pub fn remove_content_selectors(job: &mut (impl CompilationJob + ?Sized)) {
    for unit in job.units_mut() {
        let elements = create_op_xref_map(unit);

        for func in unit.functions_mut() {
            remove_select_bindings_in_list(&mut func.ops, &elements);
        }

        unit.create_mut().for_each_mut(|op| match op {
            ir::CreateOp::Listener(l) => remove_select_bindings_in_list(&mut l.handler_ops, &elements),
            ir::CreateOp::Animation(a) => remove_select_bindings_in_list(&mut a.handler_ops, &elements),
            ir::CreateOp::AnimationListener(l) => {
                remove_select_bindings_in_list(&mut l.handler_ops, &elements);
            }
            ir::CreateOp::TwoWayListener(l) => {
                remove_select_bindings_in_list(&mut l.handler_ops, &elements);
            }
            ir::CreateOp::RepeaterCreate(r) => {
                if let Some(track_ops) = &mut r.track_by_ops {
                    remove_select_bindings_in_list(track_ops, &elements);
                }
            }
            _ => {}
        });

        remove_select_bindings_in_list(unit.update_mut(), &elements);
    }
}

fn remove_select_bindings_in_list(
    ops: &mut ir::OpList<ir::UpdateOp>,
    elements: &indexmap::IndexMap<ir::XrefId, ir::CreateOp>,
) {
    let ids = ops.ids();
    for op_id in ids {
        if let ir::UpdateOp::Binding(binding) = &ops[op_id] {
            let target = elements
                .get(&binding.target)
                .expect("All attributes should have an slottable target.");
            if is_select_attribute(&binding.name) && target.kind() == ir::OpKind::Projection {
                ops.remove(op_id);
            }
        }
    }
}

fn is_select_attribute(name: &str) -> bool {
    name.eq_ignore_ascii_case("select")
}
