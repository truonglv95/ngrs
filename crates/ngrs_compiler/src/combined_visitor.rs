//! Port of `@angular/compiler/src/combined_visitor.ts`
//!
//! Combines recursive expression AST traversal ([`RecursiveAstVisitor`]) with recursive
//! R3 template AST traversal so a single visitor can inspect every template and expression
//! node in an Angular template.
//!
//! Reference: `_submodules/angular/packages/compiler/src/combined_visitor.ts`

use crate::expression_parser::ast::{AST, ASTWithSource, LiteralMap, RecursiveAstVisitor};

/// Borrowed expression wrapper handling [`AST`], [`ASTWithSource`], and [`LiteralMap`]
/// uniformly (matching `if (node instanceof ASTWithSource) this.visit(node.ast)` in TypeScript).
#[derive(Debug, Clone, Copy)]
pub enum CombinedExprRef<'a> {
    /// Direct [`AST`] expression node.
    Ast(&'a AST),
    /// Expression wrapped in [`ASTWithSource`].
    AstWithSource(&'a ASTWithSource),
    /// Direct [`LiteralMap`] node (e.g. `ViewportDeferredTrigger.options`).
    LiteralMap(&'a LiteralMap),
}

impl<'a> From<&'a AST> for CombinedExprRef<'a> {
    fn from(ast: &'a AST) -> Self {
        Self::Ast(ast)
    }
}

impl<'a> From<&'a ASTWithSource> for CombinedExprRef<'a> {
    fn from(ast: &'a ASTWithSource) -> Self {
        Self::AstWithSource(ast)
    }
}

impl<'a> From<&'a LiteralMap> for CombinedExprRef<'a> {
    fn from(map: &'a LiteralMap) -> Self {
        Self::LiteralMap(map)
    }
}

/// Union of an expression node or a template AST node accepted by
/// [`CombinedRecursiveAstVisitor::visit_combined`].
#[derive(Debug, Clone, Copy)]
pub enum CombinedNode<'a, N> {
    /// Direct [`AST`] expression node.
    Ast(&'a AST),
    /// Expression wrapped in [`ASTWithSource`].
    AstWithSource(&'a ASTWithSource),
    /// R3 template AST node.
    Template(&'a N),
}

/// View of an R3 `Element` node for combined traversal.
#[derive(Debug, Clone, Copy)]
pub struct ElementNodeView<'a, N> {
    pub attributes: &'a [N],
    pub inputs: &'a [N],
    pub outputs: &'a [N],
    pub references: &'a [N],
    pub children: &'a [N],
}

/// View of an R3 `Template` node for combined traversal.
#[derive(Debug, Clone, Copy)]
pub struct TemplateElementView<'a, N> {
    pub attributes: &'a [N],
    pub inputs: &'a [N],
    pub outputs: &'a [N],
    pub template_attrs: &'a [N],
    pub variables: &'a [N],
    pub references: &'a [N],
    pub children: &'a [N],
}

/// View of an R3 `Icu` node for combined traversal.
#[derive(Debug, Clone)]
pub struct IcuNodeView<'a, N> {
    pub vars: Vec<&'a N>,
    pub placeholders: Vec<&'a N>,
}

/// View of an R3 `DeferredBlock` node for combined traversal.
///
/// Mirrors `DeferredBlock.visitAll` order: hydrate triggers, main triggers,
/// prefetch triggers, children, and optional placeholder/loading/error blocks.
#[derive(Debug, Clone)]
pub struct DeferredBlockView<'a, N> {
    pub hydrate_triggers: &'a [N],
    pub triggers: &'a [N],
    pub prefetch_triggers: &'a [N],
    pub children: &'a [N],
    pub placeholder: Option<&'a N>,
    pub loading: Option<&'a N>,
    pub error: Option<&'a N>,
}

/// Kind of an R3 `DeferredTrigger` node for combined traversal.
#[derive(Debug, Clone, Copy)]
pub enum DeferredTriggerView<'a> {
    /// `BoundDeferredTrigger` (`when` trigger) holding a bound expression.
    Bound(CombinedExprRef<'a>),
    /// `ViewportDeferredTrigger` holding optional `LiteralMap` options.
    Viewport { options: Option<CombinedExprRef<'a>> },
    /// Trigger without embedded expression (`idle`, `immediate`, `hover`, `timer`,
    /// `interaction`, `never`).
    Other,
}

/// View of an R3 `SwitchBlock` node for combined traversal.
#[derive(Debug, Clone, Copy)]
pub struct SwitchBlockView<'a, N> {
    pub expression: CombinedExprRef<'a>,
    pub groups: &'a [N],
    pub exhaustive_check: Option<&'a N>,
}

