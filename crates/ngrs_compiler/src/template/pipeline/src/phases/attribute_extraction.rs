//! Port of `@angular/compiler/src/template/pipeline/src/phases/attribute_extraction.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/attribute_extraction.ts`

use indexmap::IndexMap;

use crate::core::SecurityContext;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::{
    CompilationJob, CompilationJobKind, CompilationUnit,
};
use crate::template::pipeline::src::util::elements::create_op_xref_id_map;

enum InsertionPlacement {
    Before(ir::OpId),
    PushHost,
}

/// Find all extractable attribute and binding ops, and create `ExtractedAttributeOp`s for them.
/// In cases where no instruction needs to be generated for the attribute or binding, it is removed.
pub fn extract_attributes(job: &mut dyn CompilationJob) {
    let job_kind = job.kind();
    for unit in job.units_mut() {
        let elements = create_op_xref_id_map(unit);
        let mut insertions: Vec<(InsertionPlacement, ir::ExtractedAttributeOp)> = Vec::new();

        // 1. Nested arrow function ops (matching `unit.ops()` order)
        for func in unit.functions_mut() {
            process_update_op_list(&mut func.ops, job_kind, &elements, &mut insertions);
        }

        // 2. Create ops and their nested handler/track ops
        let create_ids = unit.create().ids();
        for create_id in create_ids {
            let listener_extraction = match &unit.create()[create_id] {
                ir::CreateOp::Listener(op) if !op.is_legacy_animation_listener => {
                    if job_kind == CompilationJobKind::Host {
                        None
                    } else {
                        let owner = lookup_element(&elements, op.target);
                        Some((
                            InsertionPlacement::Before(owner),
                            ir::create_extracted_attribute_op(
                                op.target,
                                ir::BindingKind::Property,
                                None,
                                op.name.clone(),
                                None,
                                None,
                                None,
                                SecurityContext::None,
                            ),
                        ))
                    }
                }
                ir::CreateOp::TwoWayListener(op) => {
                    if job_kind != CompilationJobKind::Host {
                        let owner = lookup_element(&elements, op.target);
                        Some((
                            InsertionPlacement::Before(owner),
                            ir::create_extracted_attribute_op(
                                op.target,
                                ir::BindingKind::Property,
                                None,
                                op.name.clone(),
                                None,
                                None,
                                None,
                                SecurityContext::None,
                            ),
                        ))
                    } else {
                        None
                    }
                }
                _ => None,
            };

            if let Some(ext) = listener_extraction {
                insertions.push(ext);
            }

            match &mut unit.create_mut()[create_id] {
                ir::CreateOp::Listener(l) => {
                    process_update_op_list(
                        &mut l.handler_ops,
                        job_kind,
                        &elements,
                        &mut insertions,
                    );
                }
                ir::CreateOp::Animation(a) => {
                    process_update_op_list(
                        &mut a.handler_ops,
                        job_kind,
                        &elements,
                        &mut insertions,
                    );
                }
                ir::CreateOp::AnimationListener(l) => {
                    process_update_op_list(
                        &mut l.handler_ops,
                        job_kind,
                        &elements,
                        &mut insertions,
                    );
                }
                ir::CreateOp::TwoWayListener(l) => {
                    process_update_op_list(
                        &mut l.handler_ops,
                        job_kind,
                        &elements,
                        &mut insertions,
                    );
                }
                ir::CreateOp::RepeaterCreate(r) => {
                    if let Some(track_ops) = &mut r.track_by_ops {
                        process_update_op_list(track_ops, job_kind, &elements, &mut insertions);
                    }
                }
                _ => {}
            }
        }

        // 3. Update ops
        process_update_op_list(unit.update_mut(), job_kind, &elements, &mut insertions);

        // Apply collected `ExtractedAttributeOp` insertions to `unit.create` in exact order.
        apply_insertions(unit, insertions);
    }
}

fn apply_insertions(
    unit: &mut dyn CompilationUnit,
    insertions: Vec<(InsertionPlacement, ir::ExtractedAttributeOp)>,
) {
    for (placement, extracted_op) in insertions {
        match placement {
            InsertionPlacement::Before(owner_id) => {
                unit.create_mut().insert_before(owner_id, extracted_op);
            }
            InsertionPlacement::PushHost => {
                unit.create_mut().push(extracted_op);
            }
        }
    }
}

