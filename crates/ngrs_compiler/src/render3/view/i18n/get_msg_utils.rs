//! Port of `@angular/compiler/src/render3/view/i18n/get_msg_utils.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/view/i18n/get_msg_utils.ts`

use indexmap::IndexMap;

use crate::i18n::i18n_ast as i18n;
use crate::output::map_util::map_literal;
use crate::output::output_ast::{
    DeclareVarStmt, Expression, ExpressionStmt, I18nMetaBlock, INFERRED_TYPE, LeadingComment,
    ReadVarExpr, Statement, StmtModifier, literal, literal_map, variable,
};
use crate::render3::util::ts_ignore_comment;
use crate::render3::view::i18n::icu_serializer::serialize_icu_node;
use crate::render3::view::i18n::meta::i18n_meta_to_js_doc;
use crate::render3::view::i18n::util::{
    format_i18n_placeholder_name, format_i18n_placeholder_names_in_map,
};

/// Generates Closure-Compiler `goog.getMsg(...)` declaration and variable assignment statements.
pub fn create_google_get_msg_statements(
    var: &ReadVarExpr,
    message: &i18n::Message,
    closure_var: &ReadVarExpr,
    placeholder_values: &IndexMap<String, Expression>,
) -> Vec<Statement> {
    let message_string = serialize_i18n_message_for_get_msg(message);
    let mut args = vec![literal(message_string)];

    if !placeholder_values.is_empty() {
        args.push(map_literal(
            format_i18n_placeholder_names_in_map(placeholder_values, true),
            true,
        ));

        let original_code_entries: Vec<(String, Expression, bool)> = placeholder_values
            .keys()
            .map(|param| {
                let source_text = if let Some(ph) = message.placeholders.get(param) {
                    ph.source_span.to_string()
                } else if let Some(sub_msg) = message.placeholder_to_message.get(param) {
                    sub_msg
                        .nodes
                        .iter()
                        .map(|n| n.source_span().to_string())
                        .collect::<String>()
                } else {
                    String::new()
                };
                (
                    format_i18n_placeholder_name(param, true),
                    literal(source_text),
                    true,
                )
            })
            .collect();

        args.push(map_literal(
            [("original_code", literal_map(original_code_entries))],
            false,
        ));
    }

    let get_msg_call = variable("goog")
        .prop("getMsg")
        .call_fn_with_options(args, None, false, vec![ts_ignore_comment()]);

    let jsdoc = i18n_meta_to_js_doc(&I18nMetaBlock::from(message));
    let goog_get_msg_stmt = Statement::DeclareVar(DeclareVarStmt::new(
        closure_var.name.clone(),
        Some(get_msg_call),
        Some(INFERRED_TYPE),
        StmtModifier::Final,
        None,
        vec![LeadingComment::from_jsdoc(jsdoc)],
    ));

    let i18n_assignment_stmt = Statement::Expression(ExpressionStmt::new(
        Expression::BinaryOperator(var.set(Expression::ReadVar(closure_var.clone()))),
        None,
        Vec::new(),
    ));

    vec![goog_get_msg_stmt, i18n_assignment_stmt]
}

struct GetMsgSerializerVisitor;

impl GetMsgSerializerVisitor {
    fn format_ph(value: &str) -> String {
        format!("{{${}}}", format_i18n_placeholder_name(value, true))
    }
}

impl i18n::Visitor<()> for GetMsgSerializerVisitor {
    type Result = String;

    fn visit_text(&mut self, text: &i18n::Text, _context: ()) -> String {
        text.value.clone()
    }

    fn visit_container(&mut self, container: &i18n::Container, _context: ()) -> String {
        container
            .children
            .iter()
            .map(|child| child.visit(self, ()))
            .collect()
    }

    fn visit_icu(&mut self, icu: &i18n::Icu, _context: ()) -> String {
        serialize_icu_node(icu)
    }

    fn visit_tag_placeholder(&mut self, ph: &i18n::TagPlaceholder, _context: ()) -> String {
        if ph.is_void {
            Self::format_ph(&ph.start_name)
        } else {
            let children: String = ph
                .children
                .iter()
                .map(|child| child.visit(self, ()))
                .collect();
            format!(
                "{}{children}{}",
                Self::format_ph(&ph.start_name),
                Self::format_ph(&ph.close_name)
            )
        }
    }

    fn visit_placeholder(&mut self, ph: &i18n::Placeholder, _context: ()) -> String {
        Self::format_ph(&ph.name)
    }

    fn visit_block_placeholder(&mut self, ph: &i18n::BlockPlaceholder, _context: ()) -> String {
        let children: String = ph
            .children
            .iter()
            .map(|child| child.visit(self, ()))
            .collect();
        format!(
            "{}{children}{}",
            Self::format_ph(&ph.start_name),
            Self::format_ph(&ph.close_name)
        )
    }

    fn visit_icu_placeholder(&mut self, ph: &i18n::IcuPlaceholder, _context: ()) -> String {
        Self::format_ph(&ph.name)
    }
}

/// Serializes an [`i18n::Message`] into the `goog.getMsg` template format.
pub fn serialize_i18n_message_for_get_msg(message: &i18n::Message) -> String {
    let mut visitor = GetMsgSerializerVisitor;
    message
        .nodes
        .iter()
        .map(|node| node.visit(&mut visitor, ()))
        .collect()
}
