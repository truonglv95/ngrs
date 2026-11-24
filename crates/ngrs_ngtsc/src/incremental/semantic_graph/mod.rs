//! Semantic dependency graph for Angular incremental builds.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/incremental/semantic_graph/`.

pub mod api;
pub mod graph;
pub mod symbols;
pub mod type_parameters;
pub mod util;

pub use api::{
    SemanticReference, SemanticSymbol, SemanticSymbolRef, SemanticSymbolSet,
    get_symbol_identifier,
};
pub use graph::{SemanticDepGraph, SemanticDepGraphUpdater, SemanticDependencyResult};
pub use symbols::{
    ComponentSymbol, DirectiveSymbol, DirectiveSymbolData, InjectableSymbol, NgModuleSymbol,
    OpaqueSymbol, PipeSymbol, RemotelyScopedComponent,
};
pub use type_parameters::{
    SemanticTypeParameter, are_type_parameters_equal, extract_semantic_type_parameters,
};
pub use util::{is_array_equal, is_reference_equal, is_set_equal, is_symbol_equal};
