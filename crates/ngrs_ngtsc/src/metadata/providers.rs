//! Transitive provider status resolution (`ExportedProviderStatusResolver`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/metadata/src/providers.ts`.

use std::cell::RefCell;

use rustc_hash::FxHashSet;

use crate::imports::Reference;
use crate::reflection::ClassDeclaration;

use super::api::MetadataReader;

/// Determines whether types may export DI providers to importing `NgModule`s by transitively
/// walking the `NgModule` and standalone component import graph.
///
/// Mirrors `ExportedProviderStatusResolver` in
/// `@angular/compiler-cli/src/ngtsc/metadata/src/providers.ts`.
pub struct ExportedProviderStatusResolver<R> {
    meta_reader: R,
    calculating: RefCell<FxHashSet<ClassDeclaration>>,
}

impl<R: MetadataReader> ExportedProviderStatusResolver<R> {
    /// Creates a new [`ExportedProviderStatusResolver`].
    pub fn new(meta_reader: R) -> Self {
        Self {
            meta_reader,
            calculating: RefCell::new(FxHashSet::default()),
        }
    }

    /// Returns `true` if `ref_` may export providers to `NgModule`s that import it.
    pub fn may_export_providers(&self, ref_: &Reference<ClassDeclaration>) -> bool {
        self.may_export_providers_inner(ref_, None)
    }

    /// Returns `true` if `ref_` may export providers, invoking `dependency_callback` for every
    /// visited type in the transitive import graph.
    pub fn may_export_providers_with_callback<F>(
        &self,
        ref_: &Reference<ClassDeclaration>,
        mut dependency_callback: F,
    ) -> bool
    where
        F: FnMut(&Reference<ClassDeclaration>),
    {
        self.may_export_providers_inner(ref_, Some(&mut dependency_callback))
    }

    fn may_export_providers_inner(
        &self,
        ref_: &Reference<ClassDeclaration>,
        mut dependency_callback: Option<&mut (dyn FnMut(&Reference<ClassDeclaration>) + '_)>,
    ) -> bool {
        if !self.calculating.borrow_mut().insert(ref_.node.clone()) {
            // Treat cyclic edges as not contributing providers.
            return false;
        }

        if let Some(cb) = dependency_callback.as_deref_mut() {
            cb(ref_);
        }

        let result = self.compute_provider_status(ref_, dependency_callback);
        self.calculating.borrow_mut().remove(&ref_.node);
        result
    }

    fn compute_provider_status(
        &self,
        ref_: &Reference<ClassDeclaration>,
        mut dependency_callback: Option<&mut (dyn FnMut(&Reference<ClassDeclaration>) + '_)>,
    ) -> bool {
        if let Some(dir_meta) = self.meta_reader.get_directive_metadata(ref_) {
            if !dir_meta.is_component || !dir_meta.is_standalone {
                return false;
            }
            if dir_meta.assumed_to_export_providers {
                return true;
            }
            for imp in dir_meta.imports.as_deref().unwrap_or(&[]) {
                if self.may_export_providers_inner(
                    imp,
                    dependency_callback.as_deref_mut(),
                ) {
                    return true;
                }
            }
            return false;
        }

        if self.meta_reader.get_pipe_metadata(ref_).is_some() {
            return false;
        }

        if let Some(ng_module_meta) = self.meta_reader.get_ng_module_metadata(ref_) {
            if ng_module_meta.may_declare_providers {
                return true;
            }
            for imp in &ng_module_meta.imports {
                if self.may_export_providers_inner(
                    imp,
                    dependency_callback.as_deref_mut(),
                ) {
                    return true;
                }
            }
            return false;
        }

        false
    }
}
