//! Template global, expression, and literal autocompletion engine (`CompletionEngine`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/src/completion.ts`.

use indexmap::IndexMap;
use ngrs_compiler::expression_parser::ast::AST;
use ngrs_compiler::render3::r3_ast::Template;
use ngrs_compiler::render3::view::t2_api::{ScopedNode, TemplateEntity};
use tsrs_ast::{
    ModifierFlags, Node, SymbolFlags, get_source_file_of_node, has_syntactic_modifier,
    is_call_expression, is_conditional_expression, is_identifier, is_numeric_literal,
    is_parenthesized_expression, is_property_access_expression, is_string_literal,
};
use tsrs_checker::Checker;
use tsrs_core::P;

use crate::file_system::AbsoluteFsPath;
use crate::util::{get_token_at_position, node_start};

use super::api::{
    Completion, CompletionKind, ExpressionCompletion, ExpressionCompletionTarget, GlobalCompletion,
    LetDeclarationCompletion, LiteralCompletionTarget, ReferenceCompletion, SymbolNode,
    TcbLocation, VariableCompletion,
};
use super::comments::{ExpressionIdentifier, FindOptions, find_first_matching_node};
use super::context::TypeCheckData;

/// Powers global, expression (`foo.|`, `foo?.|`), and literal autocompletion for a component's TCB.
///
/// Mirrors `CompletionEngine` in `@angular/compiler-cli/src/ngtsc/typecheck/src/completion.ts`.
pub struct CompletionEngine {
    tcb: P<Node>,
    data: TypeCheckData,
    tcb_path: AbsoluteFsPath,
    tcb_is_shim: bool,
    component_context: Option<TcbLocation>,
    global_ts_context: Option<TcbLocation>,
}

impl CompletionEngine {
    /// Creates a new [`CompletionEngine`] for `tcb` and `data`.
    pub fn new(
        tcb: P<Node>,
        data: TypeCheckData,
        tcb_path: AbsoluteFsPath,
        tcb_is_shim: bool,
    ) -> Self {
        let global_read = find_first_matching_node(
            tcb,
            &FindOptions::new(is_property_access_expression)
                .with_expression_identifier(ExpressionIdentifier::ComponentCompletion),
        );

        let (component_context, global_ts_context) = if let Some(read_node) = global_read {
            let sf = get_source_file_of_node(read_node);
            let name_node = read_node.as_property_access_expression().name();
            let pos = node_start(name_node, sf)
                .or_else(|| name_node.pos().source_offset())
                .unwrap_or(0);
            (
                Some(TcbLocation::new(tcb_path.clone(), tcb_is_shim, pos)),
                Some(TcbLocation::new(
                    tcb_path.clone(),
                    tcb_is_shim,
                    pos.saturating_sub(1),
                )),
            )
        } else {
            (None, None)
        };

        Self {
            tcb,
            data,
            tcb_path,
            tcb_is_shim,
            component_context,
            global_ts_context,
        }
    }

    /// Returns the [`TcbLocation`] of the global `this` context in the TCB.
    pub fn get_global_ts_context(&self) -> Option<TcbLocation> {
        self.global_ts_context.clone()
    }

    /// Returns [`GlobalCompletion`] merging the component's class context with in-scope template
    /// references, `let-` variables, and `@let` declarations.
    pub fn get_global_completions(
        &self,
        context: Option<&Template>,
        node: Option<SymbolNode>,
    ) -> Option<GlobalCompletion> {
        let component_context = self.component_context.clone()?;
        let template_context = self.get_template_context_completions(context);

        let sf = get_source_file_of_node(self.tcb);
        let mut node_context: Option<TcbLocation> = None;

        if let Some(SymbolNode::Ast(ast)) = node {
            match ast {
                AST::EmptyExpr(empty) => {
                    if let Some(loc_node) = find_first_matching_node(
                        self.tcb,
                        &FindOptions::new(is_identifier).with_span(empty.source_span),
                    ) && let Some(start) = node_start(loc_node, sf)
                    {
                        node_context =
                            Some(TcbLocation::new(self.tcb_path.clone(), self.tcb_is_shim, start));
                    }
                }
                AST::PropertyRead(pr)
                    if matches!(
                        pr.receiver.as_ref(),
                        AST::ImplicitReceiver(_) | AST::ThisReceiver(_)
                    ) =>
                {
                    if let Some(loc_node) = find_first_matching_node(
                        self.tcb,
                        &FindOptions::new(is_property_access_expression).with_span(pr.source_span),
                    ) && let Some(start) = node_start(loc_node, sf)
                    {
                        node_context =
                            Some(TcbLocation::new(self.tcb_path.clone(), self.tcb_is_shim, start));
                    }
                }
                _ => {}
            }
        }

        Some(GlobalCompletion {
            component_context,
            template_context,
            node_context,
        })
    }

    /// Resolves the [`TcbLocation`] for autocompleting `expr` (`PropertyRead` or `SafePropertyRead`).
    pub fn get_expression_completion_location(
        &self,
        expr: &ExpressionCompletionTarget,
    ) -> Option<TcbLocation> {
        let ts_expr = self.find_property_access_for_completion(expr)?;
        let name_end = ts_expr
            .as_property_access_expression()
            .name()
            .end()
            .source_offset()?;
        Some(TcbLocation::new(
            self.tcb_path.clone(),
            self.tcb_is_shim,
            name_end,
        ))
    }

