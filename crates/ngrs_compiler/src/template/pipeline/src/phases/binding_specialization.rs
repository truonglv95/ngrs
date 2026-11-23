//! Port of `@angular/compiler/src/template/pipeline/src/phases/binding_specialization.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/binding_specialization.ts`

use std::collections::HashSet;

use crate::ml_parser::tags::split_ns_name;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::{
    CompilationJob, CompilationJobKind, TemplateCompilationMode,
};
use crate::template::pipeline::src::util::attributes::is_aria_attribute;

/// Specializes generic [`ir::BindingOp`] operations into specific property, attribute, animation,
/// DOM property, or two-way property operations.
pub fn specialize_bindings(job: &mut dyn CompilationJob) {
    let mut elements: HashSet<ir::XrefId> = HashSet::new();
    for unit in job.units() {
        for op in unit.create() {
            if !ir::is_element_or_container_op(op) {
                continue;
            }
            if let Some(slot_op) = op.as_consumes_slot() {
                elements.insert(slot_op.xref());
            }
        }
    }

    let job_mode = job.mode();
    let job_kind = job.kind();
    let mut non_bindable_targets: HashSet<ir::XrefId> = HashSet::new();

    for unit in job.units_mut() {
        for func in unit.functions_mut() {
            specialize_in_update_list(
                &mut func.ops,
                job_mode,
                job_kind,
                &elements,
                &mut non_bindable_targets,
            );
        }

        unit.create_mut().for_each_mut(|op| match op {
            ir::CreateOp::Listener(l) => specialize_in_update_list(
                &mut l.handler_ops,
                job_mode,
                job_kind,
                &elements,
                &mut non_bindable_targets,
            ),
            ir::CreateOp::Animation(a) => specialize_in_update_list(
                &mut a.handler_ops,
                job_mode,
                job_kind,
                &elements,
                &mut non_bindable_targets,
            ),
            ir::CreateOp::AnimationListener(l) => specialize_in_update_list(
                &mut l.handler_ops,
                job_mode,
                job_kind,
                &elements,
                &mut non_bindable_targets,
            ),
            ir::CreateOp::TwoWayListener(l) => specialize_in_update_list(
                &mut l.handler_ops,
                job_mode,
                job_kind,
                &elements,
                &mut non_bindable_targets,
            ),
            ir::CreateOp::RepeaterCreate(r) => {
                if let Some(track_ops) = &mut r.track_by_ops {
                    specialize_in_update_list(
                        track_ops,
                        job_mode,
                        job_kind,
                        &elements,
                        &mut non_bindable_targets,
                    );
                }
            }
            _ => {}
        });

        specialize_in_update_list(
            unit.update_mut(),
            job_mode,
            job_kind,
            &elements,
            &mut non_bindable_targets,
        );
    }

    if !non_bindable_targets.is_empty() {
        for unit in job.units_mut() {
            unit.create_mut().for_each_mut(|op| match op {
                ir::CreateOp::Element(el) if non_bindable_targets.contains(&el.xref) => {
                    el.non_bindable = true;
                }
                ir::CreateOp::ElementStart(el) if non_bindable_targets.contains(&el.xref) => {
                    el.non_bindable = true;
                }
                ir::CreateOp::Container(c) if non_bindable_targets.contains(&c.xref) => {
                    c.non_bindable = true;
                }
                ir::CreateOp::ContainerStart(c) if non_bindable_targets.contains(&c.xref) => {
                    c.non_bindable = true;
                }
                ir::CreateOp::Template(t) if non_bindable_targets.contains(&t.xref) => {
                    t.non_bindable = true;
                }
                ir::CreateOp::RepeaterCreate(r) if non_bindable_targets.contains(&r.xref) => {
                    r.non_bindable = true;
                }
                ir::CreateOp::ConditionalCreate(c) if non_bindable_targets.contains(&c.xref) => {
                    c.non_bindable = true;
                }
                ir::CreateOp::ConditionalBranchCreate(c)
                    if non_bindable_targets.contains(&c.xref) =>
                {
                    c.non_bindable = true;
                }
                ir::CreateOp::BoundaryCreate(b) if non_bindable_targets.contains(&b.xref) => {
                    b.non_bindable = true;
                }
                _ => {}
            });
        }
    }
}

