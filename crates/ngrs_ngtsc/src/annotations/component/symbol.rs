//! Incremental semantic symbol for Angular `@Component` declarations (`ComponentSymbol`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/component/src/symbol.ts`.
//!
//! Re-exports [`crate::incremental::semantic_graph::symbols::ComponentSymbol`] so the incremental
//! semantic dependency graph and [`super::ComponentDecoratorHandler`] share the exact same type.

pub use crate::incremental::semantic_graph::{
    ComponentSymbol, DirectiveSymbol, DirectiveSymbolData, SemanticReference, SemanticSymbol,
    SemanticSymbolRef, SemanticTypeParameter, extract_semantic_type_parameters,
};
