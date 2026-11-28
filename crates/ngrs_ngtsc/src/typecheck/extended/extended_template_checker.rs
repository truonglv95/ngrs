//! Implementation of [`ExtendedTemplateChecker`] (`ExtendedTemplateCheckerImpl`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/src/extended_template_checker.ts`.

use ngrs_compiler::expression_parser::ast::AST;
use ngrs_compiler::render3::r3_ast::{self, DeferredTrigger, TemplateAttr};

use crate::core::{DiagnosticCategoryLabel, NgCompilerOptions};
use crate::diagnostics::{ErrorCode, NgDiagnosticCategory};
use crate::reflection::ClassDeclaration;
use crate::typecheck::api::{OptimizeFor, TemplateDiagnostic, TemplateTypeChecker};

use super::api::{ExtendedTemplateChecker, TemplateCheck, TemplateCheckFactory, TemplateContext};
use super::checks::all_diagnostic_factories;
use super::checks::interpolated_signal_not_invoked::{
    ast_has_signal_property_read, bound_attr_has_signal_candidate,
};

#[derive(Default, Clone, Copy)]
struct TemplatePresenceSummary {
    has_bound_event: bool,
    has_banana_candidate: bool,
    has_structural_template_attr: bool,
    has_prefixed_text_attr: bool,
    has_skip_hydration_attr: bool,
    has_bound_attr: bool,
    has_let_decl: bool,
    has_defer_block: bool,
    has_bound_text: bool,
    has_nullish_coalescing: bool,
    has_optional_chain: bool,
    has_uninvoked_signal_candidate: bool,
}

impl TemplatePresenceSummary {
    fn scan(nodes: &[r3_ast::Node]) -> Self {
        let mut s = Self::default();
        s.visit_slice(nodes);
        s
    }

    fn visit_ast(&mut self, ast: &AST) {
        if self.has_nullish_coalescing && self.has_optional_chain {
            return;
        }
        match ast {
            AST::Binary(b) => {
                if b.operation == "??" {
                    self.has_nullish_coalescing = true;
                }
                self.visit_ast(&b.left);
                self.visit_ast(&b.right);
            }
            AST::SafePropertyRead(s) => {
                self.has_optional_chain = true;
                self.visit_ast(&s.receiver);
            }
            AST::SafeKeyedRead(s) => {
                self.has_optional_chain = true;
                self.visit_ast(&s.receiver);
                self.visit_ast(&s.key);
            }
            AST::SafeCall(s) => {
                self.has_optional_chain = true;
                self.visit_ast(&s.receiver);
                for a in &s.args {
                    self.visit_ast(a);
                }
            }
            AST::Interpolation(i) => {
                for e in &i.expressions {
                    self.visit_ast(e);
                }
            }
            AST::PropertyRead(p) => self.visit_ast(&p.receiver),
            AST::KeyedRead(k) => {
                self.visit_ast(&k.receiver);
                self.visit_ast(&k.key);
            }
            AST::Call(c) => {
                self.visit_ast(&c.receiver);
                for a in &c.args {
                    self.visit_ast(a);
                }
            }
            AST::Conditional(c) => {
                self.visit_ast(&c.condition);
                self.visit_ast(&c.true_exp);
                self.visit_ast(&c.false_exp);
            }
            AST::BindingPipe(p) => {
                self.visit_ast(&p.exp);
                for a in &p.args {
                    self.visit_ast(a);
                }
            }
            AST::Chain(c) => {
                for e in &c.expressions {
                    self.visit_ast(e);
                }
            }
            AST::PrefixNot(n) => self.visit_ast(&n.expression),
            AST::Unary(u) => self.visit_ast(&u.expr),
            AST::TypeofExpression(t) => self.visit_ast(&t.expression),
            AST::VoidExpression(v) => self.visit_ast(&v.expression),
            AST::NonNullAssert(n) => self.visit_ast(&n.expression),
            AST::ParenthesizedExpression(p) => self.visit_ast(&p.expression),
            AST::LiteralArray(a) => {
                for e in &a.expressions {
                    self.visit_ast(e);
                }
            }
            AST::SpreadElement(s) => self.visit_ast(&s.expression),
            AST::LiteralMap(m) => {
                for v in &m.values {
                    self.visit_ast(v);
                }
            }
            AST::TemplateLiteral(t) => {
                for e in &t.expressions {
                    self.visit_ast(e);
                }
            }
            AST::TaggedTemplateLiteral(t) => {
                self.visit_ast(&t.tag);
                for e in &t.template.expressions {
                    self.visit_ast(e);
                }
            }
            AST::ArrowFunction(f) => self.visit_ast(&f.body),
            AST::EmptyExpr(_)
            | AST::ImplicitReceiver(_)
            | AST::ThisReceiver(_)
            | AST::LiteralPrimitive(_)
            | AST::TemplateLiteralElement(_)
            | AST::RegularExpressionLiteral(_) => {}
        }
    }

