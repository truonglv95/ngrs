//! Template type-checking context (`TypeCheckContextImpl`) orchestrating per-file `.ngtypecheck.ts`
//! shim generation, inline TCBs, inline type constructors, DOM schema checks, and out-of-band
//! diagnostics.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/src/context.ts`.

use std::rc::Rc;
use std::sync::Arc;

use indexmap::IndexMap;
use ngrs_compiler::core::SchemaMetadata;
use ngrs_compiler::render3::r3_ast::{self, HostElement};
use ngrs_compiler::render3::view::t2_api::{
    BoundTarget, HostTarget, Target, TargetBinder,
};
use ngrs_compiler::render3::view::t2_binder::R3TargetBinder;
use ngrs_compiler::typecheck::api::{
    TcbInputMapping, TypeCheckingConfig, TypeCtorFields, TypeCtorMetadata,
};
use ngrs_compiler::typecheck::generate_type_check_block;
use ngrs_compiler::typecheck::oob::OutOfBandDiagnosticRecorder;
use ngrs_compiler::typecheck::ops::TcbGenericContextBehavior;
use ngrs_compiler::typecheck::schema::DomSchemaChecker;
use ngrs_compiler::util::ParseSourceFile;
use rustc_hash::FxHashSet;
use tsrs_ast::{NodeId, SourceFile, get_source_file_of_node};
use tsrs_core::P;

use crate::diagnostics::{ErrorCode, make_diagnostic};
use crate::file_system::AbsoluteFsPath;
use crate::imports::{Reference, ReferenceEmitter};
use crate::incremental::{ReusableTypeCheckData, source_file_to_abs_path};
use crate::perf::{PerfEvent, PerfRecorder};
use crate::program_driver::{FileUpdate, InliningMode};
use crate::reflection::{ClassDeclaration, ReflectionHost};
use crate::translator::{
    ImportManager, ImportManagerConfig, print_node_with_context,
};
use crate::util::node_start_and_width;

use super::api::{
    HostBindingsContext, TemplateContext, TemplateDiagnostic, TemplateId, TypeCheckBlockMetadata,
    TypeCheckContext, TypeCheckableDirectiveMeta,
};
use super::diagnostics::get_template_diagnostics;
use super::dom::DomSchemaCheckerImpl;
use super::environment::Environment;
use super::oob::{OutOfBandDiagnosticRecorderImpl, SourceFileLookupFn};
use super::reference_emit_environment::ReferenceEmitEnvironment;
use super::shim::TypeCheckShimGenerator;
use super::source::{TemplateSourceManager, TypeCheckSourceResolver};
use super::tcb_adapter::{SharedTcbAdapterCache, adapt_type_check_block_metadata};
use super::tcb_util::{
    TcbInliningRequirement, ensure_type_check_file_preparation_imports,
    requires_inline_type_check_block_cached,
};
use super::type_check_file::{TCB_FUNCTION_PREFIX, TypeCheckFile};
use super::type_constructor::{generate_inline_type_ctor, requires_inline_type_ctor};

/// Data tracked for each component/directive processed by the template type-checker.
///
/// Mirrors `TypeCheckData` in `@angular/compiler-cli/src/ngtsc/typecheck/src/context.ts`.
#[derive(Clone)]
pub struct TypeCheckData {
    pub template: Option<Arc<[r3_ast::Node]>>,
    pub bound_target: Arc<dyn BoundTarget<TypeCheckableDirectiveMeta> + Send + Sync>,
    pub template_parsing_diagnostics: Vec<TemplateDiagnostic>,
    pub host_element: Option<HostElement>,
}

impl std::fmt::Debug for TypeCheckData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TypeCheckData")
            .field("has_template", &self.template.is_some())
            .field(
                "template_parsing_diagnostics",
                &self.template_parsing_diagnostics,
            )
            .field("has_host_element", &self.host_element.is_some())
            .finish_non_exhaustive()
    }
}

/// Finalized type-checking data for a single `.ngtypecheck.ts` shim file.
#[derive(Debug, Clone)]
pub struct ShimTypeCheckingData {
    pub path: AbsoluteFsPath,
    pub genesis_diagnostics: Vec<TemplateDiagnostic>,
    pub has_inlines: bool,
    pub data: IndexMap<TemplateId, TypeCheckData>,
}

/// Per-input-file type-checking state stored in [`super::checker::TemplateTypeCheckerImpl`] and
/// reusable across incremental builds via [`ReusableTypeCheckData`].
///
/// Mirrors `FileTypeCheckingData` in `@angular/compiler-cli/src/ngtsc/typecheck/src/checker.ts`.
#[derive(Debug, Clone)]
pub struct FileTypeCheckingData {
    pub has_inlines: bool,
    pub source_manager: Arc<TemplateSourceManager>,
    pub shim_data: IndexMap<AbsoluteFsPath, ShimTypeCheckingData>,
    pub is_complete: bool,
}

impl Default for FileTypeCheckingData {
    fn default() -> Self {
        Self::new()
    }
}

impl FileTypeCheckingData {
    pub fn new() -> Self {
        Self {
            has_inlines: false,
            source_manager: Arc::new(TemplateSourceManager::new()),
            shim_data: IndexMap::new(),
            is_complete: false,
        }
    }
}

