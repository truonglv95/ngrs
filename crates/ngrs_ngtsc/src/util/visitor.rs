//! AST visitor and statement-insertion transformer helpers for `ngtsc`.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/util/src/visitor.ts`.

use std::cell::RefCell;
use std::rc::Rc;

use rustc_hash::FxHashMap;
use tsrs_ast::{
    Node, NodeFactory, NodeVisitorHooks, SourceFile, is_block, is_class_declaration,
    is_source_file, new_node_visitor,
};
use tsrs_core::P;
use tsrs_printer::EmitContext;

/// Result of visiting a statement/declaration in a list, allowing additional statements to be
/// spliced immediately before and/or after the visited node in its enclosing block or source file.
///
/// Mirrors `VisitListEntryResult` in `@angular/compiler-cli/src/ngtsc/util/src/visitor.ts`.
#[derive(Debug, Clone)]
pub struct VisitListEntryResult {
    pub node: P<Node>,
    pub before: Vec<P<Node>>,
    pub after: Vec<P<Node>>,
}

impl VisitListEntryResult {
    /// Returns `node` with no prepended or appended sibling statements.
    #[inline]
    pub fn unchanged(node: P<Node>) -> Self {
        Self {
            node,
            before: Vec::new(),
            after: Vec::new(),
        }
    }

    /// Returns `node` with statements to insert immediately before it.
    pub fn with_before(node: P<Node>, before: Vec<P<Node>>) -> Self {
        Self {
            node,
            before,
            after: Vec::new(),
        }
    }

    /// Returns `node` with statements to insert immediately after it.
    pub fn with_after(node: P<Node>, after: Vec<P<Node>>) -> Self {
        Self {
            node,
            before: Vec::new(),
            after,
        }
    }

    /// Returns `node` with statements to insert both before and after it.
    pub fn with_before_and_after(
        node: P<Node>,
        before: Vec<P<Node>>,
        after: Vec<P<Node>>,
    ) -> Self {
        Self {
            node,
            before,
            after,
        }
    }
}

/// Trait for `ngtsc` AST transformers that visit class declarations and optionally splice sibling
/// statements before or after them in enclosing `Block` / `SourceFile` statement lists.
///
/// Mirrors abstract class `Visitor` in `@angular/compiler-cli/src/ngtsc/util/src/visitor.ts`.
pub trait Visitor {
    /// Visits a `ClassDeclaration` after its children have been visited.
    fn visit_class_declaration(
        &mut self,
        node: P<Node>,
        factory: &NodeFactory,
    ) -> VisitListEntryResult;

    /// Visits any non-`ClassDeclaration` node after its children have been visited.
    fn visit_other_node(&mut self, node: P<Node>, _factory: &NodeFactory) -> P<Node> {
        node
    }
}

impl<T: Visitor + ?Sized> Visitor for &mut T {
    fn visit_class_declaration(
        &mut self,
        node: P<Node>,
        factory: &NodeFactory,
    ) -> VisitListEntryResult {
        (**self).visit_class_declaration(node, factory)
    }

    fn visit_other_node(&mut self, node: P<Node>, factory: &NodeFactory) -> P<Node> {
        (**self).visit_other_node(node, factory)
    }
}

struct VisitorState<'a> {
    visitor: &'a mut (dyn Visitor + 'a),
    before: FxHashMap<P<Node>, Vec<P<Node>>>,
    after: FxHashMap<P<Node>, Vec<P<Node>>>,
}

impl VisitorState<'_> {
    fn post_visit_node(&mut self, node: P<Node>, factory: &NodeFactory) -> P<Node> {
        let mut visited_node = if is_class_declaration(node) {
            let result = self.visitor.visit_class_declaration(node, factory);
            if !result.before.is_empty() {
                self.before.insert(result.node, result.before);
            }
            if !result.after.is_empty() {
                self.after.insert(result.node, result.after);
            }
            result.node
        } else {
            self.visitor.visit_other_node(node, factory)
        };

        if is_block(visited_node) || is_source_file(visited_node) {
            visited_node = self.maybe_process_statements(visited_node, factory);
        }

        visited_node
    }

    fn maybe_process_statements(&mut self, node: P<Node>, factory: &NodeFactory) -> P<Node> {
        let statements = node.statements();
        if statements
            .iter()
            .all(|stmt| !self.before.contains_key(stmt) && !self.after.contains_key(stmt))
        {
            return node;
        }

        let mut new_statements = Vec::with_capacity(statements.len() + 2);
        for &stmt in statements {
            if let Some(before_stmts) = self.before.remove(&stmt) {
                new_statements.extend(before_stmts);
            }
            new_statements.push(stmt);
            if let Some(after_stmts) = self.after.remove(&stmt) {
                new_statements.extend(after_stmts);
            }
        }

        let old_list = node.statement_list().expect("block or source file has statements");
        if old_list.has_trailing_comma()
            && let Some(&last) = new_statements.last()
        {
            last.mark_trailing_comma();
        }
        let statements_list = factory.new_node_list(new_statements);

        if is_block(node) {
            factory.update_block(node, statements_list, node.as_block().multi_line())
        } else {
            let sf = node.as_source_file();
            factory.update_source_file(node, statements_list, sf.end_of_file_token)
        }
    }
}

