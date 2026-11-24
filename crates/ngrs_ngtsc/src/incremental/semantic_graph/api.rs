//! Core semantic symbol trait, handle, and reference types.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/incremental/semantic_graph/src/api.ts`.

use std::any::Any;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use rustc_hash::FxHashSet;
use tsrs_ast::{get_source_file_of_node, is_source_file};

use super::symbols::DirectiveSymbolData;
use crate::file_system::AbsoluteFsPath;
use crate::incremental::api::{path_str_to_abs_path, source_file_to_abs_path};
use crate::reflection::ClassDeclaration;

/// Set of [`SemanticSymbolRef`] handles keyed by pointer identity (mirroring JS `Set<SemanticSymbol>`).
pub type SemanticSymbolSet = FxHashSet<SemanticSymbolRef>;

/// Computes the file-local unique identifier for `decl` if it is a top-level declaration in a
/// `SourceFile`, or `None` if nested inside a function/method/namespace block.
///
/// Mirrors `getSymbolIdentifier` in `@angular/compiler-cli/src/ngtsc/incremental/semantic_graph/src/api.ts`.
pub fn get_symbol_identifier(decl: &ClassDeclaration) -> Option<String> {
    let parent = decl.node.parent()?;
    if is_source_file(parent) {
        return Some(decl.name.clone());
    }
    None
}

/// Computes the [`AbsoluteFsPath`] of the file declaring `decl`.
pub fn get_symbol_path(decl: &ClassDeclaration) -> AbsoluteFsPath {
    if let Some(sf) = get_source_file_of_node(decl.node) {
        source_file_to_abs_path(&sf)
    } else {
        path_str_to_abs_path(&decl.source_file_path)
    }
}

/// Represents a symbol recognizable across incremental rebuilds so its captured metadata can be
/// compared against the prior compilation to determine public API, emit, and type-check block
/// invalidation.
///
/// Mirrors abstract class `SemanticSymbol` in
/// `@angular/compiler-cli/src/ngtsc/incremental/semantic_graph/src/api.ts`.
pub trait SemanticSymbol: Any + fmt::Debug + Send + Sync {
    /// Upcasts `self` to `&dyn Any` for downcasting to concrete symbol types.
    fn as_any(&self) -> &dyn Any;

    /// The class declaration for this symbol.
    fn decl(&self) -> &ClassDeclaration;

    /// The path of the file that declares this symbol.
    fn path(&self) -> &AbsoluteFsPath;

    /// File-local identifier of this symbol (typically top-level class name), or `None` if it
    /// cannot be recognized across rebuilds when its AST node changes.
    fn identifier(&self) -> Option<&str>;

    /// Determines whether a change to *this* symbol affects its public API and therefore requires
    /// downstream symbols referencing it to be re-emitted.
    fn is_public_api_affected(&self, previous_symbol: &dyn SemanticSymbol) -> bool;

    /// Determines whether a change to *other* symbols (`public_api_affected`) or local scope
    /// changes should cause *this* symbol's file to be re-emitted.
    ///
    /// Returns `None` when emit invalidation is not tracked on this symbol kind (mirroring
    /// `symbol.isEmitAffected === undefined` in TypeScript).
    fn is_emit_affected(
        &self,
        _previous_symbol: &dyn SemanticSymbol,
        _public_api_affected: &SemanticSymbolSet,
    ) -> Option<bool> {
        None
    }

    /// Determines whether a change to *this* symbol affects template type-check blocks of
    /// components using it.
    fn is_type_check_api_affected(&self, previous_symbol: &dyn SemanticSymbol) -> bool;

    /// Determines whether a change to *other* symbols (`type_check_api_affected`) should cause
    /// *this* symbol's template type-check block to be regenerated.
    ///
    /// Returns `None` when TCB invalidation is not tracked on this symbol kind (mirroring
    /// `symbol.isTypeCheckBlockAffected === undefined` in TypeScript).
    fn is_type_check_block_affected(
        &self,
        _previous_symbol: &dyn SemanticSymbol,
        _type_check_api_affected: &SemanticSymbolSet,
    ) -> Option<bool> {
        None
    }

    /// Shared directive/component metadata if this symbol is a `DirectiveSymbol` or
    /// `ComponentSymbol` (enabling `@Directive` <-> `@Component` comparison without breaking
    /// public API, matching Angular's `previousSymbol instanceof DirectiveSymbol`).
    fn as_directive_data(&self) -> Option<&DirectiveSymbolData> {
        None
    }

    /// Base class semantic symbol for directive/component inheritance chain TCB checks.
    fn base_class(&self) -> Option<SemanticSymbolRef> {
        None
    }
}

/// Reference-counted handle to a [`SemanticSymbol`] with pointer-identity `Eq` and `Hash`
/// semantics (matching JavaScript's object reference identity in `Set<SemanticSymbol>`).
#[derive(Clone)]
pub struct SemanticSymbolRef(Arc<dyn SemanticSymbol>);

impl SemanticSymbolRef {
    /// Wraps a concrete [`SemanticSymbol`] in a [`SemanticSymbolRef`].
    pub fn new<S: SemanticSymbol + 'static>(symbol: S) -> Self {
        Self(Arc::new(symbol))
    }

    /// Wraps an existing `Arc<dyn SemanticSymbol>`.
    pub fn from_arc(arc: Arc<dyn SemanticSymbol>) -> Self {
        Self(arc)
    }

    /// Borrows the underlying trait object.
    #[inline]
    pub fn as_symbol(&self) -> &dyn SemanticSymbol {
        &*self.0
    }

    /// Attempts to downcast to a concrete [`SemanticSymbol`] implementation `S`.
    #[inline]
    pub fn downcast_ref<S: SemanticSymbol + 'static>(&self) -> Option<&S> {
        self.0.as_any().downcast_ref::<S>()
    }

    /// Returns the raw pointer address for identity comparison.
    #[inline]
    pub fn ptr_id(&self) -> usize {
        Arc::as_ptr(&self.0).cast::<()>() as usize
    }
}

impl std::ops::Deref for SemanticSymbolRef {
    type Target = dyn SemanticSymbol;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &*self.0
    }
}

impl fmt::Debug for SemanticSymbolRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&*self.0, f)
    }
}

impl PartialEq for SemanticSymbolRef {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for SemanticSymbolRef {}

impl Hash for SemanticSymbolRef {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.ptr_id().hash(state);
    }
}

/// Represents a reference to a [`SemanticSymbol`] emitted into a source file, capturing both
/// the target symbol and the import path (`"<moduleName>$<name>"` or `None` for local references).
///
/// Mirrors `SemanticReference` in
/// `@angular/compiler-cli/src/ngtsc/incremental/semantic_graph/src/api.ts`.
#[derive(Debug, Clone)]
pub struct SemanticReference {
    pub symbol: SemanticSymbolRef,
    pub import_path: Option<String>,
}

impl SemanticReference {
    /// Creates a new [`SemanticReference`].
    pub fn new(symbol: SemanticSymbolRef, import_path: Option<String>) -> Self {
        Self {
            symbol,
            import_path,
        }
    }

    /// Creates a local (same-file or relative non-external) [`SemanticReference`].
    pub fn local(symbol: SemanticSymbolRef) -> Self {
        Self {
            symbol,
            import_path: None,
        }
    }
}