/// View of an R3 `SwitchBlockCaseGroup` node for combined traversal.
#[derive(Debug, Clone, Copy)]
pub struct SwitchBlockCaseGroupView<'a, N> {
    pub cases: &'a [N],
    pub children: &'a [N],
}

/// View of an R3 `ForLoopBlock` node for combined traversal.
#[derive(Debug, Clone, Copy)]
pub struct ForLoopBlockView<'a, N> {
    pub item: &'a N,
    pub context_variables: &'a [N],
    pub expression: CombinedExprRef<'a>,
    pub children: &'a [N],
    pub empty: Option<&'a N>,
}

/// View of an R3 `IfBlockBranch` node for combined traversal.
#[derive(Debug, Clone, Copy)]
pub struct IfBlockBranchView<'a, N> {
    pub expression: Option<CombinedExprRef<'a>>,
    pub expression_alias: Option<&'a N>,
    pub children: &'a [N],
}

/// View of an R3 `BoundaryBlock` node for combined traversal.
#[derive(Debug, Clone, Copy)]
pub struct BoundaryBlockView<'a, N> {
    pub children: &'a [N],
    pub error_blocks: &'a [N],
}

/// View of an R3 `BoundaryErrorBlock` node for combined traversal.
#[derive(Debug, Clone, Copy)]
pub struct BoundaryErrorBlockView<'a, N> {
    pub context_variables: &'a [N],
    pub expression: Option<CombinedExprRef<'a>>,
    pub children: &'a [N],
}

/// Trait implemented by R3 template AST nodes so they can dispatch into a
/// [`CombinedRecursiveAstVisitor`].
pub trait CombinedTemplateNode: Sized {
    /// Dispatches `self` to the corresponding `visit_*` method on `visitor`.
    fn accept_combined<V: CombinedRecursiveAstVisitor<Self> + ?Sized>(&self, visitor: &mut V);
}

/// Visitor that traverses all template and expression AST nodes in a template.
/// Useful for cases where every single node needs to be visited.
///
/// Extends [`RecursiveAstVisitor`] with all R3 template visitor methods from
/// `@angular/compiler/src/combined_visitor.ts`.
pub trait CombinedRecursiveAstVisitor<N: CombinedTemplateNode>: RecursiveAstVisitor {
    /// Visits either an expression (`AST` / `ASTWithSource`) or a template node (`N`).
    fn visit_combined(&mut self, node: CombinedNode<'_, N>) {
        match node {
            CombinedNode::Ast(ast) => self.visit(ast),
            CombinedNode::AstWithSource(ast_with_source) => {
                self.visit(&ast_with_source.ast);
            }
            CombinedNode::Template(template_node) => {
                template_node.accept_combined(self);
            }
        }
    }

    /// Visits an expression reference (`AST`, `ASTWithSource`, or `LiteralMap`), unwrapping
    /// `ASTWithSource` exactly as `CombinedRecursiveAstVisitor.visit` does in TypeScript.
    fn visit_expr_ref(&mut self, expr: CombinedExprRef<'_>) {
        match expr {
            CombinedExprRef::Ast(ast) => self.visit(ast),
            CombinedExprRef::AstWithSource(ast_with_source) => self.visit(&ast_with_source.ast),
            CombinedExprRef::LiteralMap(map) => {
                let ast = AST::LiteralMap(map.clone());
                self.visit(&ast);
            }
        }
    }

    /// Visits a single template AST node.
    fn visit_template_node(&mut self, node: &N) {
        self.visit_combined(CombinedNode::Template(node));
    }

    /// Visits a slice of template AST nodes in order.
    fn visit_all_template_nodes(&mut self, nodes: &[N]) {
        for node in nodes {
            self.visit_template_node(node);
        }
    }

    fn visit_element(&mut self, element: ElementNodeView<'_, N>) {
        self.visit_all_template_nodes(element.attributes);
        self.visit_all_template_nodes(element.inputs);
        self.visit_all_template_nodes(element.outputs);
        self.visit_all_template_nodes(element.references);
        self.visit_all_template_nodes(element.children);
    }

    fn visit_template(&mut self, template: TemplateElementView<'_, N>) {
        self.visit_all_template_nodes(template.attributes);
        self.visit_all_template_nodes(template.inputs);
        self.visit_all_template_nodes(template.outputs);
        self.visit_all_template_nodes(template.template_attrs);
        self.visit_all_template_nodes(template.variables);
        self.visit_all_template_nodes(template.references);
        self.visit_all_template_nodes(template.children);
    }

