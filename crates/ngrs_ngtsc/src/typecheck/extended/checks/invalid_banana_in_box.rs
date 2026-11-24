//! `invalidBananaInBox` (`NG8101`): detects `([prop])="expr"` reversed two-way binding syntax.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/checks/invalid_banana_in_box/index.ts`.

use ngrs_compiler::render3::r3_ast;

use crate::core::NgCompilerOptions;
use crate::diagnostics::{ErrorCode, ExtendedTemplateDiagnosticName};
use crate::reflection::ClassDeclaration;
use crate::typecheck::api::TemplateDiagnostic;
use crate::typecheck::extended::api::{
    TemplateCheck, TemplateCheckFactory, TemplateCheckNode, TemplateCheckWithVisitor,
    TemplateContext, format_extended_error,
};

/// Checks for reversed two-way binding syntax `([foo])="bar"`, suggesting `[(foo)]="bar"`.
#[derive(Debug, Default)]
pub struct InvalidBananaInBoxCheck;

impl TemplateCheckWithVisitor for InvalidBananaInBoxCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::InvalidBananaInBox
    }

    fn visit_node(
        &mut self,
        ctx: &mut TemplateContext<'_>,
        _component: &ClassDeclaration,
        node: TemplateCheckNode<'_>,
    ) -> Vec<TemplateDiagnostic> {
        let TemplateCheckNode::BoundEvent(bound_event) = node else {
            return Vec::new();
        };

        let name = bound_event.name.as_str();
        if !name.starts_with('[') || !name.ends_with(']') || name.len() < 2 {
            return Vec::new();
        }

        let bound_syntax = bound_event.source_span.to_string();
        let inner = &name[1..name.len() - 1];
        let expected_bound_syntax =
            bound_syntax.replacen(&format!("({name})"), &format!("[({inner})]"), 1);
        let message = format_extended_error(
            ErrorCode::InvalidBananaInBox,
            Some(&format!(
                "In the two-way binding syntax the parentheses should be inside the brackets, ex. '{expected_bound_syntax}'"
            )),
        );

        ctx.make_template_diagnostic(&bound_event.source_span, message)
            .into_iter()
            .collect()
    }
}

impl TemplateCheck for InvalidBananaInBoxCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::InvalidBananaInBox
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
    Some(Box::new(InvalidBananaInBoxCheck))
}

/// Factory for [`InvalidBananaInBoxCheck`] (`NG8101`).
pub const FACTORY: TemplateCheckFactory = TemplateCheckFactory::new(
    ErrorCode::InvalidBananaInBox,
    ExtendedTemplateDiagnosticName::InvalidBananaInBox,
    create,
);
