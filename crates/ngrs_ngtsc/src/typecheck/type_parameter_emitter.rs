//! Transplanting generic `TypeParameterDeclaration`s into out-of-line TCBs (`TypeParameterEmitter`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/src/type_parameter_emitter.ts`.

use tsrs_ast::{
    Node, NodeFactory, get_source_file_of_node, is_identifier, is_qualified_name,
    is_type_reference_node,
};
use tsrs_core::P;

use crate::imports::{OwningModule, Reference};
use crate::reflection::{ReflectionHost, ViaModule};
use crate::translator::{TypeEmitter, can_emit_type};

#[allow(clippy::large_enum_variant)]
enum ResolvedTypeRef {
    Reference(Reference<P<Node>>),
    LocalTypeParam(P<Node>),
}

/// Checks whether generic `TypeParameterDeclaration`s on a component or directive can be safely
/// emitted into a `.ngtypecheck.ts` shim, and rewrites their constraint/default `TypeNode`s.
///
/// Mirrors `TypeParameterEmitter` in
/// `@angular/compiler-cli/src/ngtsc/typecheck/src/type_parameter_emitter.ts`.
pub struct TypeParameterEmitter<'a> {
    type_parameters: Option<&'a [P<Node>]>,
    reflector: &'a dyn ReflectionHost,
}

impl<'a> TypeParameterEmitter<'a> {
    /// Creates a new [`TypeParameterEmitter`].
    pub fn new(type_parameters: Option<&'a [P<Node>]>, reflector: &'a dyn ReflectionHost) -> Self {
        Self {
            type_parameters,
            reflector,
        }
    }

    /// Extracts the `TypeParameterDeclaration` slice from a `ClassDeclaration` AST node, if any.
    pub fn from_class_node(class_node: P<Node>, reflector: &'a dyn ReflectionHost) -> Self {
        let params = class_node.type_parameter_list().map(|l| l.nodes());
        Self::new(params, reflector)
    }

    /// Returns `true` if all constraints and default types on `self.type_parameters` can be
    /// emitted using `can_emit_reference`.
    pub fn can_emit(&self, mut can_emit_reference: impl FnMut(&Reference<P<Node>>) -> bool) -> bool {
        let Some(type_params) = self.type_parameters else {
            return true;
        };

        type_params.iter().copied().all(|tp| {
            let data = tp.as_type_parameter_declaration();
            self.can_emit_type_node(data.constraint(), &mut can_emit_reference)
                && self.can_emit_type_node(data.default_type(), &mut can_emit_reference)
        })
    }

    fn can_emit_type_node(
        &self,
        type_node: Option<P<Node>>,
        can_emit_reference: &mut impl FnMut(&Reference<P<Node>>) -> bool,
    ) -> bool {
        let Some(type_node) = type_node else {
            return true;
        };

        can_emit_type(type_node, |type_ref| match self.resolve_type_reference(type_ref) {
            None => false,
            Some(ResolvedTypeRef::Reference(r)) => can_emit_reference(&r),
            Some(ResolvedTypeRef::LocalTypeParam(_)) => true,
        })
    }

    /// Emits rewritten `TypeParameterDeclaration`s using `emit_reference` to translate external
    /// `Reference`s into `TypeReferenceNode`s.
    pub fn emit(
        &self,
        mut emit_reference: impl FnMut(&Reference<P<Node>>) -> Option<P<Node>>,
    ) -> Option<Vec<P<Node>>> {
        let type_params = self.type_parameters?;
        let factory = NodeFactory::default();
        let mut emitter = TypeEmitter::new(|type_ref| {
            self.translate_type_reference(type_ref, &mut emit_reference)
        });

        let emitted = type_params
            .iter()
            .copied()
            .map(|tp| {
                let data = tp.as_type_parameter_declaration();
                let constraint = data.constraint().map(|c| emitter.emit_type(c));
                let default_type = data.default_type().map(|d| emitter.emit_type(d));
                let detached_name = if let Some(ident) = tp.name()
                    && is_identifier(ident)
                {
                    factory.new_identifier(factory.alloc_text(ident.text()))
                } else {
                    data.name()
                };
                factory.update_type_parameter_declaration(
                    tp,
                    data.modifiers(),
                    detached_name,
                    constraint,
                    data.expression(),
                    default_type,
                )
            })
            .collect();

        Some(emitted)
    }

    fn resolve_type_reference(&self, type_ref: P<Node>) -> Option<ResolvedTypeRef> {
        let type_name = type_ref.as_type_reference_node().type_name();
        let target = if is_identifier(type_name) {
            type_name
        } else if is_qualified_name(type_name) {
            type_name.as_qualified_name().right()
        } else {
            return None;
        };

        let decl = self.reflector.get_declaration_of_identifier(target)?;
        let decl_node = decl.node;

        if self.is_local_type_parameter(decl_node) {
            return Some(ResolvedTypeRef::LocalTypeParam(type_ref));
        }

        let reference = match decl.via_module {
            Some(ViaModule::Ambient) => Reference::ambient(decl_node),
            Some(ViaModule::Module(specifier)) => {
                let resolution_context = get_source_file_of_node(type_ref)
                    .map_or_else(String::new, |sf| sf.file_name().to_owned());
                Reference::with_owning_module(
                    decl_node,
                    Some(OwningModule::new(specifier, resolution_context)),
                )
            }
            None => Reference::new(decl_node),
        };

        Some(ResolvedTypeRef::Reference(reference))
    }

    fn translate_type_reference(
        &self,
        type_ref: P<Node>,
        emit_reference: &mut impl FnMut(&Reference<P<Node>>) -> Option<P<Node>>,
    ) -> Option<P<Node>> {
        match self.resolve_type_reference(type_ref)? {
            ResolvedTypeRef::LocalTypeParam(local) => Some(local),
            ResolvedTypeRef::Reference(ref_) => {
                let type_node = emit_reference(&ref_)?;
                assert!(
                    is_type_reference_node(type_node),
                    "Expected TypeReferenceNode for emitted reference, got {:?}",
                    type_node.kind()
                );
                Some(type_node)
            }
        }
    }

    fn is_local_type_parameter(&self, decl: P<Node>) -> bool {
        self.type_parameters
            .is_some_and(|params| params.contains(&decl))
    }
}
