//! Port of `@angular/compiler/src/template/pipeline/src/phases/nonbindable.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/nonbindable.ts`

use std::collections::HashMap;

use super::super::super::ir;
use super::super::compilation::CompilationJob;

fn element_or_container_non_bindable(op: &ir::CreateOp) -> Option<(ir::XrefId, bool)> {
    match op {
        ir::CreateOp::Element(e) => Some((e.xref, e.non_bindable)),
        ir::CreateOp::ElementStart(e) => Some((e.xref, e.non_bindable)),
        ir::CreateOp::Container(c) => Some((c.xref, c.non_bindable)),
        ir::CreateOp::ContainerStart(c) => Some((c.xref, c.non_bindable)),
        ir::CreateOp::Template(t) => Some((t.xref, t.non_bindable)),
        ir::CreateOp::RepeaterCreate(r) => Some((r.xref, r.non_bindable)),
        ir::CreateOp::ConditionalCreate(c) => Some((c.xref, c.non_bindable)),
        ir::CreateOp::ConditionalBranchCreate(c) => Some((c.xref, c.non_bindable)),
        ir::CreateOp::BoundaryCreate(b) => Some((b.xref, b.non_bindable)),
        _ => None,
    }
}

/// Emits `DisableBindings` and `EnableBindings` creation instructions around elements and
/// containers marked with `ngNonBindable`.
pub fn disable_bindings(job: &mut (impl CompilationJob + ?Sized)) {
    let mut elements: HashMap<ir::XrefId, bool> = HashMap::new();
    for view in job.units() {
        for op in view.create() {
            if let Some((xref, non_bindable)) = element_or_container_non_bindable(op) {
                elements.insert(xref, non_bindable);
            }
        }
    }

    for unit in job.units_mut() {
        let create_ids = unit.create().ids();
        for op_id in create_ids {
            match &unit.create()[op_id] {
                ir::CreateOp::ElementStart(el) if el.non_bindable => {
                    let xref = el.xref;
                    unit.create_mut()
                        .insert_after(op_id, ir::create_disable_bindings_op(xref));
                }
                ir::CreateOp::ContainerStart(c) if c.non_bindable => {
                    let xref = c.xref;
                    unit.create_mut()
                        .insert_after(op_id, ir::create_disable_bindings_op(xref));
                }
                ir::CreateOp::ElementEnd(end) => {
                    let xref = end.xref;
                    let non_bindable = *elements
                        .get(&xref)
                        .expect("All attributes should have an element-like target.");
                    if non_bindable {
                        unit.create_mut()
                            .insert_before(op_id, ir::create_enable_bindings_op(xref));
                    }
                }
                ir::CreateOp::ContainerEnd(end) => {
                    let xref = end.xref;
                    let non_bindable = *elements
                        .get(&xref)
                        .expect("All attributes should have an element-like target.");
                    if non_bindable {
                        unit.create_mut()
                            .insert_before(op_id, ir::create_enable_bindings_op(xref));
                    }
                }
                _ => {}
            }
        }
    }
}
