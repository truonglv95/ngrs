//! `interpolatedSignalNotInvoked` (`NG8109`): detects Angular `Signal` values read in template
//! interpolations, DOM/attribute/class/style/animation bindings, `@if`, or `@switch` without `()`.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/checks/interpolated_signal_not_invoked/index.ts`.

use ngrs_compiler::expression_parser::ast::{AST, BindingType, PropertyRead};
use ngrs_compiler::ml_parser::tags::is_ng_template;
use ngrs_compiler::render3::r3_ast::{self, BoundAttribute, TemplateAttr};
use ngrs_compiler::render3::view::t2_api::DirectiveOwner;

use crate::core::NgCompilerOptions;
use crate::diagnostics::{ErrorCode, ExtendedTemplateDiagnosticName};
use crate::reflection::ClassDeclaration;
use crate::typecheck::api::{
    Symbol, SymbolKind, TemplateDiagnostic, TemplateSpan, TypeCheckableDirectiveMeta,
};
use crate::typecheck::extended::api::{
    TemplateCheck, TemplateCheckFactory, TemplateCheckNode, TemplateCheckWithVisitor,
    TemplateContext, format_extended_error,
};
use crate::typecheck::ts_util::is_signal_reference;

const SIGNAL_INSTANCE_PROPERTIES: &[&str] = &["set", "update", "asReadonly"];
const FUNCTION_INSTANCE_PROPERTIES: &[&str] = &["name", "length", "prototype"];

/// Ensures Angular `Signal` references are invoked (`mySignal()`) when interpolated or bound to
/// native DOM properties/attributes/classes/styles or `@if`/`@switch` conditions.
#[derive(Debug, Default)]
pub struct InterpolatedSignalNotInvokedCheck;

impl TemplateCheckWithVisitor for InterpolatedSignalNotInvokedCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::InterpolatedSignalNotInvoked
    }

    fn visit_node(
        &mut self,
        ctx: &mut TemplateContext<'_>,
        component: &ClassDeclaration,
        node: TemplateCheckNode<'_>,
    ) -> Vec<TemplateDiagnostic> {
        match node {
            TemplateCheckNode::Ast(AST::Interpolation(interp)) => interp
                .expressions
                .iter()
                .map(|expr| match expr {
                    AST::PrefixNot(p) => p.expression.as_ref(),
                    other => other,
                })
                .filter_map(|expr| match expr {
                    AST::PropertyRead(pr) => Some(pr),
                    _ => None,
                })
                .flat_map(|pr| build_diagnostic_for_signal(ctx, pr, component))
                .collect(),

            TemplateCheckNode::Element(el) if !el.inputs.is_empty() => {
                if !el
                    .inputs
                    .iter()
                    .any(|inp| bound_attr_has_signal_candidate(inp))
                {
                    return Vec::new();
                }
                if ctx
                    .template_type_checker
                    .get_foreign_component(component, el)
                    .is_some()
                {
                    return Vec::new();
                }
                let owner = DirectiveOwner::Element(el.clone());
                let directives = ctx
                    .template_type_checker
                    .get_directives_of_node(component, &owner);
                el.inputs
                    .iter()
                    .flat_map(|inp| {
                        check_bound_attribute(ctx, component, directives.as_deref(), inp)
                    })
                    .collect()
            }

            TemplateCheckNode::Template(tpl)
                if tpl.tag_name.as_deref().is_some_and(is_ng_template) =>
            {
                let any_candidate = tpl
                    .inputs
                    .iter()
                    .any(|inp| bound_attr_has_signal_candidate(inp))
                    || tpl.template_attrs.iter().any(|attr| match attr {
                        TemplateAttr::Bound(b) => bound_attr_has_signal_candidate(b),
                        TemplateAttr::Text(_) => false,
                    });
                if !any_candidate {
                    return Vec::new();
                }
                let owner = DirectiveOwner::Template(tpl.clone());
                let directives = ctx
                    .template_type_checker
                    .get_directives_of_node(component, &owner);
                let mut diags: Vec<TemplateDiagnostic> = tpl
                    .inputs
                    .iter()
                    .flat_map(|inp| {
                        check_bound_attribute(ctx, component, directives.as_deref(), inp)
                    })
                    .collect();
                for attr in &tpl.template_attrs {
                    if let TemplateAttr::Bound(b) = attr {
                        diags.extend(check_bound_attribute(
                            ctx,
                            component,
                            directives.as_deref(),
                            b,
                        ));
                    }
                }
                diags
            }

            TemplateCheckNode::IfBlock(if_block) => if_block
                .branches
                .iter()
                .filter_map(|branch| branch.expression.as_ref())
                .map(|expr| match &expr.ast {
                    AST::PrefixNot(p) => p.expression.as_ref(),
                    other => other,
                })
                .filter_map(|ast| match ast {
                    AST::PropertyRead(pr) => Some(pr),
                    _ => None,
                })
                .flat_map(|pr| build_diagnostic_for_signal(ctx, pr, component))
                .collect(),

            TemplateCheckNode::SwitchBlock(sw) => {
                let expr = match &sw.expression.ast {
                    AST::PrefixNot(p) => p.expression.as_ref(),
                    other => other,
                };
                if let AST::PropertyRead(pr) = expr {
                    build_diagnostic_for_signal(ctx, pr, component)
                } else {
                    Vec::new()
                }
            }

            _ => Vec::new(),
        }
    }
}

