//! Import rewriting (`ImportRewriter`, `NoopImportRewriter`, and `R3SymbolsImportRewriter`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/imports/src/core.ts`.

use std::sync::Arc;

pub use super::core_symbols::validate_and_rewrite_core_symbol;
use super::core_symbols::CORE_MODULE;
use crate::util::path::relative_path_between;

/// Rewrites imports of symbols being written into generated code.
///
/// Mirrors `ImportRewriter` in `@angular/compiler-cli/src/ngtsc/imports/src/core.ts`.
pub trait ImportRewriter {
    /// Optionally rewrites a reference to an imported symbol, changing either the binding prefix or
    /// the symbol name itself.
    fn rewrite_symbol(&self, symbol: &str, specifier: &str) -> String;

    /// Optionally rewrites `specifier` in the context of `in_context_of_file`.
    fn rewrite_specifier(&self, specifier: &str, in_context_of_file: &str) -> String;

    /// Optionally rewrites the identifier of a namespace import.
    fn rewrite_namespace_import_identifier(&self, specifier: &str, module_name: &str) -> String;
}

impl<T: ImportRewriter + ?Sized> ImportRewriter for &T {
    fn rewrite_symbol(&self, symbol: &str, specifier: &str) -> String {
        (**self).rewrite_symbol(symbol, specifier)
    }

    fn rewrite_specifier(&self, specifier: &str, in_context_of_file: &str) -> String {
        (**self).rewrite_specifier(specifier, in_context_of_file)
    }

    fn rewrite_namespace_import_identifier(&self, specifier: &str, module_name: &str) -> String {
        (**self).rewrite_namespace_import_identifier(specifier, module_name)
    }
}

impl<T: ImportRewriter + ?Sized> ImportRewriter for Box<T> {
    fn rewrite_symbol(&self, symbol: &str, specifier: &str) -> String {
        (**self).rewrite_symbol(symbol, specifier)
    }

    fn rewrite_specifier(&self, specifier: &str, in_context_of_file: &str) -> String {
        (**self).rewrite_specifier(specifier, in_context_of_file)
    }

    fn rewrite_namespace_import_identifier(&self, specifier: &str, module_name: &str) -> String {
        (**self).rewrite_namespace_import_identifier(specifier, module_name)
    }
}

impl<T: ImportRewriter + ?Sized> ImportRewriter for Arc<T> {
    fn rewrite_symbol(&self, symbol: &str, specifier: &str) -> String {
        (**self).rewrite_symbol(symbol, specifier)
    }

    fn rewrite_specifier(&self, specifier: &str, in_context_of_file: &str) -> String {
        (**self).rewrite_specifier(specifier, in_context_of_file)
    }

    fn rewrite_namespace_import_identifier(&self, specifier: &str, module_name: &str) -> String {
        (**self).rewrite_namespace_import_identifier(specifier, module_name)
    }
}

/// [`ImportRewriter`] implementation that performs no rewriting.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoopImportRewriter;

impl ImportRewriter for NoopImportRewriter {
    #[inline]
    fn rewrite_symbol(&self, symbol: &str, _specifier: &str) -> String {
        symbol.to_owned()
    }

    #[inline]
    fn rewrite_specifier(&self, specifier: &str, _in_context_of_file: &str) -> String {
        specifier.to_owned()
    }

    #[inline]
    fn rewrite_namespace_import_identifier(&self, specifier: &str, _module_name: &str) -> String {
        specifier.to_owned()
    }
}

/// [`ImportRewriter`] that rewrites imports from `@angular/core` to be imported relatively from the
/// internal `r3_symbols.ts` file instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct R3SymbolsImportRewriter {
    r3_symbols_path: String,
}

impl R3SymbolsImportRewriter {
    /// Creates an [`R3SymbolsImportRewriter`] targeting `r3_symbols_path`.
    pub fn new(r3_symbols_path: impl Into<String>) -> Self {
        Self {
            r3_symbols_path: r3_symbols_path.into(),
        }
    }

    /// Returns the configured path to `r3_symbols.ts`.
    #[inline]
    pub fn r3_symbols_path(&self) -> &str {
        &self.r3_symbols_path
    }
}

impl ImportRewriter for R3SymbolsImportRewriter {
    fn rewrite_symbol(&self, symbol: &str, specifier: &str) -> String {
        if specifier != CORE_MODULE {
            return symbol.to_owned();
        }
        validate_and_rewrite_core_symbol(symbol)
    }

    fn rewrite_specifier(&self, specifier: &str, in_context_of_file: &str) -> String {
        if specifier != CORE_MODULE {
            return specifier.to_owned();
        }
        relative_path_between(in_context_of_file, &self.r3_symbols_path).unwrap_or_else(|| {
            panic!(
                "Failed to rewrite import inside {CORE_MODULE}: {in_context_of_file} -> {}",
                self.r3_symbols_path
            )
        })
    }

    #[inline]
    fn rewrite_namespace_import_identifier(&self, specifier: &str, _module_name: &str) -> String {
        specifier.to_owned()
    }
}
