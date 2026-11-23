//! Port of `@angular/compiler/src/template/pipeline/src/phases/resolve_i18n_element_placeholders.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/resolve_i18n_element_placeholders.ts`

use std::collections::HashMap;

use indexmap::IndexMap;

use crate::i18n::i18n_ast as i18n;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

#[derive(Clone, Copy)]
struct PendingStructuralDirective {
    slot: usize,
}

#[derive(Clone, Copy)]
struct CurrentI18nOps {
    context_xref: ir::XrefId,
    sub_template_index: Option<usize>,
}

/// Resolves the element and template tag placeholders in i18n messages.
pub fn resolve_i18n_element_placeholders(job: &mut (impl CompilationJob + ?Sized)) {
    let mut i18n_contexts: IndexMap<ir::XrefId, ir::I18nContextOp> = IndexMap::new();
    let mut elements: HashMap<ir::XrefId, ir::ElementStartOp> = HashMap::new();
    let mut views_create: HashMap<ir::XrefId, Vec<ir::CreateOp>> = HashMap::new();

    for unit in job.units() {
        let mut ops_vec = Vec::with_capacity(unit.create().len());
        for op in unit.create() {
            match op {
                ir::CreateOp::I18nContext(ctx) => {
                    i18n_contexts.insert(ctx.xref, ctx.clone());
                }
                ir::CreateOp::ElementStart(el) => {
                    elements.insert(el.xref, el.clone());
                }
                _ => {}
            }
            ops_vec.push(op.clone());
        }
        views_create.insert(unit.xref(), ops_vec);
    }

    if i18n_contexts.is_empty() {
        return;
    }

    resolve_placeholders_for_view(
        job.root_xref(),
        &views_create,
        &mut i18n_contexts,
        &elements,
        None,
    );

    for unit in job.units_mut() {
        unit.create_mut().for_each_mut(|op| {
            if let ir::CreateOp::I18nContext(ctx) = op
                && let Some(updated) = i18n_contexts.swap_remove(&ctx.xref)
            {
                *ctx = updated;
            }
        });
    }
}

