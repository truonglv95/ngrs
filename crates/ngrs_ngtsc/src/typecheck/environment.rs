//! TCB generation environment (`Environment`) implementing `ngrs_compiler::typecheck::api::TcbEnvironment`.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/src/environment.ts`.

use indexmap::IndexMap;
use ngrs_compiler::typecheck::api::{
    TcbDirectiveMetadata, TcbEnvironment, TcbPipeMetadata, TcbReferenceKey, TcbReferenceMetadata,
    TypeCheckingConfig, TypeCtorFields, TypeCtorMetadata,
};
use ngrs_compiler::typecheck::ops::codegen::TcbExpr;
use tsrs_ast::SourceFile;
use tsrs_core::P;

use crate::file_system::AbsoluteFsPath;
use crate::imports::{Reference, ReferenceEmitter, ReferenceNode};
use crate::translator::ImportManager;

use super::reference_emit_environment::ReferenceEmitEnvironment;
use super::type_constructor::generate_type_ctor_declaration_fn;

/// Context hosting one or more Type Check Blocks (TCBs), tracking imports, `_ctorN` directive type
/// constructors, and `_pipeN` pipe instance declarations.
///
/// Mirrors `Environment` in `@angular/compiler-cli/src/ngtsc/typecheck/src/environment.ts`.
pub struct Environment<'a> {
    pub config: TypeCheckingConfig,
    pub emit_env: ReferenceEmitEnvironment<'a>,
    pub core_supports_signal_brand: bool,
    next_pipe_inst_id: usize,
    next_type_ctor_id: usize,
    type_ctors: IndexMap<TcbReferenceKey, String>,
    pub(crate) type_ctor_statements: Vec<TcbExpr>,
    pipe_insts: IndexMap<TcbReferenceKey, String>,
    pub(crate) pipe_inst_statements: Vec<TcbExpr>,
}

impl<'a> Environment<'a> {
    /// Creates a new [`Environment`].
    pub fn new(
        config: TypeCheckingConfig,
        import_manager: ImportManager,
        ref_emitter: &'a ReferenceEmitter<'a>,
        context_file: P<SourceFile>,
        copied_source_origin_path: Option<AbsoluteFsPath>,
    ) -> Self {
        Self {
            config,
            emit_env: ReferenceEmitEnvironment::new(
                import_manager,
                ref_emitter,
                context_file,
                copied_source_origin_path,
            ),
            core_supports_signal_brand: true,
            next_pipe_inst_id: 1,
            next_type_ctor_id: 1,
            type_ctors: IndexMap::new(),
            type_ctor_statements: Vec::new(),
            pipe_insts: IndexMap::new(),
            pipe_inst_statements: Vec::new(),
        }
    }

    /// Creates a new [`Environment`] with lazy empty `context_file` creation.
    pub fn new_lazy_empty(
        config: TypeCheckingConfig,
        import_manager: ImportManager,
        ref_emitter: &'a ReferenceEmitter<'a>,
        canonical_file_name: String,
    ) -> Self {
        Self {
            config,
            emit_env: ReferenceEmitEnvironment::new_lazy_empty(
                import_manager,
                ref_emitter,
                canonical_file_name,
            ),
            core_supports_signal_brand: true,
            next_pipe_inst_id: 1,
            next_type_ctor_id: 1,
            type_ctors: IndexMap::new(),
            type_ctor_statements: Vec::new(),
            pipe_insts: IndexMap::new(),
            pipe_inst_statements: Vec::new(),
        }
    }

    /// Configures whether `@angular/core` in the current program exports
    /// `ɵINPUT_SIGNAL_BRAND_WRITE_TYPE`.
    #[must_use]
    pub fn with_core_supports_signal_brand(mut self, supported: bool) -> Self {
        self.core_supports_signal_brand = supported;
        self
    }

    /// Returns the target `context_file` for this environment.
    #[inline]
    pub fn context_file(&self) -> P<SourceFile> {
        self.emit_env.context_file()
    }

