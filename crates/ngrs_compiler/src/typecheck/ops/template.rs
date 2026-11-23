//! Port of `@angular/compiler/src/typecheck/ops/template.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/ops/template.ts`

use crate::render3::r3_ast::{BoundAttribute, Template, TemplateAttr};
use crate::render3::view::t2_api::DirectiveOwner;

use crate::typecheck::api::{TcbDirectiveMetadata, TemplateGuardType};

use super::base::TcbOp;
use super::codegen::{TcbExpr, declare_variable, get_statements_block};
use super::context::Context;
use super::expression::tcb_expression;
use super::references::LocalSymbol;
use super::scope::{Scope, TcbScopedNode};

/// A [`TcbOp`] which generates a context variable (`var _tN = null! as any`) for a [`Template`].
pub struct TcbTemplateContextOp {
    scope: Scope,
}

impl TcbTemplateContextOp {
    pub fn new(scope: Scope) -> Self {
        Self { scope }
    }
}

impl TcbOp for TcbTemplateContextOp {
    fn optional(&self) -> bool {
        true
    }

    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr> {
        let ctx = TcbExpr::new(tcb.allocate_id());
        self.scope
            .add_statement(tcb, declare_variable(&ctx, TcbExpr::new("any")));
        Some(ctx)
    }
}

/// A [`TcbOp`] which descends into a [`Template`]'s children and wraps their TCB statements in a
/// block (with optional `if (...)` narrowing guards from structural directives).
pub struct TcbTemplateBodyOp {
    scope: Scope,
    template: Template,
}

impl TcbTemplateBodyOp {
    pub fn new(scope: Scope, template: Template) -> Self {
        Self { scope, template }
    }

    fn add_directive_guards(
        &self,
        guards: &mut Vec<TcbExpr>,
        tcb: &mut Context<'_>,
        directives: &[TcbDirectiveMetadata],
    ) {
        if directives.is_empty() {
            return;
        }

        let owner = DirectiveOwner::Template(self.template.clone());

        for dir in directives {
            let dir_inst_id = self.scope.resolve_directive(tcb, &owner, dir);
            let dir_id = tcb.env.reference_tcb_value(&dir.r#ref);

            for guard in &dir.ng_template_guards {
                let bound_input: Option<&BoundAttribute> = self
                    .template
                    .inputs
                    .iter()
                    .find(|i| i.name == guard.input_name)
                    .or_else(|| {
                        self.template.template_attrs.iter().find_map(|attr| match attr {
                            TemplateAttr::Bound(b) if b.name == guard.input_name => Some(b),
                            _ => None,
                        })
                    });

                if let Some(bound_input) = bound_input {
                    let mut expr = tcb_expression(&bound_input.value, tcb, self.scope);
                    expr.mark_ignore_diagnostics();

                    match guard.r#type {
                        TemplateGuardType::Binding => {
                            guards.push(expr);
                        }
                        TemplateGuardType::Invocation => {
                            let guard_invoke = TcbExpr::new(format!(
                                "{}.ngTemplateGuard_{}({}, {})",
                                dir_id.print(),
                                guard.input_name,
                                dir_inst_id.print(),
                                expr.print()
                            ))
                            .with_parse_span_info(bound_input.value.ast.source_span());
                            guards.push(guard_invoke);
                        }
                    }
                }
            }

            if dir.has_ng_template_context_guard && tcb.env.config().apply_template_context_guards {
                let ctx = self
                    .scope
                    .resolve(tcb, &LocalSymbol::Template(self.template.clone()));
                let guard_invoke = TcbExpr::new(format!(
                    "{}.ngTemplateContextGuard({}, {})",
                    dir_id.print(),
                    dir_inst_id.print(),
                    ctx.print()
                ))
                .with_ignore_diagnostics()
                .with_parse_span_info(&self.template.source_span);
                guards.push(guard_invoke);
            }
        }
    }
}

impl TcbOp for TcbTemplateBodyOp {
    fn optional(&self) -> bool {
        false
    }

    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr> {
        let directives = tcb
            .bound_target
            .get_directives_of_node(&DirectiveOwner::Template(self.template.clone()))
            .map_or_default(<[crate::typecheck::api::TcbDirectiveMetadata]>::to_vec);

        let mut directive_guards: Vec<TcbExpr> = Vec::new();
        self.add_directive_guards(&mut directive_guards, tcb, &directives);

        let guard = directive_guards.pop().map(|last| directive_guards.into_iter().fold(last, |expr, dir_guard| {
                TcbExpr::new(format!("{} && {}", expr.print(), dir_guard.print()))
            }));

        let tmpl_scope = self.scope.create_child_scope(
            tcb,
            self.scope,
            Some(TcbScopedNode::Template(self.template.clone())),
            Some(&self.template.children),
            guard.clone(),
        );

        let statements = tmpl_scope.render(tcb);
        if statements.is_empty() {
            return None;
        }

        let mut tmpl_block = format!("{{\n{}}}", get_statements_block(&statements, false));
        if let Some(g) = guard {
            tmpl_block = format!("if ({}) {tmpl_block}", g.print());
        }
        self.scope.add_statement(tcb, TcbExpr::new(tmpl_block));
        None
    }
}
