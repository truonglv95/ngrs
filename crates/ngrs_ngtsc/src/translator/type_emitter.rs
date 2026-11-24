//! Transplanting TypeScript `TypeNode`s across files (`can_emit_type` and `TypeEmitter`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/translator/src/type_emitter.ts`.

use std::cell::RefCell;
use std::rc::Rc;

use tsrs_ast::{
    Node, NodeFactory, NodeVisitor, NodeVisitorHooks, TokenFlags, get_source_file_of_node,
    is_big_int_literal, is_identifier, is_import_type_node, is_literal_expression,
    is_no_substitution_template_literal, is_numeric_literal, is_qualified_name,
    is_regular_expression_literal, is_string_literal, is_type_node, is_type_reference_node,
    new_node_visitor,
};
use tsrs_core::{P, TextRange};

/// Callback translating a `TypeReferenceNode` from its origin source file into a `TypeReferenceNode`
/// valid in the target `.d.ts` file, or `None` if the reference cannot be emitted.
pub type TypeReferenceTranslator<'a> = dyn FnMut(P<Node>) -> Option<P<Node>> + 'a;

/// Determines whether `type_node` can be safely emitted into a different `.d.ts` location.
///
/// Returns `false` if any nested `ImportTypeNode` (`import('...')`) is encountered or if `can_emit`
/// returns `false` for any nested `TypeReferenceNode`.
///
/// Mirrors `canEmitType` in `@angular/compiler-cli/src/ngtsc/translator/src/type_emitter.ts`.
pub fn can_emit_type<F>(type_node: P<Node>, mut can_emit: F) -> bool
where
    F: FnMut(P<Node>) -> bool,
{
    can_emit_type_worker(type_node, &mut can_emit)
}

fn can_emit_type_worker<F>(node: P<Node>, can_emit: &mut F) -> bool
where
    F: FnMut(P<Node>) -> bool,
{
    if is_import_type_node(node) {
        return false;
    }

    if is_type_reference_node(node) {
        if !can_emit(node) {
            return false;
        }
        if let Some(type_args) = node.as_type_reference_node().type_arguments() {
            return type_args
                .nodes()
                .iter()
                .all(|&arg| can_emit_type_worker(arg, can_emit));
        }
        return true;
    }

    let has_ineligible = node.for_each_child(&mut |child| !can_emit_type_worker(child, can_emit));
    !has_ineligible
}

/// Synthesizes a detached copy of an entity name (`Identifier` or `QualifiedName`) so it carries
/// no foreign `SourceFile` parent pointer when emitted into another file.
pub(crate) fn detach_entity_name(factory: &NodeFactory, entity_name: P<Node>) -> P<Node> {
    if is_identifier(entity_name) {
        if get_source_file_of_node(entity_name).is_some() {
            factory.new_identifier(factory.alloc_text(entity_name.text()))
        } else {
            entity_name
        }
    } else if is_qualified_name(entity_name) {
        let qn = entity_name.as_qualified_name();
        let left = detach_entity_name(factory, qn.left());
        let right = detach_entity_name(factory, qn.right());
        if left != qn.left() || right != qn.right() || get_source_file_of_node(entity_name).is_some()
        {
            factory.new_qualified_name(left, right)
        } else {
            entity_name
        }
    } else {
        entity_name
    }
}

/// Synthesizes a detached literal node (`TextRange::synthetic()`) from `node` so `tsrs_printer`
/// never slices literal text out of the wrong `SourceFile`.
pub(crate) fn clone_synthesized_literal(factory: &NodeFactory, node: P<Node>) -> P<Node> {
    let clone = if is_string_literal(node) {
        let flags = node.as_string_literal().token_flags();
        factory.new_string_literal(factory.alloc_text(node.text()), flags)
    } else if is_numeric_literal(node) {
        factory.new_numeric_literal(factory.alloc_text(node.text()), TokenFlags::None)
    } else if is_big_int_literal(node) {
        factory.new_big_int_literal(factory.alloc_text(node.text()), TokenFlags::None)
    } else if is_no_substitution_template_literal(node) {
        factory.new_no_substitution_template_literal(
            factory.alloc_text(node.text()),
            TokenFlags::None,
        )
    } else if is_regular_expression_literal(node) {
        factory.new_regular_expression_literal(factory.alloc_text(node.text()), TokenFlags::None)
    } else {
        panic!("Unsupported literal kind {:?}", node.kind());
    };
    clone.set_loc(TextRange::synthetic());
    clone
}