    /// Returns `true` if `ref_` can be referenced as a type in `self.context_file`.
    pub fn can_reference_type<T: ReferenceNode>(&self, ref_: &Reference<T>) -> bool {
        self.emit_env.can_reference_type(ref_)
    }

    /// Returns `true` if `ref_` can be referenced as a type in `self.context_file` with explicit [`crate::imports::ImportFlags`].
    pub fn can_reference_type_with_flags<T: ReferenceNode>(
        &self,
        ref_: &Reference<T>,
        flags: crate::imports::ImportFlags,
    ) -> bool {
        self.emit_env.can_reference_type_with_flags(ref_, flags)
    }

    /// Returns generated pipe instance declarations (`var _pipe1 = null! as ...`).
    pub fn pipe_inst_statements(&self) -> &[TcbExpr] {
        &self.pipe_inst_statements
    }

    /// Returns generated non-inline type constructor declarations (`const _ctor1: ... = null!`).
    pub fn type_ctor_statements(&self) -> &[TcbExpr] {
        &self.type_ctor_statements
    }
}

impl TcbEnvironment for Environment<'_> {
    fn config(&self) -> &TypeCheckingConfig {
        &self.config
    }

    fn reference_tcb_value(&mut self, r#ref: &TcbReferenceMetadata) -> TcbExpr {
        self.emit_env.reference_tcb_value(r#ref)
    }

    fn reference_external_symbol(&mut self, module_name: &str, name: &str) -> TcbExpr {
        self.emit_env.reference_external_symbol(module_name, name)
    }

    fn pipe_inst(&mut self, pipe_meta: &TcbPipeMetadata) -> TcbExpr {
        if let Some(existing) = self.pipe_insts.get(&pipe_meta.r#ref.key) {
            return TcbExpr::new(existing);
        }

        let pipe_type = self.reference_tcb_value(&pipe_meta.r#ref);
        let pipe_inst_id = format!("_pipe{}", self.next_pipe_inst_id);
        self.next_pipe_inst_id += 1;
        self.pipe_insts
            .insert(pipe_meta.r#ref.key.clone(), pipe_inst_id.clone());
        self.pipe_inst_statements.push(TcbExpr::new(format!(
            "var {pipe_inst_id} = null! as {}",
            pipe_type.print()
        )));
        TcbExpr::new(pipe_inst_id)
    }

    fn type_ctor_for(&mut self, dir: &TcbDirectiveMetadata) -> TcbExpr {
        if let Some(existing) = self.type_ctors.get(&dir.r#ref.key) {
            return TcbExpr::new(existing);
        }

        if dir.requires_inline_type_ctor {
            let type_ctor_expr = format!("{}.ngTypeCtor", self.reference_tcb_value(&dir.r#ref).print());
            self.type_ctors
                .insert(dir.r#ref.key.clone(), type_ctor_expr.clone());
            TcbExpr::new(type_ctor_expr)
        } else {
            let fn_name = format!("_ctor{}", self.next_type_ctor_id);
            self.next_type_ctor_id += 1;
            let node_type_ref = self.reference_tcb_value(&dir.r#ref);
            let meta = TypeCtorMetadata {
                fn_name: fn_name.clone(),
                body: true,
                fields: TypeCtorFields {
                    inputs: dir.inputs.clone(),
                },
                coerced_input_fields: dir.coerced_input_fields.clone(),
            };
            let type_ctor = generate_type_ctor_declaration_fn(
                &mut self.emit_env,
                &meta,
                &node_type_ref,
                dir.type_parameters.as_deref(),
            );
            self.type_ctor_statements.push(type_ctor);
            self.type_ctors
                .insert(dir.r#ref.key.clone(), fn_name.clone());
            TcbExpr::new(fn_name)
        }
    }

    fn get_prelude_statements(&mut self) -> Vec<TcbExpr> {
        let mut stmts = Vec::with_capacity(
            self.pipe_inst_statements.len() + self.type_ctor_statements.len(),
        );
        stmts.extend(self.pipe_inst_statements.iter().cloned());
        stmts.extend(self.type_ctor_statements.iter().cloned());
        stmts
    }
}
