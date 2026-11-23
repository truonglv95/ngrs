//! Port of `@angular/compiler/src/template/pipeline/src/phases/extract_i18n_messages.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/extract_i18n_messages.ts`

use indexmap::IndexMap;

use crate::output::output_ast as o;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

/// The escape sequence used to indicate message param values.
const ESCAPE: char = '\u{FFFD}';

/// Marker used to indicate an element tag.
const ELEMENT_MARKER: &str = "#";

/// Marker used to indicate a template tag.
const TEMPLATE_MARKER: &str = "*";

/// Marker used to indicate closing of an element or template tag.
const TAG_CLOSE_MARKER: &str = "/";

/// Marker used to indicate the sub-template context.
const CONTEXT_MARKER: &str = ":";

/// Marker used to indicate the start of a list of values.
const LIST_START_MARKER: &str = "[";

/// Marker used to indicate the end of a list of values.
const LIST_END_MARKER: &str = "]";

/// Delimiter used to separate multiple values in a list.
const LIST_DELIMITER: &str = "|";

/// Formats the param maps on extracted message ops into maps of `Expression` objects that can be
/// used in the final output.
pub fn extract_i18n_messages(job: &mut dyn CompilationJob) {
    let mut create_lists: Vec<ir::OpList<ir::CreateOp>> = job
        .units_mut()
        .map(|u| std::mem::take(u.create_mut()))
        .collect();

    // 1. Create an i18n message for each context.
    let mut i18n_messages_by_context: IndexMap<ir::XrefId, (usize, ir::I18nMessageOp)> =
        IndexMap::new();
    let mut i18n_blocks: IndexMap<ir::XrefId, ir::I18nStartOp> = IndexMap::new();
    let mut i18n_contexts: IndexMap<ir::XrefId, ir::I18nContextOp> = IndexMap::new();

    for (unit_idx, create_list) in create_lists.iter().enumerate() {
        for op in create_list {
            match op {
                ir::CreateOp::I18nContext(ctx_op) => {
                    let msg_op = create_i18n_message(job, ctx_op, None);
                    i18n_messages_by_context.insert(ctx_op.xref, (unit_idx, msg_op));
                    i18n_contexts.insert(ctx_op.xref, ctx_op.clone());
                }
                ir::CreateOp::I18nStart(start_op) => {
                    i18n_blocks.insert(start_op.xref, start_op.clone());
                }
                _ => {}
            }
        }
    }

    // 2. Associate sub-messages for ICUs with their root message, format ICU placeholders, and
    // remove ICU ops.
    let mut current_icu: Option<ir::IcuStartOp> = None;
    for create_list in &mut create_lists {
        let ids = create_list.ids();
        for op_id in ids {
            match &create_list[op_id] {
                ir::CreateOp::IcuStart(_) => {
                    let ir::CreateOp::IcuStart(op) = create_list.remove(op_id) else {
                        unreachable!()
                    };
                    let icu_ctx_xref = op.context.expect("ICU start op must have context");
                    current_icu = Some(op.clone());

                    let icu_context = i18n_contexts
                        .get(&icu_ctx_xref)
                        .expect("ICU context must exist");
                    if icu_context.context_kind != ir::I18nContextKind::Icu {
                        continue;
                    }
                    let i18n_block_xref = icu_context
                        .i18n_block
                        .expect("ICU context must have i18n_block");
                    let i18n_block = i18n_blocks
                        .get(&i18n_block_xref)
                        .expect("i18n block must exist");
                    if i18n_block.context == Some(icu_context.xref) {
                        continue;
                    }

                    let root_i18n_block = i18n_blocks
                        .get(&i18n_block.root)
                        .expect("root i18n block must exist");
                    let root_ctx_xref = root_i18n_block
                        .context
                        .expect("root i18n block must have context");
                    assert!(
                        i18n_messages_by_context.contains_key(&root_ctx_xref),
                        "AssertionError: ICU sub-message should belong to a root message."
                    );

                    let sub_msg_xref = {
                        let (_, sub_msg) = i18n_messages_by_context
                            .get_mut(&icu_context.xref)
                            .expect("sub-message must exist");
                        sub_msg.message_placeholder = Some(op.message_placeholder);
                        sub_msg.xref
                    };
                    let (_, root_msg) = i18n_messages_by_context.get_mut(&root_ctx_xref).unwrap();
                    root_msg.sub_messages.push(sub_msg_xref);
                }
                ir::CreateOp::IcuEnd(_) => {
                    current_icu = None;
                    create_list.remove(op_id);
                }
                ir::CreateOp::IcuPlaceholder(_) => {
                    let ir::CreateOp::IcuPlaceholder(op) = create_list.remove(op_id) else {
                        unreachable!()
                    };
                    let Some(ref icu) = current_icu else {
                        panic!("AssertionError: Unexpected ICU placeholder outside of i18n context");
                    };
                    let Some(icu_ctx_xref) = icu.context else {
                        panic!("AssertionError: Unexpected ICU placeholder outside of i18n context");
                    };
                    let (_, msg) = i18n_messages_by_context
                        .get_mut(&icu_ctx_xref)
                        .expect("ICU message must exist");
                    msg.postprocessing_params
                        .insert(op.name.clone(), o::literal(format_icu_placeholder(&op)));
                }
                _ => {}
            }
        }
    }

    for (_, (unit_idx, msg_op)) in i18n_messages_by_context {
        create_lists[unit_idx].push(msg_op);
    }

    for (unit, create_list) in job.units_mut().zip(create_lists) {
        *unit.create_mut() = create_list;
    }
}

