//! `ShimReferenceTagger` — tags `tsrs_ast::SourceFile` `referenced_files` with per-file shim paths
//! during program creation so shims are automatically loaded into the TypeScript program.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/shims/src/reference_tagger.ts`.
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/shims/src/reference_tagger.ts`

use rustc_hash::FxHashSet;
use tsrs_ast::{FileReference, SourceFile};
use tsrs_core::{P, ResolutionMode, TextRange, alloc_vec};

use crate::file_system::{AbsoluteFsPath, absolute_from_source_file, try_absolute_from};
use crate::util::typescript::is_non_declaration_ts_path;

use super::expando::{is_shim, with_sf_extension_data_mut};
use super::util::make_shim_file_name;

/// Manipulates `referenced_files` on user `SourceFile`s to add synthetic references to per-file
/// shims during program creation.
///
/// Mirrors `ShimReferenceTagger` in
/// `@angular/compiler-cli/src/ngtsc/shims/src/reference_tagger.ts`.
pub struct ShimReferenceTagger {
    suffixes: Vec<String>,
    tagged: FxHashSet<P<SourceFile>>,
    enabled: bool,
}

impl ShimReferenceTagger {
    /// Creates a new [`ShimReferenceTagger`] for the given shim extension prefixes (e.g.
    /// `["ngtypecheck"]` -> `[".ngtypecheck.ts"]`).
    pub fn new<I, S>(shim_extensions: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let suffixes = shim_extensions
            .into_iter()
            .map(|ext| format!(".{}.ts", ext.as_ref()))
            .collect();
        Self {
            suffixes,
            tagged: FxHashSet::default(),
            enabled: true,
        }
    }

    /// Returns whether tagging is currently enabled.
    #[inline]
    pub const fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Tags `sf` with `FileReference`s for all configured shim suffixes if `sf` is a user
    /// non-declaration `.ts`/`.tsx` file that has not yet been tagged by this tagger.
    pub fn tag(&mut self, sf: P<SourceFile>) {
        if !self.enabled
            || sf.is_declaration_file()
            || is_shim(sf)
            || self.tagged.contains(&sf)
            || !is_non_declaration_ts_path(sf.file_name())
        {
            return;
        }

        let sf_path = if crate::file_system::is_file_system_configured() {
            absolute_from_source_file(&sf)
        } else {
            try_absolute_from(sf.file_name())
                .unwrap_or_else(|_| AbsoluteFsPath::new_unchecked(sf.file_name()))
        };

        let referenced_files = with_sf_extension_data_mut(sf, |ext| {
            let orig = ext
                .original_referenced_files
                .get_or_insert_with(|| sf.referenced_files().to_vec());

            let mut updated = orig.clone();
            for suffix in &self.suffixes {
                updated.push(P::new(FileReference {
                    text_range: TextRange::new(0, 0),
                    file_name: make_shim_file_name(&sf_path, suffix).into_string(),
                    resolution_mode: ResolutionMode::default(),
                    preserve: false,
                }));
            }
            ext.tagged_reference_files = Some(updated.clone());
            updated
        });

        sf.referenced_files.set(alloc_vec(referenced_files));
        self.tagged.insert(sf);
    }

    /// Disables this [`ShimReferenceTagger`] and releases its set of tracked `SourceFile`s.
    pub fn finalize(&mut self) {
        self.enabled = false;
        self.tagged.clear();
    }
}
