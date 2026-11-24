//! `textAttributeNotBinding` (`NG8104`): detects static attributes written with `attr.`, `style.`,
//! or `class.` prefixes without square brackets.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/checks/text_attribute_not_binding/index.ts`.

use std::fmt::Write as _;

use ngrs_compiler::render3::r3_ast;

use crate::core::NgCompilerOptions;
use crate::diagnostics::{ErrorCode, ExtendedTemplateDiagnosticName};
use crate::reflection::ClassDeclaration;
use crate::typecheck::api::TemplateDiagnostic;
use crate::typecheck::extended::api::{
    TemplateCheck, TemplateCheckFactory, TemplateCheckNode, TemplateCheckWithVisitor,
    TemplateContext, format_extended_error,
};

/// Checks for `attr.foo="..."`, `style.foo="..."`, and `class.foo="..."` static attributes.
#[derive(Debug, Default)]
pub struct TextAttributeNotBindingCheck;

impl TemplateCheckWithVisitor for TextAttributeNotBindingCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::TextAttributeNotBinding
    }

    fn visit_node(
        &mut self,
        ctx: &mut TemplateContext<'_>,
        _component: &ClassDeclaration,
        node: TemplateCheckNode<'_>,
    ) -> Vec<TemplateDiagnostic> {
        let TemplateCheckNode::TextAttribute(text_attr) = node else {
            return Vec::new();
        };

        let name = text_attr.name.as_str();
        if !name.starts_with("attr.") && !name.starts_with("style.") && !name.starts_with("class.")
        {
            return Vec::new();
        }

        let error_string = if let Some(static_attr) = name.strip_prefix("attr.") {
            let mut msg =
                String::from("Static attributes should be written without the 'attr.' prefix.");
            if !text_attr.value.is_empty() {
                let _ = write!(msg, " For example, {static_attr}=\"{}\".", text_attr.value);
            }
            msg
        } else {
            let expected_key = format!("[{name}]");
            let expected_value = if text_attr.value == "true" || text_attr.value == "false" {
                text_attr.value.clone()
            } else {
                format!("'{}'", text_attr.value)
            };
            let mut msg = String::from(
                "Attribute, style, and class bindings should be enclosed with square braces.",
            );
            if !text_attr.value.is_empty() {
                let _ = write!(msg, " For example, '{expected_key}=\"{expected_value}\"'.");
            }
            format_extended_error(ErrorCode::TextAttributeNotBinding, Some(&msg))
        };

        ctx.make_template_diagnostic(&text_attr.source_span, error_string)
            .into_iter()
            .collect()
    }
}

impl TemplateCheck for TextAttributeNotBindingCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::TextAttributeNotBinding
    }

    fn run(
        &mut self,
        ctx: &mut TemplateContext<'_>,
        component: &ClassDeclaration,
        template: &[r3_ast::Node],
    ) -> Vec<TemplateDiagnostic> {
        self.run_with_visitor(ctx, component, template)
    }
}

#[allow(clippy::unnecessary_wraps)]
fn create(_options: &NgCompilerOptions) -> Option<Box<dyn TemplateCheck>> {
    Some(Box::new(TextAttributeNotBindingCheck))
}

/// Factory for [`TextAttributeNotBindingCheck`] (`NG8104`).
pub const FACTORY: TemplateCheckFactory = TemplateCheckFactory::new(
    ErrorCode::TextAttributeNotBinding,
    ExtendedTemplateDiagnosticName::TextAttributeNotBinding,
    create,
);
