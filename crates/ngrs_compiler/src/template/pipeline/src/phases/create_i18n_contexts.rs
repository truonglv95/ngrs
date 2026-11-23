//! Port of `@angular/compiler/src/template/pipeline/src/phases/create_i18n_contexts.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/create_i18n_contexts.ts`

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::i18n::i18n_ast as i18n;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;
use crate::util::{ParseLocation, ParseSourceFile, ParseSourceSpan};

/// Create one helper context op per i18n block (including generated descending blocks), i18n
/// attribute, and sub-message ICU.
pub fn create_i18n_contexts(job: &mut dyn CompilationJob) {
    let mut extracted_units: Vec<(
        Vec<ir::ArrowFunctionExpr>,
        ir::OpList<ir::CreateOp>,
        ir::OpList<ir::UpdateOp>,
    )> = job
        .units_mut()
        .map(|u| {
            (
                std::mem::take(u.functions_mut()),
                std::mem::take(u.create_mut()),
                std::mem::take(u.update_mut()),
            )
        })
        .collect();

    // 1. Create i18n context ops for i18n attrs.
    let mut attr_context_by_message: Vec<(i18n::Message, ir::XrefId)> = Vec::new();
    for (functions, create, update) in &mut extracted_units {
        let mut new_attr_contexts: Vec<ir::I18nContextOp> = Vec::new();

        for func in functions {
            assign_attr_contexts_in_update_list(
                job,
                &mut func.ops,
                &mut attr_context_by_message,
                &mut new_attr_contexts,
            );
        }

        create.for_each_mut(|op| match op {
            ir::CreateOp::ExtractedAttribute(ext) => {
                if let Some(ref msg) = ext.i18n_message {
                    let ctx_xref = get_or_create_attr_context(
                        job,
                        msg,
                        &mut attr_context_by_message,
                        &mut new_attr_contexts,
                    );
                    ext.i18n_context = Some(ctx_xref);
                }
            }
            ir::CreateOp::Listener(l) => assign_attr_contexts_in_update_list(
                job,
                &mut l.handler_ops,
                &mut attr_context_by_message,
                &mut new_attr_contexts,
            ),
            ir::CreateOp::Animation(a) => assign_attr_contexts_in_update_list(
                job,
                &mut a.handler_ops,
                &mut attr_context_by_message,
                &mut new_attr_contexts,
            ),
            ir::CreateOp::AnimationListener(l) => assign_attr_contexts_in_update_list(
                job,
                &mut l.handler_ops,
                &mut attr_context_by_message,
                &mut new_attr_contexts,
            ),
            ir::CreateOp::TwoWayListener(l) => assign_attr_contexts_in_update_list(
                job,
                &mut l.handler_ops,
                &mut attr_context_by_message,
                &mut new_attr_contexts,
            ),
            ir::CreateOp::RepeaterCreate(r) => {
                if let Some(track_ops) = &mut r.track_by_ops {
                    assign_attr_contexts_in_update_list(
                        job,
                        track_ops,
                        &mut attr_context_by_message,
                        &mut new_attr_contexts,
                    );
                }
            }
            _ => {}
        });

        assign_attr_contexts_in_update_list(
            job,
            update,
            &mut attr_context_by_message,
            &mut new_attr_contexts,
        );

        create.push_all(new_attr_contexts);
    }

    // 2. Create i18n context ops for root i18n blocks.
    let mut block_context_by_i18n_block: HashMap<ir::XrefId, ir::XrefId> = HashMap::new();
    for (_, create, _) in &mut extracted_units {
        let mut new_root_contexts: Vec<ir::I18nContextOp> = Vec::new();
        create.for_each_mut(|op| {
            if let ir::CreateOp::I18nStart(start_op) = op
                && start_op.xref == start_op.root
            {
                let ctx_xref = job.allocate_xref_id();
                let context_op = ir::create_i18n_context_op(
                    ir::I18nContextKind::RootI18n,
                    ctx_xref,
                    Some(start_op.xref),
                    start_op.message.clone(),
                    empty_source_span(),
                );
                new_root_contexts.push(context_op);
                start_op.context = Some(ctx_xref);
                block_context_by_i18n_block.insert(start_op.xref, ctx_xref);
            }
        });
        create.push_all(new_root_contexts);
    }

    // 3. Assign i18n contexts for child i18n blocks (inheriting from their root i18n block).
    for (_, create, _) in &mut extracted_units {
        create.for_each_mut(|op| {
            if let ir::CreateOp::I18nStart(start_op) = op
                && start_op.xref != start_op.root
            {
                let &root_ctx_xref =
                    block_context_by_i18n_block.get(&start_op.root).unwrap_or_else(|| {
                        panic!("AssertionError: Root i18n block i18n context should have been created.")
                    });
                start_op.context = Some(root_ctx_xref);
                block_context_by_i18n_block.insert(start_op.xref, root_ctx_xref);
            }
        });
    }

    // 4. Create or assign i18n contexts for ICUs.
    let mut current_i18n_op: Option<(ir::XrefId, ir::XrefId, String, Option<ir::XrefId>)> = None;
    let mut contexts_promoted_to_icu: HashSet<ir::XrefId> = HashSet::new();

    for (_, create, _) in &mut extracted_units {
        let mut new_icu_contexts: Vec<ir::I18nContextOp> = Vec::new();
        create.for_each_mut(|op| match op {
            ir::CreateOp::I18nStart(start_op) => {
                current_i18n_op = Some((
                    start_op.xref,
                    start_op.root,
                    start_op.message.id.clone(),
                    start_op.context,
                ));
            }
            ir::CreateOp::I18nEnd(_) => {
                current_i18n_op = None;
            }
            ir::CreateOp::IcuStart(icu_op) => {
                let Some((i18n_xref, i18n_root, ref i18n_msg_id, i18n_ctx)) = current_i18n_op
                else {
                    panic!("AssertionError: Unexpected ICU outside of an i18n block.");
                };
                if icu_op.message.id != *i18n_msg_id {
                    // Sub-message inside its parent i18n block message: give it its own context.
                    let ctx_xref = job.allocate_xref_id();
                    let context_op = ir::create_i18n_context_op(
                        ir::I18nContextKind::Icu,
                        ctx_xref,
                        Some(i18n_root),
                        icu_op.message.clone(),
                        empty_source_span(),
                    );
                    new_icu_contexts.push(context_op);
                    icu_op.context = Some(ctx_xref);
                } else {
                    // Only translatable content in its parent i18n block: convert parent's context
                    // into an ICU context.
                    icu_op.context = i18n_ctx;
                    let block_ctx_xref = *block_context_by_i18n_block
                        .get(&i18n_xref)
                        .expect("parent i18n block must have context");
                    contexts_promoted_to_icu.insert(block_ctx_xref);
                }
            }
            _ => {}
        });
        create.push_all(new_icu_contexts);
    }

    if !contexts_promoted_to_icu.is_empty() {
        for (_, create, _) in &mut extracted_units {
            create.for_each_mut(|op| {
                if let ir::CreateOp::I18nContext(ctx_op) = op
                    && contexts_promoted_to_icu.contains(&ctx_op.xref)
                {
                    ctx_op.context_kind = ir::I18nContextKind::Icu;
                }
            });
        }
    }

    for (unit, (functions, create, update)) in job.units_mut().zip(extracted_units) {
        *unit.functions_mut() = functions;
        *unit.create_mut() = create;
        *unit.update_mut() = update;
    }
}

