//! Port of `@angular/compiler/src/typecheck/ops/expression.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/ops/expression.ts`

use crate::expression_parser::ast::{
    AST, Binary, PropertyRead, Unary, unwrap_write_target,
};
use crate::render3::r3_ast::LetDeclaration;
use crate::render3::r3_identifiers::Identifiers as R3Identifiers;
use crate::render3::view::t2_api::TemplateEntity;

use crate::typecheck::expression::ast_to_tcb_expr;

use super::base::TcbOp;
use super::codegen::TcbExpr;
use super::context::Context;
use super::references::LocalSymbol;
use super::scope::Scope;

/// Processes an [`AST`] (or [`ASTWithSource`](crate::expression_parser::ast::ASTWithSource))
/// expression and converts it into a [`TcbExpr`], resolving references to identifiers in `scope`.
pub fn tcb_expression(ast: impl AsRef<AST>, tcb: &mut Context<'_>, scope: Scope) -> TcbExpr {
    let mut hooks = DefaultExpressionHooks;
    translate_with_hooks(ast.as_ref(), tcb, scope, &mut hooks)
}

/// Wraps an expression in `ɵunwrapWritableSignal(expr)`.
#[allow(clippy::needless_pass_by_value)]
pub fn unwrap_writable_signal(expression: TcbExpr, tcb: &mut Context<'_>) -> TcbExpr {
    let ext = R3Identifiers::unwrap_writable_signal();
    let unwrap_ref = tcb.env.reference_external_symbol(
        ext.module_name.as_deref().unwrap_or("@angular/core"),
        ext.name.as_deref().unwrap_or("ɵunwrapWritableSignal"),
    );
    TcbExpr::new(format!("{}({})", unwrap_ref.print(), expression.print()))
}

/// A [`TcbOp`] which renders a standalone Angular expression statement (e.g. `{{foo() && bar}}`).
pub struct TcbExpressionOp {
    scope: Scope,
    expression: AST,
}

impl TcbExpressionOp {
    pub fn new(scope: Scope, expression: AST) -> Self {
        Self { scope, expression }
    }
}

impl TcbOp for TcbExpressionOp {
    fn optional(&self) -> bool {
        false
    }

    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr> {
        let expr = tcb_expression(&self.expression, tcb, self.scope);
        self.scope.add_statement(tcb, expr);
        None
    }
}

/// A [`TcbOp`] which renders an Angular expression inside `if (expr) {}` (used for `@defer` `when`
/// triggers to enable TypeScript's TS2774 uninvoked function/signal diagnostic).
pub struct TcbConditionOp {
    scope: Scope,
    expression: AST,
}

impl TcbConditionOp {
    pub fn new(scope: Scope, expression: AST) -> Self {
        Self { scope, expression }
    }
}

impl TcbOp for TcbConditionOp {
    fn optional(&self) -> bool {
        false
    }

    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr> {
        let expr = tcb_expression(&self.expression, tcb, self.scope);
        self.scope
            .add_statement(tcb, TcbExpr::new(format!("if ({}) {{}}", expr.print())));
        None
    }
}

/// Customization hooks equivalent to subclassing `TcbExpressionTranslator` in TypeScript.
pub trait ExpressionResolveHooks {
    fn pre_resolve(
        &mut self,
        _ast: &AST,
        _tcb: &mut Context<'_>,
        _scope: Scope,
    ) -> Option<TcbExpr> {
        None
    }

    fn is_valid_let_declaration_access(
        &self,
        tcb: &Context<'_>,
        scope: Scope,
        target: &LetDeclaration,
        ast: &PropertyRead,
    ) -> bool {
        default_is_valid_let_declaration_access(tcb, scope, target, ast)
    }
}

struct DefaultExpressionHooks;

impl ExpressionResolveHooks for DefaultExpressionHooks {}

pub fn default_is_valid_let_declaration_access(
    tcb: &Context<'_>,
    scope: Scope,
    target: &LetDeclaration,
    ast: &PropertyRead,
) -> bool {
    let target_start = target.source_span.start.offset;
    let target_end = target.source_span.end.offset;
    let ast_start = ast.source_span.start;

    (target_start < ast_start && ast_start > target_end)
        || !scope.is_local(tcb, &TemplateEntity::LetDeclaration(target.clone()))
}

pub fn translate_with_hooks<H: ExpressionResolveHooks>(
    ast: &AST,
    tcb: &mut Context<'_>,
    scope: Scope,
    hooks: &mut H,
) -> TcbExpr {
    let config = tcb.env.config().clone();
    ast_to_tcb_expr(
        ast,
        |inner_ast| resolve_ast_with_hooks(inner_ast, tcb, scope, hooks),
        &config,
    )
}

