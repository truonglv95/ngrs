//! External `.d.ts` `NgModule` export scope resolver (`DtsModuleScopeResolver` and
//! `MetadataDtsModuleScopeResolver`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/scope/src/dependency.ts`.

use std::rc::Rc;
use std::sync::{Arc, RwLock};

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
    cache: Arc<RwLock<FxHashMap<ClassDeclaration, Option<ExportScope>>>>,
}

/// Thread-safe (`Send + Sync`) `.d.ts` `NgModule` scope resolver sharing its `ExportScope` cache
/// with [`MetadataDtsModuleScopeResolver`] when no [`AliasingHost`] is configured.
pub struct ParallelMetadataDtsModuleScopeResolver<R> {
    dts_meta_reader: R,
    cache: Arc<RwLock<FxHashMap<ClassDeclaration, Option<ExportScope>>>>,
}

impl<R: MetadataReader> ParallelMetadataDtsModuleScopeResolver<R> {
    fn resolve_inner(
        &self,
        ref_: &Reference<ClassDeclaration>,
        resolving: &mut FxHashSet<ClassDeclaration>,
    ) -> (Option<ExportScope>, bool) {
        let clazz = &ref_.node;
        let is_dts = is_from_dts_file(clazz.node) || is_dts_path(&clazz.source_file_path);
        assert!(
            is_dts,
            "Debug error: DtsModuleScopeResolver.resolve({:?} from {}), but not a .d.ts file",
            ref_.debug_name(),
            clazz.source_file_path
        );

        if let Some(cached) = self.cache.read().unwrap().get(clazz) {
            return (cached.clone(), false);
        }

        // Per-thread recursion guard: only detects genuine circular `.d.ts` NgModule re-export
        // cycles on the current thread's call stack, never colliding with sibling Rayon threads
        // concurrently resolving shared transitive modules (e.g. `ɵInternalFormsSharedModule`).
        if !resolving.insert(clazz.clone()) {
            return (None, true);
        }

        let Some(meta) = self.dts_meta_reader.get_ng_module_metadata(ref_) else {
            resolving.remove(clazz);
            self.cache.write().unwrap().insert(clazz.clone(), None);
            return (None, false);
        };

        let mut dependencies = Vec::new();
        let mut hit_cycle = false;
        for export_ref in &meta.exports {
            if let Some(directive) = self.dts_meta_reader.get_directive_metadata(export_ref) {
                dependencies.push(ScopeDependency::Directive(Arc::new(directive)));
                continue;
            }
            if let Some(pipe) = self.dts_meta_reader.get_pipe_metadata(export_ref) {
                dependencies.push(ScopeDependency::Pipe(Arc::new(pipe)));
                continue;
            }
            let (sub_scope, sub_cycle) = self.resolve_inner(export_ref, resolving);
            if sub_cycle {
                hit_cycle = true;
            }
            if let Some(export_scope) = sub_scope {
                dependencies.extend(export_scope.exported.dependencies);
            }
        }

        resolving.remove(clazz);

        let export_scope = ExportScope {
            exported: ScopeData {
                dependencies,
                is_poisoned: meta.is_poisoned,
            },
        };
        if !hit_cycle {
            self.cache
                .write()
                .unwrap()
                .insert(clazz.clone(), Some(export_scope.clone()));
        }
        (Some(export_scope), hit_cycle)
    }
}

impl<R: MetadataReader> DtsModuleScopeResolver for ParallelMetadataDtsModuleScopeResolver<R> {
    fn resolve(&self, ref_: &Reference<ClassDeclaration>) -> Option<ExportScope> {
        let mut resolving = FxHashSet::default();
        self.resolve_inner(ref_, &mut resolving).0
    }
}

