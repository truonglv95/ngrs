//! Semantic dependency graph and incremental graph updater.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/incremental/semantic_graph/src/graph.ts`.

use indexmap::{IndexMap, IndexSet};
use ngrs_compiler::output::output_ast::Expression;

use super::api::{
    SemanticReference, SemanticSymbol, SemanticSymbolRef, SemanticSymbolSet,
    get_symbol_identifier, get_symbol_path,
};
use super::symbols::OpaqueSymbol;
use crate::file_system::AbsoluteFsPath;
use crate::reflection::ClassDeclaration;

/// Result of finalizing a [`SemanticDepGraphUpdater`] at the end of the analysis/resolve phase.
///
/// Mirrors `SemanticDependencyResult` in
/// `@angular/compiler-cli/src/ngtsc/incremental/semantic_graph/src/graph.ts`.
#[derive(Debug, Clone)]
pub struct SemanticDependencyResult {
    /// Files that need to be re-emitted due to semantic dependency changes.
    pub needs_emit: IndexSet<AbsoluteFsPath>,
    /// Files for which template type-check blocks must be regenerated.
    pub needs_type_check_emit: IndexSet<AbsoluteFsPath>,
    /// Newly constructed semantic dependency graph representing the current compilation.
    pub new_graph: SemanticDepGraph,
}

/// The semantic dependency graph of a single compilation.
///
/// Mirrors `SemanticDepGraph` in
/// `@angular/compiler-cli/src/ngtsc/incremental/semantic_graph/src/graph.ts`.
#[derive(Debug, Clone, Default)]
pub struct SemanticDepGraph {
    pub files: IndexMap<AbsoluteFsPath, IndexMap<String, SemanticSymbolRef>>,
    pub symbol_by_decl: IndexMap<ClassDeclaration, SemanticSymbolRef>,
}

impl SemanticDepGraph {
    /// Creates an empty [`SemanticDepGraph`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers `symbol` in the graph by its [`ClassDeclaration`] and (if top-level) by
    /// `(path, identifier)` so it can be matched across rebuilds when its file is re-parsed.
    pub fn register_symbol(&mut self, symbol: SemanticSymbolRef) {
        if let Some(id) = symbol.identifier().map(str::to_owned) {
            self.files
                .entry(symbol.path().clone())
                .or_default()
                .insert(id, symbol.clone());
        }
        self.symbol_by_decl.insert(symbol.decl().clone(), symbol);
    }

    /// Convenience helper wrapping a concrete [`SemanticSymbol`] and registering it.
    pub fn register<S: SemanticSymbol + 'static>(&mut self, symbol: S) -> SemanticSymbolRef {
        let handle = SemanticSymbolRef::new(symbol);
        self.register_symbol(handle.clone());
        handle
    }

    /// Resolves the symbol in `self` equivalent to `symbol` from a newer compilation:
    /// 1. First looks up by exact `ClassDeclaration` (handles unchanged AST nodes and anonymous/nested symbols).
    /// 2. Falls back to `(symbol.path, symbol.identifier)` when the file was re-parsed.
    pub fn get_equivalent_symbol(&self, symbol: &dyn SemanticSymbol) -> Option<SemanticSymbolRef> {
        if let Some(found) = self.get_symbol_by_decl(symbol.decl()) {
            return Some(found);
        }
        if let Some(id) = symbol.identifier() {
            return self.get_symbol_by_name(symbol.path(), id);
        }
        None
    }

    /// Looks up a symbol by its [`ClassDeclaration`].
    pub fn get_symbol_by_decl(&self, decl: &ClassDeclaration) -> Option<SemanticSymbolRef> {
        self.symbol_by_decl.get(decl).cloned()
    }

    /// Looks up a top-level symbol by `(path, identifier)`.
    pub fn get_symbol_by_name(
        &self,
        path: &AbsoluteFsPath,
        identifier: &str,
    ) -> Option<SemanticSymbolRef> {
        self.files
            .get(path)
            .and_then(|file_map| file_map.get(identifier))
            .cloned()
    }
}

/// Builds a new [`SemanticDepGraph`] during analysis/resolve and diffs it against an optional
/// `prior_graph` to compute [`SemanticDependencyResult`].
///
/// Mirrors `SemanticDepGraphUpdater` in
/// `@angular/compiler-cli/src/ngtsc/incremental/semantic_graph/src/graph.ts`.
#[derive(Debug, Clone)]
pub struct SemanticDepGraphUpdater {
    prior_graph: Option<SemanticDepGraph>,
    new_graph: SemanticDepGraph,
    opaque_symbols: IndexMap<ClassDeclaration, SemanticSymbolRef>,
}

impl SemanticDepGraphUpdater {
    /// Creates a [`SemanticDepGraphUpdater`] seeded with `prior_graph` (or `None` on a fresh build).
    pub fn new(prior_graph: Option<SemanticDepGraph>) -> Self {
        Self {
            prior_graph,
            new_graph: SemanticDepGraph::new(),
            opaque_symbols: IndexMap::new(),
        }
    }

    /// Returns the prior compilation's [`SemanticDepGraph`], if incremental.
    #[inline]
    pub fn prior_graph(&self) -> Option<&SemanticDepGraph> {
        self.prior_graph.as_ref()
    }

