//! Provenance of loaded source file or source-map content.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/sourcemaps/src/content_origin.ts`.

/// Describes where the content for a source file or source-map originated.
///
/// Mirrors `ContentOrigin` in `@angular/compiler-cli/src/ngtsc/sourcemaps/src/content_origin.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContentOrigin {
    /// Provided programmatically when calling `SourceFileLoader::load_source_file`.
    Provided,
    /// Extracted inline from the referring file (`data:application/json;...;base64,...` or `sourcesContent`).
    Inline,
    /// Loaded from the file system via an explicit `sourceMappingURL` comment or implied `.map` path.
    FileSystem,
}
