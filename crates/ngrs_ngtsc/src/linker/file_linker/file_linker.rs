//! Per-file partial declaration linker (`FileLinker`).
//!
//! 1:1 port of `@angular/compiler-cli/linker/src/file_linker/file_linker.ts`.

use std::hash::Hash;
use std::rc::Rc;

use indexmap::IndexMap;
use ngrs_compiler::output::output_ast::Statement;
use tsrs_ast::Node;
use tsrs_core::P;

use super::super::ast::AstObject;
use super::super::fatal_linker_error::LinkerError;
use super::declaration_scope::{ConstantScopePath, DeclarationScope};
use super::emit_scopes::{EmitScope, LocalEmitScope};
use super::linker_environment::LinkerEnvironment;
use super::partial_linkers::partial_linker_selector::{
    PartialLinkerSelector, create_linker_map,
};
use crate::file_system::AbsoluteFsPath;

/// Empty statement slice constant matching `NO_STATEMENTS` in `file_linker.ts`.
pub const NO_STATEMENTS: &[Statement] = &[];

/// Shared constant statements associated with a target `TConstantScope`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstantStatementsEntry<TConstantScope> {
    pub constant_scope: TConstantScope,
    pub statements: Vec<P<Node>>,
}

/// Links all partial declarations (`ɵɵngDeclare*`) found in a single source file.
///
/// Mirrors `FileLinker<TConstantScope, TStatement, TExpression, TType>` in
/// `@angular/compiler-cli/linker/src/file_linker/file_linker.ts`.
pub struct FileLinker<TConstantScope = ConstantScopePath> {
    linker_environment: LinkerEnvironment,
    linker_selector: PartialLinkerSelector<P<Node>>,
    emit_scopes: IndexMap<TConstantScope, EmitScope>,
}

impl<TConstantScope> FileLinker<TConstantScope>
where
    TConstantScope: Eq + Hash + Clone,
{
    /// Creates a new [`FileLinker`] for `source_url` and `code`.
    pub fn new(
        linker_environment: LinkerEnvironment,
        source_url: &AbsoluteFsPath,
        code: impl Into<String>,
    ) -> Self {
        let code_str = code.into();
        let linker_map = create_linker_map(&linker_environment, source_url, &code_str);
        let linker_selector = PartialLinkerSelector::new(
            linker_map,
            std::sync::Arc::clone(&linker_environment.logger),
            linker_environment.options.unknown_declaration_version_handling,
        );
        Self {
            linker_environment,
            linker_selector,
            emit_scopes: IndexMap::new(),
        }
    }

    /// Creates a [`FileLinker`] with a custom [`PartialLinkerSelector`] (useful for unit tests).
    pub fn with_selector(
        linker_environment: LinkerEnvironment,
        linker_selector: PartialLinkerSelector<P<Node>>,
    ) -> Self {
        Self {
            linker_environment,
            linker_selector,
            emit_scopes: IndexMap::new(),
        }
    }

    /// Borrows the underlying [`LinkerEnvironment`].
    #[inline]
    pub const fn environment(&self) -> &LinkerEnvironment {
        &self.linker_environment
    }

    /// Returns `true` if `callee_name` matches a partial declaration supported by the linker.
    ///
    /// Mirrors `FileLinker.isPartialDeclaration`.
    #[inline]
    pub fn is_partial_declaration(&self, callee_name: &str) -> bool {
        self.linker_selector.supports_declaration(callee_name)
    }

    /// Links a single partial declaration call `declaration_fn(args...)` within
    /// `declaration_scope`, returning the replacement `tsrs_ast` expression node.
    ///
    /// Mirrors `FileLinker.linkPartialDeclaration` in
    /// `@angular/compiler-cli/linker/src/file_linker/file_linker.ts`.
    pub fn link_partial_declaration<D>(
        &mut self,
        declaration_fn: &str,
        args: &[P<Node>],
        declaration_scope: &D,
    ) -> Result<P<Node>, LinkerError>
    where
        D: DeclarationScope<TConstantScope, P<Node>> + ?Sized,
    {
        if args.len() != 1 {
            return Err(LinkerError::message(format!(
                "Invalid function call: It should have only a single object literal argument, but contained {}.",
                args.len()
            )));
        }

        let host_rc = Rc::clone(&self.linker_environment.host);
        let meta_obj = AstObject::parse(args[0], &*host_rc)?;
        let ng_import = meta_obj.get_node("ngImport")?;

        let min_version = meta_obj.get_string("minVersion")?;
        let version = meta_obj.get_string("version")?;
        let linker = Rc::clone(self.linker_selector.get_linker(
            declaration_fn,
            &min_version,
            &version,
        )?);

        if let Some(constant_scope) = declaration_scope.get_constant_scope_ref(ng_import) {
            let translator = self.linker_environment.translator.clone();
            let factory = Rc::clone(&self.linker_environment.factory);
            let emit_scope = self
                .emit_scopes
                .entry(constant_scope)
                .or_insert_with(|| EmitScope::new(ng_import, translator, factory));
            let definition = linker.link_partial_declaration(
                &mut emit_scope.constant_pool,
                &meta_obj,
                &version,
            )?;
            Ok(emit_scope.translate_definition(&definition)?)
        } else {
            let mut local_scope = LocalEmitScope::new(
                ng_import,
                self.linker_environment.translator.clone(),
                Rc::clone(&self.linker_environment.factory),
            );
            let definition = linker.link_partial_declaration(
                local_scope.constant_pool_mut(),
                &meta_obj,
                &version,
            )?;
            Ok(local_scope.translate_definition(&definition)?)
        }
    }

    /// Returns all shared constant statements accumulated across scopes in insertion order.
    ///
    /// Mirrors `FileLinker.getConstantStatements` in
    /// `@angular/compiler-cli/linker/src/file_linker/file_linker.ts`.
    pub fn get_constant_statements(
        &self,
    ) -> Result<Vec<ConstantStatementsEntry<TConstantScope>>, LinkerError> {
        let mut results = Vec::with_capacity(self.emit_scopes.len());
        for (constant_scope, emit_scope) in &self.emit_scopes {
            let statements = emit_scope.get_constant_statements()?;
            results.push(ConstantStatementsEntry {
                constant_scope: constant_scope.clone(),
                statements,
            });
        }
        Ok(results)
    }
}