/// Rewrites a `tsrs_ast` `TypeNode` (`P<Node>`) from an origin file into a `TypeNode` valid in a
/// target `.d.ts` context by translating `TypeReferenceNode`s and detaching literals/identifiers
/// from the origin `SourceFile`.
///
/// Mirrors `TypeEmitter` in `@angular/compiler-cli/src/ngtsc/translator/src/type_emitter.ts`.
pub struct TypeEmitter<'a> {
    translator: Box<TypeReferenceTranslator<'a>>,
    factory: NodeFactory,
}

impl<'a> TypeEmitter<'a> {
    /// Creates a new [`TypeEmitter`] with a default [`NodeFactory`].
    pub fn new(translator: impl FnMut(P<Node>) -> Option<P<Node>> + 'a) -> Self {
        Self::with_factory(translator, NodeFactory::default())
    }

    /// Creates a new [`TypeEmitter`] using `factory`.
    pub fn with_factory(
        translator: impl FnMut(P<Node>) -> Option<P<Node>> + 'a,
        factory: NodeFactory,
    ) -> Self {
        Self {
            translator: Box::new(translator),
            factory,
        }
    }

    /// Emits `type_node` into the target `.d.ts` context.
    pub fn emit_type(&mut self, type_node: P<Node>) -> P<Node> {
        // Wrap `self` access in a temporary RefCell so `tsrs_ast::NodeVisitor` (`Rc<dyn Fn>`)
        // can invoke `&mut self` re-entrantly when visiting child nodes!
        // SAFETY: `visitor` does not escape `emit_type_inner` and is dropped before returning.
        self.emit_node(type_node)
    }

    fn emit_node(&mut self, node: P<Node>) -> P<Node> {
        assert!(!is_import_type_node(node), "Unable to emit import type");

        if is_type_reference_node(node) {
            return self.emit_type_reference(node);
        }

        if is_literal_expression(node) || is_regular_expression_literal(node) {
            return clone_synthesized_literal(&self.factory, node);
        }

        if is_identifier(node) && get_source_file_of_node(node).is_some() {
            return self
                .factory
                .new_identifier(self.factory.alloc_text(node.text()));
        }

        let factory = self.factory.clone();
        let self_addr = std::ptr::from_mut::<Self>(self) as usize;
        let in_call = Rc::new(RefCell::new(()));
        let mut visitor: NodeVisitor = new_node_visitor(
            Some(Rc::new(move |_v, child| {
                let _guard = in_call.borrow_mut();
                // SAFETY: `visitor` only runs synchronously inside `node.visit_each_child` below,
                // `TypeEmitter` layout is independent of `'a`, and `in_call` enforces exclusivity.
                let this = unsafe { &mut *(self_addr as *mut TypeEmitter<'static>) };
                Some(this.emit_node(child))
            })),
            Some(factory.clone()),
            NodeVisitorHooks::default(),
        );

        let updated = node.visit_each_child(&mut visitor);
        assert!(
            !is_type_node(node) || is_type_node(updated),
            "Expected emitted node to remain a TypeNode, got {:?}",
            updated.kind()
        );
        updated
    }

    fn emit_type_reference(&mut self, type_ref: P<Node>) -> P<Node> {
        let translated = (self.translator)(type_ref)
            .unwrap_or_else(|| panic!("Unable to emit an unresolved reference"));
        assert!(
            is_type_reference_node(translated),
            "TypeReferenceTranslator must return a TypeReferenceNode, got {:?}",
            translated.kind()
        );

        let type_name = detach_entity_name(
            &self.factory,
            translated.as_type_reference_node().type_name(),
        );
        let type_arguments = type_ref
            .as_type_reference_node()
            .type_arguments()
            .map(|args| {
                let emitted_args: Vec<P<Node>> =
                    args.nodes().iter().map(|&arg| self.emit_node(arg)).collect();
                self.factory.new_node_list(emitted_args)
            });

        self.factory.new_type_reference_node(type_name, type_arguments)
    }
}