impl ReusableTypeCheckData for FileTypeCheckingData {
    fn has_inlines(&self) -> bool {
        self.has_inlines
    }
}

/// Host callbacks connecting a single [`TypeCheckContextImpl`] pass to [`super::checker::TemplateTypeCheckerImpl`].
///
/// Mirrors `TypeCheckingHost` in `@angular/compiler-cli/src/ngtsc/typecheck/src/context.ts`.
pub trait TypeCheckingHost {
    fn get_source_manager(&mut self, sf_path: &AbsoluteFsPath) -> Arc<TemplateSourceManager>;
    fn should_check_class(&mut self, node: &ClassDeclaration) -> bool;
    fn record_shim_data(&mut self, sf_path: &AbsoluteFsPath, data: ShimTypeCheckingData);
    fn record_complete(&mut self, sf_path: &AbsoluteFsPath);
}

struct PendingShimData<'a> {
    oob_recorder: OutOfBandDiagnosticRecorderImpl<'a>,
    dom_schema_checker: DomSchemaCheckerImpl,
    file: TypeCheckFile<'a>,
    data: IndexMap<TemplateId, TypeCheckData>,
    shim_diagnostics: Vec<TemplateDiagnostic>,
}

struct PendingFileTypeCheckingData<'a> {
    has_inlines: bool,
    source_manager: Arc<TemplateSourceManager>,
    shim_data: IndexMap<AbsoluteFsPath, PendingShimData<'a>>,
    source_file: Option<P<SourceFile>>,
    host_parse_file: Option<Arc<ParseSourceFile>>,
}

enum InlineOp {
    TypeCtor {
        ref_: Reference<ClassDeclaration>,
        split_point: usize,
        meta: TypeCtorMetadata,
    },
    InlineTcb {
        ref_: Reference<ClassDeclaration>,
        split_point: usize,
        meta: TypeCheckBlockMetadata,
        shim_path: AbsoluteFsPath,
    },
}

impl InlineOp {
    fn split_point(&self) -> usize {
        match self {
            Self::TypeCtor { split_point, .. } | Self::InlineTcb { split_point, .. } => {
                *split_point
            }
        }
    }
}

struct TextPatch {
    pos: usize,
    delete_end: Option<usize>,
    order: usize,
    text: String,
}

fn apply_text_patches(original: &str, mut patches: Vec<TextPatch>) -> String {
    if patches.is_empty() {
        return original.to_owned();
    }
    patches.sort_by(|a, b| a.pos.cmp(&b.pos).then(a.order.cmp(&b.order)));

    let mut out = String::with_capacity(original.len() + 256);
    let mut cursor = 0usize;
    for patch in patches {
        let pos = patch.pos.min(original.len());
        if pos > cursor {
            out.push_str(&original[cursor..pos]);
            cursor = pos;
        }
        out.push_str(&patch.text);
        if let Some(del_end) = patch.delete_end {
            let clamped_end = del_end.min(original.len());
            if clamped_end > cursor {
                cursor = clamped_end;
            }
        }
    }
    if cursor < original.len() {
        out.push_str(&original[cursor..]);
    }
    out
}

/// Concrete [`TypeCheckContext`] collecting component templates & host bindings, generating
/// `.ngtypecheck.ts` shim updates and inline TCB/type-constructor patches, and recording DOM
/// schema & out-of-band diagnostics.
///
/// Mirrors `TypeCheckContextImpl` in `@angular/compiler-cli/src/ngtsc/typecheck/src/context.ts`.
pub struct TypeCheckContextImpl<'a, 'h> {
    config: TypeCheckingConfig,
    use_case_sensitive_file_names: bool,
    core_supports_signal_brand: bool,
    parallel_codegen: bool,
    defer_adaptation_to_finalize: bool,
    fast_exported_ts_ok: bool,
    source_file_lookup: Option<Rc<SourceFileLookupFn<'a>>>,
    ref_emitter: &'a ReferenceEmitter<'a>,
    reflector: &'a dyn ReflectionHost,
    host: &'h mut dyn TypeCheckingHost,
    inlining: InliningMode,
    perf: &'a dyn PerfRecorder,
    file_map: IndexMap<AbsoluteFsPath, PendingFileTypeCheckingData<'a>>,
    op_map: IndexMap<P<SourceFile>, Vec<InlineOp>>,
    type_ctor_pending: FxHashSet<NodeId>,
    shared_adapter_cache: SharedTcbAdapterCache,
}

fn create_tcb_import_manager() -> ImportManager {
    ImportManager::new(
        ImportManagerConfig {
            force_generate_namespaces_for_new_imports: true,
            ..ImportManagerConfig::default()
        }
        .with_single_quotes(true),
    )
}

