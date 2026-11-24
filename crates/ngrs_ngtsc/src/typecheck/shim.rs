//! Per-file `.ngtypecheck.ts` shim path generation (`TypeCheckShimGenerator`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/src/shim.ts`.

use tsrs_ast::{SourceFile, SourceFileParseOptions};
use tsrs_core::{P, ScriptKind, tspath::Path};
use tsrs_parser::parse_source_file;

use crate::file_system::AbsoluteFsPath;
use crate::util::is_dts_path;

/// Default placeholder content emitted into initial `.ngtypecheck.ts` shim files.
pub const DEFAULT_TYPE_CHECK_SHIM_CONTENT: &str = "export const USED_FOR_NG_TYPE_CHECKING = true;";

/// Per-file shim generator producing `<stem>.ngtypecheck.ts` paths and placeholder `SourceFile`s.
///
/// Mirrors `TypeCheckShimGenerator` in `@angular/compiler-cli/src/ngtsc/typecheck/src/shim.ts`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TypeCheckShimGenerator;

impl TypeCheckShimGenerator {
    /// Extension prefix identifying template type-check shims (`"ngtypecheck"`).
    pub const EXTENSION_PREFIX: &'static str = "ngtypecheck";

    /// File suffix of generated template type-check shims (`".ngtypecheck.ts"`).
    pub const SHIM_SUFFIX: &'static str = ".ngtypecheck.ts";

    /// Creates a new [`TypeCheckShimGenerator`].
    pub const fn new() -> Self {
        Self
    }

    /// Returns the shim extension prefix (`"ngtypecheck"`).
    pub const fn extension_prefix(&self) -> &'static str {
        Self::EXTENSION_PREFIX
    }

    /// Type-check shims are never emitted to `.js` / `.d.ts` output.
    pub const fn should_emit(&self) -> bool {
        false
    }

    /// Generates or reuses a placeholder [`SourceFile`] at `gen_file_path`.
    pub fn generate_shim_for_file(
        &self,
        _sf: P<SourceFile>,
        gen_file_path: &AbsoluteFsPath,
        prior_shim_sf: Option<P<SourceFile>>,
    ) -> P<SourceFile> {
        if let Some(prior) = prior_shim_sf {
            return prior;
        }
        parse_source_file(
            SourceFileParseOptions {
                file_name: gen_file_path.as_str().to_owned(),
                path: Path::new(gen_file_path.as_str()),
                ..Default::default()
            },
            DEFAULT_TYPE_CHECK_SHIM_CONTENT,
            ScriptKind::TS,
        )
    }

    /// Computes the `<stem>.ngtypecheck.ts` [`AbsoluteFsPath`] for `file_name` (`foo.ts` / `foo.tsx` ->
    /// `foo.ngtypecheck.ts`).
    pub fn shim_for(file_name: &AbsoluteFsPath) -> AbsoluteFsPath {
        let raw = file_name.as_str();
        let replaced = if !is_dts_path(raw)
            && let Some(stem) = raw
                .strip_suffix(".tsx")
                .or_else(|| raw.strip_suffix(".ts"))
        {
            format!("{stem}.ngtypecheck.ts")
        } else {
            format!("{raw}.ngtypecheck.ts")
        };
        AbsoluteFsPath::try_new(&replaced)
            .unwrap_or_else(|_| AbsoluteFsPath::new_unchecked(replaced))
    }

    /// Returns `true` if `file_name` ends with `.ngtypecheck.ts`.
    #[inline]
    pub fn is_shim_path(file_name: &str) -> bool {
        file_name.ends_with(Self::SHIM_SUFFIX)
    }
}

impl crate::shims::PerFileShimGenerator for TypeCheckShimGenerator {
    fn extension_prefix(&self) -> &'static str {
        Self::EXTENSION_PREFIX
    }

    fn should_emit(&self) -> bool {
        false
    }

    fn generate_shim_for_file(
        &self,
        sf: P<SourceFile>,
        gen_file_path: &AbsoluteFsPath,
        prior_shim_sf: Option<P<SourceFile>>,
    ) -> P<SourceFile> {
        Self::generate_shim_for_file(self, sf, gen_file_path, prior_shim_sf)
    }
}
