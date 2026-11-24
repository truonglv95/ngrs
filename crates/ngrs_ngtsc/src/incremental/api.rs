//! Core incremental compilation and dependency tracking traits.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/incremental/api.ts`.

use std::hash::Hash;

use indexmap::IndexMap;
use tsrs_ast::SourceFile;
use tsrs_core::P;

use crate::file_system::{
    AbsoluteFsPath, absolute_from, absolute_from_source_file, is_file_system_configured,
};

/// Resolves a `tsrs_ast::SourceFile` to an [`AbsoluteFsPath`], using the active
/// [`crate::file_system::FileSystem`] when configured and falling back to normalizing
/// `sf.file_name()` directly when running in standalone `tsrs_compiler::Program` contexts.
pub fn source_file_to_abs_path(sf: &SourceFile) -> AbsoluteFsPath {
    if is_file_system_configured() {
        absolute_from_source_file(sf)
    } else {
        AbsoluteFsPath::try_new(sf.file_name())
            .unwrap_or_else(|_| AbsoluteFsPath::new_unchecked(sf.file_name()))
    }
}

/// Resolves a path string to an [`AbsoluteFsPath`], using [`absolute_from`] when a
/// [`crate::file_system::FileSystem`] is configured and falling back to [`AbsoluteFsPath::try_new`]
/// otherwise.
pub fn path_str_to_abs_path(path: &str) -> AbsoluteFsPath {
    if is_file_system_configured() {
        absolute_from(path)
    } else {
        AbsoluteFsPath::try_new(path).unwrap_or_else(|_| AbsoluteFsPath::new_unchecked(path))
    }
}

/// Trait abstracting over source-file keys (`P<SourceFile>`, [`AbsoluteFsPath`], etc.)
/// accepted by [`DependencyTracker`] and [`super::dependency_tracking::FileDependencyGraph`],
/// corresponding to `T extends { fileName: string } = ts.SourceFile` in TypeScript.
pub trait SourceFileKey: Clone + Eq + Hash {
    /// Converts this file key into its canonical [`AbsoluteFsPath`].
    fn to_abs_path(&self) -> AbsoluteFsPath;
}

impl SourceFileKey for P<SourceFile> {
    #[inline]
    fn to_abs_path(&self) -> AbsoluteFsPath {
        source_file_to_abs_path(self)
    }
}

impl SourceFileKey for AbsoluteFsPath {
    #[inline]
    fn to_abs_path(&self) -> AbsoluteFsPath {
        self.clone()
    }
}

impl SourceFileKey for String {
    #[inline]
    fn to_abs_path(&self) -> AbsoluteFsPath {
        path_str_to_abs_path(self)
    }
}

impl SourceFileKey for &'static str {
    #[inline]
    fn to_abs_path(&self) -> AbsoluteFsPath {
        path_str_to_abs_path(self)
    }
}

/// Trait implemented by per-file template type-checking data stored in incremental state.
///
/// Mirrors `{ hasInlines: boolean }` on `FileTypeCheckingData` in
/// `@angular/compiler-cli/src/ngtsc/typecheck`.
pub trait ReusableTypeCheckData: Clone {
    /// Whether this file's type-checking data relied on inline TCB / inline type constructors,
    /// which prevents reuse across incremental builds.
    fn has_inlines(&self) -> bool {
        false
    }
}

impl ReusableTypeCheckData for () {}

impl ReusableTypeCheckData for bool {
    fn has_inlines(&self) -> bool {
        *self
    }
}

/// Provider of analyzed trait records per `SourceFile` (implemented by `TraitCompiler` or maps).
pub trait AnalyzedRecordsProvider<AnalysisT> {
    fn get_analyzed_records(&self) -> IndexMap<P<SourceFile>, Vec<AnalysisT>>;
}

impl<AnalysisT: Clone> AnalyzedRecordsProvider<AnalysisT>
    for IndexMap<P<SourceFile>, Vec<AnalysisT>>
{
    fn get_analyzed_records(&self) -> IndexMap<P<SourceFile>, Vec<AnalysisT>> {
        self.clone()
    }
}

impl<AnalysisT, F> AnalyzedRecordsProvider<AnalysisT> for F
where
    F: Fn() -> IndexMap<P<SourceFile>, Vec<AnalysisT>>,
{
    fn get_analyzed_records(&self) -> IndexMap<P<SourceFile>, Vec<AnalysisT>> {
        (self)()
    }
}

/// Interface of the incremental build engine.
///
/// `AnalysisT` represents a unit of decorator analysis work (`ClassRecord` in `transform`).
/// `FileTypeCheckDataT` represents template type-checking data for a particular input file.
///
/// Mirrors `IncrementalBuild<AnalysisT, FileTypeCheckDataT>` in
/// `@angular/compiler-cli/src/ngtsc/incremental/api.ts`.
pub trait IncrementalBuild<AnalysisT, FileTypeCheckDataT> {
    /// Retrieve the prior analysis work, if any, done for the given source file.
    fn prior_analysis_for(&self, sf: P<SourceFile>) -> Option<Vec<AnalysisT>>;

    /// Retrieve the prior type-checking work, if any, done for the given source file.
    fn prior_type_checking_results_for(&self, file_sf: P<SourceFile>)
    -> Option<FileTypeCheckDataT>;

    /// Reports that template type-checking has completed successfully, with a map of type-checking
    /// data for each user file which can be reused in a future incremental iteration.
    fn record_successful_type_check(&self, results: IndexMap<AbsoluteFsPath, FileTypeCheckDataT>);
}

/// Tracks dependencies between source files or resources in the application.
///
/// Mirrors `DependencyTracker<T>` in `@angular/compiler-cli/src/ngtsc/incremental/api.ts`.
pub trait DependencyTracker<T: SourceFileKey = P<SourceFile>> {
    /// Record that the file `from` depends on the file `on`.
    fn add_dependency(&self, from: T, on: T);

    /// Record that the file `from` depends on the resource file `on`.
    fn add_resource_dependency(&self, from: T, on: AbsoluteFsPath);

    /// Record that the given file contains unresolvable dependencies.
    ///
    /// In practice, this means that the dependency graph cannot provide insight into the effects of
    /// future changes on that file.
    fn record_dependency_analysis_failure(&self, file: T);
}