impl<'a, 'h> TypeCheckContextImpl<'a, 'h> {
    /// Creates a new [`TypeCheckContextImpl`].
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        config: TypeCheckingConfig,
        use_case_sensitive_file_names: bool,
        source_file_lookup: Option<SourceFileLookupFn<'a>>,
        ref_emitter: &'a ReferenceEmitter<'a>,
        reflector: &'a dyn ReflectionHost,
        host: &'h mut dyn TypeCheckingHost,
        inlining: InliningMode,
        perf: &'a dyn PerfRecorder,
    ) -> Self {
        assert!(
            !(inlining == InliningMode::Error && config.use_inline_type_constructors),
            "AssertionError: invalid inlining configuration (InliningMode::Error with use_inline_type_constructors = true)"
        );

        Self {
            config,
            use_case_sensitive_file_names,
            core_supports_signal_brand: true,
            parallel_codegen: false,
            defer_adaptation_to_finalize: false,
            fast_exported_ts_ok: false,
            source_file_lookup: source_file_lookup.map(Rc::new),
            ref_emitter,
            reflector,
            host,
            inlining,
            perf,
            file_map: IndexMap::new(),
            op_map: IndexMap::new(),
            type_ctor_pending: FxHashSet::default(),
            shared_adapter_cache: SharedTcbAdapterCache::default(),
        }
    }

    /// Configures whether `@angular/core` in the current program exports
    /// `ɵINPUT_SIGNAL_BRAND_WRITE_TYPE`.
    #[must_use]
    pub fn with_core_supports_signal_brand(mut self, supported: bool) -> Self {
        self.core_supports_signal_brand = supported;
        self
    }

    /// Enables multi-core Rayon generation and rendering of out-of-line `.ngtypecheck.ts` shims
    /// during [`Self::finalize`].
    #[must_use]
    pub fn with_parallel_codegen(mut self, enabled: bool) -> Self {
        self.parallel_codegen = enabled;
        self
    }

    /// Configures whether reference emission and `TcbDirectiveMetadata` adaptation are deferred to
    /// Rayon worker threads during [`Self::finalize_with_parallel`].
    #[must_use]
    pub fn with_parallel_analysis_context(
        mut self,
        defer_adaptation_to_finalize: bool,
        fast_exported_ts_ok: bool,
    ) -> Self {
        self.defer_adaptation_to_finalize = defer_adaptation_to_finalize;
        self.fast_exported_ts_ok = fast_exported_ts_ok;
        self
    }

    fn ensure_file_and_shim(
        &mut self,
        source_file: P<SourceFile>,
    ) -> (AbsoluteFsPath, AbsoluteFsPath) {
        let sf_path = source_file_to_abs_path(&source_file);
        let shim_path = TypeCheckShimGenerator::shim_for(&sf_path);

        if !self.file_map.contains_key(&sf_path) {
            let source_manager = self.host.get_source_manager(&sf_path);
            self.file_map.insert(
                sf_path.clone(),
                PendingFileTypeCheckingData {
                    has_inlines: false,
                    source_manager,
                    shim_data: IndexMap::new(),
                    source_file: Some(source_file),
                    host_parse_file: None,
                },
            );
        }

        let file_data = self.file_map.get_mut(&sf_path).expect("inserted file_data");
        if !file_data.shim_data.contains_key(&shim_path) {
            let resolver: Rc<dyn TypeCheckSourceResolver> =
                Rc::new(Arc::clone(&file_data.source_manager));
            let dom_schema_checker = DomSchemaCheckerImpl::new(Rc::clone(&resolver));
            let oob_recorder = match &self.source_file_lookup {
                Some(lookup) => {
                    let lookup_rc = Rc::clone(lookup);
                    OutOfBandDiagnosticRecorderImpl::with_source_file_lookup(
                        resolver,
                        move |name| lookup_rc(name),
                    )
                }
                None => OutOfBandDiagnosticRecorderImpl::new(resolver),
            };
            let mut tcb_file = TypeCheckFile::new(
                shim_path.clone(),
                self.config.clone(),
                self.ref_emitter,
                self.use_case_sensitive_file_names,
            );
            tcb_file.env.core_supports_signal_brand = self.core_supports_signal_brand;
            file_data.shim_data.insert(
                shim_path.clone(),
                PendingShimData {
                    oob_recorder,
                    dom_schema_checker,
                    file: tcb_file,
                    data: IndexMap::new(),
                    shim_diagnostics: Vec::new(),
                },
            );
        }

        (sf_path, shim_path)
    }

    /// Enqueues an inline `static ngTypeCtor(...)` method to be spliced onto `dir_ref`'s class.
    pub fn add_inline_type_ctor(
        &mut self,
        origin_sf_path: &AbsoluteFsPath,
        dir_sf: P<SourceFile>,
        dir_ref: Reference<ClassDeclaration>,
        ctor_meta: TypeCtorMetadata,
    ) {
        if !self.type_ctor_pending.insert(dir_ref.node.id) {
            return;
        }
        let class_like = dir_ref
            .node
            .class_like_node()
            .unwrap_or(dir_ref.node.node);
        let Some(end) = class_like.end().source_offset() else {
            return;
        };
        let split_point = (end as usize).saturating_sub(1);
        self.op_map.entry(dir_sf).or_default().push(InlineOp::TypeCtor {
            ref_: dir_ref,
            split_point,
            meta: ctor_meta,
        });
        if let Some(file_data) = self.file_map.get_mut(origin_sf_path) {
            file_data.has_inlines = true;
        }
    }

    fn add_inline_type_check_block(
        &mut self,
        sf_path: &AbsoluteFsPath,
        shim_path: AbsoluteFsPath,
        sf: P<SourceFile>,
        ref_: Reference<ClassDeclaration>,
        meta: TypeCheckBlockMetadata,
    ) {
        let Some(end) = ref_.node.node.end().source_offset() else {
            return;
        };
        self.op_map.entry(sf).or_default().push(InlineOp::InlineTcb {
            ref_,
            split_point: end as usize,
            meta,
            shim_path,
        });
        if let Some(file_data) = self.file_map.get_mut(sf_path) {
            file_data.has_inlines = true;
        }
    }

    fn execute_operations(
        target_sf: P<SourceFile>,
        ops_source_sf: P<SourceFile>,
        ops: &[InlineOp],
        import_manager: &mut ImportManager,
        ref_emitter: &'a ReferenceEmitter<'a>,
        reflector: &dyn ReflectionHost,
        config: &TypeCheckingConfig,
        core_supports_signal_brand: bool,
        file_map: &mut IndexMap<AbsoluteFsPath, PendingFileTypeCheckingData<'a>>,
    ) -> String {
        let mut patches: Vec<TextPatch> = Vec::new();
        let mut next_order = 100usize;
        let ops_sf_path = source_file_to_abs_path(&ops_source_sf);

        for op in ops {
            let split_point = op.split_point();
            let text = match op {
                InlineOp::TypeCtor { ref_, meta, .. } => {
                    let mut emit_env = ReferenceEmitEnvironment::new(
                        std::mem::replace(import_manager, create_tcb_import_manager()),
                        ref_emitter,
                        target_sf,
                        None,
                    );
                    let code = generate_inline_type_ctor(&mut emit_env, &ref_.node, meta);
                    *import_manager = emit_env.import_manager;
                    code
                }
                InlineOp::InlineTcb {
                    ref_,
                    meta,
                    shim_path,
                    ..
                } => {
                    let copied_origin = (target_sf != ops_source_sf)
                        .then(|| source_file_to_abs_path(&ops_source_sf));
                    let temp_im = std::mem::replace(import_manager, create_tcb_import_manager());
                    let mut env =
                        Environment::new(config.clone(), temp_im, ref_emitter, target_sf, copied_origin)
                            .with_core_supports_signal_brand(core_supports_signal_brand);
                    let pos = ref_.node.node.pos().source_offset().unwrap_or(0);
                    let fn_name = format!("{TCB_FUNCTION_PREFIX}_{pos}");
                    let adapted = adapt_type_check_block_metadata(
                        ref_,
                        meta,
                        &mut env,
                        reflector,
                        TcbGenericContextBehavior::CopyClassNodes,
                    );
                    let tcb_meta = adapted.as_tcb_meta();

                    let fn_code = if let Some(pending_file) = file_map.get_mut(&ops_sf_path)
                        && let Some(shim) = pending_file.shim_data.get_mut(shim_path)
                    {
                        let code = generate_type_check_block(
                            &mut env,
                            &adapted.component,
                            &fn_name,
                            &tcb_meta,
                            &mut shim.dom_schema_checker,
                            &mut shim.oob_recorder,
                        );
                        for mut fatal in env.emit_env.fatal_errors.drain(..) {
                            fatal.node = ref_.node.name_node;
                            let diag = fatal.to_diagnostic();
                            shim.shim_diagnostics.push(TemplateDiagnostic {
                                diagnostic: diag,
                                source_file: Some(ops_source_sf),
                                type_check_id: meta.id.clone(),
                                span: None,
                                error_code: Some(fatal.code),
                            });
                        }
                        code
                    } else {
                        let mut noop_dom =
                            ngrs_compiler::typecheck::schema::NoopDomSchemaChecker;
                        let mut noop_oob =
                            ngrs_compiler::typecheck::oob::NoopOutOfBandDiagnosticRecorder;
                        generate_type_check_block(
                            &mut env,
                            &adapted.component,
                            &fn_name,
                            &tcb_meta,
                            &mut noop_dom,
                            &mut noop_oob,
                        )
                    };

                    *import_manager = env.emit_env.import_manager;
                    format!("\n{fn_code}")
                }
            };

            patches.push(TextPatch {
                pos: split_point,
                delete_end: None,
                order: next_order,
                text,
            });
            next_order += 1;
        }

        if target_sf != ops_source_sf && core_supports_signal_brand {
            let temp_im = std::mem::replace(import_manager, create_tcb_import_manager());
            let mut emit_env = ReferenceEmitEnvironment::new(temp_im, ref_emitter, target_sf, None);
            ensure_type_check_file_preparation_imports(&mut emit_env);
            *import_manager = emit_env.import_manager;
        }

        let finalized = import_manager.finalize();
        if let Some(new_imports) = finalized.new_imports.get(target_sf.file_name()) {
            for (idx, &new_imp) in new_imports.iter().enumerate() {
                let raw_printed = print_node_with_context(new_imp, Some(target_sf), None);
                let mut printed = raw_printed
                    .strip_suffix(';')
                    .unwrap_or(&raw_printed)
                    .to_owned();
                printed.push('\n');
                patches.push(TextPatch {
                    pos: 0,
                    delete_end: None,
                    order: idx,
                    text: printed,
                });
            }
        }

        for (&old_bindings, &new_bindings) in &finalized.updated_imports {
            if get_source_file_of_node(old_bindings) == Some(target_sf)
                && let Some((start, width)) = node_start_and_width(old_bindings, Some(target_sf))
            {
                patches.push(TextPatch {
                    pos: start as usize,
                    delete_end: Some((start + width) as usize),
                    order: next_order,
                    text: print_node_with_context(new_bindings, Some(target_sf), None),
                });
                next_order += 1;
            }
        }

        apply_text_patches(target_sf.text(), patches)
    }

    /// Finalizes all pending `.ngtypecheck.ts` shim files and inline `SourceFile` modifications,
    /// reporting `ShimTypeCheckingData` to `self.host` and returning the `FileUpdate` map for
    /// [`crate::program_driver::ProgramDriver::update_files`].
    pub fn finalize(self) -> IndexMap<AbsoluteFsPath, FileUpdate> {
        self.finalize_with_parallel(None)
    }

    /// Variant of [`Self::finalize`] accepting an optional [`crate::transform::api::ParallelAnalysisContext`]
    /// so deferred `TcbDirectiveMetadata` adaptation runs across Rayon worker threads.
    pub fn finalize_with_parallel(
        mut self,
        par_ctx: Option<&crate::transform::api::ParallelAnalysisContext<'_>>,
    ) -> IndexMap<AbsoluteFsPath, FileUpdate> {
        let mut updates = IndexMap::new();

        if self.inlining == InliningMode::InlineOps {
            let op_entries: Vec<(P<SourceFile>, Vec<InlineOp>)> = self
                .op_map
                .iter()
                .map(|(&sf, _)| (sf, Vec::new()))
                .collect();
            let _ = op_entries;

            let op_sfs: Vec<P<SourceFile>> = self.op_map.keys().copied().collect();
            for original_sf in op_sfs {
                if let Some(ops) = self.op_map.get(&original_sf) {
                    let mut import_manager = create_tcb_import_manager();
                    let new_text = Self::execute_operations(
                        original_sf,
                        original_sf,
                        ops,
                        &mut import_manager,
                        self.ref_emitter,
                        self.reflector,
                        &self.config,
                        self.core_supports_signal_brand,
                        &mut self.file_map,
                    );
                    updates.insert(
                        source_file_to_abs_path(&original_sf),
                        FileUpdate::inline(original_sf, new_text),
                    );
                }
            }
        }

        let mut parallel_results: rustc_hash::FxHashMap<
            (AbsoluteFsPath, AbsoluteFsPath),
            super::type_check_file::ParallelShimResult,
        > = rustc_hash::FxHashMap::default();
        let mut replay_regions: Vec<tsrs_core::arena::Region> = Vec::new();

        if self.parallel_codegen && self.file_map.len() > 2 {
            use rayon::prelude::*;

            let mut jobs: Vec<(
                (AbsoluteFsPath, AbsoluteFsPath),
                super::type_check_file::ParallelShimJob,
            )> = Vec::new();
            for (sf_path, pending_file) in &mut self.file_map {
                let copy_mode_with_ops = self.inlining == InliningMode::CopySourceToTcb
                    && pending_file
                        .source_file
                        .is_some_and(|sf| self.op_map.contains_key(&sf));
                if copy_mode_with_ops {
                    continue;
                }
                for (shim_path, shim) in &mut pending_file.shim_data {
                    if shim.file.can_render_parallel() {
                        jobs.push((
                            (sf_path.clone(), shim_path.clone()),
                            shim.file.take_parallel_job(),
                        ));
                    }
                }
            }

            if jobs.len() > 2 {
                let caller_fs = crate::file_system::active_file_system_opt();
                let chunk_outputs: Vec<(
                    Vec<(
                        (AbsoluteFsPath, AbsoluteFsPath),
                        super::type_check_file::ParallelShimResult,
                    )>,
                    Option<tsrs_core::arena::Region>,
                )> = crate::worker_pool().install(|| {
                    if let Some(pctx) = par_ctx {
                        let chunk_size = (jobs.len() / 8).max(1);
                        let mut job_slots: Vec<Option<(
                            (AbsoluteFsPath, AbsoluteFsPath),
                            super::type_check_file::ParallelShimJob,
                        )>> = jobs.into_iter().map(Some).collect();
                        job_slots
                            .par_chunks_mut(chunk_size)
                            .map(|chunk| {
                                tsrs_ast::use_id_blocks();
                                let _fs_guard =
                                    crate::file_system::ScopedThreadFileSystemGuard::enter_opt(
                                        caller_fs.as_ref(),
                                    );
                                let chunk_scratch =
                                    tsrs_core::arena::Region::new_scratch(64 << 10);
                                let _scratch_guard = chunk_scratch.enter_scratch();
                                let _emit_ctx_guard =
                                    crate::translator::ScopedTranslatorEmitContextGuard::enter();
                                let ref_emitter = (pctx.make_ref_emitter)();
                                let mut chunk_cache = SharedTcbAdapterCache::default();
                                let reflector_dyn: &dyn ReflectionHost = pctx.reflector;
                                let mut has_replay = false;
                                let mut out = Vec::with_capacity(chunk.len());
                                for slot in chunk {
                                    if let Some((key, job)) = slot.take() {
                                        let res = job.run_with_parallel_ctx(Some((
                                            reflector_dyn,
                                            &ref_emitter,
                                            &mut chunk_cache,
                                        )));
                                        if matches!(
                                            res,
                                            super::type_check_file::ParallelShimResult::NeedsReplay(_)
                                        ) {
                                            has_replay = true;
                                        }
                                        out.push((key, res));
                                    }
                                }
                                drop(chunk_cache);
                                drop(_emit_ctx_guard);
                                drop(_scratch_guard);
                                (out, has_replay.then_some(chunk_scratch))
                            })
                            .collect()
                    } else {
                        jobs.into_par_iter()
                            .map(|(key, job)| {
                                tsrs_ast::use_id_blocks();
                                let _fs_guard =
                                    crate::file_system::ScopedThreadFileSystemGuard::enter_opt(
                                        caller_fs.as_ref(),
                                    );
                                let job_scratch =
                                    tsrs_core::arena::Region::new_scratch(32 << 10);
                                let _scratch_guard = job_scratch.enter_scratch();
                                let _emit_ctx_guard =
                                    crate::translator::ScopedTranslatorEmitContextGuard::enter();
                                let res = job.run_with_parallel_ctx(None);
                                let keep = matches!(
                                    res,
                                    super::type_check_file::ParallelShimResult::NeedsReplay(_)
                                )
                                .then_some(job_scratch);
                                drop(_emit_ctx_guard);
                                drop(_scratch_guard);
                                (vec![(key, res)], keep)
                            })
                            .collect()
                    }
                });
                for (items, maybe_region) in chunk_outputs {
                    parallel_results.extend(items);
                    if let Some(reg) = maybe_region {
                        replay_regions.push(reg);
                    }
                }
            } else {
                for (key, job) in jobs {
                    parallel_results.insert(
                        key,
                        super::type_check_file::ParallelShimResult::NeedsReplay(job.blocks),
                    );
                }
            }
        }

        let sf_paths: Vec<AbsoluteFsPath> = self.file_map.keys().cloned().collect();
        for sf_path in sf_paths {
            if self.inlining == InliningMode::CopySourceToTcb
                && let Some(original_sf) = self
                    .file_map
                    .get(&sf_path)
                    .and_then(|fd| fd.source_file)
                && let Some(ops) = self.op_map.get(&original_sf)
            {
                let shim_paths: Vec<AbsoluteFsPath> = self
                    .file_map
                    .get(&sf_path)
                    .map_or_else(Vec::new, |fd| fd.shim_data.keys().cloned().collect());

                for shim_path in shim_paths {
                    let context_file = self.file_map[&sf_path].shim_data[&shim_path]
                        .file
                        .env
                        .context_file();
                    let mut extracted_im = std::mem::replace(
                        &mut self
                            .file_map
                            .get_mut(&sf_path)
                            .unwrap()
                            .shim_data
                            .get_mut(&shim_path)
                            .unwrap()
                            .file
                            .env
                            .emit_env
                            .import_manager,
                        create_tcb_import_manager(),
                    );
                    let transformed_text = Self::execute_operations(
                        context_file,
                        original_sf,
                        ops,
                        &mut extracted_im,
                        self.ref_emitter,
                        self.reflector,
                        &self.config,
                        self.core_supports_signal_brand,
                        &mut self.file_map,
                    );
                    let shim = self
                        .file_map
                        .get_mut(&sf_path)
                        .unwrap()
                        .shim_data
                        .get_mut(&shim_path)
                        .unwrap();
                    shim.file.env.emit_env.import_manager = extracted_im;
                    shim.file.set_source_content(transformed_text);
                }
            }

            let Some(pending_file_data) = self.file_map.shift_remove(&sf_path) else {
                continue;
            };
            let has_inlines = pending_file_data.has_inlines;

            for (shim_key, mut pending_shim_data) in pending_file_data.shim_data {
                let sf_text = match parallel_results.remove(&(sf_path.clone(), shim_key)) {
                    Some(super::type_check_file::ParallelShimResult::Clean(rendered)) => rendered,
                    Some(super::type_check_file::ParallelShimResult::NeedsReplay(blocks)) => {
                        pending_shim_data.file.flush_deferred_blocks_sync(
                            blocks,
                            self.reflector,
                            &mut self.shared_adapter_cache,
                            &mut pending_shim_data.dom_schema_checker,
                            &mut pending_shim_data.oob_recorder,
                            &mut pending_shim_data.shim_diagnostics,
                        );
                        pending_shim_data.file.render()
                    }
                    None => {
                        if !pending_shim_data.file.deferred_blocks.is_empty() {
                            let blocks = std::mem::take(&mut pending_shim_data.file.deferred_blocks);
                            pending_shim_data.file.flush_deferred_blocks_sync(
                                blocks,
                                self.reflector,
                                &mut self.shared_adapter_cache,
                                &mut pending_shim_data.dom_schema_checker,
                                &mut pending_shim_data.oob_recorder,
                                &mut pending_shim_data.shim_diagnostics,
                            );
                        }
                        pending_shim_data.file.render()
                    }
                };
                let shim_file_name = pending_shim_data.file.file_name;

                let mut genesis_diagnostics = pending_shim_data.shim_diagnostics;
                genesis_diagnostics.extend(pending_shim_data.dom_schema_checker.into_diagnostics());
                genesis_diagnostics.extend(pending_shim_data.oob_recorder.into_diagnostics());

                self.host.record_shim_data(
                    &sf_path,
                    ShimTypeCheckingData {
                        path: shim_file_name.clone(),
                        genesis_diagnostics,
                        has_inlines,
                        data: pending_shim_data.data,
                    },
                );

                updates.insert(shim_file_name, FileUpdate::shim(sf_text));
            }
        }

        drop(replay_regions);
        updates
    }
}

