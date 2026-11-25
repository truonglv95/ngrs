//! `uninvokedFunctionInEventBinding` (`NG8111`): detects uninvoked function references or arrow
//! functions in `(event)="..."` listeners.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/checks/uninvoked_function_in_event_binding/index.ts`.

use ngrs_compiler::expression_parser::ast::{AST, ParsedEventType};
use ngrs_compiler::render3::r3_ast::{self, BoundEvent};
use tsrs_checker::{SignatureKind, TypeFlags};

use crate::core::NgCompilerOptions;
use crate::diagnostics::{ErrorCode, ExtendedTemplateDiagnosticName};
use crate::reflection::ClassDeclaration;
use crate::typecheck::api::{Symbol, TemplateDiagnostic};
use crate::typecheck::extended::api::{
    TemplateCheck, TemplateCheckFactory, TemplateCheckNode, TemplateCheckWithVisitor,
    TemplateContext, format_extended_error,
};

/// Checks that functions referenced in event bindings (`(click)="onSave"`) are invoked (`onSave()`).
#[derive(Debug, Default)]
pub struct UninvokedFunctionInEventBindingCheck;

impl TemplateCheckWithVisitor for UninvokedFunctionInEventBindingCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::UninvokedFunctionInEventBinding
    }

    fn visit_node(
        &mut self,
        ctx: &mut TemplateContext<'_>,
        component: &ClassDeclaration,
        node: TemplateCheckNode<'_>,
    ) -> Vec<TemplateDiagnostic> {
        let TemplateCheckNode::BoundEvent(bound_event) = node else {
            return Vec::new();
        };

        if bound_event.r#type != ParsedEventType::Regular
            && bound_event.r#type != ParsedEventType::LegacyAnimation
        {
            return Vec::new();
        }

        let source_text = bound_event.handler.source.as_deref().unwrap_or("");

        match &bound_event.handler.ast {
            AST::Chain(chain) => chain
                .expressions
                .iter()
                .flat_map(|expr| {
                    assert_expression_invoked(expr, component, bound_event, source_text, ctx)
                })
                .collect(),
            AST::Conditional(cond) => [&*cond.true_exp, &*cond.false_exp]
                .into_iter()
                .flat_map(|expr| {
                    assert_expression_invoked(expr, component, bound_event, source_text, ctx)
                })
                .collect(),
            other => assert_expression_invoked(other, component, bound_event, source_text, ctx),
        }
    }
}

impl TemplateCheck for UninvokedFunctionInEventBindingCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::UninvokedFunctionInEventBinding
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

fn assert_expression_invoked(
    expression: &AST,
    component: &ClassDeclaration,
    node: &BoundEvent,
    expression_text: &str,
    ctx: &mut TemplateContext<'_>,
) -> Vec<TemplateDiagnostic> {
    match expression {
        AST::ArrowFunction(_) => {
            return ctx
                .make_template_diagnostic(
                    &node.source_span,
                    "Arrow function will not be invoked in this event listener. Did you intend to call a method?",
                )
                .into_iter()
                .collect();
        }
        AST::PropertyRead(_) | AST::SafePropertyRead(_) => {}
        _ => return Vec::new(),
    }

    let Some(symbol @ Symbol::Expression(_)) = ctx
        .template_type_checker
        .get_symbol_of_node(expression.into(), component)
    else {
        return Vec::new();
    };

    let Some(ts_type) = ctx.template_type_checker.get_type_of_symbol(&symbol) else {
        return Vec::new();
    };

    let non_callable_primitive_flags = TypeFlags::Intrinsic
        | TypeFlags::PossiblyFalsy
        | TypeFlags::Enum
        | TypeFlags::UniqueESSymbol
        | TypeFlags::StringLike;
    if !ts_type.flags().intersects(TypeFlags::Union | TypeFlags::Intersection)
        && ts_type.flags().intersects(non_callable_primitive_flags)
    {
        return Vec::new();
    }

    let has_call_signatures = ctx.with_type_checker(|checker| {
        !checker
            .get_signatures_of_type_exported(ts_type, SignatureKind::Call)
            .is_empty()
    });

    if !has_call_signatures {
        return Vec::new();
    }

    let full_expr_text = generate_string_from_expression(expression, expression_text);
    let error_string = format_extended_error(
        ErrorCode::UninvokedFunctionInEventBinding,
        Some(&format!(
            "Function in event binding should be invoked: {full_expr_text}()"
        )),
    );

    ctx.make_template_diagnostic(&node.source_span, error_string)
        .into_iter()
        .collect()
}

fn generate_string_from_expression<'a>(expression: &'a AST, source: &'a str) -> &'a str {
    let span = expression.span();
    let start = span.start.min(source.len());
    let end = span.end.min(source.len());
    if start <= end && source.is_char_boundary(start) && source.is_char_boundary(end) {
        return &source[start..end];
    }
    match expression {
        AST::PropertyRead(pr) => &pr.name,
        AST::SafePropertyRead(pr) => &pr.name,
        _ => source,
    }
}

#[allow(clippy::unnecessary_wraps)]
fn create(_options: &NgCompilerOptions) -> Option<Box<dyn TemplateCheck>> {
    Some(Box::new(UninvokedFunctionInEventBindingCheck))
}

/// Factory for [`UninvokedFunctionInEventBindingCheck`] (`NG8111`).
pub const FACTORY: TemplateCheckFactory = TemplateCheckFactory::new(
    ErrorCode::UninvokedFunctionInEventBinding,
    ExtendedTemplateDiagnosticName::UninvokedFunctionInEventBinding,
    create,
);