    fn visit_content(&mut self, children: &[N]) {
        self.visit_all_template_nodes(children);
    }

    fn visit_content_block(&mut self, children: &[N]) {
        self.visit_all_template_nodes(children);
    }

    fn visit_bound_attribute(&mut self, value: CombinedExprRef<'_>) {
        self.visit_expr_ref(value);
    }

    fn visit_bound_event(&mut self, handler: CombinedExprRef<'_>) {
        self.visit_expr_ref(handler);
    }

    fn visit_bound_text(&mut self, value: CombinedExprRef<'_>) {
        self.visit_expr_ref(value);
    }

    fn visit_icu(&mut self, icu: &IcuNodeView<'_, N>) {
        for var_node in &icu.vars {
            self.visit_template_node(var_node);
        }
        for placeholder_node in &icu.placeholders {
            self.visit_template_node(placeholder_node);
        }
    }

    fn visit_deferred_block(&mut self, deferred: &DeferredBlockView<'_, N>) {
        self.visit_all_template_nodes(deferred.hydrate_triggers);
        self.visit_all_template_nodes(deferred.triggers);
        self.visit_all_template_nodes(deferred.prefetch_triggers);
        self.visit_all_template_nodes(deferred.children);
        if let Some(placeholder) = deferred.placeholder {
            self.visit_template_node(placeholder);
        }
        if let Some(loading) = deferred.loading {
            self.visit_template_node(loading);
        }
        if let Some(error) = deferred.error {
            self.visit_template_node(error);
        }
    }

    fn visit_deferred_trigger(&mut self, trigger: DeferredTriggerView<'_>) {
        match trigger {
            DeferredTriggerView::Bound(value) => self.visit_expr_ref(value),
            DeferredTriggerView::Viewport {
                options: Some(options),
            } => self.visit_expr_ref(options),
            DeferredTriggerView::Viewport { options: None } | DeferredTriggerView::Other => {}
        }
    }

    fn visit_deferred_block_placeholder(&mut self, children: &[N]) {
        self.visit_all_template_nodes(children);
    }

    fn visit_deferred_block_error(&mut self, children: &[N]) {
        self.visit_all_template_nodes(children);
    }

    fn visit_deferred_block_loading(&mut self, children: &[N]) {
        self.visit_all_template_nodes(children);
    }

    fn visit_switch_block(&mut self, block: SwitchBlockView<'_, N>) {
        self.visit_expr_ref(block.expression);
        self.visit_all_template_nodes(block.groups);
        if let Some(exhaustive_check) = block.exhaustive_check {
            self.visit_template_node(exhaustive_check);
        }
    }

    fn visit_switch_block_case(&mut self, expression: Option<CombinedExprRef<'_>>) {
        if let Some(expr) = expression {
            self.visit_expr_ref(expr);
        }
    }

    fn visit_switch_block_case_group(&mut self, block: SwitchBlockCaseGroupView<'_, N>) {
        self.visit_all_template_nodes(block.cases);
        self.visit_all_template_nodes(block.children);
    }

    fn visit_switch_exhaustive_check(&mut self) {}

    fn visit_for_loop_block(&mut self, block: ForLoopBlockView<'_, N>) {
        self.visit_template_node(block.item);
        self.visit_all_template_nodes(block.context_variables);
        self.visit_expr_ref(block.expression);
        self.visit_all_template_nodes(block.children);
        if let Some(empty) = block.empty {
            self.visit_template_node(empty);
        }
    }

    fn visit_for_loop_block_empty(&mut self, children: &[N]) {
        self.visit_all_template_nodes(children);
    }

    fn visit_if_block(&mut self, branches: &[N]) {
        self.visit_all_template_nodes(branches);
    }

    fn visit_if_block_branch(&mut self, branch: IfBlockBranchView<'_, N>) {
        if let Some(expr) = branch.expression {
            self.visit_expr_ref(expr);
        }
        if let Some(alias) = branch.expression_alias {
            self.visit_template_node(alias);
        }
        self.visit_all_template_nodes(branch.children);
    }

    fn visit_boundary_block(&mut self, block: BoundaryBlockView<'_, N>) {
        self.visit_all_template_nodes(block.children);
        self.visit_all_template_nodes(block.error_blocks);
    }

