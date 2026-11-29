//! Semantic validation of template expressions (`TemplateSemanticsCheckerImpl`), catching illegal
//! writes to read-only template `let-` variables and non-signal `@let` declarations (`NG8005`).
//!
//! Port of:
//! - `@angular/compiler-cli/src/ngtsc/typecheck/template_semantics/api/api.ts`
//! - `@angular/compiler-cli/src/ngtsc/typecheck/template_semantics/src/template_semantics_checker.ts`

use ngrs_compiler::expression_parser::ast::{
    AST, Binary, ParsedEventType, PropertyRead, RecursiveAstVisitor, Unary, unwrap_write_target,
};
use ngrs_compiler::render3::r3_ast::{self, BoundEvent, LetDeclaration, Variable};
use ngrs_compiler::render3::view::t2_api::TemplateEntity;
use tsrs_ast::get_source_file_of_node;

use crate::diagnostics::{ErrorCode, NgDiagnosticCategory};
use crate::reflection::ClassDeclaration;

use super::api::{
    OptimizeFor, SymbolNode, TemplateDiagnostic, TemplateRelatedMessage, TemplateSpan,
    TemplateTypeChecker,
};
use super::ts_util::is_signal_reference;

fn ast_has_write_operation(ast: &AST) -> bool {
    match ast {
        AST::Binary(b) => {
            Binary::is_assignment_operation(&b.operation)
                || ast_has_write_operation(&b.left)
                || ast_has_write_operation(&b.right)
        }
        AST::Unary(u) => {
            Unary::is_update_operation(&u.operator) || ast_has_write_operation(&u.expr)
        }
        AST::Chain(c) => c.expressions.iter().any(ast_has_write_operation),
        AST::Conditional(c) => {
            ast_has_write_operation(&c.condition)
                || ast_has_write_operation(&c.true_exp)
                || ast_has_write_operation(&c.false_exp)
        }
        AST::Call(c) => {
            ast_has_write_operation(&c.receiver) || c.args.iter().any(ast_has_write_operation)
        }
        AST::SafeCall(c) => {
            ast_has_write_operation(&c.receiver) || c.args.iter().any(ast_has_write_operation)
        }
        AST::PropertyRead(p) => ast_has_write_operation(&p.receiver),
        AST::SafePropertyRead(p) => ast_has_write_operation(&p.receiver),
        AST::KeyedRead(k) => {
            ast_has_write_operation(&k.receiver) || ast_has_write_operation(&k.key)
        }
        AST::SafeKeyedRead(k) => {
            ast_has_write_operation(&k.receiver) || ast_has_write_operation(&k.key)
        }
        AST::BindingPipe(p) => {
            ast_has_write_operation(&p.exp) || p.args.iter().any(ast_has_write_operation)
        }
        AST::PrefixNot(n) => ast_has_write_operation(&n.expression),
        AST::TypeofExpression(t) => ast_has_write_operation(&t.expression),
        AST::VoidExpression(v) => ast_has_write_operation(&v.expression),
        AST::NonNullAssert(n) => ast_has_write_operation(&n.expression),
        AST::ParenthesizedExpression(p) => ast_has_write_operation(&p.expression),
        AST::LiteralArray(a) => a.expressions.iter().any(ast_has_write_operation),
        AST::SpreadElement(s) => ast_has_write_operation(&s.expression),
        AST::LiteralMap(m) => m.values.iter().any(ast_has_write_operation),
        AST::TemplateLiteral(t) => t.expressions.iter().any(ast_has_write_operation),
        AST::TaggedTemplateLiteral(t) => {
            ast_has_write_operation(&t.tag)
                || t.template.expressions.iter().any(ast_has_write_operation)
        }
        AST::ArrowFunction(f) => ast_has_write_operation(&f.body),
        AST::Interpolation(i) => i.expressions.iter().any(ast_has_write_operation),
        AST::EmptyExpr(_)
        | AST::ImplicitReceiver(_)
        | AST::ThisReceiver(_)
        | AST::LiteralPrimitive(_)
        | AST::TemplateLiteralElement(_)
        | AST::RegularExpressionLiteral(_) => false,
    }
}