fn get_or_create_attr_context(
    job: &mut dyn CompilationJob,
    message: &i18n::Message,
    attr_context_by_message: &mut Vec<(i18n::Message, ir::XrefId)>,
    new_attr_contexts: &mut Vec<ir::I18nContextOp>,
) -> ir::XrefId {
    if let Some(&(_, xref)) = attr_context_by_message.iter().find(|(m, _)| m == message) {
        return xref;
    }
    let xref = job.allocate_xref_id();
    let i18n_context = ir::create_i18n_context_op(
        ir::I18nContextKind::Attr,
        xref,
        None,
        message.clone(),
        empty_source_span(),
    );
    new_attr_contexts.push(i18n_context);
    attr_context_by_message.push((message.clone(), xref));
    xref
}

fn assign_attr_contexts_in_update_list(
    job: &mut dyn CompilationJob,
    list: &mut ir::OpList<ir::UpdateOp>,
    attr_context_by_message: &mut Vec<(i18n::Message, ir::XrefId)>,
    new_attr_contexts: &mut Vec<ir::I18nContextOp>,
) {
    list.for_each_mut(|op| match op {
        ir::UpdateOp::Binding(b) => {
            if let Some(ref msg) = b.i18n_message {
                b.i18n_context = Some(get_or_create_attr_context(
                    job,
                    msg,
                    attr_context_by_message,
                    new_attr_contexts,
                ));
            }
        }
        ir::UpdateOp::Property(p) => {
            if let Some(ref msg) = p.i18n_message {
                p.i18n_context = Some(get_or_create_attr_context(
                    job,
                    msg,
                    attr_context_by_message,
                    new_attr_contexts,
                ));
            }
        }
        ir::UpdateOp::Attribute(a) => {
            if let Some(ref msg) = a.i18n_message {
                a.i18n_context = Some(get_or_create_attr_context(
                    job,
                    msg,
                    attr_context_by_message,
                    new_attr_contexts,
                ));
            }
        }
        _ => {}
    });
}

fn empty_source_span() -> ParseSourceSpan {
    let file = Arc::new(ParseSourceFile::new(String::new(), String::new()));
    let loc = ParseLocation::new(file, 0, 0, 0);
    ParseSourceSpan::new(loc.clone(), loc)
}