fn resolve_placeholders_for_view(
    view_xref: ir::XrefId,
    views_create: &HashMap<ir::XrefId, Vec<ir::CreateOp>>,
    i18n_contexts: &mut IndexMap<ir::XrefId, ir::I18nContextOp>,
    elements: &HashMap<ir::XrefId, ir::ElementStartOp>,
    mut pending_structural_directive: Option<PendingStructuralDirective>,
) {
    let Some(create_ops) = views_create.get(&view_xref) else {
        return;
    };

    let mut current_ops: Option<CurrentI18nOps> = None;
    let mut pending_structural_directive_closes: HashMap<ir::XrefId, PendingStructuralDirective> =
        HashMap::new();

    for op in create_ops {
        match op {
            ir::CreateOp::I18nStart(start_op) => {
                let context_xref = start_op
                    .context
                    .expect("Could not find i18n context for i18n op");
                assert!(
                    i18n_contexts.contains_key(&context_xref),
                    "Could not find i18n context for i18n op"
                );
                current_ops = Some(CurrentI18nOps {
                    context_xref,
                    sub_template_index: start_op.sub_template_index,
                });
            }
            ir::CreateOp::I18nEnd(_) => {
                current_ops = None;
            }
            ir::CreateOp::ElementStart(el) => {
                if let Some(placeholder) = &el.i18n_placeholder {
                    let cur = current_ops
                        .expect("i18n tag placeholder should only occur inside an i18n block");
                    let ctx = i18n_contexts.get_mut(&cur.context_xref).unwrap();
                    record_element_start(
                        el.handle.slot().expect("element slot must be allocated"),
                        placeholder,
                        ctx,
                        cur.sub_template_index,
                        pending_structural_directive,
                    );
                    if let Some(pending) = pending_structural_directive
                        && !placeholder.close_name.is_empty()
                    {
                        pending_structural_directive_closes.insert(el.xref, pending);
                    }
                    pending_structural_directive = None;
                }
            }
            ir::CreateOp::ElementEnd(end_op) => {
                if let Some(start_op) = elements.get(&end_op.xref)
                    && let Some(placeholder) = &start_op.i18n_placeholder
                {
                    let cur = current_ops.expect(
                        "AssertionError: i18n tag placeholder should only occur inside an i18n block",
                    );
                    let ctx = i18n_contexts.get_mut(&cur.context_xref).unwrap();
                    record_element_close(
                        start_op
                            .handle
                            .slot()
                            .expect("element slot must be allocated"),
                        placeholder,
                        ctx,
                        cur.sub_template_index,
                        pending_structural_directive_closes.remove(&end_op.xref),
                    );
                }
            }
            ir::CreateOp::Projection(proj) => {
                if let Some(placeholder) = &proj.i18n_placeholder {
                    let cur = current_ops
                        .expect("i18n tag placeholder should only occur inside an i18n block");
                    let slot = proj
                        .handle
                        .slot()
                        .expect("projection slot must be allocated");
                    let ctx = i18n_contexts.get_mut(&cur.context_xref).unwrap();
                    record_element_start(
                        slot,
                        placeholder,
                        ctx,
                        cur.sub_template_index,
                        pending_structural_directive,
                    );
                    record_element_close(
                        slot,
                        placeholder,
                        ctx,
                        cur.sub_template_index,
                        pending_structural_directive,
                    );
                    pending_structural_directive = None;
                }

                if let Some(fallback_view) = proj.fallback_view {
                    if let Some(fallback_ph) = &proj.fallback_view_i18n_placeholder {
                        let cur = current_ops
                            .expect("i18n tag placeholder should only occur inside an i18n block");
                        let slot = proj
                            .handle
                            .slot()
                            .expect("projection slot must be allocated");
                        {
                            let ctx = i18n_contexts.get_mut(&cur.context_xref).unwrap();
                            record_template_start(
                                views_create,
                                fallback_view,
                                slot,
                                &fallback_ph.start_name,
                                &fallback_ph.close_name,
                                ctx,
                                cur.sub_template_index,
                                pending_structural_directive,
                            );
                        }
                        resolve_placeholders_for_view(
                            fallback_view,
                            views_create,
                            i18n_contexts,
                            elements,
                            None,
                        );
                        {
                            let ctx = i18n_contexts.get_mut(&cur.context_xref).unwrap();
                            record_template_close(
                                views_create,
                                fallback_view,
                                slot,
                                &fallback_ph.close_name,
                                ctx,
                                cur.sub_template_index,
                                pending_structural_directive,
                            );
                        }
                        pending_structural_directive = None;
                    } else {
                        resolve_placeholders_for_view(
                            fallback_view,
                            views_create,
                            i18n_contexts,
                            elements,
                            None,
                        );
                    }
                }
            }
            ir::CreateOp::ConditionalCreate(c) => {
                handle_template_like_op(
                    c.xref,
                    &c.handle,
                    c.template_kind,
                    c.i18n_placeholder.as_ref(),
                    views_create,
                    i18n_contexts,
                    elements,
                    current_ops,
                    &mut pending_structural_directive,
                );
            }
            ir::CreateOp::ConditionalBranchCreate(c) => {
                handle_template_like_op(
                    c.xref,
                    &c.handle,
                    c.template_kind,
                    c.i18n_placeholder.as_ref(),
                    views_create,
                    i18n_contexts,
                    elements,
                    current_ops,
                    &mut pending_structural_directive,
                );
            }
            ir::CreateOp::Template(t) => {
                handle_template_like_op(
                    t.xref,
                    &t.handle,
                    t.template_kind,
                    t.i18n_placeholder.as_ref(),
                    views_create,
                    i18n_contexts,
                    elements,
                    current_ops,
                    &mut pending_structural_directive,
                );
            }
            ir::CreateOp::RepeaterCreate(rep) => {
                assert!(
                    pending_structural_directive.is_none(),
                    "AssertionError: Unexpected structural directive associated with @for block"
                );
                let base_slot = rep.handle.slot().expect("repeater slot must be allocated");
                let for_slot = base_slot + 1;

                if let Some(ph) = &rep.i18n_placeholder {
                    let cur = current_ops
                        .expect("i18n tag placeholder should only occur inside an i18n block");
                    {
                        let ctx = i18n_contexts.get_mut(&cur.context_xref).unwrap();
                        record_template_start(
                            views_create,
                            rep.xref,
                            for_slot,
                            &ph.start_name,
                            &ph.close_name,
                            ctx,
                            cur.sub_template_index,
                            pending_structural_directive,
                        );
                    }
                    resolve_placeholders_for_view(
                        rep.xref,
                        views_create,
                        i18n_contexts,
                        elements,
                        None,
                    );
                    {
                        let ctx = i18n_contexts.get_mut(&cur.context_xref).unwrap();
                        record_template_close(
                            views_create,
                            rep.xref,
                            for_slot,
                            &ph.close_name,
                            ctx,
                            cur.sub_template_index,
                            pending_structural_directive,
                        );
                    }
                    pending_structural_directive = None;
                } else {
                    resolve_placeholders_for_view(
                        rep.xref,
                        views_create,
                        i18n_contexts,
                        elements,
                        None,
                    );
                }

                if let Some(empty_view) = rep.empty_view {
                    let empty_slot = base_slot + 2;
                    if let Some(empty_ph) = &rep.empty_i18n_placeholder {
                        let cur = current_ops
                            .expect("i18n tag placeholder should only occur inside an i18n block");
                        {
                            let ctx = i18n_contexts.get_mut(&cur.context_xref).unwrap();
                            record_template_start(
                                views_create,
                                empty_view,
                                empty_slot,
                                &empty_ph.start_name,
                                &empty_ph.close_name,
                                ctx,
                                cur.sub_template_index,
                                pending_structural_directive,
                            );
                        }
                        resolve_placeholders_for_view(
                            empty_view,
                            views_create,
                            i18n_contexts,
                            elements,
                            None,
                        );
                        {
                            let ctx = i18n_contexts.get_mut(&cur.context_xref).unwrap();
                            record_template_close(
                                views_create,
                                empty_view,
                                empty_slot,
                                &empty_ph.close_name,
                                ctx,
                                cur.sub_template_index,
                                pending_structural_directive,
                            );
                        }
                        pending_structural_directive = None;
                    } else {
                        resolve_placeholders_for_view(
                            empty_view,
                            views_create,
                            i18n_contexts,
                            elements,
                            None,
                        );
                    }
                }
            }
            _ => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_template_like_op(
    child_view_xref: ir::XrefId,
    handle: &ir::SlotHandle,
    template_kind: ir::TemplateKind,
    i18n_placeholder: Option<&ir::TemplateI18nPlaceholder>,
    views_create: &HashMap<ir::XrefId, Vec<ir::CreateOp>>,
    i18n_contexts: &mut IndexMap<ir::XrefId, ir::I18nContextOp>,
    elements: &HashMap<ir::XrefId, ir::ElementStartOp>,
    current_ops: Option<CurrentI18nOps>,
    pending_structural_directive: &mut Option<PendingStructuralDirective>,
) {
    let Some(placeholder) = i18n_placeholder else {
        resolve_placeholders_for_view(
            child_view_xref,
            views_create,
            i18n_contexts,
            elements,
            None,
        );
        return;
    };

    let cur = current_ops.expect("i18n tag placeholder should only occur inside an i18n block");
    let slot = handle.slot().expect("template slot must be allocated");

    if template_kind == ir::TemplateKind::Structural {
        resolve_placeholders_for_view(
            child_view_xref,
            views_create,
            i18n_contexts,
            elements,
            Some(PendingStructuralDirective { slot }),
        );
    } else {
        let (start_name, close_name) = placeholder_names(placeholder);
        {
            let ctx = i18n_contexts.get_mut(&cur.context_xref).unwrap();
            record_template_start(
                views_create,
                child_view_xref,
                slot,
                start_name,
                close_name,
                ctx,
                cur.sub_template_index,
                *pending_structural_directive,
            );
        }
        resolve_placeholders_for_view(
            child_view_xref,
            views_create,
            i18n_contexts,
            elements,
            None,
        );
        {
            let ctx = i18n_contexts.get_mut(&cur.context_xref).unwrap();
            record_template_close(
                views_create,
                child_view_xref,
                slot,
                close_name,
                ctx,
                cur.sub_template_index,
                *pending_structural_directive,
            );
        }
        *pending_structural_directive = None;
    }
}

fn placeholder_names(ph: &ir::TemplateI18nPlaceholder) -> (&str, &str) {
    match ph {
        ir::TemplateI18nPlaceholder::Tag(t) => (&t.start_name, &t.close_name),
        ir::TemplateI18nPlaceholder::Block(b) => (&b.start_name, &b.close_name),
    }
}

fn record_element_start(
    slot: usize,
    placeholder: &i18n::TagPlaceholder,
    i18n_context: &mut ir::I18nContextOp,
    sub_template_index: Option<usize>,
    structural_directive: Option<PendingStructuralDirective>,
) {
    let mut flags = ir::I18nParamValueFlags::ElementTag | ir::I18nParamValueFlags::OpenTag;
    let value = if let Some(sd) = structural_directive {
        flags |= ir::I18nParamValueFlags::TemplateTag;
        ir::I18nParamValueContent::Compound {
            element: slot,
            template: sd.slot,
        }
    } else {
        ir::I18nParamValueContent::Slot(slot)
    };
    if placeholder.close_name.is_empty() {
        flags |= ir::I18nParamValueFlags::CloseTag;
    }
    add_param(
        &mut i18n_context.params,
        &placeholder.start_name,
        value,
        sub_template_index,
        flags,
    );
}

fn record_element_close(
    slot: usize,
    placeholder: &i18n::TagPlaceholder,
    i18n_context: &mut ir::I18nContextOp,
    sub_template_index: Option<usize>,
    structural_directive: Option<PendingStructuralDirective>,
) {
    if !placeholder.close_name.is_empty() {
        let mut flags = ir::I18nParamValueFlags::ElementTag | ir::I18nParamValueFlags::CloseTag;
        let value = if let Some(sd) = structural_directive {
            flags |= ir::I18nParamValueFlags::TemplateTag;
            ir::I18nParamValueContent::Compound {
                element: slot,
                template: sd.slot,
            }
        } else {
            ir::I18nParamValueContent::Slot(slot)
        };
        add_param(
            &mut i18n_context.params,
            &placeholder.close_name,
            value,
            sub_template_index,
            flags,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn record_template_start(
    views_create: &HashMap<ir::XrefId, Vec<ir::CreateOp>>,
    view_xref: ir::XrefId,
    slot: usize,
    start_name: &str,
    close_name: &str,
    i18n_context: &mut ir::I18nContextOp,
    i18n_block_sub_template_index: Option<usize>,
    structural_directive: Option<PendingStructuralDirective>,
) {
    let mut flags = ir::I18nParamValueFlags::TemplateTag | ir::I18nParamValueFlags::OpenTag;
    if close_name.is_empty() {
        flags |= ir::I18nParamValueFlags::CloseTag;
    }
    if let Some(sd) = structural_directive {
        add_param(
            &mut i18n_context.params,
            start_name,
            ir::I18nParamValueContent::Slot(sd.slot),
            i18n_block_sub_template_index,
            flags,
        );
    }
    let child_sub_template_index = get_sub_template_index_for_template_tag(
        views_create,
        i18n_block_sub_template_index,
        view_xref,
    );
    add_param(
        &mut i18n_context.params,
        start_name,
        ir::I18nParamValueContent::Slot(slot),
        child_sub_template_index,
        flags,
    );
}

fn record_template_close(
    views_create: &HashMap<ir::XrefId, Vec<ir::CreateOp>>,
    view_xref: ir::XrefId,
    slot: usize,
    close_name: &str,
    i18n_context: &mut ir::I18nContextOp,
    i18n_block_sub_template_index: Option<usize>,
    structural_directive: Option<PendingStructuralDirective>,
) {
    let flags = ir::I18nParamValueFlags::TemplateTag | ir::I18nParamValueFlags::CloseTag;
    if !close_name.is_empty() {
        let child_sub_template_index = get_sub_template_index_for_template_tag(
            views_create,
            i18n_block_sub_template_index,
            view_xref,
        );
        add_param(
            &mut i18n_context.params,
            close_name,
            ir::I18nParamValueContent::Slot(slot),
            child_sub_template_index,
            flags,
        );
        if let Some(sd) = structural_directive {
            add_param(
                &mut i18n_context.params,
                close_name,
                ir::I18nParamValueContent::Slot(sd.slot),
                i18n_block_sub_template_index,
                flags,
            );
        }
    }
}

fn get_sub_template_index_for_template_tag(
    views_create: &HashMap<ir::XrefId, Vec<ir::CreateOp>>,
    fallback_sub_template_index: Option<usize>,
    view_xref: ir::XrefId,
) -> Option<usize> {
    if let Some(ops) = views_create.get(&view_xref) {
        for child_op in ops {
            if let ir::CreateOp::I18nStart(start_op) = child_op {
                return start_op.sub_template_index;
            }
        }
    }
    fallback_sub_template_index
}

fn add_param(
    params: &mut IndexMap<String, Vec<ir::I18nParamValue>>,
    placeholder: &str,
    value: ir::I18nParamValueContent,
    sub_template_index: Option<usize>,
    flags: ir::I18nParamValueFlags,
) {
    params
        .entry(placeholder.to_string())
        .or_default()
        .push(ir::I18nParamValue {
            value,
            sub_template_index,
            flags,
        });
}