    fn visit_boundary_error_block(&mut self, block: BoundaryErrorBlockView<'_, N>) {
        self.visit_all_template_nodes(block.context_variables);
        if let Some(expr) = block.expression {
            self.visit_expr_ref(expr);
        }
        self.visit_all_template_nodes(block.children);
    }

    fn visit_let_declaration(&mut self, value: CombinedExprRef<'_>) {
        self.visit_expr_ref(value);
    }

    fn visit_variable(&mut self) {}

    fn visit_reference(&mut self) {}

    fn visit_text_attribute(&mut self) {}

    fn visit_text(&mut self) {}

    fn visit_unknown_block(&mut self) {}
}

#[cfg(test)]
mod tests {
    use crate::expression_parser::ast::{
        AST, ASTWithSource, AbsoluteSourceSpan, ImplicitReceiver, ParseSpan, PropertyRead,
        RecursiveAstVisitor, walk_ast,
    };

    use super::{
        CombinedExprRef, CombinedNode, CombinedRecursiveAstVisitor, CombinedTemplateNode,
        DeferredBlockView, DeferredTriggerView, ElementNodeView, ForLoopBlockView,
        IfBlockBranchView, SwitchBlockCaseGroupView, SwitchBlockView,
    };

    fn prop_read(name: &str) -> AST {
        let span = ParseSpan::new(0, name.len());
        let abs = AbsoluteSourceSpan::new(0, name.len());
        AST::PropertyRead(PropertyRead::new(
            span,
            abs,
            abs,
            AST::ImplicitReceiver(ImplicitReceiver::new(span, abs)),
            name,
        ))
    }

    fn prop_read_with_source(name: &str) -> ASTWithSource {
        ASTWithSource::new(
            prop_read(name),
            Some(name.to_owned()),
            "test.html",
            0,
            Vec::new(),
        )
    }

    enum MockNode {
        Element {
            inputs: Vec<Self>,
            outputs: Vec<Self>,
            children: Vec<Self>,
        },
        BoundAttr(ASTWithSource),
        BoundEvent(AST),
        BoundText(ASTWithSource),
        LetDecl(AST),
        Variable,
        IfBlock(Vec<Self>),
        IfBranch {
            expr: Option<AST>,
            alias: Option<Box<Self>>,
            children: Vec<Self>,
        },
        ForLoop {
            item: Box<Self>,
            ctx_vars: Vec<Self>,
            expr: ASTWithSource,
            children: Vec<Self>,
            empty: Option<Box<Self>>,
        },
        ForEmpty(Vec<Self>),
        Switch {
            expr: AST,
            groups: Vec<Self>,
        },
        SwitchGroup {
            cases: Vec<Self>,
            children: Vec<Self>,
        },
        SwitchCase(Option<AST>),
        Deferred {
            triggers: Vec<Self>,
            children: Vec<Self>,
            placeholder: Option<Box<Self>>,
        },
        DeferredTriggerWhen(AST),
        DeferredPlaceholder(Vec<Self>),
    }

    impl CombinedTemplateNode for MockNode {
        fn accept_combined<V: CombinedRecursiveAstVisitor<Self> + ?Sized>(&self, visitor: &mut V) {
            match self {
                Self::Element {
                    inputs,
                    outputs,
                    children,
                } => visitor.visit_element(ElementNodeView {
                    attributes: &[],
                    inputs,
                    outputs,
                    references: &[],
                    children,
                }),
                Self::BoundAttr(expr) => {
                    visitor.visit_bound_attribute(CombinedExprRef::from(expr));
                }
                Self::BoundEvent(expr) => visitor.visit_bound_event(CombinedExprRef::from(expr)),
                Self::BoundText(expr) => visitor.visit_bound_text(CombinedExprRef::from(expr)),
                Self::LetDecl(expr) => visitor.visit_let_declaration(CombinedExprRef::from(expr)),
                Self::Variable => visitor.visit_variable(),
                Self::IfBlock(branches) => visitor.visit_if_block(branches),
                Self::IfBranch {
                    expr,
                    alias,
                    children,
                } => visitor.visit_if_block_branch(IfBlockBranchView {
                    expression: expr.as_ref().map(CombinedExprRef::from),
                    expression_alias: alias.as_deref(),
                    children,
                }),
                Self::ForLoop {
                    item,
                    ctx_vars,
                    expr,
                    children,
                    empty,
                } => visitor.visit_for_loop_block(ForLoopBlockView {
                    item,
                    context_variables: ctx_vars,
                    expression: CombinedExprRef::from(expr),
                    children,
                    empty: empty.as_deref(),
                }),
                Self::ForEmpty(children) => visitor.visit_for_loop_block_empty(children),
                Self::Switch { expr, groups } => visitor.visit_switch_block(SwitchBlockView {
                    expression: CombinedExprRef::from(expr),
                    groups,
                    exhaustive_check: None,
                }),
                Self::SwitchGroup { cases, children } => {
                    visitor.visit_switch_block_case_group(SwitchBlockCaseGroupView {
                        cases,
                        children,
                    });
                }
                Self::SwitchCase(expr) => {
                    visitor.visit_switch_block_case(expr.as_ref().map(CombinedExprRef::from));
                }
                Self::Deferred {
                    triggers,
                    children,
                    placeholder,
                } => visitor.visit_deferred_block(&DeferredBlockView {
                    hydrate_triggers: &[],
                    triggers,
                    prefetch_triggers: &[],
                    children,
                    placeholder: placeholder.as_deref(),
                    loading: None,
                    error: None,
                }),
                Self::DeferredTriggerWhen(expr) => {
                    visitor.visit_deferred_trigger(DeferredTriggerView::Bound(
                        CombinedExprRef::from(expr),
                    ));
                }
                Self::DeferredPlaceholder(children) => {
                    visitor.visit_deferred_block_placeholder(children);
                }
            }
        }
    }

