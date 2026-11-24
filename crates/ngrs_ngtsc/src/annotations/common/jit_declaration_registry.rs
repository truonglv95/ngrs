//! Registry tracking Angular declarations explicitly marked for JIT compilation (`jit: true`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/common/src/jit_declaration_registry.ts`.

use std::cell::RefCell;

use indexmap::IndexSet;

use crate::reflection::ClassDeclaration;

/// Tracks Angular class declarations explicitly marked for JIT compilation (`jit: true`) that
/// skip AOT compilation by trait handlers.
///
/// Mirrors `JitDeclarationRegistry` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/jit_declaration_registry.ts`.
#[derive(Debug, Default)]
pub struct JitDeclarationRegistry {
    jit_declarations: RefCell<IndexSet<ClassDeclaration>>,
}

impl JitDeclarationRegistry {
    /// Creates an empty [`JitDeclarationRegistry`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Marks `decl` as a JIT-compiled declaration, returning `true` if newly inserted.
    pub fn register(&self, decl: ClassDeclaration) -> bool {
        self.jit_declarations.borrow_mut().insert(decl)
    }

    /// Alias for [`Self::register`].
    pub fn add(&self, decl: ClassDeclaration) -> bool {
        self.register(decl)
    }

    /// Marks `decl` for JIT compilation (alias for [`Self::register`]).
    pub fn mark_for_jit(&self, decl: ClassDeclaration) {
        let _ = self.register(decl);
    }

    /// Returns `true` if `decl` is registered as a JIT declaration.
    pub fn is_jit_declaration(&self, decl: &ClassDeclaration) -> bool {
        self.jit_declarations.borrow().contains(decl)
    }

    /// Returns `true` if `decl` is registered in this registry.
    pub fn contains(&self, decl: &ClassDeclaration) -> bool {
        self.is_jit_declaration(decl)
    }

    /// Returns a snapshot of all registered JIT [`ClassDeclaration`]s.
    pub fn declarations(&self) -> Vec<ClassDeclaration> {
        self.jit_declarations.borrow().iter().cloned().collect()
    }

    /// Returns the number of registered JIT declarations.
    pub fn len(&self) -> usize {
        self.jit_declarations.borrow().len()
    }

    /// Returns `true` if no JIT declarations have been registered.
    pub fn is_empty(&self) -> bool {
        self.jit_declarations.borrow().is_empty()
    }
}