    fn visit_text_attr(&mut self, attr: &r3_ast::TextAttribute) {
        let n = attr.name.as_str();
        if n.starts_with("attr.") || n.starts_with("style.") || n.starts_with("class.") {
            self.has_prefixed_text_attr = true;
        }
        if n == "ngSkipHydration" {
            self.has_skip_hydration_attr = true;
        }
    }

    fn visit_bound_attr(&mut self, attr: &r3_ast::BoundAttribute) {
        self.has_bound_attr = true;
        if attr.name == "ngSkipHydration" {
            self.has_skip_hydration_attr = true;
        }
        if !self.has_uninvoked_signal_candidate && bound_attr_has_signal_candidate(attr) {
            self.has_uninvoked_signal_candidate = true;
        }
        if !self.has_uninvoked_signal_candidate {
            self.check_interp_signal_candidate(&attr.value.ast);
        }
        self.visit_ast(&attr.value.ast);
    }

    fn check_interp_signal_candidate(&mut self, ast: &AST) {
        if let AST::Interpolation(interp) = ast
            && interp.expressions.iter().any(|expr| {
                let unwrapped = match expr {
                    AST::PrefixNot(p) => p.expression.as_ref(),
                    other => other,
                };
                matches!(unwrapped, AST::PropertyRead(_))
            })
        {
            self.has_uninvoked_signal_candidate = true;
        }
    }

    fn visit_bound_event(&mut self, ev: &r3_ast::BoundEvent) {
        self.has_bound_event = true;
        if ev.name.starts_with('[') && ev.name.ends_with(']') {
            self.has_banana_candidate = true;
        }
        self.visit_ast(&ev.handler.ast);
    }

    fn visit_defer_triggers(&mut self, triggers: &r3_ast::DeferredBlockTriggers) {
        if let Some(w) = &triggers.when {
            self.visit_ast(&w.value.ast);
        }
    }

