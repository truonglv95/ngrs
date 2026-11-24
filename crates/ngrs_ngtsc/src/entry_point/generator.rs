//! Flat module index source generation and `FlatIndexGenerator`.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/entry_point/src/generator.ts`.

use tsrs_ast::{ExternalModuleIndicatorOptions, SourceFile, SourceFileParseOptions};
use tsrs_core::tspath::{self, Path};
use tsrs_core::{P, ScriptKind};
use tsrs_parser::parse_source_file_owned;

use crate::file_system::{
    AbsoluteFsPath, dirname, is_file_system_configured, join, posix_dirname, posix_join,
};
use crate::util::path::{
    normalize_separators, relative_path_between, strip_extension, to_relative_import,
};

/// Computes the TypeScript source text of a generated flat module bundle index shim
/// at `flat_index_path` re-exporting all public symbols from `entry_point`.
///
/// Mirrors `FlatIndexGenerator.makeTopLevelShim` contents generation in
/// `@angular/compiler-cli/src/ngtsc/entry_point/src/generator.ts`.
pub fn flat_module_entry_point_source(flat_index_path: &str, entry_point: &str) -> String {
    let relative_entry_point = relative_path_between(flat_index_path, entry_point)
        .unwrap_or_else(|| to_relative_import(strip_extension(&normalize_separators(entry_point))));

    format!(
        "/**\n * Generated bundle index. Do not edit.\n */\n\nexport * from '{relative_entry_point}';\n"
    )
}

/// Computes the normalized `.ts` path for a generated flat module index shim adjacent to
/// `entry_point` from `relative_flat_index_path`.
///
/// Mirrors `join(dirname(entryPoint), relativeFlatIndexPath).replace(/\.js$/, '') + '.ts'`
/// in `@angular/compiler-cli/src/ngtsc/entry_point/src/generator.ts`.
pub fn resolve_flat_index_path(
    entry_point: &AbsoluteFsPath,
    relative_flat_index_path: &str,
) -> AbsoluteFsPath {
    let normalized_rel = normalize_separators(relative_flat_index_path);
    let joined = if is_file_system_configured() {
        join(dirname(entry_point).as_str(), &[normalized_rel.as_str()])
    } else {
        let entry_dir = posix_dirname(entry_point.as_str());
        posix_join(&entry_dir, &[normalized_rel.as_str()])
    };

    let without_js_or_ts = joined
        .strip_suffix(".js")
        .or_else(|| joined.strip_suffix(".ts"))
        .unwrap_or(&joined);
    AbsoluteFsPath::new_unchecked(format!("{without_js_or_ts}.ts"))
}

/// Top-level shim generator that synthesizes a flat module bundle index `.ts` `SourceFile`
/// re-exporting `export *` from the library's resolved `entry_point`.
///
/// Mirrors `FlatIndexGenerator` in `@angular/compiler-cli/src/ngtsc/entry_point/src/generator.ts`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlatIndexGenerator {
    /// Resolved main entry-point file of the library.
    pub entry_point: AbsoluteFsPath,
    /// Generated `.ts` path of the flat module index shim.
    pub flat_index_path: AbsoluteFsPath,
    /// Optional AMD/UMD flat module name (`flatModuleId`).
    pub module_name: Option<String>,
}

impl FlatIndexGenerator {
    /// Flat index shims are always emitted as `.js` and `.d.ts` artifacts.
    pub const SHOULD_EMIT: bool = true;

    /// Constructs a new [`FlatIndexGenerator`] for `entry_point`, `relative_flat_index_path`
    /// (`flatModuleOutFile`), and optional `module_name` (`flatModuleId`).
    pub fn new(
        entry_point: AbsoluteFsPath,
        relative_flat_index_path: &str,
        module_name: Option<String>,
    ) -> Self {
        let flat_index_path = resolve_flat_index_path(&entry_point, relative_flat_index_path);
        let module_name = module_name.filter(|m| !m.is_empty());
        Self {
            entry_point,
            flat_index_path,
            module_name,
        }
    }

    /// Whether TypeScript emit should include this generated shim (`true`).
    #[inline]
    pub fn should_emit(&self) -> bool {
        Self::SHOULD_EMIT
    }

    /// Generates the TypeScript source text of the flat module bundle index shim.
    pub fn source_text(&self) -> String {
        flat_module_entry_point_source(self.flat_index_path.as_str(), self.entry_point.as_str())
    }

    /// Parses and returns the generated top-level `SourceFile` shim.
    pub fn make_top_level_shim(&self) -> P<SourceFile> {
        let contents = self.source_text();
        let file_name = self.flat_index_path.as_str().to_owned();
        let path = Path::from(tspath::get_canonical_file_name(&file_name, true));
        let parse_opts = SourceFileParseOptions {
            file_name,
            path,
            external_module_indicator_options: ExternalModuleIndicatorOptions::default(),
        };
        parse_source_file_owned(parse_opts, contents, ScriptKind::TS)
    }
}