impl TypeCheckContext for TypeCheckContextImpl<'_, '_> {
    fn add_directive(
        &mut self,
        ref_: Reference<ClassDeclaration>,
        binder: &R3TargetBinder<'_, TypeCheckableDirectiveMeta>,
        schemas: Vec<SchemaMetadata>,
        template_context: Option<TemplateContext>,
        host_binding_context: Option<HostBindingsContext>,
        is_standalone: bool,
    ) {
        if !self.host.should_check_class(&ref_.node) {
            return;
        }
        if get_source_file_of_node(ref_.node.node).is_none() {
            return;
        }

        let target = Target {
            template: template_context.as_ref().map(|t| Arc::clone(&t.nodes)),
            host: host_binding_context.as_ref().map(|h| HostTarget {
                node: h.node.clone(),
                directives: h.directives.clone(),
            }),
        };
        let bound_target: Arc<dyn BoundTarget<TypeCheckableDirectiveMeta> + Send + Sync> =
            Arc::new(binder.bind(target));

        self.add_directive_prebound(
            ref_,
            bound_target,
            schemas,
            template_context,
            host_binding_context,
            is_standalone,
        );
    }

    fn add_directive_prebound(
        &mut self,
        ref_: Reference<ClassDeclaration>,
        bound_target: Arc<dyn BoundTarget<TypeCheckableDirectiveMeta> + Send + Sync>,
        schemas: Vec<SchemaMetadata>,
        template_context: Option<TemplateContext>,
        host_binding_context: Option<HostBindingsContext>,
        is_standalone: bool,
    ) {
        if !self.host.should_check_class(&ref_.node) {
            return;
        }

        let Some(source_file) = get_source_file_of_node(ref_.node.node) else {
            return;
        };
        let (sf_path, shim_path) = self.ensure_file_and_shim(source_file);
        let id = self.file_map[&sf_path]
            .source_manager
            .get_type_check_id(&ref_.node);

        let mut template_parsing_diagnostics = Vec::new();
        if let Some(tpl_ctx) = &template_context
            && let Some(parse_errors) = &tpl_ctx.parse_errors
        {
            template_parsing_diagnostics.extend(get_template_diagnostics(
                parse_errors,
                &id,
                &tpl_ctx.source_mapping,
            ));
        }

        let used_directives = bound_target.get_used_directives();

        if self.inlining == InliningMode::InlineOps {
            let mut pending_inline_ctors = Vec::new();
            {
                let shim_file = &self.file_map[&sf_path].shim_data[&shim_path].file;
                for dir in &used_directives {
                    if !dir.is_generic {
                        continue;
                    }
                    if !requires_inline_type_ctor(&dir.r#ref.node, self.reflector, |r| {
                        shim_file.can_reference_type(r)
                    }) {
                        continue;
                    }
                    let Some(dir_sf) = get_source_file_of_node(dir.r#ref.node.node) else {
                        continue;
                    };
                    let tcb_inputs = ngrs_compiler::property_mapping::ClassPropertyMapping::from_entries(
                        dir.inputs.iter().map(|e| {
                            (
                                e.class_property_name.clone(),
                                TcbInputMapping {
                                    class_property_name: e.class_property_name.clone(),
                                    binding_property_name: e.binding_property_name.clone(),
                                    is_signal: e.is_signal,
                                    required: e.required,
                                    transform_type: None,
                                },
                            )
                        }),
                    );
                    pending_inline_ctors.push((
                        dir_sf,
                        dir.r#ref.clone(),
                        TypeCtorMetadata {
                            fn_name: "ngTypeCtor".to_owned(),
                            body: !dir_sf.is_declaration_file(),
                            fields: TypeCtorFields { inputs: tcb_inputs },
                            coerced_input_fields: dir.coerced_input_fields.clone(),
                        },
                    ));
                }
            }
            for (dir_sf, dir_ref, ctor_meta) in pending_inline_ctors {
                self.add_inline_type_ctor(&sf_path, dir_sf, dir_ref, ctor_meta);
            }
        }