    /// Returns the new [`SemanticDepGraph`] currently being populated.
    #[inline]
    pub fn new_graph(&self) -> &SemanticDepGraph {
        &self.new_graph
    }

    /// Registers `symbol` in the new semantic graph under construction.
    pub fn register_symbol(&mut self, symbol: SemanticSymbolRef) {
        self.new_graph.register_symbol(symbol);
    }

    /// Convenience helper wrapping a concrete [`SemanticSymbol`] and registering it.
    pub fn register<S: SemanticSymbol + 'static>(&mut self, symbol: S) -> SemanticSymbolRef {
        let handle = SemanticSymbolRef::new(symbol);
        self.register_symbol(handle.clone());
        handle
    }

    /// Looks up the registered [`SemanticSymbolRef`] for `decl` in the current compilation, or
    /// creates and caches an [`OpaqueSymbol`] (for external `.d.ts` declarations).
    pub fn get_symbol(&mut self, decl: ClassDeclaration) -> SemanticSymbolRef {
        if let Some(sym) = self.new_graph.get_symbol_by_decl(&decl) {
            return sym;
        }
        if let Some(id) = get_symbol_identifier(&decl) {
            let path = get_symbol_path(&decl);
            if let Some(sym) = self.new_graph.get_symbol_by_name(&path, &id) {
                return sym;
            }
        }
        if let Some(opaque) = self.opaque_symbols.get(&decl) {
            return opaque.clone();
        }
        let opaque = SemanticSymbolRef::new(OpaqueSymbol::new(decl.clone()));
        self.opaque_symbols.insert(decl, opaque.clone());
        opaque
    }

    /// Creates a [`SemanticReference`] to `decl` emitted via Output AST `expr`.
    pub fn get_semantic_reference(
        &mut self,
        decl: ClassDeclaration,
        expr: &Expression,
    ) -> SemanticReference {
        SemanticReference {
            symbol: self.get_symbol(decl),
            import_path: get_import_path(expr),
        }
    }

    /// Finalizes the new semantic graph and computes `needs_emit` and `needs_type_check_emit`
    /// relative to `prior_graph`.
    pub fn finalize(self) -> SemanticDependencyResult {
        let Some(prior_graph) = &self.prior_graph else {
            return SemanticDependencyResult {
                needs_emit: IndexSet::new(),
                needs_type_check_emit: IndexSet::new(),
                new_graph: self.new_graph,
            };
        };

        let needs_emit = determine_invalidated_files(&self.new_graph, prior_graph);
        let needs_type_check_emit =
            determine_invalidated_type_check_files(&self.new_graph, prior_graph);

        SemanticDependencyResult {
            needs_emit,
            needs_type_check_emit,
            new_graph: self.new_graph,
        }
    }
}

fn determine_invalidated_files(
    new_graph: &SemanticDepGraph,
    prior_graph: &SemanticDepGraph,
) -> IndexSet<AbsoluteFsPath> {
    let mut public_api_affected = SemanticSymbolSet::default();

    for symbol in new_graph.symbol_by_decl.values() {
        let previous = prior_graph.get_equivalent_symbol(symbol.as_symbol());
        if previous
            .as_ref()
            .is_none_or(|prev| symbol.is_public_api_affected(prev.as_symbol()))
        {
            public_api_affected.insert(symbol.clone());
        }
    }

    let mut needs_emit = IndexSet::new();
    for symbol in new_graph.symbol_by_decl.values() {
        let previous = prior_graph.get_equivalent_symbol(symbol.as_symbol());
        let affected = match previous {
            Some(prev) => symbol.is_emit_affected(prev.as_symbol(), &public_api_affected),
            None => symbol
                .is_emit_affected(symbol.as_symbol(), &public_api_affected)
                .map(|_| true),
        };
        if affected == Some(true) {
            needs_emit.insert(symbol.path().clone());
        }
    }

    needs_emit
}

fn determine_invalidated_type_check_files(
    new_graph: &SemanticDepGraph,
    prior_graph: &SemanticDepGraph,
) -> IndexSet<AbsoluteFsPath> {
    let mut type_check_api_affected = SemanticSymbolSet::default();

    for symbol in new_graph.symbol_by_decl.values() {
        let previous = prior_graph.get_equivalent_symbol(symbol.as_symbol());
        if previous
            .as_ref()
            .is_none_or(|prev| symbol.is_type_check_api_affected(prev.as_symbol()))
        {
            type_check_api_affected.insert(symbol.clone());
        }
    }

    let mut needs_type_check_emit = IndexSet::new();
    for symbol in new_graph.symbol_by_decl.values() {
        let previous = prior_graph.get_equivalent_symbol(symbol.as_symbol());
        let affected = match previous {
            Some(prev) => {
                symbol.is_type_check_block_affected(prev.as_symbol(), &type_check_api_affected)
            }
            None => symbol
                .is_type_check_block_affected(symbol.as_symbol(), &type_check_api_affected)
                .map(|_| true),
        };
        if affected == Some(true) {
            needs_type_check_emit.insert(symbol.path().clone());
        }
    }

    needs_type_check_emit
}

fn get_import_path(expr: &Expression) -> Option<String> {
    if let Expression::External(ext) = expr {
        let module_name = ext.value.module_name.as_deref().unwrap_or("null");
        let name = ext.value.name.as_deref().unwrap_or("null");
        Some(format!("{module_name}${name}"))
    } else {
        None
    }
}
