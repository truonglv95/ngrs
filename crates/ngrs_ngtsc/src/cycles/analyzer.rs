//! Cycle detection and synthetic import recording (`Cycle`, `CycleHandlingStrategy`, and
//! `CycleAnalyzer`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/cycles/src/analyzer.ts`.

use std::cell::RefCell;
use std::rc::Rc;

use rustc_hash::FxHashMap;
use tsrs_ast::SourceFile;
use tsrs_core::P;

use super::imports::ImportGraph;

/// Action to take when an import cycle is detected during compilation.
///
/// Mirrors `CycleHandlingStrategy` in `@angular/compiler-cli/src/ngtsc/cycles/src/analyzer.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CycleHandlingStrategy {
    /// Add remote scoping code (`ɵɵsetNgModuleScope`) on the `NgModule` to avoid creating a cycle.
    #[default]
    UseRemoteScoping,
    /// Fail the compilation with a diagnostic error.
    Error,
}

/// Represents an import cycle that would be created by adding an import edge `from -> to`.
///
/// Mirrors `Cycle` in `@angular/compiler-cli/src/ngtsc/cycles/src/analyzer.ts`.
#[derive(Clone)]
pub struct Cycle<'a> {
    import_graph: Rc<ImportGraph<'a>>,
    pub from: P<SourceFile>,
    pub to: P<SourceFile>,
}

impl std::fmt::Debug for Cycle<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cycle")
            .field("from", &self.from.file_name())
            .field("to", &self.to.file_name())
            .finish()
    }
}

impl<'a> Cycle<'a> {
    /// Creates a new [`Cycle`] between `from` and `to`.
    pub fn new(import_graph: Rc<ImportGraph<'a>>, from: P<SourceFile>, to: P<SourceFile>) -> Self {
        Self {
            import_graph,
            from,
            to,
        }
    }

    /// Computes the sequence of [`SourceFile`]s illustrating the cyclic path `[from, to, ..., from]`.
    pub fn get_path(&self) -> Vec<P<SourceFile>> {
        let tail = self
            .import_graph
            .find_path(self.to, self.from)
            .expect("Cycle is only constructed when a path from `to` to `from` exists");
        let mut path = Vec::with_capacity(1 + tail.len());
        path.push(self.from);
        path.extend(tail);
        path
    }
}

struct CycleResults {
    from: P<SourceFile>,
    /// Cached reachability of `self.from` from each visited `SourceFile` (`true` = cyclic,
    /// `false` = acyclic).
    states: FxHashMap<P<SourceFile>, bool>,
}

impl CycleResults {
    fn new(from: P<SourceFile>) -> Self {
        Self {
            from,
            states: FxHashMap::default(),
        }
    }

    fn would_be_cyclic(&mut self, sf: P<SourceFile>, import_graph: &ImportGraph<'_>) -> bool {
        if let Some(&cached) = self.states.get(&sf) {
            return cached;
        }

        if sf == self.from {
            return true;
        }

        // Tentatively mark `sf` acyclic before recursing so pre-existing cycles in the program do
        // not cause infinite recursion.
        self.states.insert(sf, false);

        for imported in import_graph.imports_of(sf) {
            if self.would_be_cyclic(imported, import_graph) {
                self.states.insert(sf, true);
                return true;
            }
        }

        false
    }
}

/// Analyzes a TypeScript [`Program`](tsrs_compiler::Program)'s [`ImportGraph`] for import cycles
/// that would be introduced by Angular's generated imports.
///
/// Mirrors `CycleAnalyzer` in `@angular/compiler-cli/src/ngtsc/cycles/src/analyzer.ts`.
pub struct CycleAnalyzer<'a> {
    import_graph: Rc<ImportGraph<'a>>,
    cached_results: RefCell<Option<CycleResults>>,
}

impl<'a> CycleAnalyzer<'a> {
    /// Creates a [`CycleAnalyzer`] owning `import_graph`.
    pub fn new(import_graph: ImportGraph<'a>) -> Self {
        Self::from_shared(Rc::new(import_graph))
    }

    /// Creates a [`CycleAnalyzer`] sharing an `Rc<ImportGraph>`.
    pub fn from_shared(import_graph: Rc<ImportGraph<'a>>) -> Self {
        Self {
            import_graph,
            cached_results: RefCell::new(None),
        }
    }

    /// Returns a reference to the underlying [`ImportGraph`].
    #[inline]
    pub fn import_graph(&self) -> &ImportGraph<'a> {
        &self.import_graph
    }

    /// Checks whether adding an import from `from` to `to` would create a cycle in the program,
    /// returning `Some(Cycle)` if `to` already transitively imports `from`, or `None` otherwise.
    pub fn would_create_cycle(&self, from: P<SourceFile>, to: P<SourceFile>) -> Option<Cycle<'a>> {
        let mut cache_guard = self.cached_results.borrow_mut();
        if cache_guard.as_ref().is_none_or(|c| c.from != from) {
            *cache_guard = Some(CycleResults::new(from));
        }

        let results = cache_guard.as_mut().expect("initialized above");
        if results.would_be_cyclic(to, &self.import_graph) {
            Some(Cycle::new(Rc::clone(&self.import_graph), from, to))
        } else {
            None
        }
    }

    /// Records a synthetic import from `from` to `to` in the underlying [`ImportGraph`] and
    /// invalidates cached cycle results.
    pub fn record_synthetic_import(&self, from: P<SourceFile>, to: P<SourceFile>) {
        *self.cached_results.borrow_mut() = None;
        self.import_graph.add_synthetic_import(from, to);
    }
}
