//! Standalone component scope computation (`StandaloneComponentScopeReader`).
//!
//! Resolves `imports`, transitive `NgModule` exports, and `deferredImports` (including per-block
//! deferred imports), along with poisoned/invalid import diagnostics.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/scope/src/standalone.ts`.

use std::cell::RefCell;

use indexmap::{IndexMap, IndexSet};
use rustc_hash::FxHashMap;

use crate::diagnostics::NgDiagnostic;
use crate::imports::Reference;
use crate::metadata::MetadataReader;
use crate::reflection::ClassDeclaration;
use crate::util::typescript::{is_dts_path, is_from_dts_file};

use super::api::{
    ComponentScope, ComponentScopeKind, ComponentScopeReader, ExportScope, RemoteScope,
    ScopeDependency, StandaloneScope, StandaloneScopeDependency,
};
use super::dependency::DtsModuleScopeResolver;
use super::local::LocalModuleScopeRegistry;
use super::util::{
    NotStandaloneKind, make_not_standalone_diagnostic,
    make_unknown_component_deferred_import_diagnostic, make_unknown_component_import_diagnostic,
};

#[derive(Default)]
struct StandaloneScopeCache {
    scopes: FxHashMap<ClassDeclaration, Option<StandaloneScope>>,
    diagnostics: FxHashMap<ClassDeclaration, Vec<NgDiagnostic>>,
}

/// Computes [`StandaloneScope`]s for standalone components based on their `imports` and
/// `deferredImports`, expanding imported `NgModule` export scopes where necessary.
///
/// Mirrors `StandaloneComponentScopeReader` in
/// `@angular/compiler-cli/src/ngtsc/scope/src/standalone.ts`.
pub struct StandaloneComponentScopeReader<'a, M, D> {
    meta_reader: M,
    local_module_reader: &'a LocalModuleScopeRegistry<'a>,
    dts_module_reader: D,
    cache: RefCell<StandaloneScopeCache>,
}