    fn visit_slice(&mut self, nodes: &[r3_ast::Node]) {
        for node in nodes {
            match node {
                r3_ast::Node::BoundText(bt) => {
                    self.has_bound_text = true;
                    if !self.has_uninvoked_signal_candidate {
                        self.check_interp_signal_candidate(&bt.value.ast);
                    }
                    self.visit_ast(&bt.value.ast);
                }
                r3_ast::Node::Element(el) => {
                    for a in &el.attributes {
                        self.visit_text_attr(a);
                    }
                    for b in &el.inputs {
                        self.visit_bound_attr(b);
                    }
                    for o in &el.outputs {
                        self.visit_bound_event(o);
                    }
                    self.visit_slice(&el.children);
                }
                r3_ast::Node::Template(tpl) => {
                    if !tpl.template_attrs.is_empty() {
                        self.has_structural_template_attr = true;
                    }
                    for a in &tpl.attributes {
                        self.visit_text_attr(a);
                    }
                    for b in &tpl.inputs {
                        self.visit_bound_attr(b);
                    }
                    for o in &tpl.outputs {
                        self.visit_bound_event(o);
                    }
                    for ta in &tpl.template_attrs {
                        match ta {
                            TemplateAttr::Text(t) => self.visit_text_attr(t),
                            TemplateAttr::Bound(b) => self.visit_bound_attr(b),
                        }
                    }
                    self.visit_slice(&tpl.children);
                }
                r3_ast::Node::TextAttribute(a) => self.visit_text_attr(a),
                r3_ast::Node::BoundAttribute(b) => self.visit_bound_attr(b),
                r3_ast::Node::BoundEvent(o) => self.visit_bound_event(o),
                r3_ast::Node::Content(c) => {
                    for a in &c.attributes {
                        self.visit_text_attr(a);
                    }
                    self.visit_slice(&c.children);
                }
                r3_ast::Node::ContentBlock(cb) => self.visit_slice(&cb.children),
                r3_ast::Node::DeferredBlock(d) => {
                    self.has_defer_block = true;
                    self.visit_defer_triggers(&d.triggers);
                    self.visit_defer_triggers(&d.prefetch_triggers);
                    self.visit_defer_triggers(&d.hydrate_triggers);
                    self.visit_slice(&d.children);
                    if let Some(p) = &d.placeholder {
                        self.visit_slice(&p.children);
                    }
                    if let Some(l) = &d.loading {
                        self.visit_slice(&l.children);
                    }
                    if let Some(e) = &d.error {
                        self.visit_slice(&e.children);
                    }
                }
                r3_ast::Node::DeferredTrigger(dt) => {
                    self.has_defer_block = true;
                    if let DeferredTrigger::Bound(b) = dt {
                        self.visit_ast(&b.value.ast);
                    }
                }
                r3_ast::Node::DeferredBlockPlaceholder(p) => self.visit_slice(&p.children),
                r3_ast::Node::DeferredBlockLoading(l) => self.visit_slice(&l.children),
                r3_ast::Node::DeferredBlockError(e) => self.visit_slice(&e.children),
                r3_ast::Node::SwitchBlock(sw) => {
                    if !self.has_uninvoked_signal_candidate
                        && ast_has_signal_property_read(&sw.expression.ast)
                    {
                        self.has_uninvoked_signal_candidate = true;
                    }
                    self.visit_ast(&sw.expression.ast);
                    for g in &sw.groups {
                        for c in &g.cases {
                            if let Some(exp) = &c.expression {
                                self.visit_ast(&exp.ast);
                            }
                        }
                        self.visit_slice(&g.children);
                    }
                }
                r3_ast::Node::SwitchBlockCase(c) => {
                    if let Some(exp) = &c.expression {
                        self.visit_ast(&exp.ast);
                    }
                }
                r3_ast::Node::SwitchBlockCaseGroup(g) => {
                    for c in &g.cases {
                        if let Some(exp) = &c.expression {
                            self.visit_ast(&exp.ast);
                        }
                    }
                    self.visit_slice(&g.children);
                }
                r3_ast::Node::ForLoopBlock(fl) => {
                    self.visit_ast(&fl.expression.ast);
                    if let Some(tb) = &fl.track_by {
                        self.visit_ast(&tb.ast);
                    }
                    self.visit_slice(&fl.children);
                    if let Some(e) = &fl.empty {
                        self.visit_slice(&e.children);
                    }
                }
                r3_ast::Node::ForLoopBlockEmpty(e) => self.visit_slice(&e.children),
                r3_ast::Node::IfBlock(ib) => {
                    for br in &ib.branches {
                        if let Some(exp) = &br.expression {
                            if !self.has_uninvoked_signal_candidate
                                && ast_has_signal_property_read(&exp.ast)
                            {
                                self.has_uninvoked_signal_candidate = true;
                            }
                            self.visit_ast(&exp.ast);
                        }
                        self.visit_slice(&br.children);
                    }
                }
                r3_ast::Node::IfBlockBranch(br) => {
                    if let Some(exp) = &br.expression {
                        if !self.has_uninvoked_signal_candidate
                            && ast_has_signal_property_read(&exp.ast)
                        {
                            self.has_uninvoked_signal_candidate = true;
                        }
                        self.visit_ast(&exp.ast);
                    }
                    self.visit_slice(&br.children);
                }
                r3_ast::Node::LetDeclaration(ld) => {
                    self.has_let_decl = true;
                    self.visit_ast(&ld.value.ast);
                }
                r3_ast::Node::Icu(icu) => {
                    for bt in icu.vars.values() {
                        self.has_bound_text = true;
                        if !self.has_uninvoked_signal_candidate {
                            self.check_interp_signal_candidate(&bt.value.ast);
                        }
                        self.visit_ast(&bt.value.ast);
                    }
                    for ph in icu.placeholders.values() {
                        if let r3_ast::IcuPlaceholderValue::BoundText(bt) = ph {
                            self.has_bound_text = true;
                            if !self.has_uninvoked_signal_candidate {
                                self.check_interp_signal_candidate(&bt.value.ast);
                            }
                            self.visit_ast(&bt.value.ast);
                        }
                    }
                }
                r3_ast::Node::BoundaryBlock(bb) => {
                    self.visit_slice(&bb.children);
                    for eb in &bb.error_blocks {
                        if let Some(exp) = &eb.expression {
                            self.visit_ast(exp);
                        }
                        self.visit_slice(&eb.children);
                    }
                }
                r3_ast::Node::BoundaryErrorBlock(eb) => {
                    if let Some(exp) = &eb.expression {
                        self.visit_ast(exp);
                    }
                    self.visit_slice(&eb.children);
                }
                r3_ast::Node::HostElement(he) => {
                    for b in &he.bindings {
                        self.visit_bound_attr(b);
                    }
                    for l in &he.listeners {
                        self.visit_bound_event(l);
                    }
                }
                _ => {}
            }
        }
    }

