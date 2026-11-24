//! Shim generator traits (`TopLevelShimGenerator`, `PerFileShimGenerator`, and `ShimHost`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/shims/api.ts`.
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/shims/api.ts`

use std::sync::Arc;

use tsrs_ast::{ExternalModuleIndicatorOptions, SourceFile, SourceFileParseOptions};
use tsrs_compiler::CompilerHost;
use tsrs_core::{P, ScriptTarget, ensure_script_kind_from_file_name, tspath};

use crate::file_system::{AbsoluteFsPath, NgtscCompilerHost};

/// Generates a single top-level shim file for the entire TypeScript program.
///
/// Mirrors `TopLevelShimGenerator` in `@angular/compiler-cli/src/ngtsc/shims/api.ts`.
pub trait TopLevelShimGenerator {
    /// Whether this shim should be emitted during TypeScript JS/`.d.ts` emit.
    fn should_emit(&self) -> bool;

    /// Creates a `SourceFile` representing the top-level shim with its target filename.
    fn make_top_level_shim(&self) -> P<SourceFile>;
}

/// Generates a per-file shim `SourceFile` for each original user `SourceFile` in the program,
/// distinguished by a file extension prefix (e.g. `"ngtypecheck"` -> `.ngtypecheck.ts`).
///
/// Mirrors `PerFileShimGenerator` in `@angular/compiler-cli/src/ngtsc/shims/api.ts`.
pub trait PerFileShimGenerator {
    /// Extension prefix used for shims produced by this generator (without leading/trailing dots).
    fn extension_prefix(&self) -> &str;

    /// Whether shims produced by this generator should be emitted during TypeScript emit.
    fn should_emit(&self) -> bool;

    /// Generates the shim `SourceFile` for an original `sf` at `gen_file_path`, optionally reusing
    /// `prior_shim_sf` from a previous incremental program when appropriate.
    fn generate_shim_for_file(
        &self,
        sf: P<SourceFile>,
        gen_file_path: &AbsoluteFsPath,
        prior_shim_sf: Option<P<SourceFile>>,
    ) -> P<SourceFile>;
}

/// Minimal host surface consumed by [`ShimAdapter`](super::ShimAdapter), mirroring
/// `Pick<ts.CompilerHost, 'getSourceFile' | 'fileExists'>`.
pub trait ShimHost {
    fn get_source_file(
        &self,
        file_name: &AbsoluteFsPath,
        language_version: ScriptTarget,
    ) -> Option<P<SourceFile>>;

    fn file_exists(&self, file_name: &AbsoluteFsPath) -> bool;
}

impl<H: ShimHost + ?Sized> ShimHost for &H {
    fn get_source_file(
        &self,
        file_name: &AbsoluteFsPath,
        language_version: ScriptTarget,
    ) -> Option<P<SourceFile>> {
        (**self).get_source_file(file_name, language_version)
    }

    fn file_exists(&self, file_name: &AbsoluteFsPath) -> bool {
        (**self).file_exists(file_name)
    }
}

impl<H: ShimHost + ?Sized> ShimHost for Arc<H> {
    fn get_source_file(
        &self,
        file_name: &AbsoluteFsPath,
        language_version: ScriptTarget,
    ) -> Option<P<SourceFile>> {
        (**self).get_source_file(file_name, language_version)
    }

    fn file_exists(&self, file_name: &AbsoluteFsPath) -> bool {
        (**self).file_exists(file_name)
    }
}

impl ShimHost for NgtscCompilerHost {
    fn get_source_file(
        &self,
        file_name: &AbsoluteFsPath,
        language_version: ScriptTarget,
    ) -> Option<P<SourceFile>> {
        Self::get_source_file(self, file_name.as_str(), language_version)
    }

    fn file_exists(&self, file_name: &AbsoluteFsPath) -> bool {
        Self::file_exists(self, file_name.as_str())
    }
}

impl ShimHost for dyn CompilerHost {
    fn get_source_file(
        &self,
        file_name: &AbsoluteFsPath,
        _language_version: ScriptTarget,
    ) -> Option<P<SourceFile>> {
        if !self.fs().file_exists(file_name.as_str()) {
            return None;
        }
        let path = tspath::to_path(
            file_name.as_str(),
            self.get_current_directory(),
            self.fs().use_case_sensitive_file_names(),
        );
        let opts = SourceFileParseOptions {
            file_name: file_name.as_str().to_owned(),
            path,
            external_module_indicator_options: ExternalModuleIndicatorOptions::default(),
        };
        if let Some(embedded) = tsrs_vfs::bundled::embedded_file(file_name.as_str()) {
            let kind = ensure_script_kind_from_file_name(file_name.as_str());
            return Some(tsrs_parser::parse_source_file_embedded(opts, embedded, kind));
        }
        CompilerHost::get_source_file(self, opts)
    }

    fn file_exists(&self, file_name: &AbsoluteFsPath) -> bool {
        self.fs().file_exists(file_name.as_str())
    }
}