fn get_target_node_expression(
    tcb: &mut Context<'_>,
    scope: Scope,
    target_node: &TemplateEntity,
    expression_node: &AST,
) -> TcbExpr {
    let mut expr = scope.resolve(tcb, &LocalSymbol::from(target_node));
    expr.add_parse_span_info(expression_node.source_span());
    expr
}

fn resolve_ast_with_hooks<H: ExpressionResolveHooks>(
    ast: &AST,
    tcb: &mut Context<'_>,
    scope: Scope,
    hooks: &mut H,
) -> Option<TcbExpr> {
    if let Some(custom) = hooks.pre_resolve(ast, tcb, scope) {
        return Some(custom);
    }

    match ast {
        AST::PropertyRead(pr) if matches!(pr.receiver.as_ref(), AST::ImplicitReceiver(_)) => {
            let target = tcb.bound_target.get_expression_target(ast).cloned()?;
            let target_expr = get_target_node_expression(tcb, scope, &target, ast);
            if let TemplateEntity::LetDeclaration(let_decl) = &target
                && !hooks.is_valid_let_declaration_access(tcb, scope, let_decl, pr)
            {
                tcb.oob_recorder
                    .let_used_before_definition(&tcb.id, pr, let_decl);
                return Some(TcbExpr::new(format!("{} as any", target_expr.print())));
            }
            Some(target_expr)
        }
        AST::Binary(bin) if Binary::is_assignment_operation(&bin.operation) => {
            let read_ast = unwrap_write_target(&bin.left);
            let AST::PropertyRead(read) = read_ast else {
                return None;
            };
            if !matches!(
                read.receiver.as_ref(),
                AST::ImplicitReceiver(_) | AST::ThisReceiver(_)
            ) {
                return None;
            }
            let target = tcb.bound_target.get_expression_target(read_ast).cloned()?;
            let target_expression = get_target_node_expression(tcb, scope, &target, read_ast);
            let rhs_expr = translate_with_hooks(&bin.right, tcb, scope, hooks);
            let mut result = TcbExpr::new(format!(
                "({} = {})",
                target_expression.print(),
                rhs_expr.print()
            ));
            result.add_parse_span_info(read.source_span);
            if let TemplateEntity::LetDeclaration(let_decl) = &target {
                result.mark_ignore_diagnostics();
                tcb.oob_recorder
                    .illegal_write_to_let_declaration(&tcb.id, read_ast, let_decl);
            }
            Some(result)
        }
        AST::Unary(un) if Unary::is_update_operation(&un.operator) => {
            let read_ast = unwrap_write_target(&un.expr);
            let AST::PropertyRead(read) = read_ast else {
                return None;
            };
            if !matches!(
                read.receiver.as_ref(),
                AST::ImplicitReceiver(_) | AST::ThisReceiver(_)
            ) {
                return None;
            }
            let target = tcb.bound_target.get_expression_target(read_ast).cloned()?;
            let target_expression = get_target_node_expression(tcb, scope, &target, read_ast);
            let mut result = TcbExpr::new(if un.is_prefix {
                format!("({}{})", un.operator, target_expression.print())
            } else {
                format!("({}{})", target_expression.print(), un.operator)
            });
            result.add_parse_span_info(read.source_span);
            if let TemplateEntity::LetDeclaration(let_decl) = &target {
                result.mark_ignore_diagnostics();
                tcb.oob_recorder
                    .illegal_write_to_let_declaration(&tcb.id, read_ast, let_decl);
            }
            Some(result)
        }
        AST::ImplicitReceiver(_) | AST::ThisReceiver(_) => Some(TcbExpr::new("this")),
        AST::BindingPipe(pipe_ast) => {
            let expr = translate_with_hooks(&pipe_ast.exp, tcb, scope, hooks);
            let pipe_meta = tcb.get_pipe_by_name(&pipe_ast.name).cloned();
            let pipe = match pipe_meta {
                None => {
                    tcb.oob_recorder
                        .missing_pipe(&tcb.id, pipe_ast, tcb.host_is_standalone);
                    TcbExpr::new("(0 as any)")
                }
                Some(meta) if meta.is_explicitly_deferred => {
                    let enclosing_blocks = tcb.bound_target.get_defer_blocks_of_pipe(pipe_ast);
                    if enclosing_blocks.is_empty() {
                        tcb.oob_recorder
                            .deferred_pipe_used_eagerly(&tcb.id, pipe_ast, None, None);
                        TcbExpr::new("(0 as any)")
                    } else if let Some(allowed_blocks) = &meta.deferred_blocks {
                        let is_allowed = enclosing_blocks.iter().any(|b| {
                            b.defined_name
                                .as_deref()
                                .is_some_and(|n| allowed_blocks.contains(n))
                        });
                        if !is_allowed {
                            let current_block_name = enclosing_blocks
                                .last()
                                .and_then(|b| b.defined_name.as_deref())
                                .unwrap_or("unnamed");
                            let declared: Vec<String> = allowed_blocks.iter().cloned().collect();
                            tcb.oob_recorder.deferred_pipe_used_eagerly(
                                &tcb.id,
                                pipe_ast,
                                Some(current_block_name),
                                Some(&declared),
                            );
                            TcbExpr::new("(0 as any)")
                        } else {
                            tcb.env.pipe_inst(&meta)
                        }
                    } else {
                        tcb.env.pipe_inst(&meta)
                    }
                }
                Some(meta) => tcb.env.pipe_inst(&meta),
            };

            let args: Vec<String> = pipe_ast
                .args
                .iter()
                .map(|arg| translate_with_hooks(arg, tcb, scope, hooks).print())
                .collect();
            let mut method_access = TcbExpr::new(format!("{}.transform", pipe.print()))
                .with_parse_span_info(pipe_ast.name_span);
            if !tcb.env.config().check_type_of_pipes {
                method_access = TcbExpr::new(format!("({} as any)", method_access.print()));
            }
            let mut all_args = Vec::with_capacity(1 + args.len());
            all_args.push(expr.print());
            all_args.extend(args);
            Some(
                TcbExpr::new(format!("{}({})", method_access.print(), all_args.join(", ")))
                    .with_parse_span_info(pipe_ast.source_span),
            )
        }
        AST::Call(call)
            if matches!(
                call.receiver.as_ref(),
                AST::PropertyRead(_) | AST::SafePropertyRead(_)
            ) =>
        {
            resolve_call_or_safe_call(
                ast,
                &call.receiver,
                &call.args,
                call.source_span,
                tcb,
                scope,
                hooks,
            )
        }
        AST::SafeCall(call)
            if matches!(
                call.receiver.as_ref(),
                AST::PropertyRead(_) | AST::SafePropertyRead(_)
            ) =>
        {
            resolve_call_or_safe_call(
                ast,
                &call.receiver,
                &call.args,
                call.source_span,
                tcb,
                scope,
                hooks,
            )
        }
        _ => None,
    }
}

