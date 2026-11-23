//! Port of `@angular/compiler/src/template/pipeline/src/phases/defer_resolve_targets.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/defer_resolve_targets.ts`

use indexmap::IndexMap;

use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::{ComponentCompilationJob, ViewCompilationUnit};

#[derive(Default)]
struct Scope {
    targets: IndexMap<String, (ir::XrefId, ir::SlotHandle)>,
}

fn get_scope_for_view<'a>(
    scopes: &'a mut IndexMap<ir::XrefId, Scope>,
    views: &IndexMap<ir::XrefId, ViewCompilationUnit>,
    view_xref: ir::XrefId,
) -> &'a Scope {
    if !scopes.contains_key(&view_xref) {
        let view = views.get(&view_xref).expect("view must exist");
        let mut scope = Scope::default();
        for op in &view.create {
            if !ir::is_element_or_container_op(op) {
                continue;
            }
            let Some(local_refs) = op.local_refs() else {
                continue;
            };
            match local_refs {
                ir::LocalRefs::None => {}
                ir::LocalRefs::ConstIndex(_) => {
                    panic!("LocalRefs were already processed, but were needed to resolve defer targets.");
                }
                ir::LocalRefs::Refs(refs) => {
                    let slot_op = op
                        .as_consumes_slot()
                        .expect("element or container op must consume slot");
                    for r in refs {
                        if !r.target.is_empty() {
                            continue;
                        }
                        scope.targets.insert(
                            r.name.clone(),
                            (slot_op.xref(), slot_op.handle().clone()),
                        );
                    }
                }
            }
        }
        scopes.insert(view_xref, scope);
    }
    scopes.get(&view_xref).unwrap()
}

/// Resolves local reference target names on `@defer` triggers (`on hover`, `on interaction`,
/// `on viewport`) across enclosing views or default `@placeholder` elements.
pub fn resolve_defer_target_names(job: &mut ComponentCompilationJob<'_>) {
    let mut scopes: IndexMap<ir::XrefId, Scope> = IndexMap::new();
    let view_xrefs: Vec<ir::XrefId> = job.views.keys().copied().collect();

    for unit_xref in view_xrefs {
        // Collect `DeferOp` metadata and `DeferOnOp` indices in this view first so we can query
        // `job.views` without simultaneous mutable borrows.
        let mut defers: IndexMap<ir::XrefId, (ir::XrefId, Option<ir::XrefId>)> = IndexMap::new();
        let mut defer_on_ids: Vec<(ir::OpId, ir::XrefId, ir::DeferOpModifierKind)> = Vec::new();

        for (op_id, op) in job.views[&unit_xref].create.iter_with_ids() {
            match op {
                ir::CreateOp::Defer(d) => {
                    defers.insert(d.xref, (d.main_view, d.placeholder_view));
                }
                ir::CreateOp::DeferOn(on_op) => {
                    defer_on_ids.push((op_id, on_op.defer, on_op.modifier));
                }
                _ => {}
            }
        }

        for (op_id, defer_xref, modifier) in defer_on_ids {
            let &(main_view, placeholder_view) =
                defers.get(&defer_xref).expect("defer op must exist");
            let effective_placeholder_view = if modifier == ir::DeferOpModifierKind::Hydrate {
                Some(main_view)
            } else {
                placeholder_view
            };

            let target_info = {
                let ir::CreateOp::DeferOn(ref on_op) = job.views[&unit_xref].create[op_id] else {
                    unreachable!()
                };
                match &on_op.trigger {
                    ir::DeferTrigger::Idle { .. }
                    | ir::DeferTrigger::Never
                    | ir::DeferTrigger::Immediate
                    | ir::DeferTrigger::Timer { .. } => continue,
                    ir::DeferTrigger::Hover { target }
                    | ir::DeferTrigger::Interaction { target }
                    | ir::DeferTrigger::Viewport { target, .. } => target.target_name.clone(),
                }
            };

            let resolved = resolve_trigger_target(
                &mut scopes,
                &job.views,
                unit_xref,
                target_info.as_deref(),
                effective_placeholder_view,
            );

            if let Some((target_xref, target_view, steps, target_slot)) = resolved
                && let ir::CreateOp::DeferOn(ref mut on_op) =
                    job.views.get_mut(&unit_xref).unwrap().create[op_id]
            {
                let (ir::DeferTrigger::Hover { target: target_mut }
                | ir::DeferTrigger::Interaction { target: target_mut }
                | ir::DeferTrigger::Viewport {
                    target: target_mut, ..
                }) = &mut on_op.trigger
                else {
                    unreachable!()
                };
                target_mut.target_xref = Some(target_xref);
                target_mut.target_view = Some(target_view);
                target_mut.target_slot_view_steps = Some(steps);
                target_mut.target_slot = Some(target_slot);
            }
        }
    }
}

fn resolve_trigger_target(
    scopes: &mut IndexMap<ir::XrefId, Scope>,
    views: &IndexMap<ir::XrefId, ViewCompilationUnit>,
    defer_owner_view: ir::XrefId,
    target_name: Option<&str>,
    placeholder_view: Option<ir::XrefId>,
) -> Option<(ir::XrefId, ir::XrefId, isize, ir::SlotHandle)> {
    let Some(target_name) = target_name else {
        // A `None` target name indicates we should default to the first element in the placeholder
        // block.
        let pv_xref = placeholder_view
            .expect("defer on trigger with no target name must have a placeholder block");
        let placeholder = views
            .get(&pv_xref)
            .expect("AssertionError: could not find placeholder view for defer on trigger");
        for placeholder_op in &placeholder.create {
            if let Some(slot_op) = placeholder_op.as_consumes_slot()
                && (ir::is_element_or_container_op(placeholder_op)
                    || ir::Op::kind(placeholder_op) == ir::OpKind::Projection)
            {
                return Some((slot_op.xref(), pv_xref, -1, slot_op.handle().clone()));
            }
        }
        return None;
    };

    let mut current_view_xref: Option<ir::XrefId> = placeholder_view.or(Some(defer_owner_view));
    let mut step: isize = if placeholder_view.is_some() { -1 } else { 0 };

    while let Some(v_xref) = current_view_xref {
        let scope = get_scope_for_view(scopes, views, v_xref);
        if let Some((xref, slot)) = scope.targets.get(target_name) {
            return Some((*xref, v_xref, step, slot.clone()));
        }

        current_view_xref = views.get(&v_xref).expect("view must exist").parent;
        step += 1;
    }

    None
}
