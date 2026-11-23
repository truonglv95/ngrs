//! Port of `@angular/compiler/src/template/pipeline/src/phases/i18n_const_collection.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/i18n_const_collection.ts`

use std::collections::HashSet;

use indexmap::IndexMap;

use crate::constant_pool::ConstantPool;
use crate::i18n::i18n_ast as i18n;
use crate::output::map_util::map_literal;
use crate::output::output_ast as o;
use crate::render3::r3_identifiers::Identifiers;
use crate::render3::view::i18n::get_msg_utils::create_google_get_msg_statements;
use crate::render3::view::i18n::localize_utils::create_localize_statements;
use crate::render3::view::i18n::util::format_i18n_placeholder_names_in_map;
use crate::util::sanitize_identifier;

use super::super::super::ir;
use super::super::compilation::{AnyOpRef, CompilationUnit, ComponentCompilationJob};

const NG_I18N_CLOSURE_MODE: &str = "ngI18nClosureMode";
const TRANSLATION_VAR_PREFIX: &str = "i18n_";
const I18N_ICU_MAPPING_PREFIX: &str = "I18N_EXP_";
const ESCAPE: char = '\u{FFFD}';
const CLOSURE_TRANSLATION_VAR_PREFIX: &str = "MSG_";
const MESSAGE_EXTRACTION_LIMIT: usize = 250;

fn get_translation_const_prefix(extra: &str) -> String {
    format!("{CLOSURE_TRANSLATION_VAR_PREFIX}{extra}").to_uppercase()
}

fn declare_i18n_variable(variable: &o::ReadVarExpr) -> o::Statement {
    o::Statement::DeclareVar(o::DeclareVarStmt::new(
        variable.name.clone(),
        None,
        Some(o::INFERRED_TYPE),
        o::StmtModifier::None,
        variable.source_span.clone(),
        Vec::new(),
    ))
}