fn process_update_op_list(
    update_list: &mut ir::OpList<ir::UpdateOp>,
    job_kind: CompilationJobKind,
    elements: &IndexMap<ir::XrefId, ir::OpId>,
    insertions: &mut Vec<(InsertionPlacement, ir::ExtractedAttributeOp)>,
) {
    let ids = update_list.ids();
    for op_id in ids {
        let mut should_remove = false;
        match &update_list[op_id] {
            ir::UpdateOp::Attribute(op) => {
                if let ir::BindingExpression::Expression(expr) = &op.expression
                    && op.is_text_attribute
                {
                    let extracted_op = ir::create_extracted_attribute_op(
                        op.target,
                        if op.is_structural_template_attribute {
                            ir::BindingKind::Template
                        } else {
                            ir::BindingKind::Attribute
                        },
                        op.namespace.clone(),
                        op.name.clone(),
                        Some(expr.clone()),
                        op.i18n_context,
                        op.i18n_message.clone(),
                        op.security_context.clone(),
                    );
                    let placement = if job_kind == CompilationJobKind::Host {
                        InsertionPlacement::PushHost
                    } else {
                        InsertionPlacement::Before(lookup_element(elements, op.target))
                    };
                    insertions.push((placement, extracted_op));
                    should_remove = true;
                }
            }
            ir::UpdateOp::Property(op) => {
                if op.binding_kind != ir::BindingKind::LegacyAnimation
                    && op.binding_kind != ir::BindingKind::Animation
                {
                    let binding_kind = if op.i18n_message.is_some() && op.template_kind.is_none() {
                        // If the binding has an i18n context, it is an i18n attribute, and should
                        // have that kind in the consts array.
                        ir::BindingKind::I18n
                    } else if op.is_structural_template_attribute {
                        ir::BindingKind::Template
                    } else {
                        ir::BindingKind::Property
                    };

                    let owner = lookup_element(elements, op.target);
                    insertions.push((
                        InsertionPlacement::Before(owner),
                        ir::create_extracted_attribute_op(
                            op.target,
                            binding_kind,
                            None,
                            op.name.clone(),
                            None,
                            None,
                            None,
                            op.security_context.clone(),
                        ),
                    ));
                }
            }
            ir::UpdateOp::TwoWayProperty(op) => {
                let owner = lookup_element(elements, op.target);
                insertions.push((
                    InsertionPlacement::Before(owner),
                    ir::create_extracted_attribute_op(
                        op.target,
                        ir::BindingKind::TwoWayProperty,
                        None,
                        op.name.clone(),
                        None,
                        None,
                        None,
                        op.security_context.clone(),
                    ),
                ));
            }
            ir::UpdateOp::StyleProp(op) => {
                if let ir::BindingExpression::Expression(expr) = &op.expression
                    && matches!(ir::as_ir_expression(expr), Some(ir::IrExpression::Empty(_)))
                {
                    let owner = lookup_element(elements, op.target);
                    insertions.push((
                        InsertionPlacement::Before(owner),
                        ir::create_extracted_attribute_op(
                            op.target,
                            ir::BindingKind::Property,
                            None,
                            op.name.clone(),
                            None,
                            None,
                            None,
                            SecurityContext::Style,
                        ),
                    ));
                }
            }
            ir::UpdateOp::ClassProp(op) => {
                if matches!(
                    ir::as_ir_expression(&op.expression),
                    Some(ir::IrExpression::Empty(_))
                ) {
                    let owner = lookup_element(elements, op.target);
                    insertions.push((
                        InsertionPlacement::Before(owner),
                        ir::create_extracted_attribute_op(
                            op.target,
                            ir::BindingKind::Property,
                            None,
                            op.name.clone(),
                            None,
                            None,
                            None,
                            SecurityContext::Style,
                        ),
                    ));
                }
            }
            _ => {}
        }

        if should_remove {
            update_list.remove(op_id);
        }
    }
}

/// Looks up an element in the given map by xref ID.
fn lookup_element(elements: &IndexMap<ir::XrefId, ir::OpId>, xref: ir::XrefId) -> ir::OpId {
    *elements
        .get(&xref)
        .expect("All attributes should have an element-like target.")
}
