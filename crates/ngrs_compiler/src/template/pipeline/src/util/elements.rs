//! Port of `@angular/compiler/src/template/pipeline/src/util/elements.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/util/elements.ts`

use indexmap::IndexMap;

use super::super::super::ir;
use super::super::compilation::CompilationUnit;

/// Gets a map of all slot-consuming [`ir::CreateOp`]s in `unit` keyed by their [`ir::XrefId`].
///
/// For `RepeaterCreate` ops with an `@empty` view, the `empty_view` xref is also mapped to the
/// `RepeaterCreate` op.
pub fn create_op_xref_map(unit: &dyn CompilationUnit) -> IndexMap<ir::XrefId, ir::CreateOp> {
    let mut map = IndexMap::new();
    for op in unit.create() {
        let Some(slot_op) = op.as_consumes_slot() else {
            continue;
        };
        map.insert(slot_op.xref(), op.clone());
        if let ir::CreateOp::RepeaterCreate(rep) = op
            && let Some(empty_view) = rep.empty_view
        {
            map.insert(empty_view, op.clone());
        }
    }
    map
}

/// Gets a map of [`ir::XrefId`] to [`ir::OpId`] in `unit.create()` for in-place lookups and edits.
pub fn create_op_xref_id_map(unit: &dyn CompilationUnit) -> IndexMap<ir::XrefId, ir::OpId> {
    let mut map = IndexMap::new();
    for (op_id, op) in unit.create().iter_with_ids() {
        let Some(slot_op) = op.as_consumes_slot() else {
            continue;
        };
        map.insert(slot_op.xref(), op_id);
        if let ir::CreateOp::RepeaterCreate(rep) = op
            && let Some(empty_view) = rep.empty_view
        {
            map.insert(empty_view, op_id);
        }
    }
    map
}
