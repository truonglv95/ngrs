//! `missingStructuralDirective` (`NG8116`): detects custom structural directives (`*myDir`) used
//! in a standalone component without importing a matching directive.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/checks/missing_structural_directive/index.ts`.

use ngrs_compiler::render3::r3_ast::{self, TemplateAttr};
use ngrs_compiler::render3::view::t2_api::DirectiveOwner;

use crate::core::NgCompilerOptions;
use crate::diagnostics::{ErrorCode, ExtendedTemplateDiagnosticName};
use crate::reflection::ClassDeclaration;
use crate::typecheck::api::TemplateDiagnostic;
use crate::typecheck::extended::api::{
    TemplateCheck, TemplateCheckFactory, TemplateCheckNode, TemplateCheckWithVisitor,
    TemplateContext, format_extended_error,
};

/// Known `CommonModule` structural directive attributes handled separately by `NG8103`.
pub const KNOWN_CONTROL_FLOW_DIRECTIVES: &[&str] = &[
    "ngIf",
    "ngFor",
    "ngForOf",
    "ngForTrackBy",
    "ngSwitchCase",
    "ngSwitchDefault",
    "ngIfThen",
    "ngIfElse",
];

/// Checks for `*customStructuralDir` usage in standalone components without a matching imported
/// directive selector.
#[derive(Debug, Default)]
pub struct MissingStructuralDirectiveCheck;

impl TemplateCheckWithVisitor for MissingStructuralDirectiveCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::MissingStructuralDirective
    }

    fn visit_node(
        &mut self,
        ctx: &mut TemplateContext<'_>,
        component: &ClassDeclaration,
        node: TemplateCheckNode<'_>,
    ) -> Vec<TemplateDiagnostic> {
        let TemplateCheckNode::Template(tpl) = node else {
            return Vec::new();
        };

        let Some(custom_attr) = tpl
            .template_attrs
            .iter()
            .find(|attr| !KNOWN_CONTROL_FLOW_DIRECTIVES.contains(&attr.name()))
        else {
            return Vec::new();
        };

        let attr_name = custom_attr.name();
        let expected_selector_part = format!("[{attr_name}]");
        let owner = DirectiveOwner::Template(tpl.clone());
        let has_structural_directive = ctx
            .template_type_checker
            .get_directives_of_node(component, &owner)
            .is_some_and(|dirs| {
                dirs.iter().any(|dir| {
                    dir.selector
                        .as_deref()
                        .is_some_and(|sel| sel.contains(&expected_selector_part))
                })
            });

        if has_structural_directive {
            return Vec::new();
        }

        let source_span = match custom_attr {
            TemplateAttr::Text(t) => t.key_span.as_ref().unwrap_or(&t.source_span),
            TemplateAttr::Bound(b) => &b.key_span,
        };

        let error_message = format_extended_error(
            ErrorCode::MissingStructuralDirective,
            Some(&format!(
                "A structural directive `{attr_name}` was used in the template \
                 without a corresponding import in the component. \
                 Make sure that the directive is included in the `@Component.imports` array of this component."
            )),
        );

        ctx.make_template_diagnostic(source_span, error_message)
            .into_iter()
            .collect()
    }
}

impl TemplateCheck for MissingStructuralDirectiveCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::MissingStructuralDirective
    }

    fn run(
        &mut self,
        ctx: &mut TemplateContext<'_>,
        component: &ClassDeclaration,
        template: &[r3_ast::Node],
    ) -> Vec<TemplateDiagnostic> {
        let Some(meta) = ctx.template_type_checker.get_directive_metadata(component) else {
            return Vec::new();
        };
        if !meta.is_standalone {
            return Vec::new();
        }
        self.run_with_visitor(ctx, component, template)
    }
}

#[allow(clippy::unnecessary_wraps)]
fn create(_options: &NgCompilerOptions) -> Option<Box<dyn TemplateCheck>> {
    Some(Box::new(MissingStructuralDirectiveCheck))
}

/// Factory for [`MissingStructuralDirectiveCheck`] (`NG8116`).
pub const FACTORY: TemplateCheckFactory = TemplateCheckFactory::new(
    ErrorCode::MissingStructuralDirective,
    ExtendedTemplateDiagnosticName::MissingStructuralDirective,
    create,
);
