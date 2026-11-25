//! `unusedLetDeclaration` (`NG8112`): detects `@let x = ...;` declarations never read in the template.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/checks/unused_let_declaration/index.ts`.

use ngrs_compiler::render3::r3_ast::{self, LetDeclaration};
use ngrs_compiler::render3::view::t2_api::TemplateEntity;
use rustc_hash::FxHashSet;

use crate::core::NgCompilerOptions;
use crate::diagnostics::{ErrorCode, ExtendedTemplateDiagnosticName};
use crate::reflection::ClassDeclaration;
use crate::typecheck::api::TemplateDiagnostic;
use crate::typecheck::extended::api::{
    TemplateCheck, TemplateCheckFactory, TemplateCheckNode, TemplateCheckWithVisitor,
    TemplateContext, format_extended_error,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct LetSpanKey {
    start: usize,
    end: usize,
}

impl LetSpanKey {
    fn of(decl: &LetDeclaration) -> Self {
        Self {
            start: decl.source_span.start.offset,
            end: decl.source_span.end.offset,
        }
    }
}

/// Ensures that all `@let` declarations in a component template are read at least once.
#[derive(Debug, Default)]
pub struct UnusedLetDeclarationCheck {
    all_let_declarations: Vec<LetDeclaration>,
    seen_let_keys: FxHashSet<LetSpanKey>,
    used_let_keys: FxHashSet<LetSpanKey>,
}

impl TemplateCheckWithVisitor for UnusedLetDeclarationCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::UnusedLetDeclaration
    }

    fn visit_node(
        &mut self,
        ctx: &mut TemplateContext<'_>,
        component: &ClassDeclaration,
        node: TemplateCheckNode<'_>,
    ) -> Vec<TemplateDiagnostic> {
        match node {
            TemplateCheckNode::LetDeclaration(decl) => {
                let key = LetSpanKey::of(decl);
                if self.seen_let_keys.insert(key) {
                    self.all_let_declarations.push(decl.clone());
                }
            }
            TemplateCheckNode::Ast(ast) => {
                if let Some(TemplateEntity::LetDeclaration(target_decl)) = ctx
                    .template_type_checker
                    .get_expression_target(ast, component)
                {
                    self.used_let_keys.insert(LetSpanKey::of(&target_decl));
                }
            }
            _ => {}
        }
        Vec::new()
    }
}

impl TemplateCheck for UnusedLetDeclarationCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::UnusedLetDeclaration
    }

    fn run(
        &mut self,
        ctx: &mut TemplateContext<'_>,
        component: &ClassDeclaration,
        template: &[r3_ast::Node],
    ) -> Vec<TemplateDiagnostic> {
        if !template_has_let_declaration(template) {
            return Vec::new();
        }
        self.all_let_declarations.clear();
        self.seen_let_keys.clear();
        self.used_let_keys.clear();

        let _ = self.run_with_visitor(ctx, component, template);

        let mut diagnostics = Vec::new();
        for decl in &self.all_let_declarations {
            if !self.used_let_keys.contains(&LetSpanKey::of(decl))
                && let Some(diag) = ctx.make_template_diagnostic(
                    &decl.source_span,
                    format_extended_error(
                        ErrorCode::UnusedLetDeclaration,
                        Some(&format!(
                            "@let {} is declared but its value is never read.",
                            decl.name
                        )),
                    ),
                )
            {
                diagnostics.push(diag);
            }
        }

        self.all_let_declarations.clear();
        self.seen_let_keys.clear();
        self.used_let_keys.clear();
        diagnostics
    }
}

#[allow(clippy::unnecessary_wraps)]
fn create(_options: &NgCompilerOptions) -> Option<Box<dyn TemplateCheck>> {
    Some(Box::new(UnusedLetDeclarationCheck::default()))
}

fn template_has_let_declaration(nodes: &[r3_ast::Node]) -> bool {
    for node in nodes {
        match node {
            r3_ast::Node::LetDeclaration(_) => return true,
            r3_ast::Node::Element(el) if template_has_let_declaration(&el.children) => {
                return true;
            }
            r3_ast::Node::Template(tpl) if template_has_let_declaration(&tpl.children) => {
                return true;
            }
            r3_ast::Node::Content(c) if template_has_let_declaration(&c.children) => return true,
            r3_ast::Node::ContentBlock(cb) if template_has_let_declaration(&cb.children) => {
                return true;
            }
            r3_ast::Node::IfBlock(ib)
                if ib
                    .branches
                    .iter()
                    .any(|br| template_has_let_declaration(&br.children)) =>
            {
                return true;
            }
            r3_ast::Node::IfBlockBranch(br) if template_has_let_declaration(&br.children) => {
                return true;
            }
            r3_ast::Node::ForLoopBlock(fl)
                if template_has_let_declaration(&fl.children)
                    || fl
                        .empty
                        .as_ref()
                        .is_some_and(|e| template_has_let_declaration(&e.children)) =>
            {
                return true;
            }
            r3_ast::Node::ForLoopBlockEmpty(e) if template_has_let_declaration(&e.children) => {
                return true;
            }
            r3_ast::Node::SwitchBlock(sw)
                if sw
                    .groups
                    .iter()
                    .any(|g| template_has_let_declaration(&g.children)) =>
            {
                return true;
            }
            r3_ast::Node::SwitchBlockCaseGroup(g) if template_has_let_declaration(&g.children) => {
                return true;
            }
            r3_ast::Node::DeferredBlock(d)
                if template_has_let_declaration(&d.children)
                    || d.placeholder
                        .as_ref()
                        .is_some_and(|p| template_has_let_declaration(&p.children))
                    || d.loading
                        .as_ref()
                        .is_some_and(|l| template_has_let_declaration(&l.children))
                    || d.error
                        .as_ref()
                        .is_some_and(|e| template_has_let_declaration(&e.children)) =>
            {
                return true;
            }
            r3_ast::Node::DeferredBlockPlaceholder(p)
                if template_has_let_declaration(&p.children) =>
            {
                return true;
            }
            r3_ast::Node::DeferredBlockLoading(l) if template_has_let_declaration(&l.children) => {
                return true;
            }
            r3_ast::Node::DeferredBlockError(e) if template_has_let_declaration(&e.children) => {
                return true;
            }
            r3_ast::Node::BoundaryBlock(bb)
                if template_has_let_declaration(&bb.children)
                    || bb
                        .error_blocks
                        .iter()
                        .any(|eb| template_has_let_declaration(&eb.children)) =>
            {
                return true;
            }
            r3_ast::Node::BoundaryErrorBlock(eb) if template_has_let_declaration(&eb.children) => {
                return true;
            }
            _ => {}
        }
    }
    false
}

/// Factory for [`UnusedLetDeclarationCheck`] (`NG8112`).
pub const FACTORY: TemplateCheckFactory = TemplateCheckFactory::new(
    ErrorCode::UnusedLetDeclaration,
    ExtendedTemplateDiagnosticName::UnusedLetDeclaration,
    create,
);