    #[inline]
    fn may_match_check(self, code: ErrorCode) -> bool {
        match code {
            ErrorCode::InvalidBananaInBox => self.has_banana_candidate,
            ErrorCode::MissingControlFlowDirective
            | ErrorCode::MissingStructuralDirective
            | ErrorCode::MissingNgForOfLet => self.has_structural_template_attr,
            ErrorCode::TextAttributeNotBinding => self.has_prefixed_text_attr,
            ErrorCode::SuffixNotSupported | ErrorCode::NumericCssPropertyRequiresUnit => {
                self.has_bound_attr
            }
            ErrorCode::UninvokedFunctionInEventBinding => self.has_bound_event,
            ErrorCode::UnusedLetDeclaration => self.has_let_decl,
            ErrorCode::SkipHydrationNotStatic => self.has_skip_hydration_attr,
            ErrorCode::DeferTriggerMisconfiguration => self.has_defer_block,
            ErrorCode::UninvokedFunctionInTextInterpolation => self.has_bound_text,
            ErrorCode::InterpolatedSignalNotInvoked => self.has_uninvoked_signal_candidate,
            ErrorCode::NullishCoalescingNotNullable => self.has_nullish_coalescing,
            ErrorCode::OptionalChainNotNullable => self.has_optional_chain,
            _ => true,
        }
    }
}

struct ConfiguredCheck {
    check: Box<dyn TemplateCheck>,
    category_label: DiagnosticCategoryLabel,
    category: NgDiagnosticCategory,
}

/// Concrete [`ExtendedTemplateChecker`] running all configured Angular extended template checks
/// while honoring `NgCompilerOptions::extended_diagnostics` (`Warning` / `Error` / `Suppress`).
///
/// Mirrors `ExtendedTemplateCheckerImpl` in
/// `@angular/compiler-cli/src/ngtsc/typecheck/extended/src/extended_template_checker.ts`.
pub struct ExtendedTemplateCheckerImpl<'a> {
    template_type_checker: &'a mut dyn TemplateTypeChecker,
    checks: Vec<ConfiguredCheck>,
}

impl<'a> ExtendedTemplateCheckerImpl<'a> {
    /// Creates an [`ExtendedTemplateCheckerImpl`] configured with all 13 built-in Angular extended
    /// template diagnostic checks and `options`.
    pub fn new(
        template_type_checker: &'a mut dyn TemplateTypeChecker,
        options: &NgCompilerOptions,
    ) -> Self {
        Self::with_factories(template_type_checker, all_diagnostic_factories(), options)
    }

    /// Creates an [`ExtendedTemplateCheckerImpl`] from a custom slice of [`TemplateCheckFactory`]s.
    pub fn with_factories(
        template_type_checker: &'a mut dyn TemplateTypeChecker,
        factories: &[TemplateCheckFactory],
        options: &NgCompilerOptions,
    ) -> Self {
        let mut checks = Vec::with_capacity(factories.len());

        for factory in factories {
            let category_label = options
                .extended_diagnostics
                .as_ref()
                .map_or(DiagnosticCategoryLabel::Warning, |cfg| {
                    cfg.get_check_category(factory.name)
                });

            let Some(category) = category_label.to_diagnostic_category() else {
                // `DiagnosticCategoryLabel::Suppress`: skip this check entirely.
                continue;
            };

            let Some(check) = factory.create(options) else {
                continue;
            };

            checks.push(ConfiguredCheck {
                check,
                category_label,
                category,
            });
        }

        Self {
            template_type_checker,
            checks,
        }
    }

    /// Returns the number of active (non-suppressed) checks configured on this checker.
    #[inline]
    pub fn active_check_count(&self) -> usize {
        self.checks.len()
    }
}

impl ExtendedTemplateChecker for ExtendedTemplateCheckerImpl<'_> {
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

        let summary = TemplatePresenceSummary::scan(&template);
        let mut diagnostics = Vec::new();
        for configured in &mut self.checks {
            let code = configured.check.code();
            if !summary.may_match_check(code) {
                continue;
            }
            let mut ctx = TemplateContext::new(
                self.template_type_checker,
                component,
                code,
                configured.category_label,
                configured.category,
            );
            diagnostics.extend(configured.check.run(&mut ctx, component, &template));
        }

        diagnostics
    }
}
