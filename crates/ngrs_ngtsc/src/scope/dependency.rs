//! External `.d.ts` `NgModule` export scope resolver (`DtsModuleScopeResolver` and
//! `MetadataDtsModuleScopeResolver`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/scope/src/dependency.ts`.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use rustc_hash::{FxHashMap, FxHashSet};
use tsrs_ast::SourceFile;
use tsrs_core::P;

use crate::imports::{AliasingHost, Reference};
use crate::metadata::MetadataReader;
use crate::reflection::ClassDeclaration;
use crate::util::typescript::{get_source_file, is_dts_path, is_from_dts_file};

use super::api::{ExportScope, ScopeData, ScopeDependency};

/// Resolves the [`ExportScope`] of an external `.d.ts` `NgModule`.
pub trait DtsModuleScopeResolver {
    fn resolve(&self, ref_: &Reference<ClassDeclaration>) -> Option<ExportScope>;
}

impl<T: DtsModuleScopeResolver + ?Sized> DtsModuleScopeResolver for &T {
    fn resolve(&self, ref_: &Reference<ClassDeclaration>) -> Option<ExportScope> {
        (**self).resolve(ref_)
    }
}

impl<T: DtsModuleScopeResolver + ?Sized> DtsModuleScopeResolver for Box<T> {
    fn resolve(&self, ref_: &Reference<ClassDeclaration>) -> Option<ExportScope> {
        (**self).resolve(ref_)
    }
}

impl<T: DtsModuleScopeResolver + ?Sized> DtsModuleScopeResolver for Rc<T> {
    fn resolve(&self, ref_: &Reference<ClassDeclaration>) -> Option<ExportScope> {
        (**self).resolve(ref_)
    }
}

impl<T: DtsModuleScopeResolver + ?Sized> DtsModuleScopeResolver for Arc<T> {
    fn resolve(&self, ref_: &Reference<ClassDeclaration>) -> Option<ExportScope> {
        (**self).resolve(ref_)
    }
}

/// Reads Angular metadata from `.d.ts` `NgModule` declarations and computes their transitive
/// [`ExportScope`], applying shallow re-export aliases when an [`AliasingHost`] is configured.
///
/// Mirrors `MetadataDtsModuleScopeResolver` in
/// `@angular/compiler-cli/src/ngtsc/scope/src/dependency.ts`.
pub struct MetadataDtsModuleScopeResolver<'a, R> {
    dts_meta_reader: R,
    aliasing_host: Option<Box<dyn AliasingHost + 'a>>,
    cache: RefCell<FxHashMap<ClassDeclaration, Option<ExportScope>>>,
    resolving: RefCell<FxHashSet<ClassDeclaration>>,
}

impl<'a, R: MetadataReader> MetadataDtsModuleScopeResolver<'a, R> {
    /// Creates a new [`MetadataDtsModuleScopeResolver`].
    pub fn new(dts_meta_reader: R, aliasing_host: Option<Box<dyn AliasingHost + 'a>>) -> Self {
        Self {
            dts_meta_reader,
            aliasing_host,
            cache: RefCell::new(FxHashMap::default()),
            resolving: RefCell::new(FxHashSet::default()),
        }
    }

    fn maybe_alias(
        &self,
        dep: ScopeDependency,
        maybe_alias_from: Option<P<SourceFile>>,
        is_re_export: bool,
    ) -> ScopeDependency {
        let Some(aliasing_host) = &self.aliasing_host else {
            return dep;
        };
        let Some(via_sf) = maybe_alias_from else {
            return dep;
        };
        let ref_ = dep.ref_();
        if get_source_file(ref_.node.node) == Some(via_sf) {
            return dep;
        }
        let Some(alias) = aliasing_host.get_alias_in(&ref_.node, via_sf, is_re_export) else {
            return dep;
        };
        let aliased_ref = ref_.clone_with_alias(alias);
        dep.with_ref(aliased_ref)
    }
}

impl<R: MetadataReader> DtsModuleScopeResolver for MetadataDtsModuleScopeResolver<'_, R> {
    fn resolve(&self, ref_: &Reference<ClassDeclaration>) -> Option<ExportScope> {
        let clazz = &ref_.node;
        let is_dts = is_from_dts_file(clazz.node) || is_dts_path(&clazz.source_file_path);
        assert!(
            is_dts,
            "Debug error: DtsModuleScopeResolver.resolve({:?} from {}), but not a .d.ts file",
            ref_.debug_name(),
            clazz.source_file_path
        );

        if let Some(cached) = self.cache.borrow().get(clazz) {
            return cached.clone();
        }

        if !self.resolving.borrow_mut().insert(clazz.clone()) {
            return None;
        }

        let source_file = get_source_file(clazz.node);
        let Some(meta) = self.dts_meta_reader.get_ng_module_metadata(ref_) else {
            self.resolving.borrow_mut().remove(clazz);
            self.cache.borrow_mut().insert(clazz.clone(), None);
            return None;
        };

        let mut declarations = FxHashSet::default();
        for decl_ref in &meta.declarations {
            declarations.insert(decl_ref.node.clone());
        }

        let mut dependencies = Vec::new();

        for export_ref in &meta.exports {
            if let Some(directive) = self.dts_meta_reader.get_directive_metadata(export_ref) {
                let is_re_export = !declarations.contains(&export_ref.node);
                dependencies.push(self.maybe_alias(
                    ScopeDependency::Directive(directive),
                    source_file,
                    is_re_export,
                ));
                continue;
            }

            if let Some(pipe) = self.dts_meta_reader.get_pipe_metadata(export_ref) {
                let is_re_export = !declarations.contains(&export_ref.node);
                dependencies.push(self.maybe_alias(
                    ScopeDependency::Pipe(pipe),
                    source_file,
                    is_re_export,
                ));
                continue;
            }

            if let Some(export_scope) = self.resolve(export_ref) {
                if self.aliasing_host.is_none() {
                    dependencies.extend(export_scope.exported.dependencies);
                } else {
                    for dep in export_scope.exported.dependencies {
                        dependencies.push(self.maybe_alias(dep, source_file, true));
                    }
                }
            }
        }

        self.resolving.borrow_mut().remove(clazz);

        let export_scope = ExportScope {
            exported: ScopeData {
                dependencies,
                is_poisoned: meta.is_poisoned,
            },
        };
        self.cache
            .borrow_mut()
            .insert(clazz.clone(), Some(export_scope.clone()));
        Some(export_scope)
    }
}