    #[derive(Default)]
    struct PropertyCollector {
        reads: Vec<String>,
        var_count: usize,
    }

    impl RecursiveAstVisitor for PropertyCollector {
        fn visit_property_read(&mut self, ast: &PropertyRead) {
            self.reads.push(ast.name.clone());
            walk_ast(self, &AST::PropertyRead(ast.clone()));
        }
    }

    impl CombinedRecursiveAstVisitor<MockNode> for PropertyCollector {
        fn visit_variable(&mut self) {
            self.var_count += 1;
        }
    }

    #[test]
    fn traverses_template_and_expression_nodes_in_order() {
        let root = MockNode::Element {
            inputs: vec![MockNode::BoundAttr(prop_read_with_source("inputVal"))],
            outputs: vec![MockNode::BoundEvent(prop_read("handleClick"))],
            children: vec![
                MockNode::LetDecl(prop_read("letExpr")),
                MockNode::IfBlock(vec![MockNode::IfBranch {
                    expr: Some(prop_read("ifCond")),
                    alias: Some(Box::new(MockNode::Variable)),
                    children: vec![MockNode::BoundText(prop_read_with_source("ifBody"))],
                }]),
                MockNode::ForLoop {
                    item: Box::new(MockNode::Variable),
                    ctx_vars: vec![MockNode::Variable],
                    expr: prop_read_with_source("items"),
                    children: vec![MockNode::BoundText(prop_read_with_source("itemText"))],
                    empty: Some(Box::new(MockNode::ForEmpty(vec![MockNode::BoundText(
                        prop_read_with_source("emptyText"),
                    )]))),
                },
                MockNode::Switch {
                    expr: prop_read("switchExpr"),
                    groups: vec![MockNode::SwitchGroup {
                        cases: vec![MockNode::SwitchCase(Some(prop_read("caseOne")))],
                        children: vec![MockNode::BoundText(prop_read_with_source("caseBody"))],
                    }],
                },
                MockNode::Deferred {
                    triggers: vec![MockNode::DeferredTriggerWhen(prop_read("whenCond"))],
                    children: vec![MockNode::BoundText(prop_read_with_source("deferMain"))],
                    placeholder: Some(Box::new(MockNode::DeferredPlaceholder(vec![
                        MockNode::BoundText(prop_read_with_source("deferPlaceholder")),
                    ]))),
                },
            ],
        };

        let mut collector = PropertyCollector::default();
        collector.visit_combined(CombinedNode::Template(&root));

        assert_eq!(
            collector.reads,
            vec![
                "inputVal",
                "handleClick",
                "letExpr",
                "ifCond",
                "ifBody",
                "items",
                "itemText",
                "emptyText",
                "switchExpr",
                "caseOne",
                "caseBody",
                "whenCond",
                "deferMain",
                "deferPlaceholder",
            ]
        );
        assert_eq!(collector.var_count, 3);
    }

    #[test]
    fn unwraps_ast_with_source_directly() {
        let mut collector = PropertyCollector::default();
        let wrapped = prop_read_with_source("directWrapped");
        collector.visit_combined(CombinedNode::<MockNode>::AstWithSource(&wrapped));
        assert_eq!(collector.reads, vec!["directWrapped"]);
    }
}
