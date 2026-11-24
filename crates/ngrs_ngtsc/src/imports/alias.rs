//! Aliasing hosts and `AliasStrategy` for directive/pipe re-exports across `NgModule`s.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/imports/src/alias.ts`.

use std::sync::Arc;

use ngrs_compiler::output::output_ast::{Expression, ExternalExpr, ExternalReference};
use tsrs_ast::SourceFile;
use tsrs_core::P;

use super::emitter::{
    EmittedReference, ImportFlags, ImportedFile, ReferenceEmitResult, ReferenceEmitStrategy,
    UnifiedModulesHost,
};
use super::references::Reference;
use crate::reflection::{ClassDeclaration, ReflectionHost};
use crate::util::typescript::get_source_file;

/// Host for the aliasing system, allowing alternative exports/imports of directives and pipes.
///
/// Mirrors `AliasingHost` in `@angular/compiler-cli/src/ngtsc/imports/src/alias.ts`.
pub trait AliasingHost {
    /// Controls whether any alias re-exports are rendered into `.d.ts` files.
    fn alias_exports_in_dts(&self) -> bool;

    /// Determines a name by which `ref_` should be re-exported from `context`, or `None` if no
    /// alias export should be generated.
    fn maybe_alias_symbol_as(
        &self,
        ref_: &Reference<ClassDeclaration>,
        context: P<SourceFile>,
        ng_module_name: &str,
        is_re_export: bool,
    ) -> Option<String>;

    /// Determines an [`Expression`] by which `decl` should be imported from `via` using an alias
    /// export, or `None` if normal import rules should be used.
    fn get_alias_in(
        &self,
        decl: &ClassDeclaration,
        via: P<SourceFile>,
        is_re_export: bool,
    ) -> Option<Expression>;
}

impl<T: AliasingHost + ?Sized> AliasingHost for &T {
    fn alias_exports_in_dts(&self) -> bool {
        (**self).alias_exports_in_dts()
    }

    fn maybe_alias_symbol_as(
        &self,
        ref_: &Reference<ClassDeclaration>,
        context: P<SourceFile>,
        ng_module_name: &str,
        is_re_export: bool,
    ) -> Option<String> {
        (**self).maybe_alias_symbol_as(ref_, context, ng_module_name, is_re_export)
    }

    fn get_alias_in(
        &self,
        decl: &ClassDeclaration,
        via: P<SourceFile>,
        is_re_export: bool,
    ) -> Option<Expression> {
        (**self).get_alias_in(decl, via, is_re_export)
    }
}

impl<T: AliasingHost + ?Sized> AliasingHost for Box<T> {
    fn alias_exports_in_dts(&self) -> bool {
        (**self).alias_exports_in_dts()
    }

    fn maybe_alias_symbol_as(
        &self,
        ref_: &Reference<ClassDeclaration>,
        context: P<SourceFile>,
        ng_module_name: &str,
        is_re_export: bool,
    ) -> Option<String> {
        (**self).maybe_alias_symbol_as(ref_, context, ng_module_name, is_re_export)
    }

    fn get_alias_in(
        &self,
        decl: &ClassDeclaration,
        via: P<SourceFile>,
        is_re_export: bool,
    ) -> Option<Expression> {
        (**self).get_alias_in(decl, via, is_re_export)
    }
}

impl<T: AliasingHost + ?Sized> AliasingHost for Arc<T> {
    fn alias_exports_in_dts(&self) -> bool {
        (**self).alias_exports_in_dts()
    }

    fn maybe_alias_symbol_as(
        &self,
        ref_: &Reference<ClassDeclaration>,
        context: P<SourceFile>,
        ng_module_name: &str,
        is_re_export: bool,
    ) -> Option<String> {
        (**self).maybe_alias_symbol_as(ref_, context, ng_module_name, is_re_export)
    }

    fn get_alias_in(
        &self,
        decl: &ClassDeclaration,
        via: P<SourceFile>,
        is_re_export: bool,
    ) -> Option<Expression> {
        (**self).get_alias_in(decl, via, is_re_export)
    }
}

/// [`AliasingHost`] that generates and consumes alias re-exports when module names for each file
/// are determined by a [`UnifiedModulesHost`].
///
/// Mirrors `UnifiedModulesAliasingHost` in `alias.ts`.
pub struct UnifiedModulesAliasingHost<H> {
    unified_modules_host: H,
}