    /// Resolves in-process [`ExpressionCompletion`]s on the receiver of `expr` using `tsrs_checker`.
    pub fn collect_expression_completions(
        &self,
        expr: &ExpressionCompletionTarget,
        checker: &mut Checker,
    ) -> Option<Vec<ExpressionCompletion>> {
        let ts_expr = self.find_property_access_for_completion(expr)?;
        let pa = ts_expr.as_property_access_expression();
        let name_end = pa.name().end().source_offset()?;
        let tcb_loc = TcbLocation::new(self.tcb_path.clone(), self.tcb_is_shim, name_end);

        let receiver_node = pa.expression();
        let recv_type = checker.get_type_at_location(receiver_node);
        let apparent = checker.get_apparent_type(recv_type);
        let props = checker.get_properties_of_type(apparent);

        let completions = props
            .iter()
            .copied()
            .filter(|&sym| {
                !sym.declarations().iter().copied().any(|decl| {
                    has_syntactic_modifier(decl, ModifierFlags::Private | ModifierFlags::Protected)
                })
            })
            .map(|sym| {
                let kind = if sym.flags().intersects(SymbolFlags::Method) {
                    CompletionKind::Method
                } else {
                    CompletionKind::Property
                };
                ExpressionCompletion {
                    name: sym.name().to_owned(),
                    kind,
                    tcb_location: tcb_loc.clone(),
                }
            })
            .collect();

        Some(completions)
    }

    /// Resolves the [`TcbLocation`] for autocompleting a `LiteralPrimitive` or `TextAttribute`.
    pub fn get_literal_completion_location(
        &self,
        expr: &LiteralCompletionTarget,
    ) -> Option<TcbLocation> {
        let ts_expr = match expr {
            LiteralCompletionTarget::TextAttribute(attr) => {
                let paren = find_first_matching_node(
                    self.tcb,
                    &FindOptions::new(is_parenthesized_expression).with_span(&attr.source_span),
                )?;
                let inner = paren.expression()?;
                is_string_literal(inner).then_some(inner)?
            }
            LiteralCompletionTarget::LiteralPrimitive(lit) => find_first_matching_node(
                self.tcb,
                &FindOptions::new(|n: P<Node>| is_string_literal(n) || is_numeric_literal(n))
                    .with_span(lit.source_span),
            )?,
        };

        let mut pos = ts_expr.end().source_offset()?;
        if is_string_literal(ts_expr) {
            pos = pos.saturating_sub(1);
        }
        Some(TcbLocation::new(
            self.tcb_path.clone(),
            self.tcb_is_shim,
            pos,
        ))
    }

    fn find_property_access_for_completion(
        &self,
        expr: &ExpressionCompletionTarget,
    ) -> Option<P<Node>> {
        match expr {
            ExpressionCompletionTarget::PropertyRead(pr) => find_first_matching_node(
                self.tcb,
                &FindOptions::new(is_property_access_expression).with_span(pr.name_span),
            ),
            ExpressionCompletionTarget::SafePropertyRead(spr) => {
                if let Some(direct) = find_first_matching_node(
                    self.tcb,
                    &FindOptions::new(is_property_access_expression).with_span(spr.name_span),
                ) {
                    return Some(direct);
                }

                let ternary_paren = find_first_matching_node(
                    self.tcb,
                    &FindOptions::new(is_parenthesized_expression).with_span(spr.source_span),
                )?;
                let cond = ternary_paren.expression()?;
                if !is_conditional_expression(cond) {
                    return None;
                }
                let when_true = cond.as_conditional_expression().when_true;
                if is_property_access_expression(when_true) {
                    Some(when_true)
                } else if is_call_expression(when_true) {
                    let callee = when_true.as_call_expression().expression;
                    is_property_access_expression(callee).then_some(callee)
                } else {
                    None
                }
            }
        }
    }

    fn get_template_context_completions(
        &self,
        context: Option<&Template>,
    ) -> IndexMap<String, Completion> {
        let scoped = context.cloned().map(ScopedNode::Template);
        let entities = self.data.bound_target.get_entities_in_scope(scoped.as_ref());

        let mut template_context = IndexMap::new();
        for entity in entities {
            match entity {
                TemplateEntity::Reference(r) => {
                    template_context.insert(
                        r.name.clone(),
                        Completion::Reference(ReferenceCompletion { node: r.clone() }),
                    );
                }
                TemplateEntity::LetDeclaration(l) => {
                    template_context.insert(
                        l.name.clone(),
                        Completion::LetDeclaration(LetDeclarationCompletion { node: l.clone() }),
                    );
                }
                TemplateEntity::Variable(v) => {
                    template_context.insert(
                        v.name.clone(),
                        Completion::Variable(VariableCompletion { node: v.clone() }),
                    );
                }
            }
        }
        template_context
    }
}

#[allow(dead_code)]
fn _keep_token_helper(_: fn(P<tsrs_ast::SourceFile>, u32) -> P<Node>) {
    let _ = get_token_at_position;
}
