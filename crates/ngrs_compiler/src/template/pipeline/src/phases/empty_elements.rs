//! Port of `@angular/compiler/src/template/pipeline/src/phases/empty_elements.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/empty_elements.ts`

use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

/// Replace sequences of mergeable instructions (e.g. `ElementStart` and `ElementEnd`) with a
/// consolidated instruction (e.g. `Element`).
pub fn collapse_empty_instructions(job: &mut dyn CompilationJob) {
    for unit in job.units_mut() {
        let ids = unit.create().ids();
        for op_id in ids {
            let expected_start_kind = match ir::Op::kind(&unit.create()[op_id]) {
                ir::OpKind::ElementEnd => ir::OpKind::ElementStart,
                ir::OpKind::ContainerEnd => ir::OpKind::ContainerStart,
                ir::OpKind::I18nEnd => ir::OpKind::I18nStart,
                _ => continue,
            };

            // Locate the previous (non-ignored) op (`OpKind::Pipe` does not prevent merging).
            let mut prev_id = unit.create().prev_id(op_id);
            while let Some(pid) = prev_id {
                if ir::Op::kind(&unit.create()[pid]) == ir::OpKind::Pipe {
                    prev_id = unit.create().prev_id(pid);
                } else {
                    break;
                }
            }

            let Some(pid) = prev_id else {
                continue;
            };
            if ir::Op::kind(&unit.create()[pid]) != expected_start_kind {
                continue;
            }

            let merged_op = match unit.create()[pid].clone() {
                ir::CreateOp::ElementStart(s) => ir::CreateOp::Element(ir::ElementOp {
                    xref: s.xref,
                    handle: s.handle,
                    num_slots_used: s.num_slots_used,
                    tag: s.tag,
                    namespace: s.namespace,
                    attributes: s.attributes,
                    local_refs: s.local_refs,
                    non_bindable: s.non_bindable,
                    i18n_placeholder: s.i18n_placeholder,
                    start_source_span: s.start_source_span,
                    whole_source_span: s.whole_source_span,
                }),
                ir::CreateOp::ContainerStart(s) => ir::CreateOp::Container(ir::ContainerOp {
                    xref: s.xref,
                    handle: s.handle,
                    num_slots_used: s.num_slots_used,
                    attributes: s.attributes,
                    local_refs: s.local_refs,
                    non_bindable: s.non_bindable,
                    start_source_span: s.start_source_span,
                    whole_source_span: s.whole_source_span,
                }),
                ir::CreateOp::I18nStart(s) => ir::CreateOp::I18n(ir::I18nOp {
                    xref: s.xref,
                    handle: s.handle,
                    num_slots_used: s.num_slots_used,
                    root: s.root,
                    message: s.message,
                    message_index: s.message_index,
                    sub_template_index: s.sub_template_index,
                    context: s.context,
                    source_span: s.source_span,
                }),
                _ => unreachable!(),
            };

            unit.create_mut().replace(pid, merged_op);
            unit.create_mut().remove(op_id);
        }
    }
}