fn check_events_in_slice(
    nodes: &[r3_ast::Node],
    template_type_checker: &mut dyn TemplateTypeChecker,
    component: &ClassDeclaration,
    diagnostics: &mut Vec<TemplateDiagnostic>,
) {
    for node in nodes {
        match node {
            r3_ast::Node::Element(el) => {
                for ev in &el.outputs {
                    check_single_event(ev, template_type_checker, component, diagnostics);
                }
                check_events_in_slice(&el.children, template_type_checker, component, diagnostics);
            }
            r3_ast::Node::Template(tpl) => {
                for ev in &tpl.outputs {
                    check_single_event(ev, template_type_checker, component, diagnostics);
                }
                check_events_in_slice(&tpl.children, template_type_checker, component, diagnostics);
            }
            r3_ast::Node::BoundEvent(ev) => {
                check_single_event(ev, template_type_checker, component, diagnostics);
            }
            r3_ast::Node::Content(c) => {
                check_events_in_slice(&c.children, template_type_checker, component, diagnostics);
            }
            r3_ast::Node::ContentBlock(cb) => {
                check_events_in_slice(&cb.children, template_type_checker, component, diagnostics);
            }
            r3_ast::Node::DeferredBlock(d) => {
                check_events_in_slice(&d.children, template_type_checker, component, diagnostics);
                if let Some(p) = &d.placeholder {
                    check_events_in_slice(&p.children, template_type_checker, component, diagnostics);
                }
                if let Some(l) = &d.loading {
                    check_events_in_slice(&l.children, template_type_checker, component, diagnostics);
                }
                if let Some(e) = &d.error {
                    check_events_in_slice(&e.children, template_type_checker, component, diagnostics);
                }
            }
            r3_ast::Node::DeferredBlockPlaceholder(p) => {
                check_events_in_slice(&p.children, template_type_checker, component, diagnostics);
            }
            r3_ast::Node::DeferredBlockLoading(l) => {
                check_events_in_slice(&l.children, template_type_checker, component, diagnostics);
            }
            r3_ast::Node::DeferredBlockError(e) => {
                check_events_in_slice(&e.children, template_type_checker, component, diagnostics);
            }
            r3_ast::Node::SwitchBlock(sw) => {
                for g in &sw.groups {
                    check_events_in_slice(&g.children, template_type_checker, component, diagnostics);
                }
            }
            r3_ast::Node::SwitchBlockCaseGroup(g) => {
                check_events_in_slice(&g.children, template_type_checker, component, diagnostics);
            }
            r3_ast::Node::ForLoopBlock(fl) => {
                check_events_in_slice(&fl.children, template_type_checker, component, diagnostics);
                if let Some(e) = &fl.empty {
                    check_events_in_slice(&e.children, template_type_checker, component, diagnostics);
                }
            }
            r3_ast::Node::ForLoopBlockEmpty(e) => {
                check_events_in_slice(&e.children, template_type_checker, component, diagnostics);
            }
            r3_ast::Node::IfBlock(ib) => {
                for br in &ib.branches {
                    check_events_in_slice(&br.children, template_type_checker, component, diagnostics);
                }
            }
            r3_ast::Node::IfBlockBranch(br) => {
                check_events_in_slice(&br.children, template_type_checker, component, diagnostics);
            }
            r3_ast::Node::BoundaryBlock(bb) => {
                check_events_in_slice(&bb.children, template_type_checker, component, diagnostics);
                for eb in &bb.error_blocks {
                    check_events_in_slice(&eb.children, template_type_checker, component, diagnostics);
                }
            }
            r3_ast::Node::BoundaryErrorBlock(eb) => {
                check_events_in_slice(&eb.children, template_type_checker, component, diagnostics);
            }
            r3_ast::Node::HostElement(he) => {
                for l in &he.listeners {
                    check_single_event(l, template_type_checker, component, diagnostics);
                }
            }
            _ => {}
        }
    }
}