fn resolve_call_or_safe_call<H: ExpressionResolveHooks>(
    full_call_ast: &AST,
    receiver: &AST,
    call_args: &[AST],
    call_source_span: crate::expression_parser::ast::AbsoluteSourceSpan,
    tcb: &mut Context<'_>,
    scope: Scope,
    hooks: &mut H,
) -> Option<TcbExpr> {
    let (inner_receiver, name, name_span) = match receiver {
        AST::PropertyRead(pr) => (pr.receiver.as_ref(), pr.name.as_str(), pr.name_span),
        AST::SafePropertyRead(spr) => (spr.receiver.as_ref(), spr.name.as_str(), spr.name_span),
        _ => return None,
    };

    if matches!(inner_receiver, AST::ImplicitReceiver(_)) && call_args.len() == 1 {
        if name == "$safeNavigationMigration" {
            let expr = translate_with_hooks(&call_args[0], tcb, scope, hooks);
            return Some(
                TcbExpr::new(format!("({})", expr.print())).with_parse_span_info(call_source_span),
            );
        }
        if name == "$any" {
            let expr = translate_with_hooks(&call_args[0], tcb, scope, hooks);
            return Some(
                TcbExpr::new(format!("({} as any)", expr.print()))
                    .with_parse_span_info(call_source_span),
            );
        }
    }

    let target = tcb
        .bound_target
        .get_expression_target(full_call_ast)
        .cloned()?;
    let mut method = get_target_node_expression(tcb, scope, &target, full_call_ast);
    method
        .add_parse_span_info(name_span)
        .wrap_for_type_checker();
    let args: Vec<String> = call_args
        .iter()
        .map(|arg| translate_with_hooks(arg, tcb, scope, hooks).print())
        .collect();
    Some(
        TcbExpr::new(format!("{}({})", method.print(), args.join(", ")))
            .with_parse_span_info(call_source_span),
    )
}