impl<H: UnifiedModulesHost> UnifiedModulesAliasingHost<H> {
    /// Creates a new [`UnifiedModulesAliasingHost`].
    pub fn new(unified_modules_host: H) -> Self {
        Self {
            unified_modules_host,
        }
    }

    fn alias_name(&self, decl: &ClassDeclaration, context: P<SourceFile>) -> String {
        let sf_opt = get_source_file(decl.node);
        let decl_file_name = sf_opt
            .as_deref()
            .map_or(decl.source_file_path.as_str(), SourceFile::file_name);
        let decl_module = self
            .unified_modules_host
            .file_name_to_module_name(decl_file_name, context.file_name());

        // Escape anything outside `[a-zA-Z0-9/_]` as `_`, and replace `/` with `$`.
        let replaced: String = decl_module
            .chars()
            .map(|c| {
                if c == '/' {
                    '$'
                } else if c.is_ascii_alphanumeric() || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();

        format!("ɵng${replaced}$${}", decl.name)
    }
}

impl<H: UnifiedModulesHost> AliasingHost for UnifiedModulesAliasingHost<H> {
    #[inline]
    fn alias_exports_in_dts(&self) -> bool {
        false
    }

    fn maybe_alias_symbol_as(
        &self,
        ref_: &Reference<ClassDeclaration>,
        context: P<SourceFile>,
        _ng_module_name: &str,
        is_re_export: bool,
    ) -> Option<String> {
        if !is_re_export {
            return None;
        }
        Some(self.alias_name(&ref_.node, context))
    }

    fn get_alias_in(
        &self,
        decl: &ClassDeclaration,
        via: P<SourceFile>,
        is_re_export: bool,
    ) -> Option<Expression> {
        if !is_re_export {
            return None;
        }
        let module_name = self
            .unified_modules_host
            .file_name_to_module_name(via.file_name(), via.file_name());
        Some(Expression::External(ExternalExpr::new(
            ExternalReference::new(Some(module_name), Some(self.alias_name(decl, via))),
            None,
            None,
            None,
        )))
    }
}

/// [`AliasingHost`] that exports directives/pipes from any file containing an `NgModule` in which
/// they are declared/exported under a private `ɵngExportɵ...` symbol name.
///
/// Mirrors `PrivateExportAliasingHost` in `alias.ts`.
pub struct PrivateExportAliasingHost<R> {
    host: R,
}

impl<R: ReflectionHost> PrivateExportAliasingHost<R> {
    /// Creates a new [`PrivateExportAliasingHost`].
    pub fn new(host: R) -> Self {
        Self { host }
    }
}

impl<R: ReflectionHost> AliasingHost for PrivateExportAliasingHost<R> {
    #[inline]
    fn alias_exports_in_dts(&self) -> bool {
        true
    }

    fn maybe_alias_symbol_as(
        &self,
        ref_: &Reference<ClassDeclaration>,
        context: P<SourceFile>,
        ng_module_name: &str,
        _is_re_export: bool,
    ) -> Option<String> {
        if ref_.has_owning_module_guess() {
            return None;
        }

        let exports = self
            .host
            .get_exports_of_module(context.as_node())
            .unwrap_or_else(|| {
                panic!("Could not determine the exports of: {}", context.file_name())
            });

        if exports.values().any(|value| value.node == ref_.node.node) {
            return None;
        }

        Some(format!("ɵngExportɵ{ng_module_name}ɵ{}", ref_.node.name))
    }

    #[inline]
    fn get_alias_in(
        &self,
        _decl: &ClassDeclaration,
        _via: P<SourceFile>,
        _is_re_export: bool,
    ) -> Option<Expression> {
        None
    }
}

/// [`ReferenceEmitStrategy`] that emits the `alias` attached to a [`Reference`], unless
/// [`ImportFlags::NoAliasing`] is set.
///
/// Mirrors `AliasStrategy` in `alias.ts`.
#[derive(Debug, Clone, Copy, Default)]
pub struct AliasStrategy;

impl AliasStrategy {
    pub const fn new() -> Self {
        Self
    }
}

impl ReferenceEmitStrategy for AliasStrategy {
    fn emit(
        &self,
        ref_: &Reference,
        _context: P<SourceFile>,
        import_mode: ImportFlags,
    ) -> Option<ReferenceEmitResult> {
        if import_mode.contains(ImportFlags::NoAliasing) {
            return None;
        }
        let alias = ref_.alias.as_ref()?;
        Some(ReferenceEmitResult::Emitted(EmittedReference::new(
            alias.clone(),
            ImportedFile::Unknown,
        )))
    }
}