fn create_i18n_message(
    job: &mut dyn CompilationJob,
    context: &ir::I18nContextOp,
    message_placeholder: Option<String>,
) -> ir::I18nMessageOp {
    let formatted_params = format_params(&context.params);
    let formatted_postprocessing_params = format_params(&context.postprocessing_params);
    let needs_postprocessing = context.params.values().any(|v| v.len() > 1);
    ir::create_i18n_message_op(
        job.allocate_xref_id(),
        context.xref,
        context.i18n_block,
        context.message.clone(),
        message_placeholder,
        formatted_params,
        formatted_postprocessing_params,
        needs_postprocessing,
    )
}

fn format_icu_placeholder(op: &ir::IcuPlaceholderOp) -> String {
    assert_eq!(
        op.strings.len(),
        op.expression_placeholders.len() + 1,
        "AssertionError: Invalid ICU placeholder with {} strings and {} expressions",
        op.strings.len(),
        op.expression_placeholders.len()
    );
    let values: Vec<String> = op
        .expression_placeholders
        .iter()
        .map(format_value)
        .collect();
    let mut out = String::new();
    for (i, s) in op.strings.iter().enumerate() {
        out.push_str(s);
        if let Some(val) = values.get(i) {
            out.push_str(val);
        }
    }
    out
}

fn format_params(
    params: &IndexMap<String, Vec<ir::I18nParamValue>>,
) -> IndexMap<String, o::Expression> {
    let mut formatted_params = IndexMap::new();
    for (placeholder, placeholder_values) in params {
        if let Some(serialized_values) = format_param_values(placeholder_values) {
            formatted_params.insert(placeholder.clone(), o::literal(serialized_values));
        }
    }
    formatted_params
}

fn format_param_values(values: &[ir::I18nParamValue]) -> Option<String> {
    if values.is_empty() {
        return None;
    }
    let serialized_values: Vec<String> = values.iter().map(format_value).collect();
    if serialized_values.len() == 1 {
        Some(serialized_values.into_iter().next().unwrap())
    } else {
        Some(format!(
            "{LIST_START_MARKER}{}{LIST_END_MARKER}",
            serialized_values.join(LIST_DELIMITER)
        ))
    }
}

fn format_value(value: &ir::I18nParamValue) -> String {
    // Element tags with a structural directive use a special form that concatenates the element
    // and template values.
    if value.flags.contains(ir::I18nParamValueFlags::ElementTag)
        && value.flags.contains(ir::I18nParamValueFlags::TemplateTag)
    {
        let ir::I18nParamValueContent::Compound { element, template } = value.value else {
            panic!(
                "AssertionError: Expected i18n param value to have an element and template slot"
            );
        };
        let element_value = format_value(&ir::I18nParamValue {
            value: ir::I18nParamValueContent::Slot(element),
            sub_template_index: value.sub_template_index,
            flags: ir::I18nParamValueFlags(
                value.flags.bits() & !ir::I18nParamValueFlags::TemplateTag.bits(),
            ),
        });
        let template_value = format_value(&ir::I18nParamValue {
            value: ir::I18nParamValueContent::Slot(template),
            sub_template_index: value.sub_template_index,
            flags: ir::I18nParamValueFlags(
                value.flags.bits() & !ir::I18nParamValueFlags::ElementTag.bits(),
            ),
        });
        if value.flags.contains(ir::I18nParamValueFlags::OpenTag)
            && value.flags.contains(ir::I18nParamValueFlags::CloseTag)
        {
            return format!("{template_value}{element_value}{template_value}");
        }
        return if value.flags.contains(ir::I18nParamValueFlags::CloseTag) {
            format!("{element_value}{template_value}")
        } else {
            format!("{template_value}{element_value}")
        };
    }

    // Self-closing tags use a special form that concatenates the start and close tag values.
    if value.flags.contains(ir::I18nParamValueFlags::OpenTag)
        && value.flags.contains(ir::I18nParamValueFlags::CloseTag)
    {
        let open_part = format_value(&ir::I18nParamValue {
            value: value.value.clone(),
            sub_template_index: value.sub_template_index,
            flags: ir::I18nParamValueFlags(
                value.flags.bits() & !ir::I18nParamValueFlags::CloseTag.bits(),
            ),
        });
        let close_part = format_value(&ir::I18nParamValue {
            value: value.value.clone(),
            sub_template_index: value.sub_template_index,
            flags: ir::I18nParamValueFlags(
                value.flags.bits() & !ir::I18nParamValueFlags::OpenTag.bits(),
            ),
        });
        return format!("{open_part}{close_part}");
    }

    let raw_value = match &value.value {
        ir::I18nParamValueContent::String(s) => s.clone(),
        ir::I18nParamValueContent::Slot(slot) => slot.to_string(),
        ir::I18nParamValueContent::Compound { .. } => {
            panic!("AssertionError: Unexpected compound i18n param value without ElementTag and TemplateTag flags")
        }
    };

    // If there are no special flags, just return the raw value.
    if value.flags == ir::I18nParamValueFlags::None {
        return raw_value;
    }

    // Encode the remaining flags as part of the value.
    let tag_marker = if value.flags.contains(ir::I18nParamValueFlags::ElementTag) {
        ELEMENT_MARKER
    } else if value.flags.contains(ir::I18nParamValueFlags::TemplateTag) {
        TEMPLATE_MARKER
    } else {
        ""
    };
    let close_marker =
        if !tag_marker.is_empty() && value.flags.contains(ir::I18nParamValueFlags::CloseTag) {
            TAG_CLOSE_MARKER
        } else {
            ""
        };
    let context = match value.sub_template_index {
        None => String::new(),
        Some(idx) => format!("{CONTEXT_MARKER}{idx}"),
    };

    format!("{ESCAPE}{close_marker}{tag_marker}{raw_value}{context}{ESCAPE}")
}
