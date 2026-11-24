//! File and resource dependency graph tracking physical -> logical file invalidation.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/incremental/src/dependency_tracking.ts`.

use std::sync::RwLock;

use indexmap::{IndexMap, IndexSet};
use tsrs_ast::SourceFile;
use tsrs_core::P;

use super::api::{DependencyTracker, SourceFileKey, source_file_to_abs_path};
use crate::file_system::AbsoluteFsPath;
use crate::partial_evaluator::DependencyTracker as EvaluatorDependencyTracker;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct FileNode {
    depends_on: IndexSet<AbsoluteFsPath>,
    uses_resources: IndexSet<AbsoluteFsPath>,
    failed_analysis: bool,
}

/// Implementation of the [`DependencyTracker`] dependency graph API.
///
/// Determines whether a given file has "logically" changed given the set of physical changes
/// (direct edits/deletions to `.ts` files or external template/style resources on disk):
/// 1. The file itself has physically changed (or failed dependency analysis).
/// 2. One of its file dependencies has physically changed or been deleted.
/// 3. One of its resource dependencies has physically changed.
///
/// Mirrors `FileDependencyGraph` in
/// `@angular/compiler-cli/src/ngtsc/incremental/src/dependency_tracking.ts`.
#[derive(Debug)]
pub struct FileDependencyGraph<T: SourceFileKey = P<SourceFile>> {
    nodes: RwLock<IndexMap<T, FileNode>>,
}

impl<T: SourceFileKey> Default for FileDependencyGraph<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: SourceFileKey> Clone for FileDependencyGraph<T> {
    fn clone(&self) -> Self {
        let map = self
            .nodes
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        Self {
            nodes: RwLock::new(map),
        }
    }
}

impl<T: SourceFileKey> FileDependencyGraph<T> {
    /// Creates an empty [`FileDependencyGraph`].
    pub fn new() -> Self {
        Self {
            nodes: RwLock::new(IndexMap::new()),
        }
    }

    /// Returns all resource dependencies recorded for `from`.
    pub fn get_resource_dependencies(&self, from: &T) -> Vec<AbsoluteFsPath> {
        let nodes = self
            .nodes
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        nodes
            .get(from)
            .map_or_else(Vec::new, |node| node.uses_resources.iter().cloned().collect())
    }

    /// Returns all direct `.ts`/`.d.ts` file dependencies recorded for `from`.
    pub fn get_file_dependencies(&self, from: &T) -> Vec<AbsoluteFsPath> {
        let nodes = self
            .nodes
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        nodes
            .get(from)
            .map_or_else(Vec::new, |node| node.depends_on.iter().cloned().collect())
    }

    /// Returns `true` if `file` was marked as having failed dependency analysis.
    pub fn has_failed_analysis(&self, file: &T) -> bool {
        let nodes = self
            .nodes
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        nodes.get(file).is_some_and(|node| node.failed_analysis)
    }

    /// Updates `self` from a `previous` dependency graph, incorporating physical changes:
    /// 1. Files which have NOT logically changed (and were not deleted) have their dependency
    ///    edges carried over into `self`.
    /// 2. Files which HAVE logically changed are added to the returned `IndexSet<AbsoluteFsPath>`.
    ///
    /// Mirrors `FileDependencyGraph.updateWithPhysicalChanges`.
    pub fn update_with_physical_changes(
        &self,
        previous: &FileDependencyGraph<T>,
        changed_ts_paths: &IndexSet<AbsoluteFsPath>,
        deleted_ts_paths: &IndexSet<AbsoluteFsPath>,
        changed_resources: &IndexSet<AbsoluteFsPath>,
    ) -> IndexSet<AbsoluteFsPath> {
        let mut logically_changed = IndexSet::new();
        let prev_nodes = previous
            .nodes
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut curr_nodes = self
            .nodes
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        for (sf, node) in prev_nodes.iter() {
            let sf_path = sf.to_abs_path();
            if is_logically_changed(
                &sf_path,
                node,
                changed_ts_paths,
                deleted_ts_paths,
                changed_resources,
            ) {
                logically_changed.insert(sf_path);
            } else if !deleted_ts_paths.contains(&sf_path) {
                curr_nodes.insert(
                    sf.clone(),
                    FileNode {
                        depends_on: node.depends_on.clone(),
                        uses_resources: node.uses_resources.clone(),
                        failed_analysis: false,
                    },
                );
            }
        }

        logically_changed
    }
}

impl<T: SourceFileKey> DependencyTracker<T> for FileDependencyGraph<T> {
    fn add_dependency(&self, from: T, on: T) {
        let on_path = on.to_abs_path();
        let mut nodes = self
            .nodes
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        nodes.entry(from).or_default().depends_on.insert(on_path);
    }

    fn add_resource_dependency(&self, from: T, resource: AbsoluteFsPath) {
        let mut nodes = self
            .nodes
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        nodes
            .entry(from)
            .or_default()
            .uses_resources
            .insert(resource);
    }

    fn record_dependency_analysis_failure(&self, file: T) {
        let mut nodes = self
            .nodes
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        nodes.entry(file).or_default().failed_analysis = true;
    }
}

impl EvaluatorDependencyTracker for FileDependencyGraph<P<SourceFile>> {
    fn add_dependency(&self, from: P<SourceFile>, on: P<SourceFile>) {
        DependencyTracker::add_dependency(self, from, on);
    }

    fn add_resource_dependency(&self, from: P<SourceFile>, on: &AbsoluteFsPath) {
        DependencyTracker::add_resource_dependency(self, from, on.clone());
    }

    fn record_dependency_analysis_failure(&self, file: P<SourceFile>) {
        DependencyTracker::record_dependency_analysis_failure(self, file);
    }
}

impl EvaluatorDependencyTracker for FileDependencyGraph<AbsoluteFsPath> {
    fn add_dependency(&self, from: P<SourceFile>, on: P<SourceFile>) {
        DependencyTracker::add_dependency(
            self,
            source_file_to_abs_path(&from),
            source_file_to_abs_path(&on),
        );
    }

    fn add_resource_dependency(&self, from: P<SourceFile>, on: &AbsoluteFsPath) {
        DependencyTracker::add_resource_dependency(
            self,
            source_file_to_abs_path(&from),
            on.clone(),
        );
    }

    fn record_dependency_analysis_failure(&self, file: P<SourceFile>) {
        DependencyTracker::record_dependency_analysis_failure(
            self,
            source_file_to_abs_path(&file),
        );
    }
}

fn is_logically_changed(
    sf_path: &AbsoluteFsPath,
    node: &FileNode,
    changed_ts_paths: &IndexSet<AbsoluteFsPath>,
    deleted_ts_paths: &IndexSet<AbsoluteFsPath>,
    changed_resources: &IndexSet<AbsoluteFsPath>,
) -> bool {
    if node.failed_analysis {
        return true;
    }

    if changed_ts_paths.contains(sf_path) || deleted_ts_paths.contains(sf_path) {
        return true;
    }

    for dep in &node.depends_on {
        if changed_ts_paths.contains(dep) || deleted_ts_paths.contains(dep) {
            return true;
        }
    }

    for res in &node.uses_resources {
        if changed_resources.contains(res) {
            return true;
        }
    }

    false
}
