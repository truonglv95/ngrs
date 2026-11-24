//! Path manipulation helpers for `ngtsc`.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/util/src/path.ts` and path helpers from
//! `@angular/compiler-cli/src/ngtsc/file_system/src/util.ts`.

use tsrs_core::tspath::{
    ComparePathsOptions, EncodedRootLength, get_directory_path, get_encoded_root_length,
    get_relative_path_from_directory, normalize_path, normalize_slashes, path_is_relative,
};

/// Converts Windows-style `\` separators to POSIX `/` separators.
#[inline]
pub fn normalize_separators(path: &str) -> String {
    normalize_slashes(path)
}

/// Removes a `.d.ts`, `.ts`, `.tsx`, or `.js` extension from a file name, matching Angular's
/// `stripExtension` (`/(?:\.d)?\.ts$|\.tsx$|\.js$/`).
#[inline]
pub fn strip_extension(path: &str) -> &str {
    path.strip_suffix(".d.ts")
        .or_else(|| path.strip_suffix(".ts"))
        .or_else(|| path.strip_suffix(".tsx"))
        .or_else(|| path.strip_suffix(".js"))
        .unwrap_or(path)
}

/// Converts a relative path into a valid relative module specifier starting with `./` or `../`.
pub fn to_relative_import(relative_path: &str) -> String {
    let normalized = normalize_separators(relative_path);
    if path_is_relative(&normalized) {
        normalized
    } else {
        format!("./{normalized}")
    }
}

/// Computes the extensionless relative module specifier from file `from` to file `to`, returning
/// `None` if `to` resolves to the exact directory of `from` or if the paths do not share a root.
///
/// Mirrors `relativePathBetween` in `@angular/compiler-cli/src/ngtsc/util/src/path.ts`.
pub fn relative_path_between(from: &str, to: &str) -> Option<String> {
    let norm_from = resolve_for_comparison(from);
    let norm_to = resolve_for_comparison(to);

    let from_root = get_encoded_root_length(&norm_from);
    let to_root = get_encoded_root_length(&norm_to);
    if (from_root == EncodedRootLength::Relative) != (to_root == EncodedRootLength::Relative) {
        return None;
    }

    let from_dir = get_directory_path(&norm_from);
    let opts = ComparePathsOptions {
        use_case_sensitive_file_names: true,
        current_directory: "/".to_owned(),
    };
    let rel = get_relative_path_from_directory(&from_dir, &norm_to, &opts);
    // If paths were on different disk volumes (e.g. `c:/` vs `d:/`), TypeScript returns an
    // absolute path instead of a relative one.
    if get_encoded_root_length(&rel) != EncodedRootLength::Relative {
        return None;
    }

    let stripped = strip_extension(&rel);
    if stripped.is_empty() || stripped == "." {
        None
    } else {
        Some(to_relative_import(stripped))
    }
}

/// Attempts to generate a project-relative path for `file_name` against `root_dirs`.
///
/// Mirrors `getProjectRelativePath` in `@angular/compiler-cli/src/ngtsc/util/src/path.ts`.
pub fn get_project_relative_path<S, F>(
    file_name: &str,
    root_dirs: &[S],
    get_canonical_file_name: F,
) -> Option<String>
where
    S: AsRef<str>,
    F: Fn(&str) -> String,
{
    let file_path = resolve_for_comparison(&get_canonical_file_name(file_name));
    let opts = ComparePathsOptions {
        use_case_sensitive_file_names: true,
        current_directory: "/".to_owned(),
    };

    for root_dir in root_dirs {
        let canonical_root = resolve_for_comparison(&get_canonical_file_name(root_dir.as_ref()));
        if (get_encoded_root_length(&canonical_root) == EncodedRootLength::Relative)
            != (get_encoded_root_length(&file_path) == EncodedRootLength::Relative)
        {
            continue;
        }
        let rel = get_relative_path_from_directory(&canonical_root, &file_path, &opts);
        if get_encoded_root_length(&rel) == EncodedRootLength::Relative && !rel.starts_with("..") {
            return Some(rel);
        }
    }

    None
}

fn resolve_for_comparison(path: &str) -> String {
    let slashed = normalize_slashes(path);
    if get_encoded_root_length(&slashed) == EncodedRootLength::Relative {
        normalize_path(&format!("/{slashed}"))
    } else {
        normalize_path(&slashed)
    }
}
