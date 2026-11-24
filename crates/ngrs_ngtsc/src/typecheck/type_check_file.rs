//! Out-of-line `.ngtypecheck.ts` file builder (`TypeCheckFile`) implementing [`TcbEnvironment`].
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/src/type_check_file.ts`.

use ngrs_compiler::typecheck::api::{
    TcbDirectiveMetadata, TcbEnvironment, TcbPipeMetadata, TcbReferenceMetadata,
    TypeCheckingConfig,
};
use ngrs_compiler::typecheck::generate_type_check_block;
use ngrs_compiler::typecheck::oob::OutOfBandDiagnosticRecorder;
use ngrs_compiler::typecheck::ops::{TcbExpr, TcbGenericContextBehavior};
use ngrs_compiler::typecheck::schema::DomSchemaChecker;
use tsrs_ast::{SourceFile, SourceFileParseOptions};
use tsrs_core::{P, ScriptKind, tspath::{Path, get_canonical_file_name}};
use tsrs_parser::parse_source_file;

use crate::file_system::AbsoluteFsPath;
use crate::imports::{Reference, ReferenceEmitter, ReferenceNode};
use crate::incremental::source_file_to_abs_path;
use crate::reflection::{ClassDeclaration, ReflectionHost};
use crate::translator::{
    ImportManager, ImportManagerConfig, print_node_with_context,
};

use super::api::TypeCheckBlockMetadata;
use super::environment::Environment;
use super::tcb_adapter::adapt_type_check_block_metadata;
use super::tcb_util::ensure_type_check_file_preparation_imports;

/// Function name prefix used for generated Type Check Blocks (`_tcb1`, `_tcb2`, ...).
pub const TCB_FUNCTION_PREFIX: &str = "_tcb";

/// Represents a `.ngtypecheck.ts` shim file hosting one or more component Type Check Blocks,
/// hoisting shared pipe instances and directive type constructors to module top-level.
///
/// Mirrors `TypeCheckFile` in `@angular/compiler-cli/src/ngtsc/typecheck/src/type_check_file.ts`.
pub struct TypeCheckFile<'a> {
    pub file_name: AbsoluteFsPath,
    pub env: Environment<'a>,
    next_tcb_id: usize,
    tcb_statements: Vec<String>,
    source_content: String,
}

impl<'a> TypeCheckFile<'a> {
    /// Creates a new [`TypeCheckFile`] at `file_name`.
    pub fn new(
        file_name: AbsoluteFsPath,
        config: TypeCheckingConfig,
        ref_emitter: &'a ReferenceEmitter<'a>,
        use_case_sensitive_file_names: bool,
    ) -> Self {
        let canonical = get_canonical_file_name(file_name.as_str(), use_case_sensitive_file_names);
        let context_file = parse_source_file(
            SourceFileParseOptions {
                file_name: canonical.clone(),
                path: Path::new(&canonical),
                ..Default::default()
            },
            "",
            ScriptKind::TS,
        );
        let import_manager = ImportManager::new(
            ImportManagerConfig {
                force_generate_namespaces_for_new_imports: true,
                ..ImportManagerConfig::default()
            }
            .with_single_quotes(true),
        );

        Self {
            file_name,
            env: Environment::new(config, import_manager, ref_emitter, context_file, None),
            next_tcb_id: 1,
            tcb_statements: Vec::new(),
            source_content: String::new(),
        }
    }

    /// Returns `true` if user source statements were copied into this shim (`CopySourceToTcb` mode).
    #[inline]
    pub fn has_copied_source(&self) -> bool {
        self.env.emit_env.copied_source_origin_path.is_some()
    }

    /// Configures `source_file` as the copied origin source for `CopySourceToTcb` mode.
    pub fn set_copied_source_origin(&mut self, source_file: P<SourceFile>) {
        let origin_path = source_file_to_abs_path(&source_file);
        if self.env.emit_env.copied_source_origin_path.as_ref() == Some(&origin_path) {
            return;
        }
        let ctx_name = self.env.context_file().file_name().to_owned();
        self.env.emit_env.copied_source_origin_path = Some(origin_path);
        self.env.emit_env.context_file = parse_source_file(
            SourceFileParseOptions {
                file_name: ctx_name.clone(),
                path: Path::new(&ctx_name),
                ..Default::default()
            },
            source_file.text(),
            ScriptKind::TS,
        );
    }

    /// Sets pre-rendered copied source text before [`Self::render`].
    pub fn set_source_content(&mut self, text: impl Into<String>) {
        self.source_content = text.into();
    }

    /// Returns `true` if `ref_` can be referenced as a type in this shim file.
    pub fn can_reference_type<T: ReferenceNode>(&self, ref_: &Reference<T>) -> bool {
        self.env.can_reference_type(ref_)
    }

    /// Returns `true` if `ref_` can be referenced as a type in this shim file with explicit [`crate::imports::ImportFlags`].
    pub fn can_reference_type_with_flags<T: ReferenceNode>(
        &self,
        ref_: &Reference<T>,
        flags: crate::imports::ImportFlags,
    ) -> bool {
        self.env.can_reference_type_with_flags(ref_, flags)
    }

    /// Adapts `meta` and appends a `function _tcbN(...) { ... }` block to this shim file.
    pub fn add_type_check_block(
        &mut self,
        ref_: &Reference<ClassDeclaration>,
        meta: &TypeCheckBlockMetadata,
        dom_schema_checker: &mut dyn DomSchemaChecker,
        oob_recorder: &mut dyn OutOfBandDiagnosticRecorder,
        generic_context_behavior: TcbGenericContextBehavior,
        reflector: &dyn ReflectionHost,
    ) {
        let fn_id = format!("{TCB_FUNCTION_PREFIX}{}", self.next_tcb_id);
        self.next_tcb_id += 1;

        let adapted = adapt_type_check_block_metadata(
            ref_,
            meta,
            &mut self.env,
            reflector,
            generic_context_behavior,
        );
        let tcb_meta = adapted.as_tcb_meta();
        let fn_code = generate_type_check_block(
            self,
            &adapted.component,
            &fn_id,
            &tcb_meta,
            dom_schema_checker,
            oob_recorder,
        );
        self.tcb_statements.push(fn_code);
    }

    /// Renders the complete TypeScript source text of this `.ngtypecheck.ts` shim file.
    pub fn render(&mut self) -> String {
        let mut source = self.source_content.clone();

        if !self.has_copied_source() {
            if self.env.core_supports_signal_brand {
                ensure_type_check_file_preparation_imports(&mut self.env.emit_env);
            }

            let import_changes = self.env.emit_env.import_manager.finalize();
            debug_assert!(
                import_changes.updated_imports.is_empty(),
                "Expected no existing imports to be updated for a fresh .ngtypecheck.ts file"
            );

            let context_file = self.env.context_file();
            if let Some(new_imports) = import_changes.new_imports.get(context_file.file_name()) {
                let rendered_imports = new_imports
                    .iter()
                    .copied()
                    .map(|imp| print_node_with_context(imp, Some(context_file), None))
                    .collect::<Vec<_>>()
                    .join("\n");
                source.push_str(&rendered_imports);
            }
        }

        source.push('\n');

        for expr in &self.env.pipe_inst_statements {
            source.push_str(&expr.print());
            source.push_str(";\n");
        }

        for expr in &self.env.type_ctor_statements {
            source.push_str(&expr.print());
            source.push_str(";\n");
        }

        source.push('\n');

        for stmt in &self.tcb_statements {
            source.push_str(stmt);
            source.push('\n');
        }

        source.push_str("\nexport const IS_A_MODULE = true;\n");
        source
    }
}

impl TcbEnvironment for TypeCheckFile<'_> {
    fn config(&self) -> &TypeCheckingConfig {
        self.env.config()
    }

    fn reference_tcb_value(&mut self, r#ref: &TcbReferenceMetadata) -> TcbExpr {
        self.env.reference_tcb_value(r#ref)
    }

    fn reference_external_symbol(&mut self, module_name: &str, name: &str) -> TcbExpr {
        self.env.reference_external_symbol(module_name, name)
    }

    fn pipe_inst(&mut self, pipe_meta: &TcbPipeMetadata) -> TcbExpr {
        self.env.pipe_inst(pipe_meta)
    }

    fn type_ctor_for(&mut self, dir: &TcbDirectiveMetadata) -> TcbExpr {
        self.env.type_ctor_for(dir)
    }

    fn get_prelude_statements(&mut self) -> Vec<TcbExpr> {
        // `TypeCheckFile::render` hoists pipe instances and type constructors to module top-level!
        Vec::new()
    }
}