impl TemplateCheck for InterpolatedSignalNotInvokedCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::InterpolatedSignalNotInvoked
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

fn check_bound_attribute(
    ctx: &mut TemplateContext<'_>,
    component: &ClassDeclaration,
    directives_of_element: Option<&[TypeCheckableDirectiveMeta]>,
    node: &BoundAttribute,
) -> Vec<TemplateDiagnostic> {
    if directives_of_element.is_some_and(|dirs| {
        dirs.iter()
            .any(|dir| dir.inputs.get_by_binding_property_name(&node.name).is_some())
    }) {
        return Vec::new();
    }

    if !matches!(
        node.r#type,
        BindingType::Property
            | BindingType::Class
            | BindingType::Style
            | BindingType::Attribute
            | BindingType::Animation
            | BindingType::LegacyAnimation
    ) {
        return Vec::new();
    }

    let mut reads = Vec::new();
    collect_property_reads(&node.value.ast, &mut reads);
    reads
        .into_iter()
        .flat_map(|pr| build_diagnostic_for_signal(ctx, pr, component))
        .collect()
}

#[inline]
pub(crate) fn bound_attr_has_signal_candidate(node: &BoundAttribute) -> bool {
    matches!(
        node.r#type,
        BindingType::Property
            | BindingType::Class
            | BindingType::Style
            | BindingType::Attribute
            | BindingType::Animation
            | BindingType::LegacyAnimation
    ) && ast_has_signal_property_read(&node.value.ast)
}

pub(crate) fn ast_has_signal_property_read(ast: &AST) -> bool {
    match ast {
        AST::PrefixNot(p) => matches!(p.expression.as_ref(), AST::PropertyRead(_)),
        AST::PropertyRead(_) => true,
        AST::Conditional(c) => {
            ast_has_signal_property_read(&c.condition)
                || ast_has_signal_property_read(&c.true_exp)
                || ast_has_signal_property_read(&c.false_exp)
        }
        AST::ParenthesizedExpression(p) => ast_has_signal_property_read(&p.expression),
        AST::NonNullAssert(n) => ast_has_signal_property_read(&n.expression),
        _ => false,
    }
}

