//! Out-of-line `.ngtypecheck.ts` file builder (`TypeCheckFile`) implementing [`TcbEnvironment`].
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/src/type_check_file.ts`.

use ngrs_compiler::core::SchemaMetadata;
use ngrs_compiler::expression_parser::ast::{AST, BindingPipe, PropertyRead};
use ngrs_compiler::render3::r3_ast::{
    BoundAttribute, BoundEvent, Element, ForLoopBlock, HostElement, LetDeclaration, Reference as TmplReference,
    Variable,
};
use ngrs_compiler::render3::view::t2_api::ConflictingBindingKind;
use ngrs_compiler::schema::ElementSchemaRegistry as _;
use ngrs_compiler::typecheck::api::{
    TcbDirectiveMetadata, TcbEnvironment, TcbPipeMetadata, TcbReferenceMetadata,
    TypeCheckingConfig,
};
use ngrs_compiler::typecheck::generate_type_check_block;
use ngrs_compiler::typecheck::oob::{
    ControlFlowProjectionNode, ElementOrTemplate, FormFieldUnsupportedNode,
    OutOfBandDiagnosticCategory, OutOfBandDiagnosticRecorder, ReferenceDeferredTrigger,
    SplitTwoWayOutputConsumer, TcbDirectiveSummary,
};
use ngrs_compiler::typecheck::ops::{TcbExpr, TcbGenericContextBehavior};
use ngrs_compiler::typecheck::schema::DomSchemaChecker;
use ngrs_compiler::util::ParseSourceSpan;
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

use super::api::{TemplateDiagnostic, TypeCheckBlockMetadata};
use super::environment::Environment;
use super::tcb_adapter::{
    DeferredAdaptedTcbBundle, adapt_type_check_block_metadata, prepare_deferred_tcb_block_metadata,
};
use super::tcb_util::ensure_type_check_file_preparation_imports;

/// Function name prefix used for generated Type Check Blocks (`_tcb1`, `_tcb2`, ...).
pub const TCB_FUNCTION_PREFIX: &str = "_tcb";

pub(crate) struct DeferredTcbBlock {
    pub fn_id: String,
    pub class_ref: Reference<ClassDeclaration>,
    pub source_file: P<SourceFile>,
    pub adapted: DeferredAdaptedTcbBundle,
}

pub(crate) struct ParallelShimJob {
    pub context_file_or_name: Result<P<SourceFile>, String>,
    pub config: TypeCheckingConfig,
    pub core_supports_signal_brand: bool,
    pub source_content: String,
    pub blocks: Vec<DeferredTcbBlock>,
}

pub(crate) enum ParallelShimResult {
    Clean(String),
    NeedsReplay(Vec<DeferredTcbBlock>),
}

#[derive(Default)]
struct FlaggingDomAndOob {
    had_issue: bool,
}

impl DomSchemaChecker for FlaggingDomAndOob {
    fn check_element(
        &mut self,
        _id: &str,
        tag_name: &str,
        _source_span_for_diagnostics: &ParseSourceSpan,
        schemas: &[SchemaMetadata],
        _host_is_standalone: bool,
    ) {
        let name = tag_name.strip_prefix(":xhtml:").unwrap_or(tag_name);
        if !super::dom::REGISTRY.has_element(name, schemas) {
            self.had_issue = true;
        }
    }

    fn check_template_element_property(
        &mut self,
        _id: &str,
        tag_name: &str,
        name: &str,
        _span: &ParseSourceSpan,
        schemas: &[SchemaMetadata],
        _host_is_standalone: bool,
    ) {
        if super::dom::REGISTRY.validate_property(name).error
            || !super::dom::REGISTRY.has_property(tag_name, name, schemas)
        {
            self.had_issue = true;
        }
    }

    fn check_template_element_event(
        &mut self,
        _id: &str,
        _tag_name: &str,
        event_name: &str,
        _span: &ParseSourceSpan,
        _schemas: &[SchemaMetadata],
        _has_component: bool,
    ) {
        if !super::dom::REGISTRY.is_known_event_of_any_element(event_name) {
            self.had_issue = true;
        }
    }

    fn check_host_element_property(
        &mut self,
        _id: &str,
        _element: &HostElement,
        _name: &str,
        _span: &ParseSourceSpan,
        _schemas: &[SchemaMetadata],
    ) {
        self.had_issue = true;
    }
}

impl OutOfBandDiagnosticRecorder for FlaggingDomAndOob {
    fn missing_reference_target(&mut self, _id: &str, _ref: &TmplReference) {
        self.had_issue = true;
    }
    fn missing_pipe(&mut self, _id: &str, _ast: &BindingPipe, _is_standalone: bool) {
        self.had_issue = true;
    }
    fn deferred_pipe_used_eagerly(
        &mut self,
        _id: &str,
        _ast: &BindingPipe,
        _current_block_name: Option<&str>,
        _declared_blocks: Option<&[String]>,
    ) {
        self.had_issue = true;
    }
    fn deferred_component_used_eagerly(
        &mut self,
        _id: &str,
        _element: &ElementOrTemplate,
        _dir_meta: &TcbDirectiveMetadata,
        _current_block_name: Option<&str>,
        _declared_blocks: Option<&[String]>,
    ) {
        self.had_issue = true;
    }
    fn duplicate_template_var(&mut self, _id: &str, _variable: &Variable, _first_decl: &Variable) {
        self.had_issue = true;
    }
    fn suboptimal_type_inference(&mut self, _id: &str, _variables: &[Variable]) {
        self.had_issue = true;
    }
    fn split_two_way_binding(
        &mut self,
        _id: &str,
        _input: &BoundAttribute,
        _output: &BoundEvent,
        _input_consumer: &TcbDirectiveSummary,
        _output_consumer: &SplitTwoWayOutputConsumer,
    ) {
        self.had_issue = true;
    }
    fn missing_required_inputs(
        &mut self,
        _id: &str,
        _element: &ElementOrTemplate,
        _directive_name: &str,
        _is_component: bool,
        _input_aliases: &[String],
    ) {
        self.had_issue = true;
    }
    fn illegal_for_loop_track_access(
        &mut self,
        _id: &str,
        _block: &ForLoopBlock,
        _access: &PropertyRead,
    ) {
        self.had_issue = true;
    }
    fn inaccessible_deferred_trigger_element(
        &mut self,
        _id: &str,
        _trigger: &ReferenceDeferredTrigger,
    ) {
        self.had_issue = true;
    }
    fn control_flow_preventing_content_projection(
        &mut self,
        _id: &str,
        _category: OutOfBandDiagnosticCategory,
        _projection_node: &ElementOrTemplate,
        _component_name: &str,
        _slot_selector: &str,
        _control_flow_node: &ControlFlowProjectionNode,
        _preserves_whitespaces: bool,
    ) {
        self.had_issue = true;
    }
    fn illegal_write_to_let_declaration(
        &mut self,
        _id: &str,
        _node: &AST,
        _target: &LetDeclaration,
    ) {
        self.had_issue = true;
    }
    fn let_used_before_definition(
        &mut self,
        _id: &str,
        _node: &PropertyRead,
        _target: &LetDeclaration,
    ) {
        self.had_issue = true;
    }
    fn conflicting_declaration(&mut self, _id: &str, _current: &LetDeclaration) {
        self.had_issue = true;
    }
    fn defer_implicit_trigger_missing_placeholder(
        &mut self,
        _id: &str,
        _trigger: &ReferenceDeferredTrigger,
    ) {
        self.had_issue = true;
    }
    fn defer_implicit_trigger_invalid_placeholder(
        &mut self,
        _id: &str,
        _trigger: &ReferenceDeferredTrigger,
    ) {
        self.had_issue = true;
    }
    fn form_field_unsupported_binding(&mut self, _id: &str, _node: &FormFieldUnsupportedNode) {
        self.had_issue = true;
    }
    fn multiple_matching_components(
        &mut self,
        _id: &str,
        _element: &Element,
        _component_names: &[String],
    ) {
        self.had_issue = true;
    }
    fn conflicting_host_directive_binding(
        &mut self,
        _id: &str,
        _node: &ElementOrTemplate,
        _directive_name: &str,
        _kind: ConflictingBindingKind,
        _class_property_name: &str,
        _aliases: &[String],
    ) {
        self.had_issue = true;
    }
}

impl ParallelShimJob {
    pub fn run_with_parallel_ctx(
        self,
        par_ctx: Option<(
            &dyn ReflectionHost,
            &ReferenceEmitter<'_>,
            &mut super::tcb_adapter::SharedTcbAdapterCache,
        )>,
    ) -> ParallelShimResult {
        tsrs_ast::use_id_blocks();
        let scratch_region = tsrs_core::arena::Region::new_scratch(32 << 10);
        let _scratch_guard = scratch_region.enter();
        let dummy_emitter = ReferenceEmitter::new(Vec::new());
        let ref_emitter = match &par_ctx {
            Some((_, emitter, _)) => *emitter,
            None => &dummy_emitter,
        };
        let import_manager = ImportManager::new(
            ImportManagerConfig {
                force_generate_namespaces_for_new_imports: true,
                ..ImportManagerConfig::default()
            }
            .with_single_quotes(true),
        );
        let env = match self.context_file_or_name {
            Ok(sf) => Environment::new(self.config, import_manager, ref_emitter, sf, None),
            Err(canonical) => {
                Environment::new_lazy_empty(self.config, import_manager, ref_emitter, canonical)
            }
        }
        .with_core_supports_signal_brand(self.core_supports_signal_brand);

        let mut temp_file = TypeCheckFile {
            file_name: AbsoluteFsPath::new_unchecked(String::new()),
            env,
            next_tcb_id: 1,
            tcb_statements: Vec::with_capacity(self.blocks.len()),
            source_content: self.source_content,
            deferred_blocks: Vec::new(),
        };

        let mut dom_checker = FlaggingDomAndOob::default();
        let mut oob_checker = FlaggingDomAndOob::default();
        let mut local_fallback_cache = super::tcb_adapter::SharedTcbAdapterCache::default();
        let mut par_ctx = par_ctx;

        let mut pending_iter = self.blocks.into_iter();
        while let Some(block) = pending_iter.next() {
            let adapted = match &mut par_ctx {
                Some((reflector, _, shared_cache)) => block.adapted.into_adapted_with_env(
                    &block.class_ref,
                    &mut temp_file.env,
                    *reflector,
                    shared_cache,
                ),
                None => {
                    let _ = &mut local_fallback_cache;
                    block.adapted.into_adapted_prepared()
                }
            };
            let tcb_meta = adapted.as_tcb_meta();
            let fn_code = generate_type_check_block(
                &mut temp_file,
                &adapted.component,
                &block.fn_id,
                &tcb_meta,
                &mut dom_checker,
                &mut oob_checker,
            );
            if dom_checker.had_issue
                || oob_checker.had_issue
                || !temp_file.env.emit_env.fatal_errors.is_empty()
            {
                let mut replay = Vec::with_capacity(1 + pending_iter.len());
                replay.push(DeferredTcbBlock {
                    fn_id: block.fn_id,
                    class_ref: block.class_ref,
                    source_file: block.source_file,
                    adapted: DeferredAdaptedTcbBundle::Ready(Box::new(adapted)),
                });
                replay.extend(pending_iter);
                return ParallelShimResult::NeedsReplay(replay);
            }
            temp_file.tcb_statements.push(fn_code);
        }

        ParallelShimResult::Clean(temp_file.render())
    }
}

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
    pub(crate) deferred_blocks: Vec<DeferredTcbBlock>,
}

impl<'a> TypeCheckFile<'a> {
    /// Creates a new [`TypeCheckFile`] at `file_name` without eagerly invoking `parse_source_file`.
    pub fn new(
        file_name: AbsoluteFsPath,
        config: TypeCheckingConfig,
        ref_emitter: &'a ReferenceEmitter<'a>,
        use_case_sensitive_file_names: bool,
    ) -> Self {
        let canonical = get_canonical_file_name(file_name.as_str(), use_case_sensitive_file_names);
        let import_manager = ImportManager::new(
            ImportManagerConfig {
                force_generate_namespaces_for_new_imports: true,
                ..ImportManagerConfig::default()
            }
            .with_single_quotes(true),
        );

        Self {
            file_name,
            env: Environment::new_lazy_empty(config, import_manager, ref_emitter, canonical),
            next_tcb_id: 1,
            tcb_statements: Vec::new(),
            source_content: String::new(),
            deferred_blocks: Vec::new(),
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
        let ctx_name = self.env.emit_env.canonical_file_name().to_owned();
        self.env.emit_env.copied_source_origin_path = Some(origin_path);
        self.env.emit_env.set_context_file(parse_source_file(
            SourceFileParseOptions {
                file_name: ctx_name.clone(),
                path: Path::new(&ctx_name),
                ..Default::default()
            },
            source_file.text(),
            ScriptKind::TS,
        ));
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

    /// Adapts `meta`'s unique directive references on the main thread and queues both
    /// `TargetPrepopulator` and `generate_type_check_block` for parallel execution during
    /// [`super::context::TypeCheckContextImpl::finalize`].
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn add_deferred_type_check_block(
        &mut self,
        ref_: Reference<ClassDeclaration>,
        source_file: P<SourceFile>,
        meta: &TypeCheckBlockMetadata,
        generic_context_behavior: TcbGenericContextBehavior,
        reflector: &dyn ReflectionHost,
        shim_dir_id: u32,
        shared_cache: &mut super::tcb_adapter::SharedTcbAdapterCache,
    ) {
        let fn_id = format!("{TCB_FUNCTION_PREFIX}{}", self.next_tcb_id);
        self.next_tcb_id += 1;

        let adapted = prepare_deferred_tcb_block_metadata(
            &ref_,
            meta,
            &mut self.env,
            reflector,
            generic_context_behavior,
            shim_dir_id,
            shared_cache,
        );
        self.deferred_blocks.push(DeferredTcbBlock {
            fn_id,
            class_ref: ref_,
            source_file,
            adapted,
        });
    }

    /// Queues `meta` with zero main-thread reference adaptation so both
    /// `prepare_deferred_tcb_block_metadata` and `generate_type_check_block` execute in parallel on
    /// Rayon workers during [`super::context::TypeCheckContextImpl::finalize`].
    pub(crate) fn add_unprepared_type_check_block(
        &mut self,
        ref_: Reference<ClassDeclaration>,
        source_file: P<SourceFile>,
        meta: TypeCheckBlockMetadata,
        behavior: TcbGenericContextBehavior,
        shim_dir: &str,
    ) {
        let fn_id = format!("{TCB_FUNCTION_PREFIX}{}", self.next_tcb_id);
        self.next_tcb_id += 1;

        self.deferred_blocks.push(DeferredTcbBlock {
            fn_id,
            class_ref: ref_,
            source_file,
            adapted: DeferredAdaptedTcbBundle::Unprepared {
                meta,
                behavior,
                shim_dir: shim_dir.to_owned(),
            },
        });
    }

    pub(crate) fn flush_deferred_blocks_sync(
        &mut self,
        blocks: Vec<DeferredTcbBlock>,
        reflector: &dyn ReflectionHost,
        shared_cache: &mut super::tcb_adapter::SharedTcbAdapterCache,
        dom_schema_checker: &mut dyn DomSchemaChecker,
        oob_recorder: &mut dyn OutOfBandDiagnosticRecorder,
        shim_diagnostics: &mut Vec<TemplateDiagnostic>,
    ) {
        for block in blocks {
            let adapted = block.adapted.into_adapted_with_env(
                &block.class_ref,
                &mut self.env,
                reflector,
                shared_cache,
            );
            let tcb_meta = adapted.as_tcb_meta();
            let fn_code = generate_type_check_block(
                self,
                &adapted.component,
                &block.fn_id,
                &tcb_meta,
                dom_schema_checker,
                oob_recorder,
            );
            self.tcb_statements.push(fn_code);
            for mut fatal in self.env.emit_env.fatal_errors.drain(..) {
                fatal.node = block.class_ref.node.name_node;
                let diag = fatal.to_diagnostic();
                shim_diagnostics.push(TemplateDiagnostic {
                    diagnostic: diag,
                    source_file: Some(block.source_file),
                    type_check_id: adapted.id.clone(),
                    span: None,
                    error_code: Some(fatal.code),
                });
            }
        }
    }

    pub(crate) fn can_render_parallel(&self) -> bool {
        !self.deferred_blocks.is_empty()
            && self.tcb_statements.is_empty()
            && !self.has_copied_source()
            && self.env.emit_env.import_manager.is_empty()
            && self.env.emit_env.fatal_errors.is_empty()
    }

    pub(crate) fn take_parallel_job(&mut self) -> ParallelShimJob {
        ParallelShimJob {
            context_file_or_name: self.env.emit_env.peek_context_file().map_err(str::to_owned),
            config: self.env.config.clone(),
            core_supports_signal_brand: self.env.core_supports_signal_brand,
            source_content: self.source_content.clone(),
            blocks: std::mem::take(&mut self.deferred_blocks),
        }
    }

    /// Renders the complete TypeScript source text of this `.ngtypecheck.ts` shim file.
    pub fn render(&mut self) -> String {
        let estimated_tcb_len: usize = self.tcb_statements.iter().map(|s| s.len() + 1).sum();
        let mut source = String::with_capacity(self.source_content.len() + estimated_tcb_len + 256);
        source.push_str(&self.source_content);

        if !self.has_copied_source() {
            if self.env.core_supports_signal_brand {
                ensure_type_check_file_preparation_imports(&mut self.env.emit_env);
            }

            let context_file = self.env.context_file();
            if !self
                .env
                .emit_env
                .import_manager
                .try_render_fresh_file_imports(context_file, &mut source)
            {
                let import_changes = self.env.emit_env.import_manager.finalize();
                debug_assert!(
                    import_changes.updated_imports.is_empty(),
                    "Expected no existing imports to be updated for a fresh .ngtypecheck.ts file"
                );
                if let Some(new_imports) = import_changes.new_imports.get(context_file.file_name())
                {
                    for (idx, &imp) in new_imports.iter().enumerate() {
                        if idx > 0 {
                            source.push('\n');
                        }
                        source.push_str(&print_node_with_context(imp, Some(context_file), None));
                    }
                }
            }
        }

        source.push('\n');

        for expr in &self.env.pipe_inst_statements {
            expr.append_to(&mut source);
            source.push_str(";\n");
        }

        for expr in &self.env.type_ctor_statements {
            expr.append_to(&mut source);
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
