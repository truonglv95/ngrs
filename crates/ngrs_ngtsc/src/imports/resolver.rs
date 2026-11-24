//! Module specifier to `SourceFile` resolver (`ModuleResolver`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/imports/src/resolver.ts`.

use std::cell::RefCell;
use std::sync::Arc;

use rustc_hash::FxHashMap;
use tsrs_ast::SourceFile;
use tsrs_compiler::{CompilerHost, Program};
use tsrs_core::{CompilerOptions, P, ResolutionMode};
use tsrs_module::{ResolutionHost, ResolverOptions, new_resolver};
use tsrs_vfs::FS;

use crate::file_system::{absolute_from, is_file_system_configured};

struct CompilerResolutionHost<'a>(&'a dyn CompilerHost);

impl ResolutionHost for CompilerResolutionHost<'_> {
    fn fs(&self) -> &dyn FS {
        self.0.fs()
    }

    fn get_current_directory(&self) -> &str {
        self.0.get_current_directory()
    }
}

/// Resolves module specifiers relative to a containing file into `tsrs_ast` [`SourceFile`]s
/// belonging to a [`Program`].
///
/// Mirrors `ModuleResolver` in `@angular/compiler-cli/src/ngtsc/imports/src/resolver.ts`.
pub struct ModuleResolver {
    program: &'static Program,
    compiler_options: P<CompilerOptions>,
    host: Arc<dyn CompilerHost>,
    cache: RefCell<FxHashMap<(String, String), Option<P<SourceFile>>>>,
}

impl ModuleResolver {
    /// Creates a new [`ModuleResolver`] with explicit `compiler_options` and `host`.
    pub fn new(
        program: &'static Program,
        compiler_options: P<CompilerOptions>,
        host: Arc<dyn CompilerHost>,
    ) -> Self {
        Self {
            program,
            compiler_options,
            host,
            cache: RefCell::new(FxHashMap::default()),
        }
    }

    /// Creates a [`ModuleResolver`] directly from a `tsrs_compiler::Program`, inheriting its
    /// `options()` and `host()`.
    pub fn from_program(program: &'static Program) -> Self {
        Self::new(program, program.options(), Arc::clone(program.host()))
    }

    /// Returns the underlying [`Program`].
    #[inline]
    pub fn program(&self) -> &'static Program {
        self.program
    }

    /// Resolves `module_name` imported from `containing_file` to its target [`SourceFile`] in the
    /// [`Program`], or `None` if resolution fails or the resolved file is not in the program.
    pub fn resolve_module(&self, module_name: &str, containing_file: &str) -> Option<P<SourceFile>> {
        let key = (containing_file.to_owned(), module_name.to_owned());
        if let Some(&cached) = self.cache.borrow().get(&key) {
            return cached;
        }

        let resolved_sf = self.resolve_module_uncached(module_name, containing_file);
        self.cache.borrow_mut().insert(key, resolved_sf);
        resolved_sf
    }

    fn resolve_module_uncached(
        &self,
        module_name: &str,
        containing_file: &str,
    ) -> Option<P<SourceFile>> {
        // Fast path: check `Program`'s pre-resolved module map when `containing_file` is in the program.
        if let Some(containing_sf) = self.lookup_source_file(containing_file) {
            for mode in [
                ResolutionMode::NONE,
                ResolutionMode::ESM,
                ResolutionMode::COMMON_JS,
            ] {
                if let Some(resolved) = self.program.get_resolved_module(containing_sf, module_name, mode)
                    && resolved.is_resolved()
                    && let Some(sf) = self.lookup_source_file(resolved.resolved_file_name)
                {
                    return Some(sf);
                }
            }
        }

        // Full module resolution via `tsrs_module`.
        let res_host = CompilerResolutionHost(&*self.host);
        let resolver = new_resolver(ResolverOptions::new(&res_host, self.compiler_options));
        let Ok((resolved, _)) =
            resolver.resolve_module_name(module_name, containing_file, ResolutionMode::NONE, None)
        else {
            return None;
        };

        if !resolved.is_resolved() {
            return None;
        }

        self.lookup_source_file(resolved.resolved_file_name)
    }

    fn lookup_source_file(&self, file_name: &str) -> Option<P<SourceFile>> {
        if let Some(sf) = self.program.get_source_file(file_name) {
            return Some(sf);
        }
        if is_file_system_configured() && crate::file_system::is_rooted(file_name) {
            let abs = absolute_from(file_name);
            if let Some(sf) = self.program.get_source_file(abs.as_str()) {
                return Some(sf);
            }
        }
        None
    }
}
