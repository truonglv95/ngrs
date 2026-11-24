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

/// Factory for [`UnusedLetDeclarationCheck`] (`NG8112`).
pub const FACTORY: TemplateCheckFactory = TemplateCheckFactory::new(
    ErrorCode::UnusedLetDeclaration,
    ExtendedTemplateDiagnosticName::UnusedLetDeclaration,
    create,
);
