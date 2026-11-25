//! Linker import generator (`LinkerImportGenerator`).
//!
//! 1:1 port of `@angular/compiler-cli/linker/src/linker_import_generator.ts`.

use tsrs_ast::{Node, NodeFactory, NodeFlags};
use tsrs_core::P;

use super::fatal_linker_error::FatalLinkerError;
use crate::translator::{AstFactory, ImportGenerator, ImportRequest};

/// Generates `@angular/core` runtime references during Output AST translation by creating property
/// accesses on the `ngImport` namespace expression passed into each `ɵɵngDeclare*` call.
///
/// In the Ivy Linker, imports can ONLY come from `@angular/core`; attempting to import from any
/// other module produces a [`FatalLinkerError`].
///
/// Mirrors `LinkerImportGenerator` in
/// `@angular/compiler-cli/linker/src/linker_import_generator.ts`.
#[derive(Clone)]
pub struct LinkerImportGenerator {
    node_factory: NodeFactory,
    ng_import: P<Node>,
    fatal_error: Option<FatalLinkerError>,
}

impl LinkerImportGenerator {
    /// Creates a new [`LinkerImportGenerator`] using `node_factory` and the `ng_import` namespace
    /// expression (e.g. `i0` or `core`).
    pub fn new(node_factory: NodeFactory, ng_import: P<Node>) -> Self {
        Self {
            node_factory,
            ng_import,
            fatal_error: None,
        }
    }

    /// Returns the `ngImport` namespace expression wrapped by this generator.
    #[inline]
    pub const fn ng_import(&self) -> P<Node> {
        self.ng_import
    }

    /// Takes any [`FatalLinkerError`] recorded during [`ImportGenerator::add_import`] calls.
    #[inline]
    pub fn take_error(&mut self) -> Option<FatalLinkerError> {
        self.fatal_error.take()
    }

    /// Fallible version of `addImport` using an arbitrary [`AstFactory`], matching TypeScript's
    /// `LinkerImportGenerator.addImport` signature directly.
    pub fn try_add_import_with_factory<F>(
        factory: &mut F,
        ng_import: F::Expression,
        export_module_specifier: &str,
        export_symbol_name: Option<&str>,
        error_node: Option<P<Node>>,
    ) -> Result<F::Expression, FatalLinkerError>
    where
        F: AstFactory,
    {
        if export_module_specifier != "@angular/core" {
            return Err(FatalLinkerError::new(
                error_node,
                "Unable to import from anything other than '@angular/core'",
            ));
        }

        match export_symbol_name {
            None => Ok(ng_import),
            Some(symbol_name) => Ok(factory.create_property_access(ng_import, symbol_name)),
        }
    }

    /// Resolves an import from `export_module_specifier` for optional `export_symbol_name`,
    /// returning [`FatalLinkerError`] if `export_module_specifier != "@angular/core"`.
    pub fn try_add_import(
        &self,
        export_module_specifier: &str,
        export_symbol_name: Option<&str>,
    ) -> Result<P<Node>, FatalLinkerError> {
        self.assert_module_name(export_module_specifier)?;

        let Some(symbol_name) = export_symbol_name else {
            return Ok(self.ng_import);
        };

        let prop = self
            .node_factory
            .new_identifier(self.node_factory.alloc_text(symbol_name));
        Ok(self.node_factory.new_property_access_expression(
            self.ng_import,
            None,
            prop,
            NodeFlags::None,
        ))
    }

    /// Fallible version of [`ImportGenerator::add_import`] accepting an [`ImportRequest`].
    pub fn try_add_import_request(
        &self,
        request: &ImportRequest,
    ) -> Result<P<Node>, FatalLinkerError> {
        self.try_add_import(
            &request.export_module_specifier,
            request.export_symbol_name.as_deref(),
        )
    }

    fn assert_module_name(&self, module_name: &str) -> Result<(), FatalLinkerError> {
        if module_name != "@angular/core" {
            return Err(FatalLinkerError::with_node(
                self.ng_import,
                "Unable to import from anything other than '@angular/core'",
            ));
        }
        Ok(())
    }
}

impl ImportGenerator for LinkerImportGenerator {
    fn add_import(&mut self, request: ImportRequest) -> P<Node> {
        match self.try_add_import_request(&request) {
            Ok(expr) => expr,
            Err(err) => {
                if self.fatal_error.is_none() {
                    self.fatal_error = Some(err);
                }
                self.ng_import
            }
        }
    }
}
