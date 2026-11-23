//! Port of `@angular/compiler/src/template/pipeline/src/phases/control_directives.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/control_directives.ts`

use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::{ComponentCompilationJob, ViewCompilationUnit};

fn is_eligible_control_property(name: &str, kind: ir::OpKind) -> bool {
    match name {
        "formField" | "formControl" => kind == ir::OpKind::Property,
        "formControlName" => matches!(kind, ir::OpKind::Property | ir::OpKind::Attribute),
        "ngModel" => matches!(
            kind,
            ir::OpKind::Attribute | ir::OpKind::Property | ir::OpKind::TwoWayProperty
        ),
        _ => false,
    }
}

/// Emits `controlCreate` and `control` instructions for eligible `[formField]`, `[formControl]`,
/// `formControlName`, and `ngModel` bindings.
pub fn specialize_control_properties(job: &mut ComponentCompilationJob<'_>) {
    for view in job.views.values_mut() {
        process_view(view);
    }
}

fn process_view(view: &mut ViewCompilationUnit) {
    let update_ids = view.update.ids();
    for op_id in update_ids {
        let eligible = match &view.update[op_id] {
            ir::UpdateOp::Property(op)
                if is_eligible_control_property(&op.name, ir::OpKind::Property) =>
            {
                Some((op.target, op.source_span.clone()))
            }
            ir::UpdateOp::TwoWayProperty(op)
                if is_eligible_control_property(&op.name, ir::OpKind::TwoWayProperty) =>
            {
                Some((op.target, op.source_span.clone()))
            }
            ir::UpdateOp::Attribute(op)
                if is_eligible_control_property(&op.name, ir::OpKind::Attribute) =>
            {
                Some((op.target, op.source_span.clone()))
            }
            _ => None,
        };

        if let Some((target, source_span)) = eligible {
            let Some(target_create_id) = find_create_instruction(view, target) else {
                // If we didn't find a relevant create instruction, it's possible this property
                // was applied to an element that doesn't support control instructions (like a
                // structural directive or block). We can safely ignore it.
                continue;
            };

            let control_create_op = ir::create_control_create_op(source_span.clone());
            view.create.insert_after(target_create_id, control_create_op);
            view.update
                .insert_after(op_id, ir::create_control_op(target, source_span));
        }
    }
}

fn find_create_instruction(view: &ViewCompilationUnit, target: ir::XrefId) -> Option<ir::OpId> {
    for (op_id, create_op) in view.create.iter_with_ids() {
        let relevant_xref = match create_op {
            ir::CreateOp::Container(c) => Some(c.xref),
            ir::CreateOp::ContainerStart(c) => Some(c.xref),
            ir::CreateOp::Element(el) => Some(el.xref),
            ir::CreateOp::ElementStart(el) => Some(el.xref),
            _ => None,
        };
        if relevant_xref == Some(target) {
            return Some(op_id);
        }
    }
    None
}
