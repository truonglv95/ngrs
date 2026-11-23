//! Port of `@angular/compiler/src/template/pipeline/src/phases/namespace.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/namespace.ts`

use super::super::super::ir;
use super::super::compilation::CompilationJob;

/// Emits namespace transition ops (`NamespaceOp`) between HTML, SVG, and `MathML` before
/// `ElementStart` operations whenever the active namespace changes.
pub fn emit_namespace_changes(job: &mut (impl CompilationJob + ?Sized)) {
    for unit in job.units_mut() {
        let mut active_namespace = ir::Namespace::HTML;
        let create_ids = unit.create().ids();

        for op_id in create_ids {
            let elem_ns = match &unit.create()[op_id] {
                ir::CreateOp::ElementStart(el) => el.namespace,
                _ => continue,
            };

            if elem_ns != active_namespace {
                unit.create_mut()
                    .insert_before(op_id, ir::create_namespace_op(elem_ns));
                active_namespace = elem_ns;
            }
        }
    }
}
