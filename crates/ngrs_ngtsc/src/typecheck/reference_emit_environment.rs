//! Reference and external-symbol emission environment for TCBs (`ReferenceEmitEnvironment`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/src/reference_emit_environment.ts`.

use ngrs_compiler::typecheck::api::TcbReferenceMetadata;
use ngrs_compiler::typecheck::ops::codegen::TcbExpr;
use tsrs_ast::{Node, SourceFile, is_identifier, is_property_access_expression};
use tsrs_core::P;

use crate::diagnostics::{ErrorCode, FatalDiagnosticError, make_diagnostic_chain};
use crate::file_system::AbsoluteFsPath;
use crate::imports::{ImportFlags, Reference, ReferenceEmitter, ReferenceNode};
use crate::translator::{ImportManager, ImportRequest};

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
    pub context_file: P<SourceFile>,
    pub copied_source_origin_path: Option<AbsoluteFsPath>,
    pub fatal_errors: Vec<FatalDiagnosticError>,
}

impl<'a> ReferenceEmitEnvironment<'a> {
    /// Creates a new [`ReferenceEmitEnvironment`].
    pub fn new(
        import_manager: ImportManager,
        ref_emitter: &'a ReferenceEmitter<'a>,
        context_file: P<SourceFile>,
        copied_source_origin_path: Option<AbsoluteFsPath>,
    ) -> Self {
        Self {
            import_manager,
            ref_emitter,
            context_file,
            copied_source_origin_path,
            fatal_errors: Vec::new(),
        }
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
            .emit(&ref_.to_erased(), self.context_file, flags)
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
                    self.context_file.as_node(),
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
        let import_result: P<Node> = self.import_manager.add_import(ImportRequest::named(
            self.context_file,
            module_name,
            name,
        ));

        if is_identifier(import_result) {
            TcbExpr::new(import_result.text())
        } else if is_property_access_expression(import_result) {
            let pa = import_result.as_property_access_expression();
            let lhs = pa.expression();
            assert!(
                is_identifier(lhs),
                "Unexpected non-identifier receiver in import property access"
            );
            TcbExpr::new(format!("{}.{}", lhs.text(), pa.name().text()))
        } else {
            panic!(
                "Unexpected value returned by ImportManager: {:?}",
                import_result.kind()
            );
        }
    }
}
