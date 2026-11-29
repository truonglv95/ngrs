//! Core traits, visitor infrastructure, and error-formatting helpers for Angular Extended Template
//! Diagnostics (`@angular/compiler-cli/src/ngtsc/typecheck/extended/api/`).
//!
//! Port of:
//! - `@angular/compiler-cli/src/ngtsc/typecheck/extended/api/api.ts`
//! - `@angular/compiler-cli/src/ngtsc/typecheck/extended/api/extended_template_checker.ts`
//! - `@angular/compiler-cli/src/ngtsc/typecheck/extended/api/format-extended-error.ts`

use ngrs_compiler::expression_parser::ast::{AST, RecursiveAstVisitor, walk_ast};
use ngrs_compiler::ml_parser::tags::is_ng_template;
use ngrs_compiler::render3::r3_ast::{self, DeferredTrigger, IcuPlaceholderValue, TemplateAttr};
use tsrs_checker::Checker;
use tsrs_compiler::{CheckerHandle, Context as TsCompilerContext};

use crate::core::{DiagnosticCategoryLabel, NgCompilerOptions};
use crate::diagnostics::{
    ErrorCode, ExtendedTemplateDiagnosticName, NgDiagnosticCategory, NgDiagnosticMessageText,
};
use crate::reflection::ClassDeclaration;
use crate::typecheck::api::{
    TemplateDiagnostic, TemplateRelatedMessage, TemplateSpan, TemplateTypeChecker,
};

/// Base URL for Angular extended diagnostic detail pages.
///
/// Mirrors `EXTENDED_ERROR_DETAILS_PAGE_BASE_URL` in
/// `@angular/compiler-cli/src/ngtsc/typecheck/extended/api/format-extended-error.ts`.
pub const EXTENDED_ERROR_DETAILS_PAGE_BASE_URL: &str = "https://angular.dev/extended-diagnostics";

/// Formats an extended template diagnostic message with a `"Find more at https://angular.dev/extended-diagnostics/NGXXXX"`
/// link, matching `formatExtendedError` in `@angular/compiler-cli`.
pub fn format_extended_error(code: ErrorCode, message: Option<&str>) -> String {
    let full_code = format!("NG{}", code.code());
    let details = format!("Find more at {EXTENDED_ERROR_DETAILS_PAGE_BASE_URL}/{full_code}");

    let Some(msg) = message.filter(|m| !m.is_empty()) else {
        return details;
    };

    let separator = if msg.ends_with(['.', ',', ';', '!', '?', '\n']) {
        ""
    } else {
        "."
    };
    format!("{msg}{separator} {details}")
}

