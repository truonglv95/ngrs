//! Directed visibility graph tracking transitive references between Angular declarations.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/entry_point/src/reference_graph.ts`.

use std::hash::Hash;

use indexmap::{IndexMap, IndexSet};

use crate::reflection::DeclarationNode;

/// Tracks directed visibility edges (`from` -> `to`) between declarations (such as exported
/// `NgModule`s or standalone directives/components and the declarations they expose to consumers).
///
/// Uses [`IndexMap`] and [`IndexSet`] so traversal and shortest/first-discovered path reporting
/// preserve deterministic insertion order matching JavaScript's `Map`/`Set`.
///
/// Mirrors `ReferenceGraph` in `@angular/compiler-cli/src/ngtsc/entry_point/src/reference_graph.ts`.
#[derive(Clone, Debug)]
pub struct ReferenceGraph<T = DeclarationNode>
where
    T: Eq + Hash + Clone,
{
    references: IndexMap<T, IndexSet<T>>,
}

impl<T> Default for ReferenceGraph<T>
where
    T: Eq + Hash + Clone,
{
    fn default() -> Self {
        Self::new()
    }
}

impl<T> ReferenceGraph<T>
where
    T: Eq + Hash + Clone,
{
    /// Creates an empty [`ReferenceGraph`].
    pub fn new() -> Self {
        Self {
            references: IndexMap::new(),
        }
    }

    /// Records a directed reference edge from `from` to `to`.
    pub fn add(&mut self, from: T, to: T) {
        self.references.entry(from).or_default().insert(to);
    }

    /// Returns the direct outgoing references recorded from `from`, if any.
    pub fn direct_references_of(&self, from: &T) -> Option<&IndexSet<T>> {
        self.references.get(from)
    }

    /// Returns `true` if the graph contains a direct edge `from` -> `to`.
    pub fn has_direct_reference(&self, from: &T, to: &T) -> bool {
        self.references
            .get(from)
            .is_some_and(|edges| edges.contains(to))
    }

    /// Returns the number of source nodes that have outgoing edges in the graph.
    #[inline]
    pub fn len(&self) -> usize {
        self.references.len()
    }

    /// Returns `true` if no edges have been recorded.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.references.is_empty()
    }

    /// Computes all declarations transitively reachable from `target` in deterministic DFS
    /// insertion order. Cycles are handled safely without infinite recursion.
    pub fn transitive_references_of(&self, target: &T) -> IndexSet<T> {
        let mut set = IndexSet::new();
        self.collect_transitive_references(&mut set, target);
        set
    }

    /// Finds a directed path `[source, ..., target]` from `source` to `target`, or `None`
    /// if `target` is not reachable from `source`.
    pub fn path_from(&self, source: &T, target: &T) -> Option<Vec<T>> {
        let mut seen = IndexSet::new();
        self.collect_path_from(source, target, &mut seen)
    }

    fn collect_path_from(
        &self,
        source: &T,
        target: &T,
        seen: &mut IndexSet<T>,
    ) -> Option<Vec<T>> {
        if source == target {
            return Some(vec![target.clone()]);
        }
        if !seen.insert(source.clone()) {
            return None;
        }

        let edges = self.references.get(source)?;
        for edge in edges {
            if let Some(partial_path) = self.collect_path_from(edge, target, seen) {
                let mut path = Vec::with_capacity(1 + partial_path.len());
                path.push(source.clone());
                path.extend(partial_path);
                return Some(path);
            }
        }

        None
    }

    fn collect_transitive_references(&self, set: &mut IndexSet<T>, decl: &T) {
        if let Some(edges) = self.references.get(decl) {
            for r in edges {
                if set.insert(r.clone()) {
                    self.collect_transitive_references(set, r);
                }
            }
        }
    }
}