fn specialize_in_update_list(
    list: &mut ir::OpList<ir::UpdateOp>,
    job_mode: TemplateCompilationMode,
    job_kind: CompilationJobKind,
    elements: &HashSet<ir::XrefId>,
    non_bindable_targets: &mut HashSet<ir::XrefId>,
) {
    let ids = list.ids();
    for op_id in ids {
        if !matches!(&list[op_id], ir::UpdateOp::Binding(_)) {
            continue;
        }
        let ir::UpdateOp::Binding(op) = list[op_id].clone() else {
            unreachable!()
        };

        match op.binding_kind {
            ir::BindingKind::Attribute => {
                if op.name == "ngNonBindable" {
                    list.remove(op_id);
                    assert!(
                        elements.contains(&op.target),
                        "All attributes should have an element-like target."
                    );
                    non_bindable_targets.insert(op.target);
                } else if op.name.starts_with("animate.") {
                    let animation_kind = if op.name == "animate.enter" {
                        ir::AnimationKind::Enter
                    } else {
                        ir::AnimationKind::Leave
                    };
                    list.replace(
                        op_id,
                        ir::create_animation_binding_op(
                            op.name,
                            op.target,
                            animation_kind,
                            op.expression,
                            op.security_context,
                            op.source_span,
                            ir::AnimationBindingKind::String,
                        ),
                    );
                } else {
                    let (namespace, name) = split_ns_name(&op.name, false);
                    let ns_owned = namespace.map(str::to_string);
                    let name_owned = name.to_string();
                    list.replace(
                        op_id,
                        ir::create_attribute_op(
                            op.target,
                            ns_owned,
                            name_owned,
                            op.expression,
                            op.security_context,
                            op.is_text_attribute,
                            op.is_structural_template_attribute,
                            op.template_kind,
                            op.i18n_message,
                            op.source_span,
                        ),
                    );
                }
            }
            ir::BindingKind::Animation => {
                let animation_kind = if op.name == "animate.enter" {
                    ir::AnimationKind::Enter
                } else {
                    ir::AnimationKind::Leave
                };
                list.replace(
                    op_id,
                    ir::create_animation_binding_op(
                        op.name,
                        op.target,
                        animation_kind,
                        op.expression,
                        op.security_context,
                        op.source_span,
                        ir::AnimationBindingKind::Value,
                    ),
                );
            }
            ir::BindingKind::Property | ir::BindingKind::LegacyAnimation => {
                // Convert a property binding targeting an ARIA attribute (e.g. [aria-label]) into an
                // attribute binding when we know it can't also target an input. Note that a `Host` job
                // is always `DomOnly`, so this condition must be checked first.
                if job_mode == TemplateCompilationMode::DomOnly && is_aria_attribute(&op.name) {
                    list.replace(
                        op_id,
                        ir::create_attribute_op(
                            op.target,
                            None,
                            op.name,
                            op.expression,
                            op.security_context,
                            false,
                            op.is_structural_template_attribute,
                            op.template_kind,
                            op.i18n_message,
                            op.source_span,
                        ),
                    );
                } else if job_kind == CompilationJobKind::Host {
                    list.replace(
                        op_id,
                        ir::create_dom_property_op(
                            op.name,
                            op.expression,
                            op.binding_kind,
                            op.i18n_context,
                            op.security_context,
                            op.source_span,
                        ),
                    );
                } else {
                    list.replace(
                        op_id,
                        ir::create_property_op(
                            op.target,
                            op.name,
                            op.expression,
                            op.binding_kind,
                            op.security_context,
                            op.is_structural_template_attribute,
                            op.template_kind,
                            op.i18n_context,
                            op.i18n_message,
                            op.source_span,
                        ),
                    );
                }
            }
            ir::BindingKind::TwoWayProperty => {
                let ir::BindingExpression::Expression(expr) = op.expression else {
                    panic!(
                        "Expected value of two-way property binding \"{}\" to be an expression",
                        op.name
                    );
                };

                list.replace(
                    op_id,
                    ir::create_two_way_property_op(
                        op.target,
                        op.name,
                        expr,
                        op.security_context,
                        op.is_structural_template_attribute,
                        op.template_kind,
                        op.i18n_context,
                        op.i18n_message,
                        op.source_span,
                    ),
                );
            }
            ir::BindingKind::I18n
            | ir::BindingKind::ClassName
            | ir::BindingKind::StyleProperty
            | ir::BindingKind::Template => {
                panic!("Unhandled binding of kind {:?}", op.binding_kind);
            }
        }
    }
}