        let mut used_dependencies: Vec<Reference<ClassDeclaration>> =
            Vec::with_capacity(used_directives.len() + 4);
        used_dependencies.extend(used_directives.iter().map(|d| d.r#ref.clone()));
        if let Some(tpl_ctx) = &template_context {
            for pipe_name in bound_target.get_used_pipes() {
                if let Some(pipe_meta) = tpl_ctx.pipes.get(&pipe_name) {
                    used_dependencies.push(pipe_meta.r#ref.clone());
                }
            }
        }

        let shim_dir: &str = match shim_path.as_str().rfind('/') {
            Some(idx) => &shim_path.as_str()[..idx],
            None => "",
        };
        let shim_dir_id = self.shared_adapter_cache.intern_shim_dir(shim_dir);

        let inlining_requirement = {
            let shim_file = &self.file_map[&sf_path].shim_data[&shim_path].file;
            requires_inline_type_check_block_cached(
                &ref_,
                &shim_file.env.emit_env,
                &used_dependencies,
                self.reflector,
                shim_dir_id,
                &mut self.shared_adapter_cache.can_ref_cache,
                self.fast_exported_ts_ok,
            )
        };

        {
            let shim_data = self
                .file_map
                .get_mut(&sf_path)
                .unwrap()
                .shim_data
                .get_mut(&shim_path)
                .unwrap();
            shim_data.data.insert(
                id.clone(),
                TypeCheckData {
                    template: template_context.as_ref().map(|t| Arc::clone(&t.nodes)),
                    bound_target: Arc::clone(&bound_target),
                    template_parsing_diagnostics,
                    host_element: host_binding_context.as_ref().map(|h| h.node.clone()),
                },
            );
        }

        if self.inlining == InliningMode::Error
            && inlining_requirement == TcbInliningRequirement::MustInline
        {
            let diag = make_diagnostic(
                ErrorCode::InlineTcbRequired,
                ref_.node.name_node,
                "This component requires inline template type-checking, which is not supported by the current environment.",
                None,
            );
            let shim_data = self
                .file_map
                .get_mut(&sf_path)
                .unwrap()
                .shim_data
                .get_mut(&shim_path)
                .unwrap();
            shim_data.shim_diagnostics.push(TemplateDiagnostic {
                diagnostic: diag,
                source_file: Some(source_file),
                type_check_id: id,
                span: None,
                error_code: Some(ErrorCode::InlineTcbRequired),
            });
            self.perf.event_count(PerfEvent::SkipGenerateTcbNoInline);
            return;
        }

        let (tpl_pipes, preserve_whitespaces) = {
            let file_entry = self.file_map.get_mut(&sf_path).unwrap();
            let extracted_tpl = if let Some(tpl_ctx) = template_context {
                file_entry.source_manager.capture_template_source(
                    id.clone(),
                    tpl_ctx.source_mapping,
                    tpl_ctx.file,
                );
                (Some(tpl_ctx.pipes), tpl_ctx.preserve_whitespaces)
            } else {
                (None, false)
            };
            if let Some(host_ctx) = host_binding_context {
                let host_parse_file = Arc::clone(file_entry.host_parse_file.get_or_insert_with(
                    || {
                        Arc::new(ParseSourceFile::new(
                            source_file.text(),
                            source_file.file_name(),
                        ))
                    },
                ));
                file_entry.source_manager.capture_host_bindings_mapping(
                    id.clone(),
                    host_ctx.source_mapping,
                    host_parse_file,
                );
            }
            extracted_tpl
        };

        let meta = TypeCheckBlockMetadata {
            id,
            bound_target,
            pipes: tpl_pipes,
            schemas,
            is_standalone,
            preserve_whitespaces,
        };

        self.perf.event_count(PerfEvent::GenerateTcb);

        if inlining_requirement != TcbInliningRequirement::None
            && matches!(
                self.inlining,
                InliningMode::InlineOps | InliningMode::CopySourceToTcb
            )
        {
            let shim_clone = shim_path.clone();
            self.add_inline_type_check_block(&sf_path, shim_clone, source_file, ref_, meta);
            if self.inlining == InliningMode::CopySourceToTcb {
                let shim_data = self
                    .file_map
                    .get_mut(&sf_path)
                    .unwrap()
                    .shim_data
                    .get_mut(&shim_path)
                    .unwrap();
                shim_data.file.set_copied_source_origin(source_file);
            }
        } else {
            let behavior = if inlining_requirement
                == TcbInliningRequirement::ShouldInlineForGenericBounds
                && self.inlining == InliningMode::Error
            {
                TcbGenericContextBehavior::FallbackToAny
            } else {
                TcbGenericContextBehavior::UseEmitter
            };
            let shim_data = self
                .file_map
                .get_mut(&sf_path)
                .unwrap()
                .shim_data
                .get_mut(&shim_path)
                .unwrap();
            if self.parallel_codegen {
                if self.defer_adaptation_to_finalize {
                    shim_data.file.add_unprepared_type_check_block(
                        ref_.clone(),
                        source_file,
                        meta,
                        behavior,
                        shim_dir,
                    );
                } else {
                    shim_data.file.add_deferred_type_check_block(
                        ref_.clone(),
                        source_file,
                        &meta,
                        behavior,
                        self.reflector,
                        shim_dir_id,
                        &mut self.shared_adapter_cache,
                    );
                }
            } else {
                shim_data.file.add_type_check_block(
                    &ref_,
                    &meta,
                    &mut shim_data.dom_schema_checker as &mut dyn DomSchemaChecker,
                    &mut shim_data.oob_recorder as &mut dyn OutOfBandDiagnosticRecorder,
                    behavior,
                    self.reflector,
                );
            }
            for mut fatal in shim_data.file.env.emit_env.fatal_errors.drain(..) {
                fatal.node = ref_.node.name_node;
                let diag = fatal.to_diagnostic();
                shim_data.shim_diagnostics.push(TemplateDiagnostic {
                    diagnostic: diag,
                    source_file: Some(source_file),
                    type_check_id: shim_data
                        .data
                        .keys()
                        .next_back()
                        .cloned()
                        .unwrap_or_default(),
                    span: None,
                    error_code: Some(fatal.code),
                });
            }
        }
    }
}