/// Zero-copy borrowed template or expression AST node passed to
/// [`TemplateCheckWithVisitor::visit_node`].
#[derive(Debug, Clone, Copy)]
pub enum TemplateCheckNode<'a> {
    Element(&'a r3_ast::Element),
    Template(&'a r3_ast::Template),
    TextAttribute(&'a r3_ast::TextAttribute),
    BoundAttribute(&'a r3_ast::BoundAttribute),
    BoundEvent(&'a r3_ast::BoundEvent),
    BoundText(&'a r3_ast::BoundText),
    Variable(&'a r3_ast::Variable),
    Reference(&'a r3_ast::Reference),
    DeferredBlock(&'a r3_ast::DeferredBlock),
    DeferredTrigger(&'a r3_ast::DeferredTrigger),
    IfBlock(&'a r3_ast::IfBlock),
    IfBlockBranch(&'a r3_ast::IfBlockBranch),
    ForLoopBlock(&'a r3_ast::ForLoopBlock),
    SwitchBlock(&'a r3_ast::SwitchBlock),
    SwitchBlockCaseGroup(&'a r3_ast::SwitchBlockCaseGroup),
    SwitchBlockCase(&'a r3_ast::SwitchBlockCase),
    LetDeclaration(&'a r3_ast::LetDeclaration),
    OtherTemplate(&'a r3_ast::Node),
    Ast(&'a AST),
}

/// Context provided to a [`TemplateCheck`] during execution over a component's template.
///
/// Mirrors `TemplateContext<Code>` in
/// `@angular/compiler-cli/src/ngtsc/typecheck/extended/api/api.ts`.
///
/// **Safety**: Provides short-lived `tsrs_checker::Checker` access via [`Self::with_type_checker`]
/// and [`Self::type_checker`] so a `CheckerHandle` is never held across mutating
/// [`TemplateTypeChecker`] calls (`get_symbol_of_node`, `get_directives_of_node`, etc.).
pub struct TemplateContext<'a> {
    /// Interface providing symbol, type, directive, and diagnostic queries over the component template.
    pub template_type_checker: &'a mut dyn TemplateTypeChecker,
    /// Component class declaration currently being checked.
    pub component: &'a ClassDeclaration,
    /// Diagnostic code of the running check.
    pub code: ErrorCode,
    /// Configured [`DiagnosticCategoryLabel`] (`Warning` or `Error`; `Suppress` checks are skipped).
    pub category_label: DiagnosticCategoryLabel,
    /// Resolved [`NgDiagnosticCategory`] corresponding to `category_label`.
    pub category: NgDiagnosticCategory,
}

impl<'a> TemplateContext<'a> {
    /// Creates a new [`TemplateContext`].
    pub fn new(
        template_type_checker: &'a mut dyn TemplateTypeChecker,
        component: &'a ClassDeclaration,
        code: ErrorCode,
        category_label: DiagnosticCategoryLabel,
        category: NgDiagnosticCategory,
    ) -> Self {
        Self {
            template_type_checker,
            component,
            code,
            category_label,
            category,
        }
    }

    /// Acquires a short-lived [`CheckerHandle`] from the type-checking program.
    ///
    /// Drop the returned handle before calling any `&mut self` methods on `self.template_type_checker`!
    pub fn type_checker(&self) -> CheckerHandle {
        let ctx = TsCompilerContext::default();
        let program = self.template_type_checker.get_type_check_program();
        if let Some(comp_sf) = tsrs_ast::get_source_file_of_node(self.component.node) {
            let sf_abs = crate::file_system::AbsoluteFsPath::try_new(comp_sf.file_name())
                .unwrap_or_else(|_| crate::file_system::AbsoluteFsPath::new_unchecked(comp_sf.file_name()));
            let shim_path = crate::typecheck::TypeCheckShimGenerator::shim_for(&sf_abs);
            if let Some(prog_sf) = program
                .get_source_file(shim_path.as_str())
                .or_else(|| program.get_source_file(comp_sf.file_name()))
                .and_then(|sf| program.get_source_file_by_path(sf.path()))
            {
                return program.get_type_checker_for_file(&ctx, prog_sf);
            }
        }
        program.get_type_checker(&ctx)
    }

    /// Executes `f` with a short-lived `&mut tsrs_checker::Checker` bound to the type-checking
    /// program, automatically releasing the lock upon return.
    pub fn with_type_checker<R>(&self, f: impl FnOnce(&mut Checker) -> R) -> R {
        let mut checker = self.type_checker();
        f(&mut checker)
    }

    /// Creates a [`TemplateDiagnostic`] for `source_span` in `self.component`'s template using
    /// the configured diagnostic category and `self.code`.
    pub fn make_template_diagnostic(
        &self,
        source_span: impl Into<TemplateSpan>,
        message: impl Into<NgDiagnosticMessageText>,
    ) -> Option<TemplateDiagnostic> {
        self.make_template_diagnostic_with_related(source_span, message, None)
    }

    /// Creates a [`TemplateDiagnostic`] with optional secondary [`TemplateRelatedMessage`]s.
    pub fn make_template_diagnostic_with_related(
        &self,
        source_span: impl Into<TemplateSpan>,
        message: impl Into<NgDiagnosticMessageText>,
        related_information: Option<Vec<TemplateRelatedMessage>>,
    ) -> Option<TemplateDiagnostic> {
        self.template_type_checker.make_template_diagnostic(
            self.component,
            source_span.into(),
            self.category,
            self.code,
            message.into(),
            related_information,
        )
    }
}

/// Single extended template check operating over a component's Render3 template AST.
///
/// Mirrors `TemplateCheck<Code>` in `@angular/compiler-cli/src/ngtsc/typecheck/extended/api/api.ts`.
pub trait TemplateCheck {
    /// Unique Angular [`ErrorCode`] emitted by this check.
    fn code(&self) -> ErrorCode;

    /// Executes this check over `component` and `template`, returning any generated diagnostics.
    fn run(
        &mut self,
        ctx: &mut TemplateContext<'_>,
        component: &ClassDeclaration,
        template: &[r3_ast::Node],
    ) -> Vec<TemplateDiagnostic>;
}

/// Convenience trait mirroring Angular's `TemplateCheckWithVisitor<Code>` abstract base class,
/// visiting every Render3 template node and expression AST node in `template` and invoking
/// [`Self::visit_node`] for each one.
pub trait TemplateCheckWithVisitor {
    /// Unique Angular [`ErrorCode`] emitted by this check.
    fn code(&self) -> ErrorCode;

    /// Whether [`TemplateVisitor`] should visit desugared structural directive `templateAttrs` on
    /// non-`<ng-template>` elements (mirrors `canVisitStructuralAttributes = true` in Angular).
    #[inline]
    fn can_visit_structural_attributes(&self) -> bool {
        true
    }

    /// Visits a single Render3 template node or expression AST node.
    fn visit_node(
        &mut self,
        ctx: &mut TemplateContext<'_>,
        component: &ClassDeclaration,
        node: TemplateCheckNode<'_>,
    ) -> Vec<TemplateDiagnostic>;

    /// Default visitor traversal visiting all template and expression AST nodes in `template`.
    fn run_with_visitor(
        &mut self,
        ctx: &mut TemplateContext<'_>,
        component: &ClassDeclaration,
        template: &[r3_ast::Node],
    ) -> Vec<TemplateDiagnostic>
    where
        Self: Sized,
    {
        let mut visitor = TemplateVisitor {
            ctx,
            component,
            check: self,
            diagnostics: Vec::new(),
        };
        visitor.visit_all_template_nodes(template);
        visitor.diagnostics
    }
}

struct TemplateVisitor<'a, 'ctx, C: TemplateCheckWithVisitor> {
    ctx: &'a mut TemplateContext<'ctx>,
    component: &'a ClassDeclaration,
    check: &'a mut C,
    diagnostics: Vec<TemplateDiagnostic>,
}

impl<C: TemplateCheckWithVisitor> TemplateVisitor<'_, '_, C> {
    #[inline]
    fn emit_for(&mut self, check_node: TemplateCheckNode<'_>) {
        let more = self.check.visit_node(self.ctx, self.component, check_node);
        self.diagnostics.extend(more);
    }

    fn visit_all_template_nodes(&mut self, nodes: &[r3_ast::Node]) {
        for node in nodes {
            self.visit_template_node(node);
        }
    }

    fn visit_text_attr(&mut self, attr: &r3_ast::TextAttribute) {
        self.emit_for(TemplateCheckNode::TextAttribute(attr));
    }

    fn visit_bound_attr(&mut self, attr: &r3_ast::BoundAttribute) {
        self.emit_for(TemplateCheckNode::BoundAttribute(attr));
        self.visit(&attr.value.ast);
    }

    fn visit_bound_event(&mut self, ev: &r3_ast::BoundEvent) {
        self.emit_for(TemplateCheckNode::BoundEvent(ev));
        self.visit(&ev.handler.ast);
    }

    fn visit_bound_text(&mut self, bt: &r3_ast::BoundText) {
        self.emit_for(TemplateCheckNode::BoundText(bt));
        self.visit(&bt.value.ast);
    }

    fn visit_var(&mut self, v: &r3_ast::Variable) {
        self.emit_for(TemplateCheckNode::Variable(v));
    }

    fn visit_ref(&mut self, r: &r3_ast::Reference) {
        self.emit_for(TemplateCheckNode::Reference(r));
    }

    fn visit_deferred_trigger(&mut self, tr: &DeferredTrigger) {
        self.emit_for(TemplateCheckNode::DeferredTrigger(tr));
        match tr {
            DeferredTrigger::Bound(b) => self.visit(&b.value.ast),
            DeferredTrigger::Viewport(v) => {
                if let Some(opts) = &v.options {
                    self.visit(&AST::LiteralMap(opts.clone()));
                }
            }
            _ => {}
        }
    }

    fn visit_if_branch(&mut self, br: &r3_ast::IfBlockBranch) {
        self.emit_for(TemplateCheckNode::IfBlockBranch(br));
        if let Some(expr) = &br.expression {
            self.visit(&expr.ast);
        }
        if let Some(alias) = &br.expression_alias {
            self.visit_var(alias);
        }
        self.visit_all_template_nodes(&br.children);
    }

    fn visit_switch_case(&mut self, c: &r3_ast::SwitchBlockCase) {
        self.emit_for(TemplateCheckNode::SwitchBlockCase(c));
        if let Some(expr) = &c.expression {
            self.visit(&expr.ast);
        }
    }

    fn visit_switch_group(&mut self, grp: &r3_ast::SwitchBlockCaseGroup) {
        self.emit_for(TemplateCheckNode::SwitchBlockCaseGroup(grp));
        for c in &grp.cases {
            self.visit_switch_case(c);
        }
        self.visit_all_template_nodes(&grp.children);
    }

    fn visit_template_node(&mut self, node: &r3_ast::Node) {
        match node {
            r3_ast::Node::Element(el) => {
                self.emit_for(TemplateCheckNode::Element(el));
                for attr in &el.attributes {
                    self.visit_text_attr(attr);
                }
                for inp in &el.inputs {
                    self.visit_bound_attr(inp);
                }
                for out in &el.outputs {
                    self.visit_bound_event(out);
                }
                for r in &el.references {
                    self.visit_ref(r);
                }
                self.visit_all_template_nodes(&el.children);
            }
            r3_ast::Node::Template(tpl) => {
                self.emit_for(TemplateCheckNode::Template(tpl));
                let is_inline_template = tpl.tag_name.as_deref().is_some_and(is_ng_template);
                for attr in &tpl.attributes {
                    self.visit_text_attr(attr);
                }
                if is_inline_template {
                    for inp in &tpl.inputs {
                        self.visit_bound_attr(inp);
                    }
                    for out in &tpl.outputs {
                        self.visit_bound_event(out);
                    }
                }
                if self.check.can_visit_structural_attributes() || is_inline_template {
                    for ta in &tpl.template_attrs {
                        match ta {
                            TemplateAttr::Text(t) => self.visit_text_attr(t),
                            TemplateAttr::Bound(b) => self.visit_bound_attr(b),
                        }
                    }
                }
                for v in &tpl.variables {
                    self.visit_var(v);
                }
                for r in &tpl.references {
                    self.visit_ref(r);
                }
                self.visit_all_template_nodes(&tpl.children);
            }
            r3_ast::Node::TextAttribute(attr) => self.visit_text_attr(attr),
            r3_ast::Node::BoundAttribute(attr) => self.visit_bound_attr(attr),
            r3_ast::Node::BoundEvent(ev) => self.visit_bound_event(ev),
            r3_ast::Node::BoundText(bt) => self.visit_bound_text(bt),
            r3_ast::Node::Variable(v) => self.visit_var(v),
            r3_ast::Node::Reference(r) => self.visit_ref(r),
            r3_ast::Node::Content(c) => {
                self.emit_for(TemplateCheckNode::OtherTemplate(node));
                for attr in &c.attributes {
                    self.visit_text_attr(attr);
                }
                self.visit_all_template_nodes(&c.children);
            }
            r3_ast::Node::ContentBlock(cb) => {
                self.emit_for(TemplateCheckNode::OtherTemplate(node));
                for v in &cb.variables {
                    self.visit_var(v);
                }
                self.visit_all_template_nodes(&cb.children);
            }
            r3_ast::Node::Icu(icu) => {
                self.emit_for(TemplateCheckNode::OtherTemplate(node));
                for bt in icu.vars.values() {
                    self.visit_bound_text(bt);
                }
                for ph in icu.placeholders.values() {
                    match ph {
                        IcuPlaceholderValue::Text(_) => {}
                        IcuPlaceholderValue::BoundText(bt) => self.visit_bound_text(bt),
                    }
                }
            }
            r3_ast::Node::DeferredBlock(def) => {
                self.emit_for(TemplateCheckNode::DeferredBlock(def));
                for tr in def.hydrate_triggers.ordered_triggers() {
                    self.visit_deferred_trigger(&tr);
                }
                for tr in def.triggers.ordered_triggers() {
                    self.visit_deferred_trigger(&tr);
                }
                for tr in def.prefetch_triggers.ordered_triggers() {
                    self.visit_deferred_trigger(&tr);
                }
                self.visit_all_template_nodes(&def.children);
                if let Some(p) = &def.placeholder {
                    self.visit_all_template_nodes(&p.children);
                }
                if let Some(l) = &def.loading {
                    self.visit_all_template_nodes(&l.children);
                }
                if let Some(e) = &def.error {
                    self.visit_all_template_nodes(&e.children);
                }
            }
            r3_ast::Node::DeferredTrigger(tr) => self.visit_deferred_trigger(tr),
            r3_ast::Node::DeferredBlockPlaceholder(p) => {
                self.emit_for(TemplateCheckNode::OtherTemplate(node));
                self.visit_all_template_nodes(&p.children);
            }
            r3_ast::Node::DeferredBlockLoading(l) => {
                self.emit_for(TemplateCheckNode::OtherTemplate(node));
                self.visit_all_template_nodes(&l.children);
            }
            r3_ast::Node::DeferredBlockError(e) => {
                self.emit_for(TemplateCheckNode::OtherTemplate(node));
                self.visit_all_template_nodes(&e.children);
            }
            r3_ast::Node::SwitchBlock(sw) => {
                self.emit_for(TemplateCheckNode::SwitchBlock(sw));
                self.visit(&sw.expression.ast);
                for grp in &sw.groups {
                    self.visit_switch_group(grp);
                }
                if let Some(ex) = &sw.exhaustive_check
                    && let Some(expr) = &ex.expression
                {
                    self.visit(&expr.ast);
                }
            }
            r3_ast::Node::SwitchBlockCaseGroup(grp) => self.visit_switch_group(grp),
            r3_ast::Node::SwitchBlockCase(c) => self.visit_switch_case(c),
            r3_ast::Node::SwitchExhaustiveCheck(ex) => {
                self.emit_for(TemplateCheckNode::OtherTemplate(node));
                if let Some(expr) = &ex.expression {
                    self.visit(&expr.ast);
                }
            }
            r3_ast::Node::ForLoopBlock(fl) => {
                self.emit_for(TemplateCheckNode::ForLoopBlock(fl));
                self.visit_var(&fl.item);
                for cv in &fl.context_variables {
                    self.visit_var(cv);
                }
                self.visit(&fl.expression.ast);
                if let Some(tb) = &fl.track_by {
                    self.visit(&tb.ast);
                }
                self.visit_all_template_nodes(&fl.children);
                if let Some(empty) = &fl.empty {
                    self.visit_all_template_nodes(&empty.children);
                }
            }
            r3_ast::Node::ForLoopBlockEmpty(e) => {
                self.emit_for(TemplateCheckNode::OtherTemplate(node));
                self.visit_all_template_nodes(&e.children);
            }
            r3_ast::Node::IfBlock(ib) => {
                self.emit_for(TemplateCheckNode::IfBlock(ib));
                for br in &ib.branches {
                    self.visit_if_branch(br);
                }
            }
            r3_ast::Node::IfBlockBranch(br) => self.visit_if_branch(br),
            r3_ast::Node::LetDeclaration(ld) => {
                self.emit_for(TemplateCheckNode::LetDeclaration(ld));
                self.visit(&ld.value.ast);
            }
            r3_ast::Node::BoundaryBlock(bb) => {
                self.emit_for(TemplateCheckNode::OtherTemplate(node));
                self.visit_all_template_nodes(&bb.children);
                for eb in &bb.error_blocks {
                    for cv in &eb.context_variables {
                        self.visit_var(cv);
                    }
                    if let Some(expr) = &eb.expression {
                        self.visit(expr);
                    }
                    self.visit_all_template_nodes(&eb.children);
                }
            }
            r3_ast::Node::BoundaryErrorBlock(eb) => {
                self.emit_for(TemplateCheckNode::OtherTemplate(node));
                for cv in &eb.context_variables {
                    self.visit_var(cv);
                }
                if let Some(expr) = &eb.expression {
                    self.visit(expr);
                }
                self.visit_all_template_nodes(&eb.children);
            }
            r3_ast::Node::HostElement(he) => {
                self.emit_for(TemplateCheckNode::OtherTemplate(node));
                for b in &he.bindings {
                    self.visit_bound_attr(b);
                }
                for l in &he.listeners {
                    self.visit_bound_event(l);
                }
            }
            r3_ast::Node::Comment(_) | r3_ast::Node::Text(_) | r3_ast::Node::UnknownBlock(_) => {
                self.emit_for(TemplateCheckNode::OtherTemplate(node));
            }
        }
    }
}

impl<C: TemplateCheckWithVisitor> RecursiveAstVisitor for TemplateVisitor<'_, '_, C> {
    fn visit(&mut self, ast: &AST) {
        let more = self
            .check
            .visit_node(self.ctx, self.component, TemplateCheckNode::Ast(ast));
        self.diagnostics.extend(more);
        walk_ast(self, ast);
    }
}

/// Factory binding an [`ErrorCode`] and [`ExtendedTemplateDiagnosticName`] to a [`TemplateCheck`]
/// constructor.
///
/// Mirrors `TemplateCheckFactory<Code, Name>` in
/// `@angular/compiler-cli/src/ngtsc/typecheck/extended/api/api.ts`.
pub struct TemplateCheckFactory {
    pub code: ErrorCode,
    pub name: ExtendedTemplateDiagnosticName,
    create_fn: fn(&NgCompilerOptions) -> Option<Box<dyn TemplateCheck>>,
}

impl TemplateCheckFactory {
    /// Creates a new [`TemplateCheckFactory`].
    pub const fn new(
        code: ErrorCode,
        name: ExtendedTemplateDiagnosticName,
        create_fn: fn(&NgCompilerOptions) -> Option<Box<dyn TemplateCheck>>,
    ) -> Self {
        Self {
            code,
            name,
            create_fn,
        }
    }

    /// Instantiates the [`TemplateCheck`] for `options`, or `None` if disabled by compiler options.
    pub fn create(&self, options: &NgCompilerOptions) -> Option<Box<dyn TemplateCheck>> {
        (self.create_fn)(options)
    }
}

impl std::fmt::Debug for TemplateCheckFactory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TemplateCheckFactory")
            .field("code", &self.code)
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// Interface to generate extended diagnostics from component templates.
///
/// Mirrors `ExtendedTemplateChecker` in
/// `@angular/compiler-cli/src/ngtsc/typecheck/extended/api/extended_template_checker.ts`.
pub trait ExtendedTemplateChecker {
    /// Runs all configured [`TemplateCheck`]s over `component` and returns generated
    /// [`TemplateDiagnostic`]s.
    fn get_diagnostics_for_component(
        &mut self,
        component: &ClassDeclaration,
    ) -> Vec<TemplateDiagnostic>;
}

/// Stack-scoped `Any`-compatible wrapper around `&mut dyn ExtendedTemplateChecker` passed into
/// [`crate::transform::DecoratorHandler::extended_template_check`].
pub struct ErasedExtendedTemplateChecker {
    ptr: *mut (dyn ExtendedTemplateChecker + 'static),
}

impl ErasedExtendedTemplateChecker {
    /// Temporarily wraps `checker` so it can be passed as `&mut dyn Any` to `f`.
    pub fn with<R>(
        checker: &mut dyn ExtendedTemplateChecker,
        f: impl FnOnce(&mut Self) -> R,
    ) -> R {
        // SAFETY: `self` only lives on the stack for the synchronous execution of `f`.
        #[allow(clippy::transmute_ptr_to_ptr)]
        let ptr: *mut (dyn ExtendedTemplateChecker + 'static) = unsafe {
            std::mem::transmute::<
                *mut dyn ExtendedTemplateChecker,
                *mut (dyn ExtendedTemplateChecker + 'static),
            >(checker)
        };
        let mut erased = Self { ptr };
        f(&mut erased)
    }

    /// Re-borrows the underlying `&mut dyn ExtendedTemplateChecker`.
    pub fn get_mut(&mut self) -> &mut dyn ExtendedTemplateChecker {
        unsafe { &mut *self.ptr }
    }
}

/// Returns `true` if `node` originates from an unchecked `KeyedRead` (`arr[i]`), unwrapping
/// parentheses, non-null assertions, and safe navigation operations (`?.`, `?.[]`, `?.()`).
///
/// Mirrors `isAccessFromUncheckedIndex` in
/// `@angular/compiler-cli/src/ngtsc/typecheck/extended/api/api.ts`.
pub fn is_access_from_unchecked_index(node: &AST) -> bool {
    match node {
        AST::KeyedRead(_) => true,
        AST::SafePropertyRead(s) => is_access_from_unchecked_index(&s.receiver),
        AST::SafeKeyedRead(s) => is_access_from_unchecked_index(&s.receiver),
        AST::SafeCall(s) => is_access_from_unchecked_index(&s.receiver),
        AST::ParenthesizedExpression(p) => is_access_from_unchecked_index(&p.expression),
        AST::NonNullAssert(n) => is_access_from_unchecked_index(&n.expression),
        _ => false,
    }
}