#[inline]
fn check_single_event(
    event: &BoundEvent,
    template_type_checker: &mut dyn TemplateTypeChecker,
    component: &ClassDeclaration,
    diagnostics: &mut Vec<TemplateDiagnostic>,
) {
    let needs_two_way =
        event.r#type == ParsedEventType::TwoWay && matches!(&event.handler.ast, AST::PropertyRead(_));
    if !needs_two_way && !ast_has_write_operation(&event.handler.ast) {
        return;
    }
    let mut expr_visitor = ExpressionSemanticsVisitor {
        template_type_checker,
        component,
        event,
        diagnostics,
    };
    expr_visitor.check_root();
}

/// Interface for semantic template checks that require [`TemplateTypeChecker`] symbol/type resolution.
///
/// Mirrors `TemplateSemanticsChecker` in
/// `@angular/compiler-cli/src/ngtsc/typecheck/template_semantics/api/api.ts`.
pub trait TemplateSemanticsChecker {
    fn get_diagnostics_for_component(
        &mut self,
        component: &ClassDeclaration,
    ) -> Vec<TemplateDiagnostic>;
}

/// Concrete [`TemplateSemanticsChecker`] verifying event-handler and two-way-binding writes against
/// read-only template variables and non-signal `@let` declarations (`NG8005`).
///
/// Mirrors `TemplateSemanticsCheckerImpl` in
/// `@angular/compiler-cli/src/ngtsc/typecheck/template_semantics/src/template_semantics_checker.ts`.
pub struct TemplateSemanticsCheckerImpl<'a> {
    template_type_checker: &'a mut dyn TemplateTypeChecker,
}

impl<'a> TemplateSemanticsCheckerImpl<'a> {
    pub fn new(template_type_checker: &'a mut dyn TemplateTypeChecker) -> Self {
        Self {
            template_type_checker,
        }
    }

    /// Runs semantic checks on pre-fetched `nodes` for `component`.
    pub fn check_template_nodes(
        template_type_checker: &mut dyn TemplateTypeChecker,
        component: &ClassDeclaration,
        nodes: &[r3_ast::Node],
    ) -> Vec<TemplateDiagnostic> {
        let mut diagnostics = Vec::new();
        check_events_in_slice(nodes, template_type_checker, component, &mut diagnostics);
        diagnostics
    }
}

impl TemplateSemanticsChecker for TemplateSemanticsCheckerImpl<'_> {
    fn get_diagnostics_for_component(
        &mut self,
        component: &ClassDeclaration,
    ) -> Vec<TemplateDiagnostic> {
        let Some(template) = self
            .template_type_checker
            .get_template(component, OptimizeFor::SingleFile)
        else {
            return Vec::new();
        };
        Self::check_template_nodes(self.template_type_checker, component, &template)
    }
}

struct ExpressionSemanticsVisitor<'a, 'b> {
    template_type_checker: &'a mut dyn TemplateTypeChecker,
    component: &'b ClassDeclaration,
    event: &'b BoundEvent,
    diagnostics: &'b mut Vec<TemplateDiagnostic>,
}

impl ExpressionSemanticsVisitor<'_, '_> {
    fn check_root(&mut self) {
        if self.event.r#type == ParsedEventType::TwoWay
            && let AST::PropertyRead(top_read) = &self.event.handler.ast
        {
            self.check_for_illegal_write_in_two_way_binding(top_read);
        }
        self.visit(&self.event.handler.ast);
    }

    fn is_implicit_or_this_receiver(ast: &PropertyRead) -> bool {
        matches!(
            ast.receiver.as_ref(),
            AST::ImplicitReceiver(_) | AST::ThisReceiver(_)
        )
    }

    fn check_for_illegal_write_in_event_binding(&mut self, ast: &PropertyRead) {
        if !Self::is_implicit_or_this_receiver(ast) {
            return;
        }
        let expr = AST::PropertyRead(ast.clone());
        let Some(TemplateEntity::Variable(target)) = self
            .template_type_checker
            .get_expression_target(&expr, self.component)
        else {
            return;
        };

        let error_message = format!(
            "Cannot use variable '{}' as the left-hand side of an assignment expression. Template variables are read-only.",
            target.name
        );
        if let Some(diag) = self.make_illegal_var_diagnostic(&target, error_message) {
            self.diagnostics.push(diag);
        }
    }

