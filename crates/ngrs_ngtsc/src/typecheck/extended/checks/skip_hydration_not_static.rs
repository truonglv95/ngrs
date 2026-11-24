//! `skipHydrationNotStatic` (`NG8108`): detects `[ngSkipHydration]="..."` bindings or invalid
//! static values (`ngSkipHydration="false"`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/checks/skip_hydration_not_static/index.ts`.

use ngrs_compiler::render3::r3_ast;

use crate::core::NgCompilerOptions;
use crate::diagnostics::{ErrorCode, ExtendedTemplateDiagnosticName};
use crate::reflection::ClassDeclaration;
use crate::typecheck::api::TemplateDiagnostic;
use crate::typecheck::extended::api::{
    TemplateCheck, TemplateCheckFactory, TemplateCheckNode, TemplateCheckWithVisitor,
    TemplateContext, format_extended_error,
};

const NG_SKIP_HYDRATION_ATTR_NAME: &str = "ngSkipHydration";

/// Ensures `ngSkipHydration` is a static attribute with value `"true"`, `""`, or omitted.
#[derive(Debug, Default)]
pub struct SkipHydrationNotStaticCheck;

impl TemplateCheckWithVisitor for SkipHydrationNotStaticCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::SkipHydrationNotStatic
    }

    fn visit_node(
        &mut self,
        ctx: &mut TemplateContext<'_>,
        _component: &ClassDeclaration,
        node: TemplateCheckNode<'_>,
    ) -> Vec<TemplateDiagnostic> {
        match node {
            TemplateCheckNode::BoundAttribute(bound)
                if bound.name == NG_SKIP_HYDRATION_ATTR_NAME =>
            {
                let error_string = format_extended_error(
                    ErrorCode::SkipHydrationNotStatic,
                    Some("ngSkipHydration should not be used as a binding"),
                );
                ctx.make_template_diagnostic(&bound.source_span, error_string)
                    .into_iter()
                    .collect()
            }
            TemplateCheckNode::TextAttribute(text)
                if text.name == NG_SKIP_HYDRATION_ATTR_NAME
                    && text.value != "true"
                    && !text.value.is_empty() =>
            {
                let error_string = format_extended_error(
                    ErrorCode::SkipHydrationNotStatic,
                    Some(
                        "ngSkipHydration only accepts \"true\" or \"\" as value or no value at all. For example 'ngSkipHydration=\"true\"' or 'ngSkipHydration'",
                    ),
                );
                ctx.make_template_diagnostic(&text.source_span, error_string)
                    .into_iter()
                    .collect()
            }
            _ => Vec::new(),
        }
    }
}

impl TemplateCheck for SkipHydrationNotStaticCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::SkipHydrationNotStatic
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
    Some(Box::new(SkipHydrationNotStaticCheck))
}

/// Factory for [`SkipHydrationNotStaticCheck`] (`NG8108`).
pub const FACTORY: TemplateCheckFactory = TemplateCheckFactory::new(
    ErrorCode::SkipHydrationNotStatic,
    ExtendedTemplateDiagnosticName::SkipHydrationNotStatic,
    create,
);
