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
                    AST::PropertyRead(pr) => Some((expr, pr)),
                    _ => None,
                })
                .flat_map(|(expr, pr)| build_diagnostic_for_signal(ctx, expr, pr, component))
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
                    AST::PropertyRead(pr) => Some((ast, pr)),
                    _ => None,
                })
                .flat_map(|(ast, pr)| build_diagnostic_for_signal(ctx, ast, pr, component))
                .collect(),

            TemplateCheckNode::SwitchBlock(sw) => {
                let expr = match &sw.expression.ast {
                    AST::PrefixNot(p) => p.expression.as_ref(),
                    other => other,
                };
                if let AST::PropertyRead(pr) = expr {
                    build_diagnostic_for_signal(ctx, expr, pr, component)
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
        let mut diagnostics = Vec::new();
        check_slice_for_signals(ctx, component, template, &mut diagnostics);
        diagnostics
    }
}

fn check_interp_ast_for_signals(
    ctx: &mut TemplateContext<'_>,
    component: &ClassDeclaration,
    ast: &AST,
    out: &mut Vec<TemplateDiagnostic>,
) {
    if let AST::Interpolation(interp) = ast {
        for expr in &interp.expressions {
            let unwrapped = match expr {
                AST::PrefixNot(p) => p.expression.as_ref(),
                other => other,
            };
            if let AST::PropertyRead(pr) = unwrapped {
                out.extend(build_diagnostic_for_signal(ctx, unwrapped, pr, component));
            }
        }
    }
}

