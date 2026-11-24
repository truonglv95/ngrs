//! No-op implementation of [`IncrementalBuild`].
//!
//! Port of `@angular/compiler-cli/src/ngtsc/incremental/src/noop.ts`.

use indexmap::IndexMap;
use tsrs_ast::SourceFile;
use tsrs_core::P;

use super::api::IncrementalBuild;
use crate::file_system::AbsoluteFsPath;

/// A stateless no-op [`IncrementalBuild`] that never reuses prior analysis or type-checking data.
///
/// Mirrors `NOOP_INCREMENTAL_BUILD` in `@angular/compiler-cli/src/ngtsc/incremental/src/noop.ts`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoopIncrementalBuild;

/// Static constant instance of [`NoopIncrementalBuild`].
pub const NOOP_INCREMENTAL_BUILD: NoopIncrementalBuild = NoopIncrementalBuild;

impl<AnalysisT, FileTypeCheckDataT> IncrementalBuild<AnalysisT, FileTypeCheckDataT>
    for NoopIncrementalBuild
{
    fn prior_analysis_for(&self, _sf: P<SourceFile>) -> Option<Vec<AnalysisT>> {
        None
    }

    fn prior_type_checking_results_for(
        &self,
        _file_sf: P<SourceFile>,
    ) -> Option<FileTypeCheckDataT> {
        None
    }

    fn record_successful_type_check(&self, _results: IndexMap<AbsoluteFsPath, FileTypeCheckDataT>) {
    }
}
