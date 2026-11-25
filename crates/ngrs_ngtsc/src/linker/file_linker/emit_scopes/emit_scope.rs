//! Shared constant-pool emit scope (`EmitScope`).
//!
//! 1:1 port of `@angular/compiler-cli/linker/src/file_linker/emit_scopes/emit_scope.ts`.

use std::cell::RefCell;
use std::rc::Rc;

use ngrs_compiler::ConstantPool;
use tsrs_ast::Node;
use tsrs_core::P;

use super::super::super::fatal_linker_error::FatalLinkerError;
use super::super::super::linker_import_generator::LinkerImportGenerator;
use super::super::partial_linkers::partial_linker::LinkedDefinition;
use super::super::translator::Translator;
use crate::translator::{AstFactory, TranslatorOptions, TypeScriptAstFactory};

/// Represents the scope in which statements and expressions related to linked partial declarations
/// are emitted when a shared constant scope (module top-level or UMD function body) is available.
///
/// Mirrors `EmitScope<TStatement, TExpression, TType>` in
/// `@angular/compiler-cli/linker/src/file_linker/emit_scopes/emit_scope.ts`.
pub struct EmitScope {
    /// Shared [`ConstantPool`] accumulating constant statements across all partial declarations in
    /// this scope.
    pub constant_pool: ConstantPool,
    ng_import: P<Node>,
    translator: Translator,
    factory: Rc<RefCell<TypeScriptAstFactory>>,
}

impl EmitScope {
    /// Creates a new [`EmitScope`] bound to `ng_import`, `translator`, and `factory`.
    pub fn new(
        ng_import: P<Node>,
        translator: Translator,
        factory: Rc<RefCell<TypeScriptAstFactory>>,
    ) -> Self {
        Self {
            constant_pool: ConstantPool::default(),
            ng_import,
            translator,
            factory,
        }
    }

    /// Returns the `ngImport` expression associated with this scope.
    #[inline]
    pub const fn ng_import(&self) -> P<Node> {
        self.ng_import
    }

    /// Translates `definition` into a `tsrs_ast` [`P<Node>`] expression, wrapping any definition
    /// side-effect statements into an IIFE `(function () { ...stmts; return expr; })()`.
    ///
    /// Mirrors `EmitScope.translateDefinition` in
    /// `@angular/compiler-cli/linker/src/file_linker/emit_scopes/emit_scope.ts`.
    pub fn translate_definition(
        &self,
        definition: &LinkedDefinition,
    ) -> Result<P<Node>, FatalLinkerError> {
        let node_factory = self.factory.borrow().node_factory().clone();
        let mut import_gen = LinkerImportGenerator::new(node_factory.clone(), self.ng_import);
        let expression = self.translator.translate_expression(
            &definition.expression,
            &mut import_gen,
            TranslatorOptions::default(),
        )?;

        if !definition.statements.is_empty() {
            let mut stmt_import_gen = LinkerImportGenerator::new(node_factory, self.ng_import);
            let mut translated_stmts = Vec::with_capacity(definition.statements.len());
            for statement in &definition.statements {
                translated_stmts.push(self.translator.translate_statement(
                    statement,
                    &mut stmt_import_gen,
                    TranslatorOptions::default(),
                )?);
            }
            Ok(self.wrap_in_iife_with_statements(expression, translated_stmts))
        } else {
            Ok(expression)
        }
    }

    /// Translates and returns all shared constant statements accumulated in `self.constant_pool`.
    ///
    /// Mirrors `EmitScope.getConstantStatements` in
    /// `@angular/compiler-cli/linker/src/file_linker/emit_scopes/emit_scope.ts`.
    pub fn get_constant_statements(&self) -> Result<Vec<P<Node>>, FatalLinkerError> {
        let node_factory = self.factory.borrow().node_factory().clone();
        let mut import_gen = LinkerImportGenerator::new(node_factory, self.ng_import);
        let mut out = Vec::with_capacity(self.constant_pool.statements.len());
        for statement in &self.constant_pool.statements {
            out.push(self.translator.translate_statement(
                statement,
                &mut import_gen,
                TranslatorOptions::default(),
            )?);
        }
        Ok(out)
    }

    fn wrap_in_iife_with_statements(
        &self,
        expression: P<Node>,
        mut statements: Vec<P<Node>>,
    ) -> P<Node> {
        let mut factory = self.factory.borrow_mut();
        let return_stmt = factory.create_return_statement(Some(expression));
        statements.push(return_stmt);
        let body = factory.create_block(statements);
        let fn_expr = factory.create_function_expression(None, Vec::new(), body, None);
        factory.create_call_expression(fn_expr, Vec::new(), false)
    }
}