fn check_slice_for_signals(
    ctx: &mut TemplateContext<'_>,
    component: &ClassDeclaration,
    nodes: &[r3_ast::Node],
    out: &mut Vec<TemplateDiagnostic>,
) {
    for node in nodes {
        match node {
            r3_ast::Node::BoundText(bt) => {
                check_interp_ast_for_signals(ctx, component, &bt.value.ast, out);
            }
            r3_ast::Node::Element(el) => {
                if !el.inputs.is_empty() {
                    if el.inputs.iter().any(bound_attr_has_signal_candidate)
                        && ctx
                            .template_type_checker
                            .get_foreign_component(component, el)
                            .is_none()
                    {
                        let owner = DirectiveOwner::Element(el.clone());
                        let directives = ctx
                            .template_type_checker
                            .get_directives_of_node(component, &owner);
                        for inp in &el.inputs {
                            out.extend(check_bound_attribute(
                                ctx,
                                component,
                                directives.as_deref(),
                                inp,
                            ));
                        }
                    }
                    for inp in &el.inputs {
                        check_interp_ast_for_signals(ctx, component, &inp.value.ast, out);
                    }
                }
                check_slice_for_signals(ctx, component, &el.children, out);
            }
            r3_ast::Node::Template(tpl) => {
                if tpl.tag_name.as_deref().is_some_and(is_ng_template) {
                    let any_candidate = tpl.inputs.iter().any(bound_attr_has_signal_candidate)
                        || tpl.template_attrs.iter().any(|attr| match attr {
                            TemplateAttr::Bound(b) => bound_attr_has_signal_candidate(b),
                            TemplateAttr::Text(_) => false,
                        });
                    if any_candidate {
                        let owner = DirectiveOwner::Template(tpl.clone());
                        let directives = ctx
                            .template_type_checker
                            .get_directives_of_node(component, &owner);
                        for inp in &tpl.inputs {
                            out.extend(check_bound_attribute(
                                ctx,
                                component,
                                directives.as_deref(),
                                inp,
                            ));
                        }
                        for attr in &tpl.template_attrs {
                            if let TemplateAttr::Bound(b) = attr {
                                out.extend(check_bound_attribute(
                                    ctx,
                                    component,
                                    directives.as_deref(),
                                    b,
                                ));
                            }
                        }
                    }
                }
                for inp in &tpl.inputs {
                    check_interp_ast_for_signals(ctx, component, &inp.value.ast, out);
                }
                for attr in &tpl.template_attrs {
                    if let TemplateAttr::Bound(b) = attr {
                        check_interp_ast_for_signals(ctx, component, &b.value.ast, out);
                    }
                }
                check_slice_for_signals(ctx, component, &tpl.children, out);
            }
            r3_ast::Node::BoundAttribute(b) => {
                check_interp_ast_for_signals(ctx, component, &b.value.ast, out);
            }
            r3_ast::Node::IfBlock(ib) => {
                for br in &ib.branches {
                    if let Some(exp) = &br.expression {
                        let unwrapped = match &exp.ast {
                            AST::PrefixNot(p) => p.expression.as_ref(),
                            other => other,
                        };
                        if let AST::PropertyRead(pr) = unwrapped {
                            out.extend(build_diagnostic_for_signal(ctx, unwrapped, pr, component));
                        }
                    }
                    check_slice_for_signals(ctx, component, &br.children, out);
                }
            }
            r3_ast::Node::IfBlockBranch(br) => {
                if let Some(exp) = &br.expression {
                    let unwrapped = match &exp.ast {
                        AST::PrefixNot(p) => p.expression.as_ref(),
                        other => other,
                    };
                    if let AST::PropertyRead(pr) = unwrapped {
                        out.extend(build_diagnostic_for_signal(ctx, unwrapped, pr, component));
                    }
                }
                check_slice_for_signals(ctx, component, &br.children, out);
            }
            r3_ast::Node::SwitchBlock(sw) => {
                let unwrapped = match &sw.expression.ast {
                    AST::PrefixNot(p) => p.expression.as_ref(),
                    other => other,
                };
                if let AST::PropertyRead(pr) = unwrapped {
                    out.extend(build_diagnostic_for_signal(ctx, unwrapped, pr, component));
                }
                for g in &sw.groups {
                    check_slice_for_signals(ctx, component, &g.children, out);
                }
            }
            r3_ast::Node::SwitchBlockCaseGroup(g) => {
                check_slice_for_signals(ctx, component, &g.children, out);
            }
            r3_ast::Node::ForLoopBlock(fl) => {
                check_slice_for_signals(ctx, component, &fl.children, out);
                if let Some(e) = &fl.empty {
                    check_slice_for_signals(ctx, component, &e.children, out);
                }
            }
            r3_ast::Node::ForLoopBlockEmpty(e) => {
                check_slice_for_signals(ctx, component, &e.children, out);
            }
            r3_ast::Node::DeferredBlock(d) => {
                check_slice_for_signals(ctx, component, &d.children, out);
                if let Some(p) = &d.placeholder {
                    check_slice_for_signals(ctx, component, &p.children, out);
                }
                if let Some(l) = &d.loading {
                    check_slice_for_signals(ctx, component, &l.children, out);
                }
                if let Some(e) = &d.error {
                    check_slice_for_signals(ctx, component, &e.children, out);
                }
            }
            r3_ast::Node::DeferredBlockPlaceholder(p) => {
                check_slice_for_signals(ctx, component, &p.children, out);
            }
            r3_ast::Node::DeferredBlockLoading(l) => {
                check_slice_for_signals(ctx, component, &l.children, out);
            }
            r3_ast::Node::DeferredBlockError(e) => {
                check_slice_for_signals(ctx, component, &e.children, out);
            }
            r3_ast::Node::Content(c) => {
                check_slice_for_signals(ctx, component, &c.children, out);
            }
            r3_ast::Node::ContentBlock(cb) => {
                check_slice_for_signals(ctx, component, &cb.children, out);
            }
            r3_ast::Node::Icu(icu) => {
                for bt in icu.vars.values() {
                    check_interp_ast_for_signals(ctx, component, &bt.value.ast, out);
                }
                for ph in icu.placeholders.values() {
                    if let r3_ast::IcuPlaceholderValue::BoundText(bt) = ph {
                        check_interp_ast_for_signals(ctx, component, &bt.value.ast, out);
                    }
                }
            }
            r3_ast::Node::BoundaryBlock(bb) => {
                check_slice_for_signals(ctx, component, &bb.children, out);
                for eb in &bb.error_blocks {
                    check_slice_for_signals(ctx, component, &eb.children, out);
                }
            }
            r3_ast::Node::BoundaryErrorBlock(eb) => {
                check_slice_for_signals(ctx, component, &eb.children, out);
            }
            r3_ast::Node::HostElement(he) => {
                for b in &he.bindings {
                    check_interp_ast_for_signals(ctx, component, &b.value.ast, out);
                }
            }
            _ => {}
        }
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
        .flat_map(|(ast_ref, pr)| build_diagnostic_for_signal(ctx, ast_ref, pr, component))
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

fn collect_property_reads<'a>(ast: &'a AST, out: &mut Vec<(&'a AST, &'a PropertyRead)>) {
    match ast {
        AST::PrefixNot(p) => {
            if let AST::PropertyRead(pr) = p.expression.as_ref() {
                out.push((p.expression.as_ref(), pr));
            }
        }
        AST::PropertyRead(pr) => out.push((ast, pr)),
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
    ast_node: &AST,
    node: &PropertyRead,
    component: &ClassDeclaration,
) -> Vec<TemplateDiagnostic> {
    if let Some(symbol) = ctx
        .template_type_checker
        .get_symbol_of_node(ast_node.into(), component)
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

    if let Some(symbol_of_receiver) = ctx
        .template_type_checker
        .get_symbol_of_node(node.receiver.as_ref().into(), component)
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
