//! Metadata registries and compound reader/registry adapters (`LocalMetadataRegistry`,
//! `CompoundMetadataReader`, and `CompoundMetadataRegistry`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/metadata/src/registry.ts` and `CompoundMetadataReader`
//! from `util.ts`.

use std::sync::RwLock;

use indexmap::IndexMap;

use crate::imports::Reference;
use crate::reflection::ClassDeclaration;

use super::api::{
    DirectiveMeta, MetaKind, MetadataReader, MetadataReaderWithIndex, MetadataRegistry,
    NgModuleMeta, PipeMeta,
};

#[derive(Default)]
struct LocalMetadataStore {
    directives: IndexMap<ClassDeclaration, DirectiveMeta>,
    ng_modules: IndexMap<ClassDeclaration, NgModuleMeta>,
    pipes: IndexMap<ClassDeclaration, PipeMeta>,
}

/// A registry of directive, pipe, and `NgModule` metadata for types defined in the current
/// compilation unit, supporting both reading and registering.
///
/// Mirrors `LocalMetadataRegistry` in `@angular/compiler-cli/src/ngtsc/metadata/src/registry.ts`.
#[derive(Default)]
pub struct LocalMetadataRegistry {
    store: RwLock<LocalMetadataStore>,
}

impl LocalMetadataRegistry {
    /// Creates an empty [`LocalMetadataRegistry`].
    pub fn new() -> Self {
        Self::default()
    }
}

impl MetadataReader for LocalMetadataRegistry {
    fn get_directive_metadata(&self, ref_: &Reference<ClassDeclaration>) -> Option<DirectiveMeta> {
        self.store.read().unwrap().directives.get(&ref_.node).cloned()
    }

    fn get_ng_module_metadata(&self, ref_: &Reference<ClassDeclaration>) -> Option<NgModuleMeta> {
        self.store.read().unwrap().ng_modules.get(&ref_.node).cloned()
    }

    fn get_pipe_metadata(&self, ref_: &Reference<ClassDeclaration>) -> Option<PipeMeta> {
        self.store.read().unwrap().pipes.get(&ref_.node).cloned()
    }
}

impl MetadataReaderWithIndex for LocalMetadataRegistry {
    fn get_known(&self, kind: MetaKind) -> Vec<ClassDeclaration> {
        let store = self.store.read().unwrap();
        match kind {
            MetaKind::Directive => store.directives.values().map(|v| v.r#ref.node.clone()).collect(),
            MetaKind::Pipe => store.pipes.values().map(|v| v.r#ref.node.clone()).collect(),
            MetaKind::NgModule => store.ng_modules.values().map(|v| v.r#ref.node.clone()).collect(),
        }
    }
}

impl MetadataRegistry for LocalMetadataRegistry {
    fn register_directive_metadata(&self, meta: DirectiveMeta) {
        self.store
            .write()
            .unwrap()
            .directives
            .insert(meta.r#ref.node.clone(), meta);
    }

    fn register_ng_module_metadata(&self, meta: NgModuleMeta) {
        self.store
            .write()
            .unwrap()
            .ng_modules
            .insert(meta.r#ref.node.clone(), meta);
    }

    fn register_pipe_metadata(&self, meta: PipeMeta) {
        self.store
            .write()
            .unwrap()
            .pipes
            .insert(meta.r#ref.node.clone(), meta);
    }
}

/// A [`MetadataReader`] that queries an ordered list of child readers until one returns metadata.
///
/// Mirrors `CompoundMetadataReader` in `@angular/compiler-cli/src/ngtsc/metadata/src/util.ts`.
#[derive(Default)]
pub struct CompoundMetadataReader<'a> {
    readers: Vec<Box<dyn MetadataReader + 'a>>,
}

impl<'a> CompoundMetadataReader<'a> {
    /// Creates a [`CompoundMetadataReader`] from boxed readers.
    pub fn new(readers: Vec<Box<dyn MetadataReader + 'a>>) -> Self {
        Self { readers }
    }

    /// Appends another [`MetadataReader`] to the lookup chain.
    pub fn push<R: MetadataReader + 'a>(&mut self, reader: R) {
        self.readers.push(Box::new(reader));
    }
}

impl MetadataReader for CompoundMetadataReader<'_> {
    fn get_directive_metadata(&self, node: &Reference<ClassDeclaration>) -> Option<DirectiveMeta> {
        for reader in &self.readers {
            if let Some(meta) = reader.get_directive_metadata(node) {
                return Some(meta);
            }
        }
        None
    }

    fn get_ng_module_metadata(&self, node: &Reference<ClassDeclaration>) -> Option<NgModuleMeta> {
        for reader in &self.readers {
            if let Some(meta) = reader.get_ng_module_metadata(node) {
                return Some(meta);
            }
        }
        None
    }

    fn get_pipe_metadata(&self, node: &Reference<ClassDeclaration>) -> Option<PipeMeta> {
        for reader in &self.readers {
            if let Some(meta) = reader.get_pipe_metadata(node) {
                return Some(meta);
            }
        }
        None
    }
}

/// A [`MetadataRegistry`] that forwards metadata registrations to multiple delegate registries.
///
/// Mirrors `CompoundMetadataRegistry` in `@angular/compiler-cli/src/ngtsc/metadata/src/registry.ts`.
#[derive(Default)]
pub struct CompoundMetadataRegistry<'a> {
    registries: Vec<Box<dyn MetadataRegistry + 'a>>,
}

impl<'a> CompoundMetadataRegistry<'a> {
    /// Creates a [`CompoundMetadataRegistry`] from boxed registries.
    pub fn new(registries: Vec<Box<dyn MetadataRegistry + 'a>>) -> Self {
        Self { registries }
    }

    /// Appends another [`MetadataRegistry`] to receive registrations.
    pub fn push<R: MetadataRegistry + 'a>(&mut self, registry: R) {
        self.registries.push(Box::new(registry));
    }
}

impl MetadataRegistry for CompoundMetadataRegistry<'_> {
    fn register_directive_metadata(&self, meta: DirectiveMeta) {
        for registry in &self.registries {
            registry.register_directive_metadata(meta.clone());
        }
    }

    fn register_ng_module_metadata(&self, meta: NgModuleMeta) {
        for registry in &self.registries {
            registry.register_ng_module_metadata(meta.clone());
        }
    }

    fn register_pipe_metadata(&self, meta: PipeMeta) {
        for registry in &self.registries {
            registry.register_pipe_metadata(meta.clone());
        }
    }
}
