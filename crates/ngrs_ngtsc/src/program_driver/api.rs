//! Core types, traits, and `NgOriginalFile` metadata tracking for `program_driver`.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/program_driver/src/api.ts`.

use std::sync::{LazyLock, RwLock};

use indexmap::IndexMap;
use rustc_hash::FxHashMap;
use tsrs_ast::SourceFile;
use tsrs_compiler::Program;
use tsrs_core::P;

use crate::file_system::AbsoluteFsPath;

/// Metadata key mirroring Angular's `NgOriginalFile` symbol (`Symbol('NgOriginalFile')`).
///
/// When an inline type-checking update replaces a user `SourceFile` in a type-checking
/// `Program`, the original `SourceFile` from the user's input program is associated with
/// the updated `SourceFile` under this metadata tag so incremental compilation can map
/// mutated TCB files back to their original user `SourceFile`s.
pub const NG_ORIGINAL_FILE: &str = "NgOriginalFile";

#[derive(Clone, Debug)]
struct OriginalFileEntry {
    original_file: Option<P<SourceFile>>,
    original_text: Option<String>,
}

static NG_ORIGINAL_FILE_REGISTRY: LazyLock<RwLock<FxHashMap<P<SourceFile>, OriginalFileEntry>>> =
    LazyLock::new(|| RwLock::new(FxHashMap::default()));

/// Attaches an `original_file` from the user's input program to an updated `SourceFile`,
/// mirroring `(sf as MaybeSourceFileWithOriginalFile)[NgOriginalFile] = originalFile`.
pub fn set_original_file(sf: P<SourceFile>, original_file: P<SourceFile>) {
    let original_text = Some(original_file.text().to_owned());
    let mut map = NG_ORIGINAL_FILE_REGISTRY
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    map.insert(
        sf,
        OriginalFileEntry {
            original_file: Some(original_file),
            original_text,
        },
    );
}

/// Attaches `NgOriginalFile` metadata (optional `original_file` and/or `original_text`)
/// to an updated `SourceFile`.
pub fn set_original_file_metadata(
    sf: P<SourceFile>,
    original_file: Option<P<SourceFile>>,
    original_text: Option<String>,
) {
    if original_file.is_none() && original_text.is_none() {
        return;
    }
    let resolved_text =
        original_text.or_else(|| original_file.map(|orig| orig.text().to_owned()));
    let mut map = NG_ORIGINAL_FILE_REGISTRY
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    map.insert(
        sf,
        OriginalFileEntry {
            original_file,
            original_text: resolved_text,
        },
    );
}

/// Retrieves the original user `SourceFile` attached via [`NG_ORIGINAL_FILE`], if any.
pub fn get_original_file(sf: P<SourceFile>) -> Option<P<SourceFile>> {
    let unredirected = unredirect_source_file(sf);
    let map = NG_ORIGINAL_FILE_REGISTRY
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    map.get(&unredirected)
        .and_then(|entry| entry.original_file)
        .or_else(|| map.get(&sf).and_then(|entry| entry.original_file))
}

/// Retrieves the original source text attached via [`NG_ORIGINAL_FILE`], if any.
pub fn get_original_text(sf: P<SourceFile>) -> Option<String> {
    let unredirected = unredirect_source_file(sf);
    let map = NG_ORIGINAL_FILE_REGISTRY
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    map.get(&unredirected)
        .and_then(|entry| entry.original_text.clone())
        .or_else(|| map.get(&sf).and_then(|entry| entry.original_text.clone()))
}

/// Returns `true` if `sf` has [`NG_ORIGINAL_FILE`] metadata attached.
pub fn has_original_file(sf: P<SourceFile>) -> bool {
    let unredirected = unredirect_source_file(sf);
    let map = NG_ORIGINAL_FILE_REGISTRY
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    map.contains_key(&unredirected) || map.contains_key(&sf)
}

/// Removes [`NG_ORIGINAL_FILE`] metadata from `sf`.
pub fn clear_original_file(sf: P<SourceFile>) {
    let unredirected = unredirect_source_file(sf);
    let mut map = NG_ORIGINAL_FILE_REGISTRY
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    map.remove(&unredirected);
    map.remove(&sf);
}

/// Unwraps any canonical redirect on `sf` and returns its attached [`NG_ORIGINAL_FILE`]
/// if present, or the unredirected `sf` itself otherwise.
///
/// Mirrors `toOriginalSourceFile` in `@angular/compiler-cli/src/ngtsc/incremental/src/incremental.ts`.
pub fn to_original_source_file(sf: P<SourceFile>) -> P<SourceFile> {
    let unredirected = unredirect_source_file(sf);
    get_original_file(unredirected).unwrap_or(unredirected)
}

/// Unwraps a redirected `SourceFile` to its canonical `SourceFile` if redirected.
#[inline]
pub fn unredirect_source_file(sf: P<SourceFile>) -> P<SourceFile> {
    sf.canonical_source_file().unwrap_or(sf)
}

