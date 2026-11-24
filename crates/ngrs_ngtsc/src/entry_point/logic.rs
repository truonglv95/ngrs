//! Entry-point discovery and flat-module resolution helpers.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/entry_point/src/logic.ts` and flat-module
//! entry-point resolution from `@angular/compiler-cli/src/ngtsc/core/src/host.ts`.

use crate::diagnostics::{
    ErrorCode, NgDiagnostic, NgDiagnosticCategory, NgDiagnosticMessageText, ng_error_code,
};
use crate::file_system::{
    AbsoluteFsPath, basename, is_file_system_configured, posix_basename, posix_normalize, resolve,
};
use crate::util::path::normalize_separators;
use crate::util::typescript::is_non_declaration_ts_path;

use super::generator::FlatIndexGenerator;

/// Message emitted for [`ErrorCode::ConfigFlatModuleNoIndex`] when `flatModuleOutFile` is enabled
/// but no unambiguous entry-point `.ts` file can be determined.
pub const FLAT_MODULE_NO_INDEX_MESSAGE: &str =
    "Angular compiler option \"flatModuleOutFile\" requires one and only one .ts file in the \"files\" field.";

/// Resolves the flat module index entry point from `root_files`:
///
/// 1. Filters `root_files` to non-declaration `.ts`/`.tsx` source files (excluding `.d.ts`).
/// 2. If there is only one such file, returns it directly.
/// 3. Otherwise (deprecated fallback), selects the file named `index.ts` with the shortest path
///    (preferring later entries on ties, matching `tsFile.length <= resolvedEntryPoint.length`).
///
/// Mirrors `findFlatIndexEntryPoint` in
/// `@angular/compiler-cli/src/ngtsc/entry_point/src/logic.ts`.
pub fn find_flat_index_entry_point(root_files: &[AbsoluteFsPath]) -> Option<AbsoluteFsPath> {
    let ts_files: Vec<&AbsoluteFsPath> = root_files
        .iter()
        .filter(|file| is_non_declaration_ts_path(file.as_str()))
        .collect();

    if ts_files.len() == 1 {
        return Some(ts_files[0].clone());
    }

    let mut resolved_entry_point: Option<&AbsoluteFsPath> = None;
    for ts_file in ts_files {
        if file_basename_str(ts_file) == "index.ts"
            && resolved_entry_point
                .is_none_or(|prev| ts_file.as_str().len() <= prev.as_str().len())
        {
            resolved_entry_point = Some(ts_file);
        }
    }

    resolved_entry_point.cloned()
}

/// Filters raw `input_files` to non-declaration `.ts`/`.tsx` files and resolves them to
/// [`AbsoluteFsPath`]s.
///
/// Mirrors `normalizedTsInputFiles` construction in `NgCompilerHost.wrap`
/// (`@angular/compiler-cli/src/ngtsc/core/src/host.ts`).
pub fn normalize_entry_point_input_files<S: AsRef<str>>(input_files: &[S]) -> Vec<AbsoluteFsPath> {
    input_files
        .iter()
        .filter(|f| is_non_declaration_ts_path(f.as_ref()))
        .map(|f| {
            if is_file_system_configured() {
                resolve(f.as_ref(), &[])
            } else {
                AbsoluteFsPath::new_unchecked(posix_normalize(&normalize_separators(f.as_ref())))
            }
        })
        .collect()
}

/// Resolves an optional [`FlatIndexGenerator`] when `flat_module_out_file` is configured,
/// returning an [`ErrorCode::ConfigFlatModuleNoIndex`] [`NgDiagnostic`] if no flat-index entry
/// point can be identified among `root_files`.
///
/// Mirrors the flat-module configuration logic in `NgCompilerHost.wrap`
/// (`@angular/compiler-cli/src/ngtsc/core/src/host.ts`).
pub fn resolve_flat_module_entry_point(
    root_files: &[AbsoluteFsPath],
    flat_module_out_file: Option<&str>,
    flat_module_id: Option<&str>,
) -> Result<Option<FlatIndexGenerator>, NgDiagnostic> {
    let Some(out_file) = flat_module_out_file.filter(|s| !s.is_empty()) else {
        return Ok(None);
    };

    let Some(entry_point) = find_flat_index_entry_point(root_files) else {
        return Err(NgDiagnostic {
            category: NgDiagnosticCategory::Error,
            code: ng_error_code(ErrorCode::ConfigFlatModuleNoIndex),
            file: None,
            file_name: None,
            start: None,
            length: None,
            message_text: NgDiagnosticMessageText::Flat(FLAT_MODULE_NO_INDEX_MESSAGE.to_owned()),
            related_information: Vec::new(),
            source: "",
            reports_unnecessary: false,
            reports_deprecated: false,
        });
    };

    let normalized_out_file = normalize_separators(out_file);
    let module_id = flat_module_id
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    Ok(Some(FlatIndexGenerator::new(
        entry_point,
        &normalized_out_file,
        module_id,
    )))
}

fn file_basename_str(path: &AbsoluteFsPath) -> String {
    if is_file_system_configured() {
        basename(path.as_str(), None).into_string()
    } else {
        let normalized = normalize_separators(path.as_str());
        posix_basename(&normalized, None).into_string()
    }
}
