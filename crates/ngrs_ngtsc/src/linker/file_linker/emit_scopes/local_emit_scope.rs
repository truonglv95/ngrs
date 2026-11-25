//! Local IIFE emit scope (`LocalEmitScope`).
//!
//! 1:1 port of `@angular/compiler-cli/linker/src/file_linker/emit_scopes/local_emit_scope.ts`.

use std::cell::RefCell;
use std::rc::Rc;

use ngrs_compiler::ConstantPool;
use ngrs_compiler::output::output_ast::Statement;
use tsrs_ast::Node;
use tsrs_core::P;

use super::super::super::fatal_linker_error::{FatalLinkerError, LinkerError};
use super::super::partial_linkers::partial_linker::LinkedDefinition;
use super::super::translator::Translator;
use super::emit_scope::EmitScope;
use crate::translator::TypeScriptAstFactory;

/// Specialization of [`EmitScope`] used when there is no shared lexical scope for constant
/// statements (for example in global scripts or when `ngImport` is not a bound lexical
/// identifier), bundling `ConstantPool` statements directly into the translated definition's IIFE.
///
/// Mirrors `LocalEmitScope<TStatement, TExpression, TType>` in
/// `@angular/compiler-cli/linker/src/file_linker/emit_scopes/local_emit_scope.ts`.
pub struct LocalEmitScope {
    inner: EmitScope,
}

impl LocalEmitScope {
    /// Creates a new [`LocalEmitScope`] bound to `ng_import`, `translator`, and `factory`.
    pub fn new(
        ng_import: P<Node>,
        translator: Translator,
        factory: Rc<RefCell<TypeScriptAstFactory>>,
    ) -> Self {
        Self {
            inner: EmitScope::new(ng_import, translator, factory),
        }
    }

    /// Borrows the local [`ConstantPool`].
    #[inline]
    pub const fn constant_pool(&self) -> &ConstantPool {
        &self.inner.constant_pool
    }

    /// Mutably borrows the local [`ConstantPool`].
    #[inline]
    pub fn constant_pool_mut(&mut self) -> &mut ConstantPool {
        &mut self.inner.constant_pool
    }

    /// Translates `definition` into a `tsrs_ast` [`P<Node>`] expression, prepending any
    /// `ConstantPool` statements onto `definition.statements` so they are emitted inside an IIFE.
    ///
    /// Mirrors `LocalEmitScope.translateDefinition` in
    /// `@angular/compiler-cli/linker/src/file_linker/emit_scopes/local_emit_scope.ts`.
    pub fn translate_definition(
        &self,
        definition: &LinkedDefinition,
    ) -> Result<P<Node>, FatalLinkerError> {
        let mut combined_statements: Vec<Statement> = Vec::with_capacity(
            self.inner.constant_pool.statements.len() + definition.statements.len(),
        );
        combined_statements.extend(self.inner.constant_pool.statements.iter().cloned());
        combined_statements.extend(definition.statements.iter().cloned());

        self.inner.translate_definition(&LinkedDefinition {
            expression: definition.expression.clone(),
            statements: combined_statements,
        })
    }

    /// Always returns an error, because [`LocalEmitScope`] already emits all constants inside the
    /// definition IIFE rather than exposing shared constant statements.
    ///
    /// Mirrors `LocalEmitScope.getConstantStatements` in
    /// `@angular/compiler-cli/linker/src/file_linker/emit_scopes/local_emit_scope.ts`.
    pub fn get_constant_statements(&self) -> Result<Vec<P<Node>>, LinkerError> {
        Err(LinkerError::message(
            "BUG - LocalEmitScope should not expose any constant statements",
        ))
    }
}
