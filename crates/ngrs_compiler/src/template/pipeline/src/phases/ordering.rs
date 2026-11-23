//! Port of `@angular/compiler/src/template/pipeline/src/phases/ordering.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/ordering.ts`

use super::super::super::ir::{self, Op};
use super::super::compilation::{CompilationJob, CompilationJobKind};

type TransformFn<T> = fn(Vec<T>) -> Vec<T>;

struct Rule<T> {
    test: fn(&T) -> bool,
    transform: Option<TransformFn<T>>,
}

fn keep_last<T>(mut ops: Vec<T>) -> Vec<T> {
    match ops.pop() {
        Some(last) => vec![last],
        None => Vec::new(),
    }
}

fn host_legacy_animation_listener_test(op: &ir::CreateOp) -> bool {
    matches!(
        op,
        ir::CreateOp::Listener(l) if l.host_listener && l.is_legacy_animation_listener
    )
}

fn basic_listener_kind_test(op: &ir::CreateOp) -> bool {
    match op {
        ir::CreateOp::Listener(l) => !(l.host_listener && l.is_legacy_animation_listener),
        ir::CreateOp::TwoWayListener(_)
        | ir::CreateOp::Animation(_)
        | ir::CreateOp::AnimationListener(_) => true,
        _ => false,
    }
}

const CREATE_ORDERING: &[Rule<ir::CreateOp>] = &[
    Rule {
        test: host_legacy_animation_listener_test,
        transform: None,
    },
    Rule {
        test: basic_listener_kind_test,
        transform: None,
    },
];

fn is_style_map(op: &ir::UpdateOp) -> bool {
    op.kind() == ir::OpKind::StyleMap
}
fn is_class_map(op: &ir::UpdateOp) -> bool {
    op.kind() == ir::OpKind::ClassMap
}
fn is_style_prop(op: &ir::UpdateOp) -> bool {
    op.kind() == ir::OpKind::StyleProp
}
fn is_class_prop(op: &ir::UpdateOp) -> bool {
    op.kind() == ir::OpKind::ClassProp
}
fn is_attribute_any(op: &ir::UpdateOp) -> bool {
    op.kind() == ir::OpKind::Attribute
}
fn is_attribute_interp(op: &ir::UpdateOp) -> bool {
    matches!(
        op,
        ir::UpdateOp::Attribute(a) if matches!(a.expression, ir::BindingExpression::Interpolation(_))
    )
}
fn is_attribute_non_interp(op: &ir::UpdateOp) -> bool {
    matches!(
        op,
        ir::UpdateOp::Attribute(a) if !matches!(a.expression, ir::BindingExpression::Interpolation(_))
    )
}
fn is_property_interp(op: &ir::UpdateOp) -> bool {
    matches!(
        op,
        ir::UpdateOp::Property(p) if matches!(p.expression, ir::BindingExpression::Interpolation(_))
    )
}
fn non_interpolation_property_kind_test(op: &ir::UpdateOp) -> bool {
    match op {
        ir::UpdateOp::Property(p) => !matches!(p.expression, ir::BindingExpression::Interpolation(_)),
        ir::UpdateOp::TwoWayProperty(_) => true,
        _ => false,
    }
}
fn is_control(op: &ir::UpdateOp) -> bool {
    op.kind() == ir::OpKind::Control
}
fn is_dom_property_interp(op: &ir::UpdateOp) -> bool {
    matches!(
        op,
        ir::UpdateOp::DomProperty(p) if matches!(p.expression, ir::BindingExpression::Interpolation(_))
    )
}
fn is_dom_property_non_interp(op: &ir::UpdateOp) -> bool {
    matches!(
        op,
        ir::UpdateOp::DomProperty(p) if !matches!(p.expression, ir::BindingExpression::Interpolation(_))
    )
}

const UPDATE_ORDERING: &[Rule<ir::UpdateOp>] = &[
    Rule {
        test: is_style_map,
        transform: Some(keep_last),
    },
    Rule {
        test: is_class_map,
        transform: Some(keep_last),
    },
    Rule {
        test: is_style_prop,
        transform: None,
    },
    Rule {
        test: is_class_prop,
        transform: None,
    },
    Rule {
        test: is_attribute_interp,
        transform: None,
    },
    Rule {
        test: is_property_interp,
        transform: None,
    },
    Rule {
        test: non_interpolation_property_kind_test,
        transform: None,
    },
    Rule {
        test: is_attribute_non_interp,
        transform: None,
    },
    Rule {
        test: is_control,
        transform: None,
    },
];