/// Visits `node` bottom-up with `visitor` using `factory`, splicing any `before`/`after` statements
/// recorded by [`Visitor::visit_class_declaration`] into enclosing `Block` or `SourceFile` nodes.
pub fn visit<V: Visitor>(
    node: P<Node>,
    visitor: &mut V,
    factory: &NodeFactory,
) -> P<Node> {
    visit_dyn(node, visitor, factory)
}

fn visit_dyn<'a>(
    node: P<Node>,
    visitor: &'a mut (dyn Visitor + 'a),
    factory: &NodeFactory,
) -> P<Node> {
    // SAFETY: `state_static` does not escape this function; every borrow of `RefCell` occurs
    // strictly after `ts_visitor.visit_each_child` completes, never across re-entrant child
    // traversal, and both `node_visitor` and `state_static` are dropped before returning.
    let visitor_static: &'static mut (dyn Visitor + 'static) =
        unsafe { std::mem::transmute(visitor) };
    let state_static = Rc::new(RefCell::new(VisitorState {
        visitor: visitor_static,
        before: FxHashMap::default(),
        after: FxHashMap::default(),
    }));

    let factory_clone = factory.clone();
    let cb_state = Rc::clone(&state_static);
    let visit_fn: tsrs_ast::VisitFn = Rc::new(move |ts_visitor, current| {
        let children_visited = ts_visitor.visit_each_child(Some(current))?;
        let transformed = cb_state
            .borrow_mut()
            .post_visit_node(children_visited, &factory_clone);
        Some(transformed)
    });

    let mut node_visitor =
        new_node_visitor(Some(visit_fn), Some(factory.clone()), NodeVisitorHooks::default());
    let result = node_visitor
        .visit_node(Some(node))
        .expect("Visitor always produces a node");
    drop(node_visitor);
    drop(state_static);
    result
}

/// Visits a [`SourceFile`] with `visitor` using `factory` and returns the transformed [`SourceFile`].
pub fn visit_source_file<V: Visitor>(
    sf: P<SourceFile>,
    visitor: &mut V,
    factory: &NodeFactory,
) -> P<SourceFile> {
    visit(sf.as_node(), visitor, factory).as_source_file_p()
}

/// Visits `node` with `visitor` using an [`EmitContext`]'s factory and hooks.
pub fn visit_with_emit_context<V: Visitor>(
    node: P<Node>,
    visitor: &mut V,
    emit_context: P<EmitContext>,
) -> P<Node> {
    visit_with_emit_context_dyn(node, visitor, emit_context)
}

fn visit_with_emit_context_dyn<'a>(
    node: P<Node>,
    visitor: &'a mut (dyn Visitor + 'a),
    emit_context: P<EmitContext>,
) -> P<Node> {
    let ast_factory = emit_context.factory.as_node_factory().clone();
    // SAFETY: `node_visitor` and `state_static` are dropped before returning from this function.
    let visitor_static: &'static mut (dyn Visitor + 'static) =
        unsafe { std::mem::transmute(visitor) };
    let state_static = Rc::new(RefCell::new(VisitorState {
        visitor: visitor_static,
        before: FxHashMap::default(),
        after: FxHashMap::default(),
    }));

    let factory_for_cb = ast_factory.clone();
    let cb_state = Rc::clone(&state_static);
    let visit_fn: tsrs_ast::VisitFn = Rc::new(move |ts_visitor, current| {
        let children_visited = ts_visitor.visit_each_child(Some(current))?;
        let transformed = cb_state
            .borrow_mut()
            .post_visit_node(children_visited, &factory_for_cb);
        Some(transformed)
    });

    let mut node_visitor = emit_context.new_node_visitor(visit_fn);
    let result = node_visitor
        .visit_node(Some(node))
        .expect("Visitor always produces a node");
    drop(node_visitor);
    drop(state_static);
    result
}

/// Read-only recursive AST walker trait for `ngtsc` analysis passes.
pub trait AstReadVisitor {
    /// Called for each visited node. Return `true` to stop descending into `node`'s children,
    /// or `false` to continue visiting descendants.
    fn visit_node(&mut self, node: P<Node>) -> bool;
}

/// Walks `root` depth-first in pre-order with `visitor`.
pub fn walk_ast<V: AstReadVisitor + ?Sized>(root: P<Node>, visitor: &mut V) {
    if visitor.visit_node(root) {
        return;
    }
    root.for_each_child(&mut |child| {
        walk_ast(child, visitor);
        false
    });
}
