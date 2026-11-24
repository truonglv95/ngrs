//! Filename and module-name helpers for generated Angular shims.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/shims/src/util.ts`.
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/shims/src/util.ts`

use crate::file_system::{AbsoluteFsPath, try_absolute_from};

/// Replaces a trailing `.ts` or `.tsx` extension (case-insensitive) of `file_name` with `suffix`.
///
/// Mirrors `makeShimFileName` in `@angular/compiler-cli/src/ngtsc/shims/src/util.ts`.
pub fn make_shim_file_name(file_name: &AbsoluteFsPath, suffix: &str) -> AbsoluteFsPath {
    let raw = file_name.as_str();
    let replaced = if raw.len() >= 4 && raw[raw.len() - 4..].eq_ignore_ascii_case(".tsx") {
        format!("{}{suffix}", &raw[..raw.len() - 4])
    } else if raw.len() >= 3 && raw[raw.len() - 3..].eq_ignore_ascii_case(".ts") {
        format!("{}{suffix}", &raw[..raw.len() - 3])
    } else {
        raw.to_owned()
    };

    try_absolute_from(&replaced).unwrap_or_else(|_| AbsoluteFsPath::new_unchecked(replaced))
}

/// Computes the generated module name for a shim originating from `original_file_name` and
/// `original_module_name`.
///
/// Mirrors `generatedModuleName` in `@angular/compiler-cli/src/ngtsc/shims/src/util.ts`.
pub fn generated_module_name(
    original_module_name: &str,
    original_file_name: &str,
    gen_suffix: &str,
) -> String {
    if original_file_name.ends_with("/index.ts") {
        format!("{original_module_name}/index{gen_suffix}")
    } else {
        format!("{original_module_name}{gen_suffix}")
    }
}