const UPDATE_HOST_ORDERING: &[Rule<ir::UpdateOp>] = &[
    Rule {
        test: is_dom_property_interp,
        transform: None,
    },
    Rule {
        test: is_dom_property_non_interp,
        transform: None,
    },
    Rule {
        test: is_attribute_any,
        transform: None,
    },
    Rule {
        test: is_style_map,
        transform: Some(keep_last),
    },
    Rule {
        test: is_class_map,
        transform: Some(keep_last),
    },
    Rule {
        test: is_style_prop,
        transform: None,
    },
    Rule {
        test: is_class_prop,
        transform: None,
    },
];

fn is_handled_op_kind(kind: ir::OpKind) -> bool {
    matches!(
        kind,
        ir::OpKind::Listener
            | ir::OpKind::TwoWayListener
            | ir::OpKind::AnimationListener
            | ir::OpKind::StyleMap
            | ir::OpKind::ClassMap
            | ir::OpKind::StyleProp
            | ir::OpKind::ClassProp
            | ir::OpKind::Property
            | ir::OpKind::TwoWayProperty
            | ir::OpKind::DomProperty
            | ir::OpKind::Attribute
            | ir::OpKind::Animation
            | ir::OpKind::Control
    )
}

/// Reorders creation and update operations within each element/target group to satisfy runtime
/// instruction ordering constraints (e.g. `StyleMap` before `ClassMap` before `StyleProp`, etc.).
pub fn order_ops(job: &mut (impl CompilationJob + ?Sized)) {
    let is_host = job.kind() == CompilationJobKind::Host;
    let update_rules = if is_host {
        UPDATE_HOST_ORDERING
    } else {
        UPDATE_ORDERING
    };

    for unit in job.units_mut() {
        order_within(unit.create_mut(), CREATE_ORDERING, |_| None);
        order_within(unit.update_mut(), update_rules, |op| {
            op.as_depends_on_slot_context()
                .map(ir::DependsOnSlotContextOpTrait::target)
        });
    }
}

fn order_within<T: ir::Op>(
    op_list: &mut ir::OpList<T>,
    ordering: &[Rule<T>],
    target_of: impl Fn(&T) -> Option<ir::XrefId>,
) {
    let mut ops_to_order: Vec<T> = Vec::new();
    let mut first_target_in_group: Option<ir::XrefId> = None;

    let ids = op_list.ids();
    for op_id in ids {
        let kind = op_list[op_id].kind();
        let current_target = target_of(&op_list[op_id]);
        let handled = is_handled_op_kind(kind);

        if !handled
            || (current_target != first_target_in_group
                && first_target_in_group.is_some()
                && current_target.is_some())
        {
            let reordered = reorder(std::mem::take(&mut ops_to_order), ordering);
            op_list.insert_before_many(op_id, reordered);
            first_target_in_group = None;
        }

        if handled {
            let removed = op_list.remove(op_id);
            ops_to_order.push(removed);
            first_target_in_group = current_target.or(first_target_in_group);
        }
    }

    let reordered = reorder(ops_to_order, ordering);
    op_list.push_all(reordered);
}

fn reorder<T>(ops: Vec<T>, ordering: &[Rule<T>]) -> Vec<T> {
    if ops.is_empty() {
        return Vec::new();
    }
    let mut groups: Vec<Vec<T>> = (0..ordering.len()).map(|_| Vec::new()).collect();
    for op in ops {
        let group_idx = ordering
            .iter()
            .position(|rule| (rule.test)(&op))
            .expect("handled op must match at least one ordering rule");
        groups[group_idx].push(op);
    }

    let mut out = Vec::new();
    for (i, group) in groups.into_iter().enumerate() {
        if let Some(transform) = ordering[i].transform {
            out.extend(transform(group));
        } else {
            out.extend(group);
        }
    }
    out
}
