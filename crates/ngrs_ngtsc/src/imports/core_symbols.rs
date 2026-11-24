//! Supported `@angular/core` runtime/type symbol table for `r3_symbols` rewriting.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/imports/src/core_symbols.ts`.

/// The module specifier for Angular core.
pub const CORE_MODULE: &str = "@angular/core";

/// Mapping of supported symbols that can be imported while compiling `@angular/core`, paired with
/// the names under which they are exported from `r3_symbols`.
pub const CORE_SUPPORTED_SYMBOLS: &[(&str, &str)] = &[
    ("ɵɵdefineInjectable", "ɵɵdefineInjectable"),
    ("ɵɵdefineService", "ɵɵdefineService"),
    ("ɵɵdefineInjector", "ɵɵdefineInjector"),
    ("ɵɵdefineNgModule", "ɵɵdefineNgModule"),
    ("ɵɵsetNgModuleScope", "ɵɵsetNgModuleScope"),
    ("ɵɵinject", "ɵɵinject"),
    ("ɵɵFactoryDeclaration", "ɵɵFactoryDeclaration"),
    ("ɵsetClassMetadata", "setClassMetadata"),
    ("ɵsetClassMetadataAsync", "setClassMetadataAsync"),
    ("ɵɵInjectableDeclaration", "ɵɵInjectableDeclaration"),
    ("ɵɵInjectorDeclaration", "ɵɵInjectorDeclaration"),
    ("ɵɵNgModuleDeclaration", "ɵɵNgModuleDeclaration"),
    ("ɵNgModuleFactory", "NgModuleFactory"),
    ("ɵnoSideEffects", "ɵnoSideEffects"),
];

/// Looks up the `r3_symbols` export name for `name`, returning `None` if `name` is not in
/// [`CORE_SUPPORTED_SYMBOLS`].
pub fn lookup_core_symbol(name: &str) -> Option<&'static str> {
    CORE_SUPPORTED_SYMBOLS
        .iter()
        .find_map(|&(core_name, r3_name)| (core_name == name).then_some(r3_name))
}

/// Fallible variant of [`validate_and_rewrite_core_symbol`].
pub fn try_validate_and_rewrite_core_symbol(name: &str) -> Result<&'static str, String> {
    lookup_core_symbol(name)
        .ok_or_else(|| format!("Importing unexpected symbol {name} while compiling {CORE_MODULE}"))
}

/// Validates that `name` is a supported `@angular/core` symbol and returns the symbol name by which
/// it is exported from `r3_symbols`.
///
/// Mirrors `validateAndRewriteCoreSymbol` in `@angular/compiler-cli/src/ngtsc/imports/src/core_symbols.ts`.
///
/// # Panics
///
/// Panics if `name` is not present in [`CORE_SUPPORTED_SYMBOLS`].
pub fn validate_and_rewrite_core_symbol(name: &str) -> String {
    match try_validate_and_rewrite_core_symbol(name) {
        Ok(rewritten) => rewritten.to_owned(),
        Err(msg) => panic!("{msg}"),
    }
}
