//! Compound [`ComponentScopeReader`] delegating across an ordered list of readers.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/scope/src/component_scope.ts`.

use crate::reflection::ClassDeclaration;

use super::api::{ComponentScope, ComponentScopeReader, RemoteScope};

/// A [`ComponentScopeReader`] that queries an ordered list of child readers until one returns a
/// scope.
///
/// Mirrors `CompoundComponentScopeReader` in
/// `@angular/compiler-cli/src/ngtsc/scope/src/component_scope.ts`.
#[derive(Default)]
pub struct CompoundComponentScopeReader<'a> {
    readers: Vec<Box<dyn ComponentScopeReader + 'a>>,
}

impl<'a> CompoundComponentScopeReader<'a> {
    /// Creates a new [`CompoundComponentScopeReader`] from boxed readers.
    pub fn new(readers: Vec<Box<dyn ComponentScopeReader + 'a>>) -> Self {
        Self { readers }
    }

    /// Appends another [`ComponentScopeReader`] to the chain.
    pub fn push<R: ComponentScopeReader + 'a>(&mut self, reader: R) {
        self.readers.push(Box::new(reader));
    }
}

impl ComponentScopeReader for CompoundComponentScopeReader<'_> {
    fn get_scope_for_component(&self, clazz: &ClassDeclaration) -> Option<ComponentScope> {
        for reader in &self.readers {
            if let Some(scope) = reader.get_scope_for_component(clazz) {
                return Some(scope);
            }
        }
        None
    }

    fn get_remote_scope(&self, clazz: &ClassDeclaration) -> Option<RemoteScope> {
        for reader in &self.readers {
            if let Some(remote_scope) = reader.get_remote_scope(clazz) {
                return Some(remote_scope);
            }
        }
        None
    }
}
