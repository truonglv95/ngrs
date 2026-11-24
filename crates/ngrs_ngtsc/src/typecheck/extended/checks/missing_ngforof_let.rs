//! `missingNgForOfLet` (`NG8105`): detects `*ngFor="..."` missing the `let` variable declaration.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/checks/missing_ngforof_let/index.ts`.

use ngrs_compiler::render3::r3_ast;

use crate::core::NgCompilerOptions;
use crate::diagnostics::{ErrorCode, ExtendedTemplateDiagnosticName};
use crate::reflection::ClassDeclaration;
use crate::typecheck::api::TemplateDiagnostic;
use crate::typecheck::extended::api::{
    TemplateCheck, TemplateCheckFactory, TemplateCheckNode, TemplateCheckWithVisitor,
    TemplateContext, format_extended_error,
};

/// Ensures `*ngFor` declares a loop variable via `let`.
#[derive(Debug, Default)]
pub struct MissingNgForOfLetCheck;

impl TemplateCheckWithVisitor for MissingNgForOfLetCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::MissingNgForOfLet
    }

    fn visit_node(
        &mut self,
        ctx: &mut TemplateContext<'_>,
        _component: &ClassDeclaration,
        node: TemplateCheckNode<'_>,
    ) -> Vec<TemplateDiagnostic> {
        let TemplateCheckNode::Template(tpl) = node else {
            return Vec::new();
        };

        if tpl.template_attrs.is_empty() || !tpl.variables.is_empty() {
            return Vec::new();
        }

        let Some(attr) = tpl.template_attrs.iter().find(|a| a.name() == "ngFor") else {
            return Vec::new();
        };

        let error_string = format_extended_error(
            ErrorCode::MissingNgForOfLet,
            Some("Your ngFor is missing a value. Did you forget to add the `let` keyword?"),
        );

        ctx.make_template_diagnostic(attr.source_span(), error_string)
            .into_iter()
            .collect()
    }
}

impl TemplateCheck for MissingNgForOfLetCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::MissingNgForOfLet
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
    Some(Box::new(MissingNgForOfLetCheck))
}

/// Factory for [`MissingNgForOfLetCheck`] (`NG8105`).
pub const FACTORY: TemplateCheckFactory = TemplateCheckFactory::new(
    ErrorCode::MissingNgForOfLet,
    ExtendedTemplateDiagnosticName::MissingNgForOfLet,
    create,
);
