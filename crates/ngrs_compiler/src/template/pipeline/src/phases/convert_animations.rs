//! Port of `@angular/compiler/src/template/pipeline/src/phases/convert_animations.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/convert_animations.ts`

use indexmap::IndexMap;

use crate::output::output_ast as o;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::{CompilationJob, CompilationJobKind};

/// Converts `AnimationBindingOp`s in update lists into `AnimationStringOp` or `AnimationOp`
/// creation instructions.
pub fn convert_animations(job: &mut dyn CompilationJob) {
    let job_kind = job.kind();
    for unit in job.units_mut() {
        let mut elements: IndexMap<ir::XrefId, ir::OpId> = IndexMap::new();
        for (op_id, op) in unit.create().iter_with_ids() {
            if !ir::is_element_or_container_op(op) {
                continue;
            }
            if let Some(slot_op) = op.as_consumes_slot() {
                elements.insert(slot_op.xref(), op_id);
            }
        }

        let mut extracted_animations: Vec<(ir::XrefId, ir::CreateOp)> = Vec::new();

        for func in unit.functions_mut() {
            extract_animation_bindings(&mut func.ops, &mut extracted_animations);
        }

        unit.create_mut().for_each_mut(|op| match op {
            ir::CreateOp::Listener(l) => {
                extract_animation_bindings(&mut l.handler_ops, &mut extracted_animations);
            }
            ir::CreateOp::Animation(a) => {
                extract_animation_bindings(&mut a.handler_ops, &mut extracted_animations);
            }
            ir::CreateOp::AnimationListener(l) => {
                extract_animation_bindings(&mut l.handler_ops, &mut extracted_animations);
            }
            ir::CreateOp::TwoWayListener(l) => {
                extract_animation_bindings(&mut l.handler_ops, &mut extracted_animations);
            }
            ir::CreateOp::RepeaterCreate(r) => {
                if let Some(track_ops) = &mut r.track_by_ops {
                    extract_animation_bindings(track_ops, &mut extracted_animations);
                }
            }
            _ => {}
        });

        extract_animation_bindings(unit.update_mut(), &mut extracted_animations);

        for (target, create_animation_op) in extracted_animations {
            if job_kind == CompilationJobKind::Host {
                unit.create_mut().push(create_animation_op);
            } else {
                let target_id = lookup_element(&elements, target);
                unit.create_mut().insert_after(target_id, create_animation_op);
            }
        }
    }
}

fn lookup_element(elements: &IndexMap<ir::XrefId, ir::OpId>, xref: ir::XrefId) -> ir::OpId {
    *elements
        .get(&xref)
        .expect("All attributes should have an element-like target.")
}

fn extract_animation_bindings(
    list: &mut ir::OpList<ir::UpdateOp>,
    out: &mut Vec<(ir::XrefId, ir::CreateOp)>,
) {
    let ids = list.ids();
    for op_id in ids {
        if matches!(&list[op_id], ir::UpdateOp::AnimationBinding(_)) {
            let ir::UpdateOp::AnimationBinding(op) = list.remove(op_id) else {
                unreachable!()
            };
            let target = op.target;
            out.push((target, get_animation_op(op)));
        }
    }
}

fn get_animation_op(op: ir::AnimationBindingOp) -> ir::CreateOp {
    let animation_kind = if op.name == "animate.enter" {
        ir::AnimationKind::Enter
    } else {
        ir::AnimationKind::Leave
    };

    if op.animation_binding_kind == ir::AnimationBindingKind::String {
        ir::CreateOp::AnimationString(ir::create_animation_string_op(
            op.name,
            op.target,
            animation_kind,
            op.expression,
            op.security_context,
            op.source_span,
        ))
    } else {
        let ir::BindingExpression::Expression(expression) = op.expression else {
            panic!("Expected animation value binding to be an expression");
        };
        let expr_span = expression.source_span().cloned();
        let ret_stmt = o::Statement::Return(o::ReturnStmt::new(expression, expr_span, Vec::new()));
        ir::CreateOp::Animation(ir::create_animation_op(
            op.name,
            op.target,
            animation_kind,
            vec![ir::UpdateOp::Statement(ir::create_statement_op(ret_stmt))],
            op.security_context,
            op.source_span,
        ))
    }
}
