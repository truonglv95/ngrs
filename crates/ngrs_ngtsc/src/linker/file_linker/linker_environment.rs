//! Shared per-build linker environment (`LinkerEnvironment`).
//!
//! 1:1 port of `@angular/compiler-cli/linker/src/file_linker/linker_environment.ts`.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use indexmap::IndexMap;
use tsrs_ast::{Node, SourceFile};
use tsrs_core::P;

use super::super::ast::AstHost;
use super::linker_options::{LinkerOptions, PartialLinkerOptions};
use super::translator::Translator;
use crate::file_system::ReadonlyFileSystem;
use crate::logging::Logger;
use crate::sourcemaps::SourceFileLoader;
use crate::translator::TypeScriptAstFactory;

/// Holds the file system, logger, AST host, AST factory, translator, source-file loader, and
/// resolved [`LinkerOptions`] shared across file linking operations.
///
/// Mirrors `LinkerEnvironment<TStatement, TExpression, TType>` in
/// `@angular/compiler-cli/linker/src/file_linker/linker_environment.ts`.
pub struct LinkerEnvironment {
    pub file_system: Arc<dyn ReadonlyFileSystem>,
    pub logger: Arc<dyn Logger>,
    pub host: Rc<dyn AstHost<P<Node>>>,
    pub factory: Rc<RefCell<TypeScriptAstFactory>>,
    pub translator: Translator,
    pub source_file_loader: Option<Rc<SourceFileLoader>>,
    pub options: LinkerOptions,
}

impl LinkerEnvironment {
    /// Creates a new [`LinkerEnvironment`], resolving `options` against
    /// [`super::linker_options::DEFAULT_LINKER_OPTIONS`].
    ///
    /// Mirrors `LinkerEnvironment.create` in
    /// `@angular/compiler-cli/linker/src/file_linker/linker_environment.ts`.
    pub fn create(
        file_system: Arc<dyn ReadonlyFileSystem>,
        logger: Arc<dyn Logger>,
        host: Rc<dyn AstHost<P<Node>>>,
        factory: Rc<RefCell<TypeScriptAstFactory>>,
        options: PartialLinkerOptions,
    ) -> Self {
        let resolved_options = options.resolve();
        let translator = Translator::new(Rc::clone(&factory));
        let source_file_loader = resolved_options.source_mapping.then(|| {
            Rc::new(SourceFileLoader::new(
                Arc::clone(&file_system),
                Arc::clone(&logger),
                IndexMap::new(),
            ))
        });

        Self {
            file_system,
            logger,
            host,
            factory,
            translator,
            source_file_loader,
            options: resolved_options,
        }
    }

    /// Attaches an explicit `tsrs_ast::SourceFile` context to this environment's [`Translator`].
    #[must_use]
    pub fn with_context_file(mut self, sf: P<SourceFile>) -> Self {
        self.translator = self.translator.with_context_file(sf);
        self
    }
}