impl<'a, M, D> StandaloneComponentScopeReader<'a, M, D>
where
    M: MetadataReader,
    D: DtsModuleScopeResolver,
{
    /// Creates a new [`StandaloneComponentScopeReader`].
    pub fn new(
        meta_reader: M,
        local_module_reader: &'a LocalModuleScopeRegistry<'a>,
        dts_module_reader: D,
    ) -> Self {
        Self {
            meta_reader,
            local_module_reader,
            dts_module_reader,
            cache: RefCell::new(StandaloneScopeCache::default()),
        }
    }

    /// Computes and returns the [`StandaloneScope`] of `clazz`, or `None` if `clazz` is not a
    /// standalone component.
    pub fn get_standalone_scope(&self, clazz: &ClassDeclaration) -> Option<StandaloneScope> {
        if let Some(cached) = self.cache.borrow().scopes.get(clazz) {
            return cached.clone();
        }

        let clazz_ref = Reference::new(clazz.clone());
        let Some(clazz_meta) = self.meta_reader.get_directive_metadata(&clazz_ref) else {
            self.cache.borrow_mut().scopes.insert(clazz.clone(), None);
            return None;
        };

        if !clazz_meta.is_component || !clazz_meta.is_standalone {
            self.cache.borrow_mut().scopes.insert(clazz.clone(), None);
            return None;
        }

        let mut dependencies: Vec<StandaloneScopeDependency> =
            vec![StandaloneScopeDependency::Directive(clazz_meta.clone())];
        let mut deferred_dependencies: Vec<ScopeDependency> = Vec::new();
        let mut seen: IndexSet<ClassDeclaration> = IndexSet::from([clazz.clone()]);
        let mut is_poisoned = clazz_meta.is_poisoned;
        let mut diagnostics: Vec<NgDiagnostic> = Vec::new();

        if let Some(imports) = &clazz_meta.imports {
            for ref_ in imports {
                if !seen.insert(ref_.node.clone()) {
                    continue;
                }

                if let Some(mut dir_meta) = self.meta_reader.get_directive_metadata(ref_) {
                    if !dir_meta.is_standalone {
                        let kind = if dir_meta.is_component {
                            NotStandaloneKind::Component
                        } else {
                            NotStandaloneKind::Directive
                        };
                        diagnostics.push(make_not_standalone_diagnostic(
                            self.local_module_reader,
                            ref_,
                            clazz_meta.raw_imports,
                            kind,
                        ));
                        is_poisoned = true;
                    }
                    if dir_meta.is_poisoned {
                        is_poisoned = true;
                    }
                    dir_meta.r#ref = ref_.clone();
                    dependencies.push(StandaloneScopeDependency::Directive(dir_meta));
                    continue;
                }

                if let Some(mut pipe_meta) = self.meta_reader.get_pipe_metadata(ref_) {
                    if !pipe_meta.is_standalone {
                        diagnostics.push(make_not_standalone_diagnostic(
                            self.local_module_reader,
                            ref_,
                            clazz_meta.raw_imports,
                            NotStandaloneKind::Pipe,
                        ));
                        is_poisoned = true;
                    }
                    pipe_meta.r#ref = ref_.clone();
                    dependencies.push(StandaloneScopeDependency::Pipe(pipe_meta));
                    continue;
                }

                if let Some(mut ng_module_meta) = self.meta_reader.get_ng_module_metadata(ref_) {
                    ng_module_meta.r#ref = ref_.clone();
                    dependencies.push(StandaloneScopeDependency::NgModule(ng_module_meta));

                    let is_dts =
                        is_from_dts_file(ref_.node.node) || is_dts_path(&ref_.node.source_file_path);
                    let ng_module_scope: Option<ExportScope> = if is_dts {
                        self.dts_module_reader.resolve(ref_)
                    } else {
                        self.local_module_reader
                            .get_scope_of_module(&ref_.node)
                            .map(|s| s.to_export_scope())
                    };

                    let Some(ng_module_scope) = ng_module_scope else {
                        is_poisoned = true;
                        continue;
                    };

                    if ng_module_scope.exported.is_poisoned {
                        is_poisoned = true;
                    }

                    for dep in ng_module_scope.exported.dependencies {
                        if seen.insert(dep.ref_().node.clone()) {
                            dependencies.push(dep.into());
                        }
                    }
                    continue;
                }

                // Unknown import (not a directive, pipe, or NgModule).
                diagnostics.push(make_unknown_component_import_diagnostic(
                    ref_,
                    clazz_meta.raw_imports,
                ));
                is_poisoned = true;
            }
        }

        if let Some(deferred_imports) = &clazz_meta.deferred_imports {
            let mut ref_to_blocks: IndexMap<ClassDeclaration, IndexSet<String>> = IndexMap::new();
            if let Some(by_block) = &clazz_meta.deferred_imports_by_block {
                for (block_name, refs) in by_block {
                    for r in refs {
                        ref_to_blocks
                            .entry(r.node.clone())
                            .or_default()
                            .insert(block_name.clone());
                    }
                }
            }

            let mut seen_deferred: IndexSet<ClassDeclaration> = IndexSet::new();
            for ref_ in deferred_imports {
                if !seen_deferred.insert(ref_.node.clone()) {
                    continue;
                }
                let deferred_blocks = ref_to_blocks.get(&ref_.node).cloned();

                if let Some(mut dir_meta) = self.meta_reader.get_directive_metadata(ref_) {
                    if !dir_meta.is_standalone {
                        let kind = if dir_meta.is_component {
                            NotStandaloneKind::Component
                        } else {
                            NotStandaloneKind::Directive
                        };
                        diagnostics.push(make_not_standalone_diagnostic(
                            self.local_module_reader,
                            ref_,
                            None,
                            kind,
                        ));
                        is_poisoned = true;
                    }
                    if dir_meta.is_poisoned {
                        is_poisoned = true;
                    }
                    dir_meta.r#ref = ref_.clone();
                    dir_meta.is_explicitly_deferred = true;
                    dir_meta.deferred_blocks = deferred_blocks;
                    deferred_dependencies.push(ScopeDependency::Directive(dir_meta));
                    continue;
                }

                if let Some(mut pipe_meta) = self.meta_reader.get_pipe_metadata(ref_) {
                    if !pipe_meta.is_standalone {
                        diagnostics.push(make_not_standalone_diagnostic(
                            self.local_module_reader,
                            ref_,
                            None,
                            NotStandaloneKind::Pipe,
                        ));
                        is_poisoned = true;
                    }
                    pipe_meta.r#ref = ref_.clone();
                    pipe_meta.is_explicitly_deferred = true;
                    pipe_meta.deferred_blocks = deferred_blocks;
                    deferred_dependencies.push(ScopeDependency::Pipe(pipe_meta));
                    continue;
                }

                diagnostics.push(make_unknown_component_deferred_import_diagnostic(
                    ref_, None,
                ));
                is_poisoned = true;
            }
        }

        let scope = StandaloneScope {
            kind: ComponentScopeKind::Standalone,
            component: clazz.clone(),
            dependencies,
            deferred_dependencies,
            schemas: clazz_meta.schemas.unwrap_or_default(),
            is_poisoned,
        };

        let mut cache = self.cache.borrow_mut();
        if !diagnostics.is_empty() {
            cache.diagnostics.insert(clazz.clone(), diagnostics);
        }
        cache.scopes.insert(clazz.clone(), Some(scope.clone()));
        Some(scope)
    }

    /// Returns any [`NgDiagnostic`]s produced when resolving the standalone scope of `clazz`, or
    /// `None` if there were no import errors.
    pub fn get_diagnostics_for_component(
        &self,
        clazz: &ClassDeclaration,
    ) -> Option<Vec<NgDiagnostic>> {
        let _ = self.get_standalone_scope(clazz);
        self.cache.borrow().diagnostics.get(clazz).cloned()
    }
}

impl<M, D> ComponentScopeReader for StandaloneComponentScopeReader<'_, M, D>
where
    M: MetadataReader,
    D: DtsModuleScopeResolver,
{
    fn get_scope_for_component(&self, clazz: &ClassDeclaration) -> Option<ComponentScope> {
        if let Some(mod_scope) = self.local_module_reader.get_scope_for_component(clazz) {
            return Some(mod_scope);
        }
        self.get_standalone_scope(clazz)
            .map(ComponentScope::Standalone)
    }

    fn get_remote_scope(&self, _clazz: &ClassDeclaration) -> Option<RemoteScope> {
        None
    }
}
