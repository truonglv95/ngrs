//! Port of `@angular/compiler/src/template/pipeline/src/phases/ng_container.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/ng_container.ts`

use std::collections::HashMap;

use crate::util::ParseSourceSpan;

use super::super::super::ir;
use super::super::compilation::CompilationJob;

const CONTAINER_TAG: &str = "ng-container";

/// Replaces `ElementStart` and matching `ElementEnd` operations whose tag is `ng-container` with
/// `ContainerStart` and `ContainerEnd` operations.
pub fn generate_ng_container_ops(job: &mut (impl CompilationJob + ?Sized)) {
    for unit in job.units_mut() {
        let mut updated_element_xrefs: HashMap<ir::XrefId, ParseSourceSpan> = HashMap::new();
        let create_ids = unit.create().ids();

        for op_id in create_ids {
            let transmuted = match &unit.create()[op_id] {
                ir::CreateOp::ElementStart(el) if el.tag.as_deref() == Some(CONTAINER_TAG) => {
                    updated_element_xrefs.insert(el.xref, el.whole_source_span.clone());
                    Some(ir::CreateOp::ContainerStart(ir::ContainerStartOp {
                        xref: el.xref,
                        handle: el.handle.clone(),
                        num_slots_used: el.num_slots_used,
                        attributes: el.attributes,
                        local_refs: el.local_refs.clone(),
                        non_bindable: el.non_bindable,
                        start_source_span: el.start_source_span.clone(),
                        whole_source_span: el.whole_source_span.clone(),
                    }))
                }
                ir::CreateOp::ElementEnd(end) if updated_element_xrefs.contains_key(&end.xref) => {
                    let fallback_span = updated_element_xrefs[&end.xref].clone();
                    Some(ir::CreateOp::ContainerEnd(ir::ContainerEndOp {
                        xref: end.xref,
                        source_span: end.source_span.clone().unwrap_or(fallback_span),
                    }))
                }
                _ => None,
            };

            if let Some(new_op) = transmuted {
                unit.create_mut().replace(op_id, new_op);
            }
        }
    }
}
