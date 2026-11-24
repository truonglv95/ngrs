//! `ShimAdapter` — generates and caches top-level and per-file shim `SourceFile`s for compiler
//! hosts across initial and incremental TypeScript programs.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/shims/src/adapter.ts`.
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/shims/src/adapter.ts`

use indexmap::IndexMap;
use rustc_hash::FxHashSet;
use tsrs_ast::SourceFile;
use tsrs_compiler::Program;
use tsrs_core::{P, ScriptTarget};

use crate::file_system::{
    AbsoluteFsPath, absolute_from, absolute_from_source_file, is_file_system_configured,
    try_absolute_from,
};
use crate::util::typescript::is_dts_path;

use super::api::{PerFileShimGenerator, ShimHost, TopLevelShimGenerator};
use super::expando::{NgFileShimData, is_file_shim_source_file, is_shim, with_sf_extension_data_mut};
use super::util::make_shim_file_name;

struct ShimGeneratorData {
    generator: Box<dyn PerFileShimGenerator>,
    suffix: String,
}

impl ShimGeneratorData {
    /// Case-insensitively matches `^(.*)\.<extensionPrefix>\.ts$` and returns capture group 1.
    fn match_prefix<'a>(&self, file_name: &'a str) -> Option<&'a str> {
        if file_name.len() < self.suffix.len() {
            return None;
        }
        let split_at = file_name.len() - self.suffix.len();
        if !file_name.is_char_boundary(split_at) {
            return None;
        }
        let (prefix, tail) = file_name.split_at(split_at);
        tail.eq_ignore_ascii_case(&self.suffix).then_some(prefix)
    }
}

/// Three-state outcome of [`ShimAdapter::maybe_generate`], mirroring TypeScript's
/// `ts.SourceFile | null | undefined` return contract:
/// - [`Generated(sf)`](Self::Generated) (`ts.SourceFile`): valid shim generated or retrieved from cache.
/// - [`NotShim`](Self::NotShim) (`null`): `file_name` does not match any shim naming pattern; the
///   host should fall through to normal source file loading.
/// - [`MissingBaseFile`](Self::MissingBaseFile) (`undefined`): `file_name` matched a shim suffix,
///   but no underlying non-shim `.ts` or `.tsx` base file exists; the host should treat the file as
///   non-existent (`None`) without falling through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShimGenerationResult {
    Generated(P<SourceFile>),
    NotShim,
    MissingBaseFile,
}

impl ShimGenerationResult {
    #[inline]
    pub const fn as_source_file(self) -> Option<P<SourceFile>> {
        match self {
            Self::Generated(sf) => Some(sf),
            Self::NotShim | Self::MissingBaseFile => None,
        }
    }

    #[inline]
    pub const fn is_generated(self) -> bool {
        matches!(self, Self::Generated(_))
    }

    #[inline]
    pub const fn is_not_shim(self) -> bool {
        matches!(self, Self::NotShim)
    }

    #[inline]
    pub const fn is_missing_base_file(self) -> bool {
        matches!(self, Self::MissingBaseFile)
    }
}

fn sf_abs_path(sf: P<SourceFile>) -> AbsoluteFsPath {
    if is_file_system_configured() {
        absolute_from_source_file(&sf)
    } else {
        try_absolute_from(sf.file_name())
            .unwrap_or_else(|_| AbsoluteFsPath::new_unchecked(sf.file_name()))
    }
}

fn to_abs_path(raw: &str) -> AbsoluteFsPath {
    if is_file_system_configured() {
        absolute_from(raw)
    } else {
        try_absolute_from(raw).unwrap_or_else(|_| AbsoluteFsPath::new_unchecked(raw))
    }
}

/// Generates and tracks synthetic shim `SourceFile`s for a TypeScript `CompilerHost`.
///
/// Mirrors `ShimAdapter` in `@angular/compiler-cli/src/ngtsc/shims/src/adapter.ts`.
pub struct ShimAdapter<H: ShimHost> {
    delegate: H,
    shims: IndexMap<AbsoluteFsPath, P<SourceFile>>,
    prior_shims: IndexMap<AbsoluteFsPath, P<SourceFile>>,
    not_shims: FxHashSet<AbsoluteFsPath>,
    generators: Vec<ShimGeneratorData>,
    pub ignore_for_emit: FxHashSet<P<SourceFile>>,
    pub extra_input_files: Vec<AbsoluteFsPath>,
    pub extension_prefixes: Vec<String>,
}

impl<H: ShimHost> ShimAdapter<H> {
    /// Creates a new [`ShimAdapter`] from `delegate`, `ts_root_files`, `top_level_generators`,
    /// `per_file_generators`, and an optional `old_program` (whose existing per-file shims are
    /// indexed for incremental reuse).
    pub fn new(
        delegate: H,
        ts_root_files: &[AbsoluteFsPath],
        top_level_generators: Vec<Box<dyn TopLevelShimGenerator>>,
        per_file_generators: Vec<Box<dyn PerFileShimGenerator>>,
        old_program: Option<&Program>,
    ) -> Self {
        let prior_source_files: Vec<P<SourceFile>> = old_program
            .map_or_else(Vec::new, |prog| prog.get_source_files().to_vec());
        Self::with_prior_source_files(
            delegate,
            ts_root_files,
            top_level_generators,
            per_file_generators,
            &prior_source_files,
        )
    }

    /// Variant of [`Self::new`] accepting an explicit slice of prior `SourceFile`s (useful for
    /// incremental compilation and unit tests).
    pub fn with_prior_source_files(
        delegate: H,
        ts_root_files: &[AbsoluteFsPath],
        top_level_generators: Vec<Box<dyn TopLevelShimGenerator>>,
        per_file_generators: Vec<Box<dyn PerFileShimGenerator>>,
        prior_source_files: &[P<SourceFile>],
    ) -> Self {
        let mut generators = Vec::with_capacity(per_file_generators.len());
        let mut extension_prefixes = Vec::with_capacity(per_file_generators.len());

        for generator in per_file_generators {
            let ext = generator.extension_prefix().to_owned();
            let suffix = format!(".{ext}.ts");
            extension_prefixes.push(ext);
            generators.push(ShimGeneratorData { generator, suffix });
        }

        let mut shims = IndexMap::new();
        let mut ignore_for_emit = FxHashSet::default();
        let mut extra_input_files = Vec::new();

        for top_gen in top_level_generators {
            let sf = top_gen.make_top_level_shim();
            with_sf_extension_data_mut(sf, |ext| {
                ext.is_top_level_shim = true;
            });

            if !top_gen.should_emit() {
                ignore_for_emit.insert(sf);
            }

            let file_name = sf_abs_path(sf);
            shims.insert(file_name.clone(), sf);
            extra_input_files.push(file_name);
        }

        for root_file in ts_root_files {
            for generator_data in &generators {
                extra_input_files.push(make_shim_file_name(root_file, &generator_data.suffix));
            }
        }

        let mut prior_shims = IndexMap::new();
        for &old_sf in prior_source_files {
            if old_sf.is_declaration_file() || !is_file_shim_source_file(old_sf) {
                continue;
            }
            prior_shims.insert(sf_abs_path(old_sf), old_sf);
        }

        Self {
            delegate,
            shims,
            prior_shims,
            not_shims: FxHashSet::default(),
            generators,
            ignore_for_emit,
            extra_input_files,
            extension_prefixes,
        }
    }

    /// Returns a reference to the underlying [`ShimHost`].
    #[inline]
    pub fn delegate(&self) -> &H {
        &self.delegate
    }

    /// Returns all currently materialized shim `SourceFile`s.
    #[inline]
    pub fn shims(&self) -> &IndexMap<AbsoluteFsPath, P<SourceFile>> {
        &self.shims
    }

    /// Produces a shim `SourceFile` if `file_name` refers to a shim that should exist in the
    /// program.
    ///
    /// Mirrors `ShimAdapter.maybeGenerate` in `adapter.ts`.
    pub fn maybe_generate(&mut self, file_name: &AbsoluteFsPath) -> ShimGenerationResult {
        if self.not_shims.contains(file_name) {
            return ShimGenerationResult::NotShim;
        }
        if let Some(&existing) = self.shims.get(file_name) {
            return ShimGenerationResult::Generated(existing);
        }

        if is_dts_path(file_name.as_str()) {
            self.not_shims.insert(file_name.clone());
            return ShimGenerationResult::NotShim;
        }

        let mut matched_idx_and_prefix: Option<(usize, String)> = None;
        for (idx, record) in self.generators.iter().enumerate() {
            if let Some(prefix) = record.match_prefix(file_name.as_str()) {
                matched_idx_and_prefix = Some((idx, prefix.to_owned()));
                break;
            }
        }

        let Some((gen_idx, prefix)) = matched_idx_and_prefix else {
            self.not_shims.insert(file_name.clone());
            return ShimGenerationResult::NotShim;
        };

        let ts_base = to_abs_path(&format!("{prefix}.ts"));
        let mut input_file = self
            .delegate
            .get_source_file(&ts_base, ScriptTarget::LATEST);
        if input_file.is_none() {
            let tsx_base = to_abs_path(&format!("{prefix}.tsx"));
            input_file = self
                .delegate
                .get_source_file(&tsx_base, ScriptTarget::LATEST);
        }

        let Some(input_sf) = input_file.filter(|&sf| !is_shim(sf)) else {
            // Valid shim-shaped path, but no underlying non-shim `.ts`/`.tsx` source file exists.
            // Intentionally NOT cached in `not_shims`, matching Angular's `ShimAdapter`.
            return ShimGenerationResult::MissingBaseFile;
        };

        let prior_shim_sf = self.prior_shims.shift_remove(file_name);
        let generator = &self.generators[gen_idx].generator;
        let shim_sf = generator.generate_shim_for_file(input_sf, file_name, prior_shim_sf);
        let extension = generator.extension_prefix().to_owned();
        let should_emit = generator.should_emit();

        with_sf_extension_data_mut(shim_sf, |ext| {
            ext.file_shim = Some(NgFileShimData::new(sf_abs_path(input_sf), extension));
        });

        if !should_emit {
            self.ignore_for_emit.insert(shim_sf);
        }

        self.shims.insert(file_name.clone(), shim_sf);
        ShimGenerationResult::Generated(shim_sf)
    }
}
