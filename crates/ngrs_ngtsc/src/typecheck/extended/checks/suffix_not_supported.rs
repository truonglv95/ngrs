//! `suffixNotSupported` (`NG8106`): detects `.px`, `.%`, and `.em` style suffixes used on
//! `[attr.*]` bindings.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/checks/suffix_not_supported/index.ts`.

use ngrs_compiler::expression_parser::ast::BindingType;
use ngrs_compiler::render3::r3_ast;

use crate::core::NgCompilerOptions;
use crate::diagnostics::{ErrorCode, ExtendedTemplateDiagnosticName};
use crate::reflection::ClassDeclaration;
use crate::typecheck::api::TemplateDiagnostic;
use crate::typecheck::extended::api::{
    TemplateCheck, TemplateCheckFactory, TemplateCheckNode, TemplateCheckWithVisitor,
    TemplateContext, format_extended_error,
};

const STYLE_SUFFIXES: &[&str] = &["px", "%", "em"];

/// Detects `.px`, `.%`, and `.em` unit suffixes used on `[attr.*]` bindings instead of `[style.*]`.
#[derive(Debug, Default)]
pub struct SuffixNotSupportedCheck;

impl TemplateCheckWithVisitor for SuffixNotSupportedCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::SuffixNotSupported
    }

    fn visit_node(
        &mut self,
        ctx: &mut TemplateContext<'_>,
        _component: &ClassDeclaration,
        node: TemplateCheckNode<'_>,
    ) -> Vec<TemplateDiagnostic> {
        let TemplateCheckNode::BoundAttribute(bound_attr) = node else {
            return Vec::new();
        };

        if bound_attr.r#type != BindingType::Attribute
            || !STYLE_SUFFIXES
                .iter()
                .any(|suffix| bound_attr.name.ends_with(&format!(".{suffix}")))
        {
            return Vec::new();
        }

        let message = format_extended_error(
            ErrorCode::SuffixNotSupported,
            Some("The '.px', '.%', '.em' suffixes are only supported on style bindings"),
        );

        ctx.make_template_diagnostic(&bound_attr.key_span, message)
            .into_iter()
            .collect()
    }
}

impl TemplateCheck for SuffixNotSupportedCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::SuffixNotSupported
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
    Some(Box::new(SuffixNotSupportedCheck))
}

/// Factory for [`SuffixNotSupportedCheck`] (`NG8106`).
pub const FACTORY: TemplateCheckFactory = TemplateCheckFactory::new(
    ErrorCode::SuffixNotSupported,
    ExtendedTemplateDiagnosticName::SuffixNotSupported,
    create,
);
