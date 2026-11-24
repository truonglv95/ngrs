//! `missingControlFlowDirective` (`NG8103`): detects `*ngIf`, `*ngFor`, `*ngSwitchCase`, and
//! `*ngSwitchDefault` used in a standalone component without importing the directive or `CommonModule`.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/checks/missing_control_flow_directive/index.ts`.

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

/// Known `CommonModule` structural control-flow directives (`(attr_name, directive_class, built_in_syntax)`).
pub const KNOWN_CONTROL_FLOW_DIRECTIVES: &[(&str, &str, &str)] = &[
    ("ngIf", "NgIf", "@if"),
    ("ngFor", "NgFor", "@for"),
    ("ngSwitchCase", "NgSwitchCase", "@switch with @case"),
    ("ngSwitchDefault", "NgSwitchDefault", "@switch with @default"),
];

fn lookup_known_control_flow_directive(name: &str) -> Option<(&'static str, &'static str)> {
    KNOWN_CONTROL_FLOW_DIRECTIVES
        .iter()
        .find(|&&(attr, _, _)| attr == name)
        .map(|&(_, dir, builtin)| (dir, builtin))
}

/// Checks for `*ngIf` / `*ngFor` / `*ngSwitchCase` / `*ngSwitchDefault` in standalone components
/// when no directive matched on the `<ng-template>` wrapper.
#[derive(Debug, Default)]
pub struct MissingControlFlowDirectiveCheck;

impl TemplateCheckWithVisitor for MissingControlFlowDirectiveCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::MissingControlFlowDirective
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

        let Some((attr, (directive_name, built_in))) = tpl
            .template_attrs
            .iter()
            .find_map(|a| lookup_known_control_flow_directive(a.name()).map(|info| (a, info)))
        else {
            return Vec::new();
        };

        let owner = DirectiveOwner::Template(tpl.clone());
        if ctx
            .template_type_checker
            .get_directives_of_node(component, &owner)
            .is_some_and(|dirs| !dirs.is_empty())
        {
            return Vec::new();
        }

        let source_span = match attr {
            TemplateAttr::Text(t) => t.key_span.as_ref().unwrap_or(&t.source_span),
            TemplateAttr::Bound(b) => &b.key_span,
        };
        let attr_name = attr.name();
        let error_message = format_extended_error(
            ErrorCode::MissingControlFlowDirective,
            Some(&format!(
                "The `*{attr_name}` directive was used in the template, \
                 but neither the `{directive_name}` directive nor the `CommonModule` was imported. \
                 Use Angular's built-in control flow {built_in} or \
                 make sure that either the `{directive_name}` directive or the `CommonModule` \
                 is included in the `@Component.imports` array of this component."
            )),
        );

        ctx.make_template_diagnostic(source_span, error_message)
            .into_iter()
            .collect()
    }
}

impl TemplateCheck for MissingControlFlowDirectiveCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::MissingControlFlowDirective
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
    Some(Box::new(MissingControlFlowDirectiveCheck))
}

/// Factory for [`MissingControlFlowDirectiveCheck`] (`NG8103`).
pub const FACTORY: TemplateCheckFactory = TemplateCheckFactory::new(
    ErrorCode::MissingControlFlowDirective,
    ExtendedTemplateDiagnosticName::MissingControlFlowDirective,
    create,
);
