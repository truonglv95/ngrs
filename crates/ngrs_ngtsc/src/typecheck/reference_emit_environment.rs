//! Reference and external-symbol emission environment for TCBs (`ReferenceEmitEnvironment`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/src/reference_emit_environment.ts`.

use std::cell::OnceCell;

use ngrs_compiler::typecheck::api::TcbReferenceMetadata;
use ngrs_compiler::typecheck::ops::codegen::TcbExpr;
use tsrs_ast::{SourceFile, SourceFileParseOptions};
use tsrs_core::{P, ScriptKind, tspath::Path};
use tsrs_parser::parse_source_file;

use crate::diagnostics::{ErrorCode, FatalDiagnosticError, make_diagnostic_chain};
use crate::file_system::AbsoluteFsPath;
use crate::imports::{ImportFlags, Reference, ReferenceEmitter, ReferenceNode};
use crate::translator::ImportManager;

/// Default [`ImportFlags`] used when checking or emitting type references into a TCB.
pub fn default_tcb_type_import_flags() -> ImportFlags {
    ImportFlags::NoAliasing | ImportFlags::AllowTypeImports | ImportFlags::AllowRelativeDtsImports
}

/// Environment tracking [`ImportManager`], [`ReferenceEmitter`], and target `context_file` for
/// emitting TypeScript expressions and types inside a TCB or inline type constructor.
///
/// Mirrors `ReferenceEmitEnvironment` in
/// `@angular/compiler-cli/src/ngtsc/typecheck/src/reference_emit_environment.ts`.
pub struct ReferenceEmitEnvironment<'a> {
    pub import_manager: ImportManager,
    pub ref_emitter: &'a ReferenceEmitter<'a>,
    context_file: OnceCell<P<SourceFile>>,
    lazy_canonical_file_name: String,
    pub copied_source_origin_path: Option<AbsoluteFsPath>,
    pub fatal_errors: Vec<FatalDiagnosticError>,
}

impl<'a> ReferenceEmitEnvironment<'a> {
    /// Creates a new [`ReferenceEmitEnvironment`] with an already-parsed `context_file`.
    pub fn new(
        import_manager: ImportManager,
        ref_emitter: &'a ReferenceEmitter<'a>,
        context_file: P<SourceFile>,
        copied_source_origin_path: Option<AbsoluteFsPath>,
    ) -> Self {
        let lazy_canonical_file_name = context_file.file_name().to_owned();
        let cell = OnceCell::new();
        let _ = cell.set(context_file);
        Self {
            import_manager,
            ref_emitter,
            context_file: cell,
            lazy_canonical_file_name,
            copied_source_origin_path,
            fatal_errors: Vec::new(),
        }
    }

    /// Creates a [`ReferenceEmitEnvironment`] for an empty `.ngtypecheck.ts` shim whose
    /// `SourceFile` AST is parsed lazily on first access.
    pub fn new_lazy_empty(
        import_manager: ImportManager,
        ref_emitter: &'a ReferenceEmitter<'a>,
        canonical_file_name: String,
    ) -> Self {
        Self {
            import_manager,
            ref_emitter,
            context_file: OnceCell::new(),
            lazy_canonical_file_name: canonical_file_name,
            copied_source_origin_path: None,
            fatal_errors: Vec::new(),
        }
    }

    /// Returns the target `context_file`, parsing an empty `SourceFile` on demand if lazy.
    #[inline]
    pub fn context_file(&self) -> P<SourceFile> {
        *self.context_file.get_or_init(|| {
            parse_source_file(
                SourceFileParseOptions {
                    file_name: self.lazy_canonical_file_name.clone(),
                    path: Path::new(&self.lazy_canonical_file_name),
                    ..Default::default()
                },
                "",
                ScriptKind::TS,
            )
        })
    }

    /// Returns the canonical file name without forcing `SourceFile` parsing.
    #[inline]
    pub fn canonical_file_name(&self) -> &str {
        self.context_file
            .get()
            .map_or(self.lazy_canonical_file_name.as_str(), |sf| sf.file_name())
    }

    /// Returns `Ok(sf)` if already initialized, or `Err(canonical_file_name)` if still lazy.
    #[inline]
    pub fn peek_context_file(&self) -> Result<P<SourceFile>, &str> {
        self.context_file
            .get()
            .copied()
            .ok_or(self.lazy_canonical_file_name.as_str())
    }

    /// Replaces the target `context_file`.
    pub fn set_context_file(&mut self, sf: P<SourceFile>) {
        sf.file_name().clone_into(&mut self.lazy_canonical_file_name);
        let cell = OnceCell::new();
        let _ = cell.set(sf);
        self.context_file = cell;
    }

    /// Returns `true` if `ref_` can be referenced as a type in `self.context_file`.
    pub fn can_reference_type<T: ReferenceNode>(&self, ref_: &Reference<T>) -> bool {
        self.can_reference_type_with_flags(ref_, default_tcb_type_import_flags())
    }

    /// Returns `true` if `ref_` can be referenced in `self.context_file` with explicit `flags`.
    pub fn can_reference_type_with_flags<T: ReferenceNode>(
        &self,
        ref_: &Reference<T>,
        flags: ImportFlags,
    ) -> bool {
        self.ref_emitter
            .emit(&ref_.to_erased(), self.context_file(), flags)
            .is_success()
    }

    /// Generates a [`TcbExpr`] referencing `ref_` in `self.context_file`.
    pub fn reference_tcb_value(&mut self, ref_: &TcbReferenceMetadata) -> TcbExpr {
        if ref_.unexported_diagnostic.is_some() || ref_.is_local || ref_.module_name.is_none() {
            if let Some(reason) = &ref_.unexported_diagnostic {
                let chain = make_diagnostic_chain(
                    format!("Unable to import symbol {}.", ref_.name),
                    Some(vec![make_diagnostic_chain(reason.clone(), None)]),
                );
                self.fatal_errors.push(FatalDiagnosticError::new(
                    ErrorCode::ImportGenerationFailure,
                    self.context_file().as_node(),
                    chain,
                ));
            }
            return TcbExpr::new(&ref_.name);
        }

        let module_name = ref_.module_name.as_deref().unwrap_or_default();
        self.reference_external_symbol(module_name, &ref_.name)
    }

    /// Registers an import via [`ImportManager`] and returns a [`TcbExpr`] (`ident` or `i0.sym`).
    pub fn reference_external_symbol(&mut self, module_name: &str, name: &str) -> TcbExpr {
        let context_file = self.context_file();
        TcbExpr::new(self.import_manager.add_value_import_expr_str(
            context_file,
            module_name,
            name,
        ))
    }
}