fn collect_property_reads<'a>(ast: &'a AST, out: &mut Vec<&'a PropertyRead>) {
    match ast {
        AST::PrefixNot(p) => {
            if let AST::PropertyRead(pr) = p.expression.as_ref() {
                out.push(pr);
            }
        }
        AST::PropertyRead(pr) => out.push(pr),
        AST::Conditional(c) => {
            collect_property_reads(&c.condition, out);
            collect_property_reads(&c.true_exp, out);
            collect_property_reads(&c.false_exp, out);
        }
        AST::ParenthesizedExpression(p) => collect_property_reads(&p.expression, out),
        AST::NonNullAssert(n) => collect_property_reads(&n.expression, out),
        _ => {}
    }
}

fn build_diagnostic_for_signal(
    ctx: &mut TemplateContext<'_>,
    node: &PropertyRead,
    component: &ClassDeclaration,
) -> Vec<TemplateDiagnostic> {
    let ast_node = AST::PropertyRead(node.clone());
    if let Some(symbol) = ctx
        .template_type_checker
        .get_symbol_of_node((&ast_node).into(), component)
        && matches!(
            symbol.kind(),
            SymbolKind::Expression | SymbolKind::LetDeclaration | SymbolKind::Variable
        )
        && is_signal_reference(&symbol, ctx.template_type_checker)
    {
        let span: TemplateSpan = match &symbol {
            Symbol::Expression(expr_sym) => ctx
                .template_type_checker
                .get_source_mapping_at_tcb_location(&expr_sym.tcb_location)
                .map_or_else(|| node.name_span.into(), |m| m.span.into()),
            _ => node.name_span.into(),
        };

        let error_string = format_extended_error(
            ErrorCode::InterpolatedSignalNotInvoked,
            Some(&format!(
                "{0} is a function and should be invoked: {0}()}}",
                node.name
            )),
        );
        return ctx
            .make_template_diagnostic(span, error_string)
            .into_iter()
            .collect();
    }

    if !FUNCTION_INSTANCE_PROPERTIES.contains(&node.name.as_str())
        && !SIGNAL_INSTANCE_PROPERTIES.contains(&node.name.as_str())
    {
        return Vec::new();
    }

    let AST::PropertyRead(receiver_pr) = node.receiver.as_ref() else {
        return Vec::new();
    };

    let receiver_ast = AST::PropertyRead(receiver_pr.clone());
    if let Some(symbol_of_receiver) = ctx
        .template_type_checker
        .get_symbol_of_node((&receiver_ast).into(), component)
        && matches!(
            symbol_of_receiver.kind(),
            SymbolKind::Expression | SymbolKind::LetDeclaration | SymbolKind::Variable
        )
        && is_signal_reference(&symbol_of_receiver, ctx.template_type_checker)
    {
        let span: TemplateSpan = match &symbol_of_receiver {
            Symbol::Expression(expr_sym) => ctx
                .template_type_checker
                .get_source_mapping_at_tcb_location(&expr_sym.tcb_location)
                .map_or_else(|| receiver_pr.name_span.into(), |m| m.span.into()),
            _ => receiver_pr.name_span.into(),
        };

        let error_string = format_extended_error(
            ErrorCode::InterpolatedSignalNotInvoked,
            Some(&format!(
                "{0} is a function and should be invoked: {0}()",
                receiver_pr.name
            )),
        );
        return ctx
            .make_template_diagnostic(span, error_string)
            .into_iter()
            .collect();
    }

    Vec::new()
}

#[allow(clippy::unnecessary_wraps)]
fn create(_options: &NgCompilerOptions) -> Option<Box<dyn TemplateCheck>> {
    Some(Box::new(InterpolatedSignalNotInvokedCheck))
}

/// Factory for [`InterpolatedSignalNotInvokedCheck`] (`NG8109`).
pub const FACTORY: TemplateCheckFactory = TemplateCheckFactory::new(
    ErrorCode::InterpolatedSignalNotInvoked,
    ExtendedTemplateDiagnosticName::InterpolatedSignalNotInvoked,
    create,
);
