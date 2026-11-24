//! Index of all `NgModule`s that export or re-export a directive or pipe (`NgModuleIndexImpl`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/metadata/src/ng_module_index.ts`.

use std::cell::RefCell;

use indexmap::{IndexMap, IndexSet};

use crate::imports::Reference;
use crate::reflection::ClassDeclaration;

use super::api::{MetaKind, MetadataReader, MetadataReaderWithIndex, NgModuleIndex};

#[derive(Default)]
struct NgModuleIndexState {
    indexed: bool,
    ng_module_authoritative_reference: IndexMap<ClassDeclaration, Reference<ClassDeclaration>>,
    type_to_exporting_modules: IndexMap<ClassDeclaration, IndexSet<ClassDeclaration>>,
}

/// Indexes all local and imported `NgModule`s to find which `NgModule`s export or re-export a
/// given directive or pipe.
///
/// Mirrors `NgModuleIndexImpl` in `@angular/compiler-cli/src/ngtsc/metadata/src/ng_module_index.ts`.
pub struct NgModuleIndexImpl<M, L> {
    meta_reader: M,
    local_reader: L,
    state: RefCell<NgModuleIndexState>,
}

impl<M, L> NgModuleIndexImpl<M, L>
where
    M: MetadataReader,
    L: MetadataReaderWithIndex,
{
    /// Creates a new [`NgModuleIndexImpl`].
    pub fn new(meta_reader: M, local_reader: L) -> Self {
        Self {
            meta_reader,
            local_reader,
            state: RefCell::new(NgModuleIndexState::default()),
        }
    }

    fn ensure_indexed(&self) {
        if self.state.borrow().indexed {
            return;
        }
        let mut state = self.state.borrow_mut();
        if state.indexed {
            return;
        }

        let mut seen_types_with_reexports: IndexMap<ClassDeclaration, IndexSet<ClassDeclaration>> =
            IndexMap::new();
        let mut local_decls = self.local_reader.get_known(MetaKind::NgModule);
        local_decls.extend(self.local_reader.get_known(MetaKind::Directive));

        for decl in local_decls {
            self.index_trait(
                &Reference::new(decl),
                &mut state,
                &mut seen_types_with_reexports,
            );
        }

        state.indexed = true;
    }

    fn index_trait(
        &self,
        ref_: &Reference<ClassDeclaration>,
        state: &mut NgModuleIndexState,
        seen_types_with_reexports: &mut IndexMap<ClassDeclaration, IndexSet<ClassDeclaration>>,
    ) {
        if seen_types_with_reexports.contains_key(&ref_.node) {
            return;
        }
        seen_types_with_reexports.insert(ref_.node.clone(), IndexSet::new());

        if let Some(dir_meta) = self.meta_reader.get_directive_metadata(ref_) {
            if let Some(imports) = &dir_meta.imports {
                for child_ref in imports {
                    self.index_trait(child_ref, state, seen_types_with_reexports);
                }
            }
            return;
        }

        let Some(ng_module_meta) = self.meta_reader.get_ng_module_metadata(ref_) else {
            return;
        };

        for child_ref in &ng_module_meta.imports {
            self.index_trait(child_ref, state, seen_types_with_reexports);
        }

        state
            .ng_module_authoritative_reference
            .entry(ref_.node.clone())
            .or_insert_with(|| ref_.clone());

        for child_ref in &ng_module_meta.exports {
            self.index_trait(child_ref, state, seen_types_with_reexports);

            let child_kind = if self.meta_reader.get_directive_metadata(child_ref).is_some() {
                Some(MetaKind::Directive)
            } else if self.meta_reader.get_pipe_metadata(child_ref).is_some() {
                Some(MetaKind::Pipe)
            } else if self.meta_reader.get_ng_module_metadata(child_ref).is_some() {
                Some(MetaKind::NgModule)
            } else {
                None
            };

            match child_kind {
                Some(MetaKind::Directive | MetaKind::Pipe) => {
                    state
                        .type_to_exporting_modules
                        .entry(child_ref.node.clone())
                        .or_default()
                        .insert(ref_.node.clone());
                    seen_types_with_reexports
                        .entry(ref_.node.clone())
                        .or_default()
                        .insert(child_ref.node.clone());
                }
                Some(MetaKind::NgModule) => {
                    if let Some(reexported_list) =
                        seen_types_with_reexports.get(&child_ref.node).cloned()
                    {
                        for reexported in reexported_list {
                            state
                                .type_to_exporting_modules
                                .entry(reexported.clone())
                                .or_default()
                                .insert(ref_.node.clone());
                            seen_types_with_reexports
                                .entry(ref_.node.clone())
                                .or_default()
                                .insert(reexported);
                        }
                    }
                }
                None => {}
            }
        }
    }
}

impl<M, L> NgModuleIndex for NgModuleIndexImpl<M, L>
where
    M: MetadataReader,
    L: MetadataReaderWithIndex,
{
    fn get_ng_modules_exporting(
        &self,
        directive_or_pipe: &ClassDeclaration,
    ) -> Vec<Reference<ClassDeclaration>> {
        self.ensure_indexed();
        let state = self.state.borrow();
        let Some(modules) = state.type_to_exporting_modules.get(directive_or_pipe) else {
            return Vec::new();
        };

        let mut refs = Vec::with_capacity(modules.len());
        for ng_module in modules {
            if let Some(auth_ref) = state.ng_module_authoritative_reference.get(ng_module) {
                refs.push(auth_ref.clone());
            }
        }
        refs
    }
}