    fn check_for_illegal_write_in_two_way_binding(&mut self, ast: &PropertyRead) {
        if !Self::is_implicit_or_this_receiver(ast) {
            return;
        }
        let expr = AST::PropertyRead(ast.clone());
        let Some(target) = self
            .template_type_checker
            .get_expression_target(&expr, self.component)
        else {
            return;
        };

        match target {
            TemplateEntity::Variable(var_decl) => {
                let Some(symbol) = self
                    .template_type_checker
                    .get_symbol_of_node(SymbolNode::Variable(var_decl.clone()), self.component)
                else {
                    return;
                };
                if !is_signal_reference(&symbol, self.template_type_checker) {
                    let msg = format!(
                        "Cannot use a non-signal variable '{}' in a two-way binding expression. Template variables are read-only.",
                        var_decl.name
                    );
                    if let Some(diag) = self.make_illegal_var_diagnostic(&var_decl, msg) {
                        self.diagnostics.push(diag);
                    }
                }
            }
            TemplateEntity::LetDeclaration(let_decl) => {
                let Some(symbol) = self.template_type_checker.get_symbol_of_node(
                    SymbolNode::LetDeclaration(let_decl.clone()),
                    self.component,
                ) else {
                    return;
                };
                if !is_signal_reference(&symbol, self.template_type_checker) {
                    let msg = format!(
                        "Cannot use non-signal @let declaration '{}' in a two-way binding expression. @let declarations are read-only.",
                        let_decl.name
                    );
                    if let Some(diag) = self.make_illegal_let_diagnostic(&let_decl, msg) {
                        self.diagnostics.push(diag);
                    }
                }
            }
            TemplateEntity::Reference(_) => {}
        }
    }

    fn make_illegal_var_diagnostic(
        &self,
        target: &Variable,
        error_message: String,
    ) -> Option<TemplateDiagnostic> {
        let decl_span = target.value_span.as_ref().unwrap_or(&target.source_span);
        let related = vec![TemplateRelatedMessage {
            text: format!("'{}' is declared here.", target.name),
            start: decl_span.start.offset as u32,
            end: decl_span.end.offset as u32,
            source_file: get_source_file_of_node(self.component.node),
        }];
        self.template_type_checker.make_template_diagnostic(
            self.component,
            TemplateSpan::Parse(self.event.handler_span.clone()),
            NgDiagnosticCategory::Error,
            ErrorCode::WriteToReadOnlyVariable,
            error_message.into(),
            Some(related),
        )
    }

    fn make_illegal_let_diagnostic(
        &self,
        target: &LetDeclaration,
        error_message: String,
    ) -> Option<TemplateDiagnostic> {
        let decl_span = &target.source_span;
        let related = vec![TemplateRelatedMessage {
            text: format!("'{}' is declared here.", target.name),
            start: decl_span.start.offset as u32,
            end: decl_span.end.offset as u32,
            source_file: get_source_file_of_node(self.component.node),
        }];
        self.template_type_checker.make_template_diagnostic(
            self.component,
            TemplateSpan::Parse(self.event.handler_span.clone()),
            NgDiagnosticCategory::Error,
            ErrorCode::WriteToReadOnlyVariable,
            error_message.into(),
            Some(related),
        )
    }
}

impl RecursiveAstVisitor for ExpressionSemanticsVisitor<'_, '_> {
    fn visit_binary(&mut self, ast: &Binary) {
        if Binary::is_assignment_operation(&ast.operation)
            && let AST::PropertyRead(lhs_read) = ast.left.as_ref()
        {
            self.check_for_illegal_write_in_event_binding(lhs_read);
        }
        self.visit(&ast.left);
        self.visit(&ast.right);
    }

    fn visit_unary(&mut self, ast: &Unary) {
        if Unary::is_update_operation(&ast.operator)
            && let AST::PropertyRead(target_read) = unwrap_write_target(&ast.expr)
        {
            self.check_for_illegal_write_in_event_binding(target_read);
        }
        self.visit(&ast.expr);
    }
}
