//! Port of `@angular/compiler/src/template/pipeline/src/phases/propagate_i18n_blocks.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/propagate_i18n_blocks.ts`

use super::super::super::ir::{self, Op};
use super::super::compilation::ComponentCompilationJob;

/// Propagates i18n blocks down through child templates that act as placeholders in a root i18n
/// message, assigning an increasing `sub_template_index` to each descending view.
pub fn propagate_i18n_blocks(job: &mut ComponentCompilationJob<'_>) {
    let root_xref = job.root_xref;
    propagate_i18n_blocks_to_templates(job, root_xref, 0);
}

fn propagate_i18n_blocks_to_templates(
    job: &mut ComponentCompilationJob<'_>,
    view_xref: ir::XrefId,
    mut sub_template_index: usize,
) -> usize {
    let mut i18n_block: Option<ir::I18nStartOp> = None;
    let create_ids = job.views[&view_xref].create.ids();

    for op_id in create_ids {
        enum Step {
            None,
            Template {
                xref: ir::XrefId,
                has_placeholder: bool,
            },
            Repeater {
                for_xref: ir::XrefId,
                has_for_placeholder: bool,
                empty_xref: Option<ir::XrefId>,
                has_empty_placeholder: bool,
            },
            Projection {
                fallback_xref: ir::XrefId,
                has_placeholder: bool,
            },
        }

        let step = match &mut job.views.get_mut(&view_xref).expect("view must exist").create[op_id]
        {
            ir::CreateOp::I18nStart(start) => {
                start.sub_template_index = if sub_template_index == 0 {
                    None
                } else {
                    Some(sub_template_index)
                };
                i18n_block = Some(start.clone());
                Step::None
            }
            ir::CreateOp::I18nEnd(_) => {
                if i18n_block
                    .as_ref()
                    .expect("Expected I18nStart before I18nEnd")
                    .sub_template_index
                    .is_none()
                {
                    sub_template_index = 0;
                }
                i18n_block = None;
                Step::None
            }
            ir::CreateOp::ConditionalCreate(c) => Step::Template {
                xref: c.xref,
                has_placeholder: c.i18n_placeholder.is_some(),
            },
            ir::CreateOp::ConditionalBranchCreate(c) => Step::Template {
                xref: c.xref,
                has_placeholder: c.i18n_placeholder.is_some(),
            },
            ir::CreateOp::Template(t) => Step::Template {
                xref: t.xref,
                has_placeholder: t.i18n_placeholder.is_some(),
            },
            ir::CreateOp::RepeaterCreate(r) => Step::Repeater {
                for_xref: r.xref,
                has_for_placeholder: r.i18n_placeholder.is_some(),
                empty_xref: r.empty_view,
                has_empty_placeholder: r.empty_i18n_placeholder.is_some(),
            },
            ir::CreateOp::Projection(p) => match p.fallback_view {
                Some(fallback_xref) => Step::Projection {
                    fallback_xref,
                    has_placeholder: p.fallback_view_i18n_placeholder.is_some(),
                },
                None => Step::None,
            },
            _ => Step::None,
        };

        match step {
            Step::None => {}
            Step::Template {
                xref,
                has_placeholder,
            } => {
                sub_template_index = propagate_i18n_blocks_for_view(
                    job,
                    xref,
                    i18n_block.as_ref(),
                    has_placeholder,
                    sub_template_index,
                );
            }
            Step::Repeater {
                for_xref,
                has_for_placeholder,
                empty_xref,
                has_empty_placeholder,
            } => {
                sub_template_index = propagate_i18n_blocks_for_view(
                    job,
                    for_xref,
                    i18n_block.as_ref(),
                    has_for_placeholder,
                    sub_template_index,
                );
                if let Some(empty_view_xref) = empty_xref {
                    sub_template_index = propagate_i18n_blocks_for_view(
                        job,
                        empty_view_xref,
                        i18n_block.as_ref(),
                        has_empty_placeholder,
                        sub_template_index,
                    );
                }
            }
            Step::Projection {
                fallback_xref,
                has_placeholder,
            } => {
                sub_template_index = propagate_i18n_blocks_for_view(
                    job,
                    fallback_xref,
                    i18n_block.as_ref(),
                    has_placeholder,
                    sub_template_index,
                );
            }
        }
    }

    sub_template_index
}

fn propagate_i18n_blocks_for_view(
    job: &mut ComponentCompilationJob<'_>,
    view_xref: ir::XrefId,
    i18n_block: Option<&ir::I18nStartOp>,
    has_i18n_placeholder: bool,
    mut sub_template_index: usize,
) -> usize {
    if has_i18n_placeholder {
        let Some(parent_i18n) = i18n_block else {
            panic!("Expected template with i18n placeholder to be in an i18n block.");
        };
        sub_template_index += 1;
        wrap_template_with_i18n(job, view_xref, parent_i18n);
    }

    propagate_i18n_blocks_to_templates(job, view_xref, sub_template_index)
}

fn wrap_template_with_i18n(
    job: &mut ComponentCompilationJob<'_>,
    view_xref: ir::XrefId,
    parent_i18n: &ir::I18nStartOp,
) {
    let already_wrapped = job.views[&view_xref]
        .create
        .first_id()
        .is_some_and(|id| job.views[&view_xref].create[id].kind() == ir::OpKind::I18nStart);

    if !already_wrapped {
        let id = job.allocate_xref_id();
        let create = &mut job.views.get_mut(&view_xref).expect("view must exist").create;
        let head = create.head();
        create.insert_after(
            head,
            ir::create_i18n_start_op(id, parent_i18n.message.clone(), Some(parent_i18n.root), None),
        );
        let tail = create.tail();
        create.insert_before(tail, ir::create_i18n_end_op(id, None));
    }
}