/// Lifts i18n messages and attribute configs into the component `consts` array and `ConstantPool`.
pub fn collect_i18n_consts(job: &mut ComponentCompilationJob<'_>) {
    let mut file_based_i18n_suffix: String = job
        .relative_context_file_path
        .encode_utf16()
        .map(|u| {
            if matches!(u as u8, b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9') && u <= 0x7F {
                (u as u8 as char).to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    file_based_i18n_suffix.push('_');

    // Step One: Build lookup maps across all compilation units.
    let mut extracted_attributes_by_i18n_context: IndexMap<
        ir::XrefId,
        Vec<(ir::XrefId, ir::OpId)>,
    > = IndexMap::new();
    let mut i18n_attributes_by_element: IndexMap<ir::XrefId, (ir::XrefId, ir::OpId)> =
        IndexMap::new();
    let mut i18n_expressions_by_element: IndexMap<ir::XrefId, Vec<ir::I18nExpressionOp>> =
        IndexMap::new();
    let mut messages: IndexMap<ir::XrefId, ir::I18nMessageOp> = IndexMap::new();

    let view_xrefs: Vec<ir::XrefId> = job.views.keys().copied().collect();

    for &view_xref in &view_xrefs {
        let create_ids = job.views[&view_xref].create.ids();
        for op_id in create_ids {
            match &mut job.views.get_mut(&view_xref).expect("view must exist").create[op_id] {
                ir::CreateOp::ExtractedAttribute(attr) => {
                    if let Some(ctx_id) = attr.i18n_context {
                        extracted_attributes_by_i18n_context
                            .entry(ctx_id)
                            .or_default()
                            .push((view_xref, op_id));
                    }
                }
                ir::CreateOp::I18nAttributes(i18n_attrs) => {
                    i18n_attributes_by_element.insert(i18n_attrs.target, (view_xref, op_id));
                }
                ir::CreateOp::I18nMessage(msg) => {
                    if msg.requires_extraction.is_none() {
                        msg.requires_extraction = Some(messages.len() >= MESSAGE_EXTRACTION_LIMIT);
                    }
                    messages.insert(msg.xref, msg.clone());
                }
                _ => {}
            }
        }

        let unit = &job.views[&view_xref];
        for op_ref in unit.iter_ops() {
            if let AnyOpRef::Update(ir::UpdateOp::I18nExpression(i18n_expr)) = op_ref
                && i18n_expr.usage == ir::I18nExpressionFor::I18nAttribute
            {
                i18n_expressions_by_element
                    .entry(i18n_expr.target)
                    .or_default()
                    .push(i18n_expr.clone());
            }
        }
    }

    // Step Two: Serialize extracted i18n messages for root i18n blocks and i18n attributes.
    let mut i18n_values_by_context: IndexMap<ir::XrefId, o::Expression> = IndexMap::new();
    let mut message_const_indices: IndexMap<ir::XrefId, ir::ConstIndex> = IndexMap::new();

    for &view_xref in &view_xrefs {
        let create_ids = job.views[&view_xref].create.ids();
        for op_id in create_ids {
            let msg_info = match &job.views[&view_xref].create[op_id] {
                ir::CreateOp::I18nMessage(msg) => Some((
                    msg.xref,
                    msg.message_placeholder.is_none(),
                    msg.i18n_block,
                    msg.i18n_context,
                )),
                _ => None,
            };

            let Some((msg_xref, is_root_msg, i18n_block, i18n_context)) = msg_info else {
                continue;
            };

            if is_root_msg {
                let (value, statements) =
                    collect_message(job, &file_based_i18n_suffix, &mut messages, msg_xref);
                if let Some(block_xref) = i18n_block {
                    let i18n_const = job.add_const(value, Some(statements));
                    message_const_indices.insert(block_xref, i18n_const);
                } else {
                    job.consts_initializers.extend(statements);
                    i18n_values_by_context.insert(i18n_context, value.clone());

                    if let Some(attrs) = extracted_attributes_by_i18n_context.get(&i18n_context) {
                        for &(attr_view_xref, attr_op_id) in attrs {
                            if let ir::CreateOp::ExtractedAttribute(attr_op) = &mut job
                                .views
                                .get_mut(&attr_view_xref)
                                .expect("view must exist")
                                .create[attr_op_id]
                            {
                                attr_op.expression = Some(value.clone());
                            }
                        }
                    }
                }
            }

            job.views
                .get_mut(&view_xref)
                .expect("view must exist")
                .create
                .remove(op_id);
        }
    }

    // Step Three: Serialize I18nAttributes configurations into the const array.
    for &view_xref in &view_xrefs {
        let elem_xrefs: Vec<ir::XrefId> = job.views[&view_xref]
            .create
            .iter()
            .filter(|elem| ir::is_element_or_container_op(elem))
            .filter_map(|elem| elem.as_consumes_slot().map(ir::ConsumesSlotOpTrait::xref))
            .collect();

        for elem_xref in elem_xrefs {
            let Some(&(attr_view_xref, attr_op_id)) = i18n_attributes_by_element.get(&elem_xref)
            else {
                continue;
            };

            let Some(i18n_expressions) = i18n_expressions_by_element.get(&elem_xref) else {
                panic!(
                    "AssertionError: Could not find any i18n expressions associated with an I18nAttributes instruction"
                );
            };

            let mut seen_property_names = HashSet::new();
            let mut i18n_attribute_config = Vec::new();
            for i18n_expr in i18n_expressions {
                if !seen_property_names.insert(i18n_expr.name.clone()) {
                    continue;
                }
                let Some(i18n_expr_value) = i18n_values_by_context.get(&i18n_expr.context) else {
                    panic!("AssertionError: Could not find i18n expression's value");
                };
                i18n_attribute_config.push(o::literal(i18n_expr.name.clone()));
                i18n_attribute_config.push(i18n_expr_value.clone());
            }

            let config_const = job.add_const(o::literal_arr(i18n_attribute_config), None);
            if let ir::CreateOp::I18nAttributes(i18n_attrs_op) = &mut job
                .views
                .get_mut(&attr_view_xref)
                .expect("view must exist")
                .create[attr_op_id]
            {
                i18n_attrs_op.i18n_attributes_config = Some(config_const);
            }
        }
    }

    // Step Four: Propagate extracted const index into I18nStart ops.
    for unit in job.views.values_mut() {
        unit.create.for_each_mut(|op| {
            if let ir::CreateOp::I18nStart(start) = op {
                let Some(&msg_index) = message_const_indices.get(&start.root) else {
                    panic!(
                        "AssertionError: Could not find corresponding i18n block index for an i18n message op; was an i18n message incorrectly assumed to correspond to an attribute?"
                    );
                };
                start.message_index = Some(msg_index);
            }
        });
    }
}

fn collect_message(
    job: &mut ComponentCompilationJob<'_>,
    file_based_i18n_suffix: &str,
    messages: &mut IndexMap<ir::XrefId, ir::I18nMessageOp>,
    message_xref: ir::XrefId,
) -> (o::Expression, Vec<o::Statement>) {
    let sub_message_ids = messages
        .get(&message_xref)
        .expect("message op must exist")
        .sub_messages
        .clone();

    let mut statements: Vec<o::Statement> = Vec::new();
    let mut sub_message_placeholders: IndexMap<String, Vec<o::Expression>> = IndexMap::new();

    for sub_message_id in sub_message_ids {
        let (sub_val, sub_stmts) =
            collect_message(job, file_based_i18n_suffix, messages, sub_message_id);
        statements.extend(sub_stmts);
        let placeholder = messages[&sub_message_id]
            .message_placeholder
            .clone()
            .expect("sub-message must have messagePlaceholder");
        sub_message_placeholders
            .entry(placeholder)
            .or_default()
            .push(sub_val);
    }

    let mut message_op = messages
        .get(&message_xref)
        .expect("message op must exist")
        .clone();
    add_sub_message_params(&mut message_op, sub_message_placeholders);

    // Sort params lexicographically by UTF-16 code units to match JS `[...entries()].sort()`.
    message_op
        .params
        .sort_by(|k1, _, k2, _| k1.encode_utf16().cmp(k2.encode_utf16()));

    let closure_var = i18n_generate_closure_var(
        job.pool,
        &message_op.message.id,
        file_based_i18n_suffix,
        job.i18n_use_external_ids,
    );

    let extra_transform_fn_params: Option<Vec<o::Expression>> =
        if message_op.needs_postprocessing || !message_op.postprocessing_params.is_empty() {
            let mut sorted_pp = message_op.postprocessing_params.clone();
            sorted_pp.sort_by(|k1, _, k2, _| k1.encode_utf16().cmp(k2.encode_utf16()));
            let formatted = format_i18n_placeholder_names_in_map(&sorted_pp, false);
            let mut extra = Vec::new();
            if !message_op.postprocessing_params.is_empty() {
                extra.push(map_literal(formatted, true));
            }
            Some(extra)
        } else {
            None
        };

    let requires_extraction = message_op
        .requires_extraction
        .expect("AssertionError: requiresExtraction of a message operation was not computed");

    let value = if requires_extraction {
        let fn_name = job.pool.unique_name(TRANSLATION_VAR_PREFIX, true);
        let return_var = o::ReadVarExpr::new("msg");
        let mut translation_statements = get_translation_decl_stmts(
            &message_op.message,
            &return_var,
            &closure_var,
            &message_op.params,
            extra_transform_fn_params.as_deref(),
        );
        translation_statements.push(o::Statement::Return(o::ReturnStmt::new(
            o::Expression::ReadVar(return_var),
            None,
            Vec::new(),
        )));

        let fn_decl = o::FunctionExpr::new(
            Vec::new(),
            translation_statements,
            Some(o::DYNAMIC_TYPE),
            None,
            None,
            Vec::new(),
        )
        .to_decl_stmt(&fn_name, o::StmtModifier::Final);
        job.pool
            .statements
            .push(o::Statement::DeclareFunction(fn_decl));
        o::variable(&fn_name).call_fn(Vec::new())
    } else {
        let main_var_name = job.pool.unique_name(TRANSLATION_VAR_PREFIX, true);
        let main_var =
            o::ReadVarExpr::with_details(main_var_name, Some(o::DYNAMIC_TYPE), None, Vec::new());
        statements.extend(get_translation_decl_stmts(
            &message_op.message,
            &main_var,
            &closure_var,
            &message_op.params,
            extra_transform_fn_params.as_deref(),
        ));
        o::Expression::ReadVar(main_var)
    };

    messages.insert(message_xref, message_op);
    (value, statements)
}

fn add_sub_message_params(
    message_op: &mut ir::I18nMessageOp,
    sub_message_placeholders: IndexMap<String, Vec<o::Expression>>,
) {
    for (placeholder, mut sub_messages) in sub_message_placeholders {
        if sub_messages.len() == 1 {
            message_op
                .params
                .insert(placeholder, sub_messages.pop().unwrap());
        } else {
            message_op.params.insert(
                placeholder.clone(),
                o::literal(format!(
                    "{ESCAPE}{I18N_ICU_MAPPING_PREFIX}{placeholder}{ESCAPE}"
                )),
            );
            message_op
                .postprocessing_params
                .insert(placeholder, o::literal_arr(sub_messages));
        }
    }
}

fn get_translation_decl_stmts(
    message: &i18n::Message,
    variable: &o::ReadVarExpr,
    closure_var: &o::ReadVarExpr,
    params: &IndexMap<String, o::Expression>,
    extra_transform_params: Option<&[o::Expression]>,
) -> Vec<o::Statement> {
    let formatted_localize_params = format_i18n_placeholder_names_in_map(params, false);
    let mut statements = vec![
        declare_i18n_variable(variable),
        o::if_stmt(
            create_closure_mode_guard(),
            create_google_get_msg_statements(variable, message, closure_var, params),
            create_localize_statements(variable, message, &formatted_localize_params),
        ),
    ];

    if let Some(extra_params) = extra_transform_params {
        let mut call_args = Vec::with_capacity(1 + extra_params.len());
        call_args.push(o::Expression::ReadVar(variable.clone()));
        call_args.extend(extra_params.iter().cloned());
        let transformed = o::import_expr(Identifiers::i18n_postprocess()).call_fn(call_args);
        statements.push(o::Statement::Expression(o::ExpressionStmt::new(
            o::Expression::BinaryOperator(variable.set(transformed)),
            None,
            Vec::new(),
        )));
    }

    statements
}

fn create_closure_mode_guard() -> o::Expression {
    o::typeof_expr(o::variable(NG_I18N_CLOSURE_MODE))
        .not_identical(o::literal_with_type("undefined", Some(o::STRING_TYPE), None))
        .and(o::variable(NG_I18N_CLOSURE_MODE))
}

fn i18n_generate_closure_var(
    pool: &mut ConstantPool,
    message_id: &str,
    file_based_i18n_suffix: &str,
    use_external_ids: bool,
) -> o::ReadVarExpr {
    let name = if use_external_ids {
        let prefix = get_translation_const_prefix("EXTERNAL_");
        let unique_suffix = pool.unique_name(file_based_i18n_suffix, true);
        format!("{prefix}{}$${unique_suffix}", sanitize_identifier(message_id))
    } else {
        let prefix = get_translation_const_prefix(file_based_i18n_suffix);
        pool.unique_name(&prefix, true)
    };
    o::ReadVarExpr::new(name)
}
