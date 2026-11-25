//! Fast substring pre-check determining whether a file may contain partial declarations
//! (`needs_linking`).
//!
//! 1:1 port of `@angular/compiler-cli/linker/src/file_linker/needs_linking.ts`.

use super::partial_linkers::partial_linker_selector::DECLARATION_FUNCTIONS;

/// Determines if the provided `source` file content may need to be processed by the Ivy Linker
/// (i.e. whether it contains any `ɵɵngDeclare*` partial declaration function name).
///
/// If `false` is returned, parsing and AST linking of the file can be safely skipped.
///
/// Mirrors `needsLinking` in `@angular/compiler-cli/linker/src/file_linker/needs_linking.ts`.
#[inline]
pub fn needs_linking(_path: &str, source: &str) -> bool {
    DECLARATION_FUNCTIONS.iter().any(|&fn_name| source.contains(fn_name))
}
