//! Port of `@angular/compiler/src/template/pipeline/src/phases/deduplicate_text_bindings.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/deduplicate_text_bindings.ts`

use std::collections::{HashMap, HashSet};

use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

/// Deduplicate text bindings, e.g. `<div class="cls1" class="cls2">`.
pub fn deduplicate_text_bindings(job: &mut dyn CompilationJob) {
    let mut seen: HashMap<ir::XrefId, HashSet<String>> = HashMap::new();
    for unit in job.units_mut() {
        let rev_ids: Vec<ir::OpId> = unit.update().ids().into_iter().rev().collect();
        for op_id in rev_ids {
            let text_binding = match &unit.update()[op_id] {
                ir::UpdateOp::Binding(op) if op.is_text_attribute => {
                    Some((op.target, op.name.clone()))
                }
                _ => None,
            };

            if let Some((target, name)) = text_binding {
                let seen_for_element = seen.entry(target).or_default();
                // For most duplicated attributes, TemplateDefinitionBuilder lists all of the values
                // in the consts array. However, for style and class attributes it only keeps the
                // last one. We replicate that behavior here since it has actual consequences for
                // apps with duplicate class or style attrs.
                if seen_for_element.contains(&name) && (name == "style" || name == "class") {
                    unit.update_mut().remove(op_id);
                }
                seen_for_element.insert(name);
            }
        }
    }
}