/// Represents a pending source text update to either a user file (inline TCB) or a
/// generated type-checking shim file (e.g. `.ngtypecheck.ts`).
///
/// Mirrors `FileUpdate` in `@angular/compiler-cli/src/ngtsc/program_driver/src/api.ts`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileUpdate {
    /// Original source text of the user file being updated, or `None` if this update
    /// targets a generated shim file that has no original user file.
    pub original_text: Option<String>,
    /// Updated TypeScript source text to place into the type-checking program.
    pub new_text: String,
    /// Original `SourceFile` from the user's input program being updated, or `None` for
    /// generated shim files.
    pub original_file: Option<P<SourceFile>>,
}

impl FileUpdate {
    /// Creates a [`FileUpdate`] from `new_text` and an optional `original_file` from the
    /// user's input program (automatically capturing `original_text` when `original_file` is `Some`).
    pub fn new(new_text: impl Into<String>, original_file: Option<P<SourceFile>>) -> Self {
        let original_text = original_file.map(|sf| sf.text().to_owned());
        Self {
            original_text,
            new_text: new_text.into(),
            original_file,
        }
    }

    /// Creates a [`FileUpdate`] from explicit `original_text` and `new_text`.
    pub fn from_text(original_text: Option<String>, new_text: impl Into<String>) -> Self {
        Self {
            original_text,
            new_text: new_text.into(),
            original_file: None,
        }
    }

    /// Creates a [`FileUpdate`] targeting a generated type-checking shim file (e.g. `.ngtypecheck.ts`),
    /// which has no original user file.
    pub fn shim(new_text: impl Into<String>) -> Self {
        Self {
            original_text: None,
            new_text: new_text.into(),
            original_file: None,
        }
    }

    /// Creates an inline [`FileUpdate`] modifying an existing `original_file` from the user's program.
    pub fn inline(original_file: P<SourceFile>, new_text: impl Into<String>) -> Self {
        Self {
            original_text: Some(original_file.text().to_owned()),
            new_text: new_text.into(),
            original_file: Some(original_file),
        }
    }
}

/// How a type-checking context should handle operations that require inlining into user source files.
///
/// Mirrors `InliningMode` in `@angular/compiler-cli/src/ngtsc/program_driver/src/api.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum InliningMode {
    /// Modify user source files inline when required (e.g. non-exported classes or generic bounds).
    #[default]
    InlineOps,
    /// Emit a diagnostic error instead of performing inline operations.
    Error,
    /// Copy user source statements into the out-of-line TCB shim instead of mutating user files.
    CopySourceToTcb,
}

/// Specifies how [`ProgramDriver::update_files`] applies a batch of file updates.
///
/// Mirrors `UpdateMode` in `@angular/compiler-cli/src/ngtsc/program_driver/src/api.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UpdateMode {
    /// Creates a completely new overlay of type-checking code on top of the user's original
    /// program, discarding all type-checking overlays from previous `update_files` calls.
    Complete,
    /// Incrementally updates the specified files in the type-checking program while retaining
    /// all other prior overlay changes.
    Incremental,
}

/// Abstraction allowing Angular's template type-checking pipeline to apply in-memory TCB
/// changes and retrieve an updated `tsrs_compiler::Program`.
///
/// Mirrors `ProgramDriver` in `@angular/compiler-cli/src/ngtsc/program_driver/src/api.ts`.
pub trait ProgramDriver: Send + Sync {
    /// How this strategy handles operations that require inlining.
    fn inlining_mode(&self) -> InliningMode {
        InliningMode::InlineOps
    }

    /// Whether this strategy supports modifying user files (inline modifications) in addition to
    /// modifying type-checking shims.
    fn supports_inline_operations(&self) -> bool {
        matches!(
            self.inlining_mode(),
            InliningMode::InlineOps | InliningMode::CopySourceToTcb
        )
    }

    /// Retrieves the latest version of the `Program`, containing all updates applied thus far.
    fn get_program(&self) -> &'static Program;

    /// Incorporates a map of file updates to either augment ([`UpdateMode::Incremental`]) or
    /// completely replace ([`UpdateMode::Complete`]) the type-checking overlay in the program.
    fn update_files(&mut self, contents: IndexMap<AbsoluteFsPath, FileUpdate>, update_mode: UpdateMode);

    /// Retrieves an optional string version for `sf` that changes whenever its contents change.
    ///
    /// Returns `None` for drivers (such as `TsCreateProgramDriver`) that create fresh immutable
    /// `SourceFile` instances on every change rather than mutating `SourceFile`s in place.
    fn get_source_file_version(&self, sf: P<SourceFile>) -> Option<String> {
        let _ = sf;
        None
    }

    /// Releases retained in-memory `.ngtypecheck.ts` overlay source buffers in one-shot CLI mode
    /// after `tc_program` has already parsed all overlay `SourceFile`s and completed type-checking.
    fn drop_one_shot_overlays(&mut self) {}

    /// Frees any derived template type-checking `Program`s (and their `CheckerPool` arena regions)
    /// owned by this driver after diagnostics and `.d.ts` emission have completed, resetting the
    /// active program back to `original_program`. When `clear_overlays` is `true`, in-memory
    /// `.ngtypecheck.ts` overlay texts are also dropped.
    fn release_type_check_program(&mut self, _clear_overlays: bool) {}
}