impl<R> MetadataDtsModuleScopeResolver<'_, R> {
    /// Returns `true` if an [`AliasingHost`] is attached to this resolver.
    #[inline]
    pub fn has_aliasing_host(&self) -> bool {
        self.aliasing_host.is_some()
    }

    /// Creates a thread-safe sibling [`ParallelMetadataDtsModuleScopeResolver`] sharing `self`'s
    /// `ExportScope` cache when no [`AliasingHost`] is configured.
    pub fn with_shared_cache<R2>(
        &self,
        dts_meta_reader: R2,
    ) -> Option<ParallelMetadataDtsModuleScopeResolver<R2>> {
        if self.aliasing_host.is_some() {
            return None;
        }
        Some(ParallelMetadataDtsModuleScopeResolver {
            dts_meta_reader,
            cache: Arc::clone(&self.cache),
        })
    }
}

impl<'a, R: MetadataReader> MetadataDtsModuleScopeResolver<'a, R> {
    /// Creates a new [`MetadataDtsModuleScopeResolver`].
    pub fn new(dts_meta_reader: R, aliasing_host: Option<Box<dyn AliasingHost + 'a>>) -> Self {
        Self {
            dts_meta_reader,
            aliasing_host,
            cache: Arc::new(RwLock::new(FxHashMap::default())),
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

    fn resolve_inner(
        &self,
        ref_: &Reference<ClassDeclaration>,
        resolving: &mut FxHashSet<ClassDeclaration>,
    ) -> (Option<ExportScope>, bool) {
        let clazz = &ref_.node;
        let is_dts = is_from_dts_file(clazz.node) || is_dts_path(&clazz.source_file_path);
        assert!(
            is_dts,
            "Debug error: DtsModuleScopeResolver.resolve({:?} from {}), but not a .d.ts file",
            ref_.debug_name(),
            clazz.source_file_path
        );

        if let Some(cached) = self.cache.read().unwrap().get(clazz) {
            return (cached.clone(), false);
        }

        if !resolving.insert(clazz.clone()) {
            return (None, true);
        }

        let source_file = get_source_file(clazz.node);
        let Some(meta) = self.dts_meta_reader.get_ng_module_metadata(ref_) else {
            resolving.remove(clazz);
            self.cache.write().unwrap().insert(clazz.clone(), None);
            return (None, false);
        };

        let mut declarations = FxHashSet::default();
        for decl_ref in &meta.declarations {
            declarations.insert(decl_ref.node.clone());
        }

        let mut dependencies = Vec::new();
        let mut hit_cycle = false;

        for export_ref in &meta.exports {
            if let Some(directive) = self.dts_meta_reader.get_directive_metadata(export_ref) {
                let is_re_export = !declarations.contains(&export_ref.node);
                dependencies.push(self.maybe_alias(
                    ScopeDependency::Directive(Arc::new(directive)),
                    source_file,
                    is_re_export,
                ));
                continue;
            }

            if let Some(pipe) = self.dts_meta_reader.get_pipe_metadata(export_ref) {
                let is_re_export = !declarations.contains(&export_ref.node);
                dependencies.push(self.maybe_alias(
                    ScopeDependency::Pipe(Arc::new(pipe)),
                    source_file,
                    is_re_export,
                ));
                continue;
            }

            let (sub_scope, sub_cycle) = self.resolve_inner(export_ref, resolving);
            if sub_cycle {
                hit_cycle = true;
            }
            if let Some(export_scope) = sub_scope {
                if self.aliasing_host.is_none() {
                    dependencies.extend(export_scope.exported.dependencies);
                } else {
                    for dep in export_scope.exported.dependencies {
                        dependencies.push(self.maybe_alias(dep, source_file, true));
                    }
                }
            }
        }

        resolving.remove(clazz);

        let export_scope = ExportScope {
            exported: ScopeData {
                dependencies,
                is_poisoned: meta.is_poisoned,
            },
        };
        if !hit_cycle {
            self.cache
                .write()
                .unwrap()
                .insert(clazz.clone(), Some(export_scope.clone()));
        }
        (Some(export_scope), hit_cycle)
    }
}

impl<R: MetadataReader> DtsModuleScopeResolver for MetadataDtsModuleScopeResolver<'_, R> {
    fn resolve(&self, ref_: &Reference<ClassDeclaration>) -> Option<ExportScope> {
        let mut resolving = FxHashSet::default();
        self.resolve_inner(ref_, &mut resolving).0
    }
}
