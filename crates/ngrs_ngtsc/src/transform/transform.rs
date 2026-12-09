//! `ivy_source_file_transformer` — transforming a TypeScript `SourceFile` with compiled Ivy
//! definitions (`static ɵfac = ...; static ɵcmp = ...;`, trailing `ɵsetClassMetadata` IIFEs,
//! `ConstantPool` constants, Angular decorator stripping, `@defer` import elision, and
//! `import * as i0 from '@angular/core'` insertion), plus JS and `.d.ts` emission helpers.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/transform/src/transform.ts`.

use std::cell::RefCell;
use std::rc::Rc;

use ngrs_compiler::ConstantPool;
use ngrs_compiler::render3::util::is_unsafe_object_key;
use rustc_hash::{FxHashMap, FxHashSet};
use tsrs_ast::{
    Kind, Node, NodeFactory, SourceFile, TokenFlags, is_constructor_declaration, is_decorator,
    is_import_declaration,
};
use tsrs_core::{CompilerOptions, ModuleKind, P, ScriptTarget, TextRange};
use tsrs_printer::{
    EmitContext, EmitFlags, PrintHandlers, PrinterOptions, SynthesizedComment, new_printer,
};
use tsrs_transformers::{ReferenceResolverRef, TransformOptions, tstransforms};

use crate::imports::{
    DefaultImportTracker, ImportRewriter, LocalCompilationExtraImportsTracker, ReferenceEmitter,
    ReferencedAliasDeclarations, get_alias_import_declaration, get_default_import_declaration,
};
use crate::perf::{NOOP_PERF_RECORDER, PerfPhase, PerfRecorder};
use crate::reflection::{Decorator, ReflectionHost};
use crate::translator::{
    ImportManager, TranslatorOptions, default_translator_emit_context,
    preset_import_manager_force_namespace_imports, print_source_file, translate_expression,
    translate_statement, translate_type,
};
use crate::util::typescript::get_source_file;
use crate::util::visitor::{VisitListEntryResult, Visitor, visit_with_emit_context};

use super::compilation::TraitCompiler;
use super::declaration::{DtsTransformRegistry, transform_dts_source_file};

/// Options configuring [`ivy_source_file_transformer`].
pub struct IvyTransformOptions<'a, 'e> {
    pub import_rewriter: Option<Box<dyn ImportRewriter>>,
    pub default_import_tracker: Option<&'a mut DefaultImportTracker>,
    pub local_compilation_extra_imports_tracker:
        Option<&'a LocalCompilationExtraImportsTracker<'e>>,
    pub perf: &'a dyn PerfRecorder,
    pub is_core: bool,
    pub is_closure_compiler_enabled: bool,
    pub emit_declaration_only: bool,
    pub ref_emitter: Option<&'a ReferenceEmitter<'e>>,
    pub enable_type_reification: bool,
    pub target: ScriptTarget,
    pub emit_context: Option<P<EmitContext>>,
    pub precomputed_constant_pool: Option<ConstantPool>,
}

impl Default for IvyTransformOptions<'_, '_> {
    fn default() -> Self {
        Self {
            import_rewriter: None,
            default_import_tracker: None,
            local_compilation_extra_imports_tracker: None,
            perf: &NOOP_PERF_RECORDER,
            is_core: false,
            is_closure_compiler_enabled: false,
            emit_declaration_only: false,
            ref_emitter: None,
            enable_type_reification: false,
            target: ScriptTarget::ES2022,
            emit_context: None,
            precomputed_constant_pool: None,
        }
    }
}

struct IvyCompilationVisitor<'a, 'c> {
    compilation: &'a mut TraitCompiler<'c>,
    constant_pool: &'a mut ConstantPool,
    emit_context: P<EmitContext>,
    class_compilation_map: FxHashMap<P<Node>, Vec<super::api::CompileResult>>,
    deferrable_imports: FxHashSet<P<Node>>,
}

impl Visitor for IvyCompilationVisitor<'_, '_> {
    fn visit_class_declaration(
        &mut self,
        node: P<Node>,
        _factory: &NodeFactory,
    ) -> VisitListEntryResult {
        if let Some(results) = self.compilation.compile_with_context(
            node,
            self.constant_pool,
            Some(self.emit_context),
        ) {
            for class_res in &results {
                if let Some(deferrable) = &class_res.deferrable_imports {
                    self.deferrable_imports.extend(deferrable.iter().copied());
                }
            }
            self.class_compilation_map.insert(node, results);
        }
        VisitListEntryResult::unchanged(node)
    }
}

struct IvyTransformationVisitor<'a, 'c, 'e> {
    compilation: &'a TraitCompiler<'c>,
    class_compilation_map: &'a FxHashMap<P<Node>, Vec<super::api::CompileResult>>,
    reflector: &'a dyn ReflectionHost,
    import_manager: &'a mut ImportManager,
    used_default_imports: &'a RefCell<Vec<P<Node>>>,
    is_closure_compiler_enabled: bool,
    is_core: bool,
    ref_emitter: Option<&'a ReferenceEmitter<'e>>,
    enable_type_reification: bool,
    emit_context: P<EmitContext>,
}

impl IvyTransformationVisitor<'_, '_, '_> {
    fn angular_core_decorators(&self, decl: P<Node>) -> FxHashSet<P<Node>> {
        let orig = self.emit_context.most_original(Some(decl)).unwrap_or(decl);
        let Some(decorators) = self.reflector.get_decorators_of_declaration(orig) else {
            return FxHashSet::default();
        };
        decorators
            .into_iter()
            .filter(|dec| self.is_core || is_from_angular_core(dec))
            .map(|dec| dec.node)
            .collect()
    }

    fn strip_angular_decorators(&self, node: P<Node>, factory: &NodeFactory) -> P<Node> {
        let mut current = node;
        if is_constructor_declaration(current) {
            let cd = current.as_constructor_declaration();
            if let Some(params_list) = cd.parameters() {
                let updated_params: Vec<P<Node>> = params_list
                    .nodes()
                    .iter()
                    .map(|&param| self.strip_angular_decorators(param, factory))
                    .collect();
                current = factory.update_constructor_declaration(
                    current,
                    current.modifiers(),
                    cd.type_parameters(),
                    Some(factory.new_node_list(updated_params)),
                    cd.type_(),
                    None,
                    cd.body(),
                );
            }
        }

        let all_modifiers = current.modifier_nodes();
        if all_modifiers.is_empty() {
            return current;
        }

        let has_any_decorator = all_modifiers.iter().any(|&m| is_decorator(m));
        if !has_any_decorator {
            return current;
        }

        let core_decorators = self.angular_core_decorators(node);
        if core_decorators.is_empty() {
            return current;
        }

        let mut kept_modifiers = Vec::with_capacity(all_modifiers.len());
        for &m in all_modifiers {
            if is_decorator(m) {
                let orig_m = self.emit_context.most_original(Some(m)).unwrap_or(m);
                if core_decorators.contains(&m) || core_decorators.contains(&orig_m) {
                    continue;
                }
            }
            kept_modifiers.push(m);
        }

        replace_node_modifiers(current, kept_modifiers, factory, self.emit_context)
    }
}

impl Visitor for IvyTransformationVisitor<'_, '_, '_> {
    fn visit_class_declaration(
        &mut self,
        node: P<Node>,
        factory: &NodeFactory,
    ) -> VisitListEntryResult {
        let original = self
            .emit_context
            .most_original(Some(node))
            .filter(|&n| tsrs_ast::is_class_declaration(n))
            .unwrap_or(node);

        let compile_results = self
            .class_compilation_map
            .get(&node)
            .or_else(|| self.class_compilation_map.get(&original));
        let Some(compile_results) = compile_results else {
            return VisitListEntryResult::unchanged(node);
        };

        let Some(source_file) = get_source_file(original).or_else(|| get_source_file(node)) else {
            return VisitListEntryResult::unchanged(node);
        };

        let mut after_statements = Vec::new();
        let mut members = node.members().to_vec();

        for field in compile_results {
            let Some(initializer) = field.initializer.as_ref() else {
                continue;
            };

            let used_imports = self.used_default_imports;
            let expr_opts = TranslatorOptions {
                record_wrapped_node: Some(Box::new(move |wrapped| {
                    if let Some(import_decl) = get_default_import_declaration(wrapped)
                        .or_else(|| get_alias_import_declaration(wrapped))
                    {
                        used_imports.borrow_mut().push(import_decl);
                    }
                })),
                annotate_for_closure_compiler: self.is_closure_compiler_enabled,
                emit_context: Some(self.emit_context),
                ..TranslatorOptions::default()
            };
            let expr_node = translate_expression(
                source_file,
                initializer,
                &mut *self.import_manager,
                expr_opts,
            );

            let type_node = if self.enable_type_reification
                && let Some(ref_emitter) = self.ref_emitter
            {
                Some(translate_type(
                    &field.type_,
                    source_file,
                    self.reflector,
                    ref_emitter,
                    self.import_manager,
                ))
            } else {
                None
            };

            let prop_name = if is_unsafe_object_key(&field.name) {
                factory.new_string_literal(factory.alloc_text(&field.name), TokenFlags::None)
            } else {
                factory.new_identifier(factory.alloc_text(&field.name))
            };

            let property = factory.new_property_declaration(
                Some(factory.new_modifier_list(vec![factory.new_modifier(Kind::StaticKeyword)])),
                prop_name,
                None,
                type_node,
                Some(expr_node),
            );

            if self.is_closure_compiler_enabled {
                add_tracked_synthetic_leading_comment(
                    self.emit_context,
                    property,
                    Kind::MultiLineCommentTrivia,
                    "* @nocollapse ",
                    false,
                );
            }

            for stmt in &field.statements {
                let stmt_opts = TranslatorOptions {
                    record_wrapped_node: Some(Box::new(move |wrapped| {
                        if let Some(import_decl) = get_default_import_declaration(wrapped)
                            .or_else(|| get_alias_import_declaration(wrapped))
                        {
                            used_imports.borrow_mut().push(import_decl);
                        }
                    })),
                    annotate_for_closure_compiler: self.is_closure_compiler_enabled,
                    emit_context: Some(self.emit_context),
                    ..TranslatorOptions::default()
                };
                let stmt_node = translate_statement(
                    source_file,
                    stmt,
                    &mut *self.import_manager,
                    stmt_opts,
                );
                mark_synthetic_ivy_statement_no_sourcemap(stmt_node, self.emit_context);
                after_statements.push(stmt_node);
            }

            members.push(property);
        }

        let to_remove = self.compilation.decorators_for(node, Some(self.emit_context));
        let mut updated_modifiers = Vec::new();
        for &m in node.modifier_nodes() {
            if is_decorator(m) {
                let orig_m = self.emit_context.most_original(Some(m)).unwrap_or(m);
                if to_remove.iter().any(|&rem| rem == m || rem == orig_m) {
                    continue;
                }
            }
            updated_modifiers.push(m);
        }

        let stripped_members: Vec<P<Node>> = members
            .into_iter()
            .map(|member| self.strip_angular_decorators(member, factory))
            .collect();

        let cd = node.as_class_declaration();
        let modifiers_list =
            (!updated_modifiers.is_empty()).then(|| factory.new_modifier_list(updated_modifiers));
        let updated_class = factory.update_class_declaration(
            node,
            modifiers_list,
            cd.name(),
            cd.type_parameters(),
            cd.heritage_clauses(),
            factory.new_node_list(stripped_members),
        );
        adjust_stripped_class_source_map_range(
            Some(source_file),
            node,
            updated_class,
            &to_remove,
            self.emit_context,
        );

        VisitListEntryResult::with_after(updated_class, after_statements)
    }

    fn visit_other_node(&mut self, node: P<Node>, _factory: &NodeFactory) -> P<Node> {
        node
    }
}

struct FileOverviewMeta {
    comments: Vec<SynthesizedComment>,
    host: P<Node>,
    #[allow(dead_code)]
    trailing: bool,
}

/// Transforms a TypeScript `SourceFile` with compiled Angular Ivy definitions from `compilation`:
/// 1. Compiles all matched classes with a file-scoped [`ConstantPool`],
/// 2. Strips Angular decorators from compiled classes, members, and constructor parameters,
/// 3. Adds `static ɵfac = ...; static ɵcmp = ...;` fields and trailing `ɵsetClassMetadata` /
///    `ɵsetClassDebugInfo` statements,
/// 4. Drops `@defer`-deferrable static `ImportDeclaration`s, and
/// 5. Inserts `ConstantPool` statements and `import * as i0 from '@angular/core'` via
///    [`ImportManager`].
///
/// Mirrors `ivyTransformFactory` / `transformIvySourceFile` in
/// `@angular/compiler-cli/src/ngtsc/transform/src/transform.ts`.
fn filter_deferrable_imports_in_source_file(
    sf: P<SourceFile>,
    deferrable_imports: &FxHashSet<P<Node>>,
    used_default_imports: &[P<Node>],
    emit_context: P<EmitContext>,
    factory: &NodeFactory,
) -> P<SourceFile> {
    if deferrable_imports.is_empty() {
        return sf;
    }
    let mut tracker = DefaultImportTracker::new();
    for &decl in used_default_imports {
        tracker.record_used_import(decl);
    }
    let mut changed = false;
    let mut kept_stmts = Vec::with_capacity(sf.statements().nodes().len());
    for &stmt in sf.statements().nodes() {
        if is_import_declaration(stmt) {
            let orig = emit_context.most_original(Some(stmt)).unwrap_or(stmt);
            if deferrable_imports.contains(&stmt) || deferrable_imports.contains(&orig) {
                changed = true;
                if let Some(filtered) = tracker.filter_used_import(stmt, emit_context) {
                    kept_stmts.push(filtered);
                }
                continue;
            }
        }
        kept_stmts.push(stmt);
    }
    if changed {
        factory
            .update_source_file(
                sf.as_node(),
                factory.new_node_list(kept_stmts),
                sf.end_of_file_token,
            )
            .as_source_file_p()
    } else {
        sf
    }
}

pub fn ivy_source_file_transformer(
    file: P<SourceFile>,
    compilation: &mut TraitCompiler<'_>,
    reflector: &dyn ReflectionHost,
    mut options: IvyTransformOptions<'_, '_>,
) -> P<SourceFile> {
    let previous_phase = if options.perf.is_active() {
        Some(options.perf.phase(PerfPhase::Compile))
    } else {
        None
    };

    let result = transform_ivy_source_file_inner(file, compilation, reflector, &mut options);

    if let Some(prev) = previous_phase {
        options.perf.phase(prev);
    }
    result
}

fn transform_ivy_source_file_inner(
    file: P<SourceFile>,
    compilation: &mut TraitCompiler<'_>,
    reflector: &dyn ReflectionHost,
    options: &mut IvyTransformOptions<'_, '_>,
) -> P<SourceFile> {
    let ctx = options
        .emit_context
        .unwrap_or_else(default_translator_emit_context);
    let factory = ctx.factory.as_node_factory().clone();

    let mut constant_pool = options
        .precomputed_constant_pool
        .take()
        .unwrap_or_else(|| ConstantPool::new(options.is_closure_compiler_enabled));
    let mut im_config = preset_import_manager_force_namespace_imports();
    if let Some(rewriter) = options.import_rewriter.take() {
        im_config = im_config.with_rewriter(rewriter);
    }
    let mut import_manager = ImportManager::with_factory(im_config, factory.clone());

    // Step 1: Compile all classes in `file` and collect results + deferrable imports.
    let mut compilation_visitor = IvyCompilationVisitor {
        compilation,
        constant_pool: &mut constant_pool,
        emit_context: ctx,
        class_compilation_map: FxHashMap::default(),
        deferrable_imports: FxHashSet::default(),
    };
    let _ = visit_with_emit_context(file.as_node(), &mut compilation_visitor, ctx);
    let IvyCompilationVisitor {
        class_compilation_map,
        deferrable_imports,
        ..
    } = compilation_visitor;

    if options.emit_declaration_only || compilation.emit_declaration_only() {
        return file;
    }

    if class_compilation_map.is_empty() && deferrable_imports.is_empty() {
        return super::implicit_signal_debug_name_transform::signal_metadata_transform(
            file,
            reflector,
            Some(ctx),
        );
    }

    let used_default_imports: RefCell<Vec<P<Node>>> = RefCell::new(Vec::new());

    // Step 2: Transform class declarations, strip Angular decorators, and splice trailing statements.
    let mut transformation_visitor = IvyTransformationVisitor {
        compilation,
        class_compilation_map: &class_compilation_map,
        reflector,
        import_manager: &mut import_manager,
        used_default_imports: &used_default_imports,
        is_closure_compiler_enabled: options.is_closure_compiler_enabled,
        is_core: options.is_core,
        ref_emitter: options.ref_emitter,
        enable_type_reification: options.enable_type_reification,
        emit_context: ctx,
    };
    let mut sf = visit_with_emit_context(file.as_node(), &mut transformation_visitor, ctx)
        .as_source_file_p();



    // Translate `ConstantPool` statements.
    let downlevel_translated = options.target == ScriptTarget::ES5;
    let mut constants = Vec::with_capacity(constant_pool.statements.len());
    for stmt in &constant_pool.statements {
        let used_ref = &used_default_imports;
        let const_opts = TranslatorOptions {
            record_wrapped_node: Some(Box::new(move |wrapped| {
                if let Some(import_decl) = get_default_import_declaration(wrapped)
                    .or_else(|| get_alias_import_declaration(wrapped))
                {
                    used_ref.borrow_mut().push(import_decl);
                }
            })),
            downlevel_tagged_templates: downlevel_translated,
            downlevel_variable_declarations: downlevel_translated,
            annotate_for_closure_compiler: options.is_closure_compiler_enabled,
            emit_context: Some(ctx),
        };
        constants.push(translate_statement(
            file,
            stmt,
            &mut import_manager,
            const_opts,
        ));
    }

    sf = filter_deferrable_imports_in_source_file(
        sf,
        &deferrable_imports,
        &used_default_imports.borrow(),
        ctx,
        &factory,
    );

    if let Some(tracker) = options.default_import_tracker.as_deref_mut() {
        for decl in used_default_imports.into_inner() {
            tracker.record_used_import(decl);
        }
    }

    if let Some(extra_tracker) = options.local_compilation_extra_imports_tracker {
        for module_name in extra_tracker.get_imports_for_file(sf) {
            import_manager.add_side_effect_import(sf, &module_name);
        }
    }

    let file_overview_meta: Option<FileOverviewMeta> = None;

    let mut referenced_aliases = ReferencedAliasDeclarations::new();
    sf = import_manager.transform_ts_file_with_aliases(
        sf,
        &constants,
        &mut referenced_aliases,
        Some(ctx),
    );

    if let Some(meta) = file_overview_meta
        && let Some(&first) = sf.statements().nodes().first()
        && first != meta.host
    {
        let comment_stmt = ctx.new_not_emitted_statement(sf.as_node());
        ctx.set_synthetic_leading_comments(comment_stmt, meta.comments);
        let mut stmts = Vec::with_capacity(1 + sf.statements().nodes().len());
        stmts.push(comment_stmt);
        stmts.extend_from_slice(sf.statements().nodes());
        sf = factory
            .update_source_file(
                sf.as_node(),
                factory.new_node_list(stmts),
                sf.end_of_file_token,
            )
            .as_source_file_p();
    }

    super::implicit_signal_debug_name_transform::signal_metadata_transform(sf, reflector, Some(ctx))
}

/// Thread-safe extracted inputs allowing [`execute_prepared_ivy_source_file_transform`] to run on
/// Rayon worker threads with zero `TraitCompiler` or `ReflectionHost` borrows.
pub struct PreparedIvyTransform {
    pub file: P<SourceFile>,
    pub constant_pool: ConstantPool,
    pub class_compilation_map: FxHashMap<P<Node>, Vec<super::api::CompileResult>>,
    pub streaming_components: Vec<(P<Node>, super::api::PreparedComponentPrecompile)>,
    pub deferrable_imports: FxHashSet<P<Node>>,
    pub class_decorators_to_remove: FxHashMap<P<Node>, Vec<P<Node>>>,
    pub core_decorators_by_decl: FxHashMap<P<Node>, FxHashSet<P<Node>>>,
    pub verified_signal_calls: Option<FxHashSet<P<Node>>>,
    pub extra_side_effect_imports: Vec<String>,
    pub is_closure_compiler_enabled: bool,
    pub is_core: bool,
    pub target: ScriptTarget,
}

fn collect_core_decorators_of_decl(
    decl: P<Node>,
    reflector: &dyn ReflectionHost,
    is_core: bool,
    out: &mut FxHashMap<P<Node>, FxHashSet<P<Node>>>,
) {
    if !decl.modifier_nodes().iter().any(|&m| is_decorator(m)) {
        return;
    }
    let Some(decorators) = reflector.get_decorators_of_declaration(decl) else {
        return;
    };
    let set: FxHashSet<P<Node>> = decorators
        .into_iter()
        .filter(|dec| is_core || is_from_angular_core(dec))
        .map(|dec| dec.node)
        .collect();
    if !set.is_empty() {
        out.insert(decl, set);
    }
}

/// Extracts all [`TraitCompiler`] compilation outputs, decorator removal sets, and verified signal
/// calls for `file` on the main thread so AST translation and lowering can run in parallel.
pub fn prepare_ivy_source_file_transform(
    file: P<SourceFile>,
    compilation: &mut TraitCompiler<'_>,
    reflector: &dyn ReflectionHost,
    precomputed_constant_pool: Option<ConstantPool>,
    local_extra_imports_tracker: Option<&LocalCompilationExtraImportsTracker<'_>>,
    is_core: bool,
    is_closure_compiler_enabled: bool,
    target: ScriptTarget,
) -> PreparedIvyTransform {
    let has_precomputed_pool = precomputed_constant_pool.is_some();
    let mut constant_pool =
        precomputed_constant_pool.unwrap_or_else(|| ConstantPool::new(is_closure_compiler_enabled));
    let mut class_compilation_map = FxHashMap::default();
    let mut streaming_components = Vec::new();
    let mut deferrable_imports = FxHashSet::default();
    let mut class_decorators_to_remove = FxHashMap::default();
    let mut core_decorators_by_decl = FxHashMap::default();

    if !has_precomputed_pool
        && let Some(streamed) = compilation.try_prepare_streaming_file_components(file)
    {
        for (class_node, prep, to_remove) in streamed {
            if let Some(shell) = &prep.streaming_shell
                && let Some(def_imps) = shell.deferrable_imports()
            {
                deferrable_imports.extend(def_imps.iter().copied());
            }
            if !to_remove.is_empty() {
                class_decorators_to_remove.insert(class_node, to_remove);
            }
            for &member in class_node.members() {
                collect_core_decorators_of_decl(
                    member,
                    reflector,
                    is_core,
                    &mut core_decorators_by_decl,
                );
                if is_constructor_declaration(member)
                    && let Some(params) = member.as_constructor_declaration().parameters()
                {
                    for &param in params.nodes() {
                        collect_core_decorators_of_decl(
                            param,
                            reflector,
                            is_core,
                            &mut core_decorators_by_decl,
                        );
                    }
                }
            }
            streaming_components.push((class_node, prep));
        }
    } else {
        #[allow(clippy::too_many_arguments)]
        fn walk_classes(
            node: P<Node>,
            compilation: &mut TraitCompiler<'_>,
            reflector: &dyn ReflectionHost,
            constant_pool: &mut ConstantPool,
            is_core: bool,
            class_compilation_map: &mut FxHashMap<P<Node>, Vec<super::api::CompileResult>>,
            deferrable_imports: &mut FxHashSet<P<Node>>,
            class_decorators_to_remove: &mut FxHashMap<P<Node>, Vec<P<Node>>>,
            core_decorators_by_decl: &mut FxHashMap<P<Node>, FxHashSet<P<Node>>>,
        ) {
            if tsrs_ast::is_class_declaration(node)
                && let Some(results) = compilation.compile_with_context(node, constant_pool, None)
            {
                for class_res in &results {
                    if let Some(deferrable) = &class_res.deferrable_imports {
                        deferrable_imports.extend(deferrable.iter().copied());
                    }
                }
                let to_remove = compilation.decorators_for(node, None);
                if !to_remove.is_empty() {
                    class_decorators_to_remove.insert(node, to_remove);
                }
                for &member in node.members() {
                    collect_core_decorators_of_decl(
                        member,
                        reflector,
                        is_core,
                        core_decorators_by_decl,
                    );
                    if is_constructor_declaration(member)
                        && let Some(params) = member.as_constructor_declaration().parameters()
                    {
                        for &param in params.nodes() {
                            collect_core_decorators_of_decl(
                                param,
                                reflector,
                                is_core,
                                core_decorators_by_decl,
                            );
                        }
                    }
                }
                class_compilation_map.insert(node, results);
            }

            node.for_each_child(&mut |child| {
                walk_classes(
                    child,
                    compilation,
                    reflector,
                    constant_pool,
                    is_core,
                    class_compilation_map,
                    deferrable_imports,
                    class_decorators_to_remove,
                    core_decorators_by_decl,
                );
                false
            });
        }

        let matched_in_file = compilation.matched_class_count_in_file(file);
        if matched_in_file > 0 {
            let mut top_level_class_nodes: Vec<P<Node>> = Vec::with_capacity(matched_in_file);
            for &stmt in file.statements().nodes() {
                if tsrs_ast::is_class_declaration(stmt) {
                    top_level_class_nodes.push(stmt);
                }
            }
            if top_level_class_nodes.len() >= matched_in_file {
                let mut compiled_count = 0usize;
                for &cls_node in &top_level_class_nodes {
                    if let Some(results) =
                        compilation.compile_with_context(cls_node, &mut constant_pool, None)
                    {
                        compiled_count += 1;
                        for class_res in &results {
                            if let Some(deferrable) = &class_res.deferrable_imports {
                                deferrable_imports.extend(deferrable.iter().copied());
                            }
                        }
                        let to_remove = compilation.decorators_for(cls_node, None);
                        if !to_remove.is_empty() {
                            class_decorators_to_remove.insert(cls_node, to_remove);
                        }
                        for &member in cls_node.members() {
                            collect_core_decorators_of_decl(
                                member,
                                reflector,
                                is_core,
                                &mut core_decorators_by_decl,
                            );
                            if is_constructor_declaration(member)
                                && let Some(params) =
                                    member.as_constructor_declaration().parameters()
                            {
                                for &param in params.nodes() {
                                    collect_core_decorators_of_decl(
                                        param,
                                        reflector,
                                        is_core,
                                        &mut core_decorators_by_decl,
                                    );
                                }
                            }
                        }
                        class_compilation_map.insert(cls_node, results);
                    }
                }
                if compiled_count < matched_in_file {
                    class_compilation_map.clear();
                    deferrable_imports.clear();
                    class_decorators_to_remove.clear();
                    core_decorators_by_decl.clear();
                    walk_classes(
                        file.as_node(),
                        compilation,
                        reflector,
                        &mut constant_pool,
                        is_core,
                        &mut class_compilation_map,
                        &mut deferrable_imports,
                        &mut class_decorators_to_remove,
                        &mut core_decorators_by_decl,
                    );
                }
            } else {
                walk_classes(
                    file.as_node(),
                    compilation,
                    reflector,
                    &mut constant_pool,
                    is_core,
                    &mut class_compilation_map,
                    &mut deferrable_imports,
                    &mut class_decorators_to_remove,
                    &mut core_decorators_by_decl,
                );
            }
        }
    }

    let verified_signal_calls = if !super::implicit_signal_debug_name_transform::may_contain_angular_signal_call(file.text()) {
        Some(FxHashSet::default())
    } else if !file.is_declaration_file()
        && file.symbol().is_some()
        && !file
            .statements()
            .nodes()
            .iter()
            .any(|&s| crate::reflection::typescript::is_non_global_module_decl(s))
    {
        // Defer signal call AST walk to the parallel Rayon worker in `materialize_streaming_components`!
        None
    } else {
        Some(
            super::implicit_signal_debug_name_transform::collect_verified_angular_signal_calls(
                file, reflector,
            ),
        )
    };

    let extra_side_effect_imports = local_extra_imports_tracker
        .map(|tracker| tracker.get_imports_for_file(file))
        .unwrap_or_default();

    PreparedIvyTransform {
        file,
        constant_pool,
        class_compilation_map,
        streaming_components,
        deferrable_imports,
        class_decorators_to_remove,
        core_decorators_by_decl,
        verified_signal_calls,
        extra_side_effect_imports,
        is_closure_compiler_enabled,
        is_core,
        target,
    }
}

struct PreparedIvyTransformationVisitor<'a> {
    class_compilation_map: &'a FxHashMap<P<Node>, Vec<super::api::CompileResult>>,
    class_decorators_to_remove: &'a FxHashMap<P<Node>, Vec<P<Node>>>,
    core_decorators_by_decl: &'a FxHashMap<P<Node>, FxHashSet<P<Node>>>,
    import_manager: &'a mut ImportManager,
    used_default_imports: &'a RefCell<Vec<P<Node>>>,
    is_closure_compiler_enabled: bool,
    emit_context: P<EmitContext>,
}

impl PreparedIvyTransformationVisitor<'_> {
    fn strip_angular_decorators(&self, node: P<Node>, factory: &NodeFactory) -> P<Node> {
        let mut current = node;
        if is_constructor_declaration(current) {
            let cd = current.as_constructor_declaration();
            if let Some(params_list) = cd.parameters() {
                let updated_params: Vec<P<Node>> = params_list
                    .nodes()
                    .iter()
                    .map(|&param| self.strip_angular_decorators(param, factory))
                    .collect();
                current = factory.update_constructor_declaration(
                    current,
                    current.modifiers(),
                    cd.type_parameters(),
                    Some(factory.new_node_list(updated_params)),
                    cd.type_(),
                    None,
                    cd.body(),
                );
            }
        }

        let all_modifiers = current.modifier_nodes();
        if all_modifiers.is_empty() || !all_modifiers.iter().any(|&m| is_decorator(m)) {
            return current;
        }

        let orig = self.emit_context.most_original(Some(node)).unwrap_or(node);
        let Some(core_decorators) = self
            .core_decorators_by_decl
            .get(&node)
            .or_else(|| self.core_decorators_by_decl.get(&orig))
        else {
            return current;
        };

        let mut kept_modifiers = Vec::with_capacity(all_modifiers.len());
        for &m in all_modifiers {
            if is_decorator(m) {
                let orig_m = self.emit_context.most_original(Some(m)).unwrap_or(m);
                if core_decorators.contains(&m) || core_decorators.contains(&orig_m) {
                    continue;
                }
            }
            kept_modifiers.push(m);
        }

        replace_node_modifiers(current, kept_modifiers, factory, self.emit_context)
    }
}

impl Visitor for PreparedIvyTransformationVisitor<'_> {
    fn visit_class_declaration(
        &mut self,
        node: P<Node>,
        factory: &NodeFactory,
    ) -> VisitListEntryResult {
        let original = self
            .emit_context
            .most_original(Some(node))
            .filter(|&n| tsrs_ast::is_class_declaration(n))
            .unwrap_or(node);

        let compile_results = self
            .class_compilation_map
            .get(&node)
            .or_else(|| self.class_compilation_map.get(&original));
        let Some(compile_results) = compile_results else {
            return VisitListEntryResult::unchanged(node);
        };

        let Some(source_file) = get_source_file(original).or_else(|| get_source_file(node)) else {
            return VisitListEntryResult::unchanged(node);
        };

        let mut after_statements = Vec::new();
        let mut members = node.members().to_vec();

        for field in compile_results {
            let Some(initializer) = field.initializer.as_ref() else {
                continue;
            };

            let used_imports = self.used_default_imports;
            let expr_opts = TranslatorOptions {
                record_wrapped_node: Some(Box::new(move |wrapped| {
                    if let Some(import_decl) = get_default_import_declaration(wrapped)
                        .or_else(|| get_alias_import_declaration(wrapped))
                    {
                        used_imports.borrow_mut().push(import_decl);
                    }
                })),
                annotate_for_closure_compiler: self.is_closure_compiler_enabled,
                emit_context: Some(self.emit_context),
                ..TranslatorOptions::default()
            };
            let expr_node = translate_expression(
                source_file,
                initializer,
                &mut *self.import_manager,
                expr_opts,
            );

            let prop_name = if is_unsafe_object_key(&field.name) {
                factory.new_string_literal(factory.alloc_text(&field.name), TokenFlags::None)
            } else {
                factory.new_identifier(factory.alloc_text(&field.name))
            };

            let property = factory.new_property_declaration(
                Some(factory.new_modifier_list(vec![factory.new_modifier(Kind::StaticKeyword)])),
                prop_name,
                None,
                None,
                Some(expr_node),
            );

            if self.is_closure_compiler_enabled {
                add_tracked_synthetic_leading_comment(
                    self.emit_context,
                    property,
                    Kind::MultiLineCommentTrivia,
                    "* @nocollapse ",
                    false,
                );
            }

            for stmt in &field.statements {
                let stmt_opts = TranslatorOptions {
                    record_wrapped_node: Some(Box::new(move |wrapped| {
                        if let Some(import_decl) = get_default_import_declaration(wrapped)
                            .or_else(|| get_alias_import_declaration(wrapped))
                        {
                            used_imports.borrow_mut().push(import_decl);
                        }
                    })),
                    annotate_for_closure_compiler: self.is_closure_compiler_enabled,
                    emit_context: Some(self.emit_context),
                    ..TranslatorOptions::default()
                };
                let stmt_node = translate_statement(
                    source_file,
                    stmt,
                    &mut *self.import_manager,
                    stmt_opts,
                );
                mark_synthetic_ivy_statement_no_sourcemap(stmt_node, self.emit_context);
                after_statements.push(stmt_node);
            }

            members.push(property);
        }

        let to_remove = self
            .class_decorators_to_remove
            .get(&node)
            .or_else(|| self.class_decorators_to_remove.get(&original))
            .map_or(&[][..], Vec::as_slice);
        let mut updated_modifiers = Vec::new();
        for &m in node.modifier_nodes() {
            if is_decorator(m) {
                let orig_m = self.emit_context.most_original(Some(m)).unwrap_or(m);
                if to_remove.iter().any(|&rem| rem == m || rem == orig_m) {
                    continue;
                }
            }
            updated_modifiers.push(m);
        }

        let stripped_members: Vec<P<Node>> = members
            .into_iter()
            .map(|member| self.strip_angular_decorators(member, factory))
            .collect();

        let cd = node.as_class_declaration();
        let modifiers_list =
            (!updated_modifiers.is_empty()).then(|| factory.new_modifier_list(updated_modifiers));
        let updated_class = factory.update_class_declaration(
            node,
            modifiers_list,
            cd.name(),
            cd.type_parameters(),
            cd.heritage_clauses(),
            factory.new_node_list(stripped_members),
        );
        adjust_stripped_class_source_map_range(
            Some(source_file),
            original,
            updated_class,
            to_remove,
            self.emit_context,
        );

        VisitListEntryResult::with_after(updated_class, after_statements)
    }

    fn visit_other_node(&mut self, node: P<Node>, _factory: &NodeFactory) -> P<Node> {
        node
    }
}

/// Executes Output-AST -> `tsrs_ast` translation, decorator stripping, `ConstantPool` insertion,
/// `ImportManager` splicing, and `signal_metadata_transform_preverified` on a worker thread,
/// returning `(transformed_sf, used_default_imports)`.
pub fn execute_prepared_ivy_source_file_transform(
    mut prepared: PreparedIvyTransform,
    ctx: P<EmitContext>,
) -> (P<SourceFile>, Vec<P<Node>>) {
    prepared.materialize_streaming_components();
    let PreparedIvyTransform {
        file,
        constant_pool,
        class_compilation_map,
        streaming_components: _,
        deferrable_imports,
        class_decorators_to_remove,
        core_decorators_by_decl,
        verified_signal_calls,
        extra_side_effect_imports,
        is_closure_compiler_enabled,
        is_core: _,
        target,
    } = prepared;

    let verified_signal_calls = verified_signal_calls.unwrap_or_default();
    if class_compilation_map.is_empty() && deferrable_imports.is_empty() {
        let out = super::implicit_signal_debug_name_transform::signal_metadata_transform_preverified(
            file,
            &verified_signal_calls,
            Some(ctx),
        );
        return (out, Vec::new());
    }

    let pre_signal_sf =
        super::implicit_signal_debug_name_transform::signal_metadata_transform_preverified(
            file,
            &verified_signal_calls,
            Some(ctx),
        );

    let factory = ctx.factory.as_node_factory().clone();
    let im_config = preset_import_manager_force_namespace_imports();
    let mut import_manager = ImportManager::with_factory(im_config, factory.clone());
    let used_default_imports: RefCell<Vec<P<Node>>> = RefCell::new(Vec::new());

    let mut transformation_visitor = PreparedIvyTransformationVisitor {
        class_compilation_map: &class_compilation_map,
        class_decorators_to_remove: &class_decorators_to_remove,
        core_decorators_by_decl: &core_decorators_by_decl,
        import_manager: &mut import_manager,
        used_default_imports: &used_default_imports,
        is_closure_compiler_enabled,
        emit_context: ctx,
    };
    let mut sf = visit_with_emit_context(pre_signal_sf.as_node(), &mut transformation_visitor, ctx)
        .as_source_file_p();

    let downlevel_translated = target == ScriptTarget::ES5;
    let mut constants = Vec::with_capacity(constant_pool.statements.len());
    for stmt in &constant_pool.statements {
        let used_ref = &used_default_imports;
        let const_opts = TranslatorOptions {
            record_wrapped_node: Some(Box::new(move |wrapped| {
                if let Some(import_decl) = get_default_import_declaration(wrapped)
                    .or_else(|| get_alias_import_declaration(wrapped))
                {
                    used_ref.borrow_mut().push(import_decl);
                }
            })),
            downlevel_tagged_templates: downlevel_translated,
            downlevel_variable_declarations: downlevel_translated,
            annotate_for_closure_compiler: is_closure_compiler_enabled,
            emit_context: Some(ctx),
        };
        constants.push(translate_statement(
            file,
            stmt,
            &mut import_manager,
            const_opts,
        ));
    }

    sf = filter_deferrable_imports_in_source_file(
        sf,
        &deferrable_imports,
        &used_default_imports.borrow(),
        ctx,
        &factory,
    );

    for module_name in &extra_side_effect_imports {
        import_manager.add_side_effect_import(sf, module_name);
    }

    let mut referenced_aliases = ReferencedAliasDeclarations::new();
    sf = import_manager.transform_ts_file_with_aliases(
        sf,
        &constants,
        &mut referenced_aliases,
        Some(ctx),
    );

    (sf, used_default_imports.into_inner())
}

pub(crate) fn wrapped_ts_node_needs_lowering(
    node: P<Node>,
    const_enum_names: &FxHashSet<&'static str>,
) -> bool {
    if tsrs_ast::is_identifier(node) {
        return !const_enum_names.is_empty() && const_enum_names.contains(node.text());
    }
    if tsrs_ast::is_type_node(node) {
        return true;
    }
    let k = node.kind();
    if matches!(
        k,
        Kind::AsExpression
            | Kind::TypeAssertionExpression
            | Kind::SatisfiesExpression
            | Kind::NonNullExpression
            | Kind::TypeParameter
            | Kind::Decorator
            | Kind::EnumDeclaration
            | Kind::ModuleDeclaration
            | Kind::ImportEqualsDeclaration
            | Kind::AccessorKeyword
            | Kind::ClassExpression
            | Kind::ClassDeclaration
    ) {
        return true;
    }
    if k == Kind::VariableDeclarationList && node.flags().intersects(tsrs_ast::NodeFlags::Using) {
        return true;
    }
    if matches!(
        k,
        Kind::CallExpression | Kind::NewExpression | Kind::TaggedTemplateExpression
    ) && !node.type_arguments().is_empty()
    {
        return true;
    }
    if matches!(
        k,
        Kind::ArrowFunction
            | Kind::FunctionExpression
            | Kind::FunctionDeclaration
            | Kind::MethodDeclaration
            | Kind::GetAccessor
            | Kind::SetAccessor
    ) && !node.type_parameters().is_empty()
    {
        return true;
    }
    if k == Kind::Parameter
        && (node.as_parameter_declaration().question_token().is_some()
            || node.modifiers().is_some())
    {
        return true;
    }
    if !const_enum_names.is_empty()
        && tsrs_ast::is_string_literal(node)
        && const_enum_names.contains(node.text())
    {
        return true;
    }
    let mut found = false;
    node.for_each_child(&mut |child| {
        if wrapped_ts_node_needs_lowering(child, const_enum_names) {
            found = true;
            return true;
        }
        false
    });
    found
}

fn output_expr_wrapped_needs_lowering(
    expr: &ngrs_compiler::output::output_ast::Expression,
    const_enum_names: &FxHashSet<&'static str>,
) -> bool {
    use ngrs_compiler::output::output_ast::{Expression as E, LiteralMapEntry};
    match expr {
        E::WrappedNode(w) => crate::translator::typescript_ast_factory::unwrap_node_from_wrapped(&w.node)
            .is_none_or(|n| wrapped_ts_node_needs_lowering(n, const_enum_names)),
        E::Fixup(f) => output_expr_wrapped_needs_lowering(&f.resolved(), const_enum_names),
        E::Literal(_) | E::ReadVar(_) | E::External(_) | E::RegularExpressionLiteral(_) => false,
        E::LiteralArray(a) => a
            .entries
            .iter()
            .any(|e| output_expr_wrapped_needs_lowering(e, const_enum_names)),
        E::LiteralMap(m) => m.entries.iter().any(|e| match e {
            LiteralMapEntry::Property(p) => {
                output_expr_wrapped_needs_lowering(&p.value, const_enum_names)
            }
            LiteralMapEntry::Spread(s) => {
                output_expr_wrapped_needs_lowering(&s.expression, const_enum_names)
            }
        }),
        E::InvokeFunction(c) => {
            output_expr_wrapped_needs_lowering(&c.fn_expr, const_enum_names)
                || c.args
                    .iter()
                    .any(|a| output_expr_wrapped_needs_lowering(a, const_enum_names))
        }
        E::Instantiate(i) => {
            output_expr_wrapped_needs_lowering(&i.class_expr, const_enum_names)
                || i.args
                    .iter()
                    .any(|a| output_expr_wrapped_needs_lowering(a, const_enum_names))
        }
        E::Function(f) => f
            .statements
            .iter()
            .any(|s| output_stmt_wrapped_needs_lowering(s, const_enum_names)),
        E::ArrowFunction(f) => match &f.body {
            ngrs_compiler::output::output_ast::ArrowFunctionBody::Expr(e) => {
                output_expr_wrapped_needs_lowering(e, const_enum_names)
            }
            ngrs_compiler::output::output_ast::ArrowFunctionBody::Statements(stmts) => stmts
                .iter()
                .any(|s| output_stmt_wrapped_needs_lowering(s, const_enum_names)),
        },
        E::ReadProp(p) => output_expr_wrapped_needs_lowering(&p.receiver, const_enum_names),
        E::ReadKey(k) => {
            output_expr_wrapped_needs_lowering(&k.receiver, const_enum_names)
                || output_expr_wrapped_needs_lowering(&k.index, const_enum_names)
        }
        E::WriteVar(w) => output_expr_wrapped_needs_lowering(&w.value, const_enum_names),
        E::WriteProp(w) => {
            output_expr_wrapped_needs_lowering(&w.receiver, const_enum_names)
                || output_expr_wrapped_needs_lowering(&w.value, const_enum_names)
        }
        E::WriteKey(w) => {
            output_expr_wrapped_needs_lowering(&w.receiver, const_enum_names)
                || output_expr_wrapped_needs_lowering(&w.index, const_enum_names)
                || output_expr_wrapped_needs_lowering(&w.value, const_enum_names)
        }
        E::Conditional(c) => {
            output_expr_wrapped_needs_lowering(&c.condition, const_enum_names)
                || output_expr_wrapped_needs_lowering(&c.true_case, const_enum_names)
                || c.false_case
                    .as_deref()
                    .is_some_and(|fc| output_expr_wrapped_needs_lowering(fc, const_enum_names))
        }
        E::BinaryOperator(b) => {
            output_expr_wrapped_needs_lowering(&b.lhs, const_enum_names)
                || output_expr_wrapped_needs_lowering(&b.rhs, const_enum_names)
        }
        E::UnaryOperator(u) => output_expr_wrapped_needs_lowering(&u.expr, const_enum_names),
        E::Not(n) => output_expr_wrapped_needs_lowering(&n.condition, const_enum_names),
        E::Parenthesized(p) => output_expr_wrapped_needs_lowering(&p.expr, const_enum_names),
        E::Typeof(t) => output_expr_wrapped_needs_lowering(&t.expr, const_enum_names),
        E::Void(v) => output_expr_wrapped_needs_lowering(&v.expr, const_enum_names),
        E::SpreadElement(s) => output_expr_wrapped_needs_lowering(&s.expression, const_enum_names),
        E::Comma(c) => c
            .parts
            .iter()
            .any(|p| output_expr_wrapped_needs_lowering(p, const_enum_names)),
        E::DynamicImport(d) => match &d.url {
            ngrs_compiler::output::output_ast::DynamicImportUrl::String(_) => false,
            ngrs_compiler::output::output_ast::DynamicImportUrl::Expr(e) => {
                output_expr_wrapped_needs_lowering(e, const_enum_names)
            }
        },
        E::Localized(l) => l
            .expressions
            .iter()
            .any(|e| output_expr_wrapped_needs_lowering(e, const_enum_names)),
        E::TemplateLiteral(t) => t
            .expressions
            .iter()
            .any(|e| output_expr_wrapped_needs_lowering(e, const_enum_names)),
        E::TaggedTemplateLiteral(t) => {
            output_expr_wrapped_needs_lowering(&t.tag, const_enum_names)
                || t.template
                    .expressions
                    .iter()
                    .any(|e| output_expr_wrapped_needs_lowering(e, const_enum_names))
        }
        E::TemplateLiteralElement(_) => false,
    }
}

fn output_stmt_wrapped_needs_lowering(
    stmt: &ngrs_compiler::output::output_ast::Statement,
    const_enum_names: &FxHashSet<&'static str>,
) -> bool {
    use ngrs_compiler::output::output_ast::Statement as S;
    match stmt {
        S::DeclareVar(d) => d
            .value
            .as_ref()
            .is_some_and(|v| output_expr_wrapped_needs_lowering(v, const_enum_names)),
        S::DeclareFunction(f) => f
            .statements
            .iter()
            .any(|s| output_stmt_wrapped_needs_lowering(s, const_enum_names)),
        S::Expression(e) => output_expr_wrapped_needs_lowering(&e.expr, const_enum_names),
        S::Return(r) => output_expr_wrapped_needs_lowering(&r.value, const_enum_names),
        S::If(i) => {
            output_expr_wrapped_needs_lowering(&i.condition, const_enum_names)
                || i.true_case
                    .iter()
                    .any(|s| output_stmt_wrapped_needs_lowering(s, const_enum_names))
                || i.false_case
                    .iter()
                    .any(|s| output_stmt_wrapped_needs_lowering(s, const_enum_names))
        }
    }
}

struct StripOnlyVisitor<'a> {
    class_compilation_map: &'a FxHashMap<P<Node>, Vec<super::api::CompileResult>>,
    class_decorators_to_remove: &'a FxHashMap<P<Node>, Vec<P<Node>>>,
    core_decorators_by_decl: &'a FxHashMap<P<Node>, FxHashSet<P<Node>>>,
    deferrable_imports: &'a FxHashSet<P<Node>>,
    emit_context: P<EmitContext>,
}

impl StripOnlyVisitor<'_> {
    fn strip_member_decorators(&self, node: P<Node>, factory: &NodeFactory) -> P<Node> {
        let mut current = node;
        if is_constructor_declaration(current) {
            let cd = current.as_constructor_declaration();
            if let Some(params_list) = cd.parameters() {
                let updated_params: Vec<P<Node>> = params_list
                    .nodes()
                    .iter()
                    .map(|&param| self.strip_member_decorators(param, factory))
                    .collect();
                current = factory.update_constructor_declaration(
                    current,
                    current.modifiers(),
                    cd.type_parameters(),
                    Some(factory.new_node_list(updated_params)),
                    cd.type_(),
                    None,
                    cd.body(),
                );
            }
        }
        let all_modifiers = current.modifier_nodes();
        if all_modifiers.is_empty() || !all_modifiers.iter().any(|&m| is_decorator(m)) {
            return current;
        }
        let orig = self.emit_context.most_original(Some(node)).unwrap_or(node);
        let Some(core_decorators) = self
            .core_decorators_by_decl
            .get(&node)
            .or_else(|| self.core_decorators_by_decl.get(&orig))
        else {
            return current;
        };
        let mut kept_modifiers = Vec::with_capacity(all_modifiers.len());
        for &m in all_modifiers {
            if is_decorator(m) {
                let orig_m = self.emit_context.most_original(Some(m)).unwrap_or(m);
                if core_decorators.contains(&m) || core_decorators.contains(&orig_m) {
                    continue;
                }
            }
            kept_modifiers.push(m);
        }
        replace_node_modifiers(current, kept_modifiers, factory, self.emit_context)
    }
}

impl Visitor for StripOnlyVisitor<'_> {
    fn visit_class_declaration(
        &mut self,
        node: P<Node>,
        factory: &NodeFactory,
    ) -> VisitListEntryResult {
        let original = self
            .emit_context
            .most_original(Some(node))
            .filter(|&n| tsrs_ast::is_class_declaration(n))
            .unwrap_or(node);
        if !self.class_compilation_map.contains_key(&node)
            && !self.class_compilation_map.contains_key(&original)
        {
            return VisitListEntryResult::unchanged(node);
        }
        let to_remove = self
            .class_decorators_to_remove
            .get(&node)
            .or_else(|| self.class_decorators_to_remove.get(&original))
            .map_or(&[][..], Vec::as_slice);
        let mut updated_modifiers = Vec::new();
        for &m in node.modifier_nodes() {
            if is_decorator(m) {
                let orig_m = self.emit_context.most_original(Some(m)).unwrap_or(m);
                if to_remove.iter().any(|&rem| rem == m || rem == orig_m) {
                    continue;
                }
            }
            updated_modifiers.push(m);
        }
        let stripped_members: Vec<P<Node>> = node
            .members()
            .iter()
            .map(|&member| self.strip_member_decorators(member, factory))
            .collect();
        let cd = node.as_class_declaration();
        let modifiers_list =
            (!updated_modifiers.is_empty()).then(|| factory.new_modifier_list(updated_modifiers));
        let updated_class = factory.update_class_declaration(
            node,
            modifiers_list,
            cd.name(),
            cd.type_parameters(),
            cd.heritage_clauses(),
            factory.new_node_list(stripped_members),
        );
        adjust_stripped_class_source_map_range(
            get_source_file(original).or_else(|| get_source_file(node)),
            original,
            updated_class,
            to_remove,
            self.emit_context,
        );
        VisitListEntryResult::unchanged(updated_class)
    }

    fn visit_other_node(&mut self, node: P<Node>, _factory: &NodeFactory) -> P<Node> {
        if !self.deferrable_imports.is_empty() && is_import_declaration(node) {
            let orig = self.emit_context.most_original(Some(node)).unwrap_or(node);
            if self.deferrable_imports.contains(&node) || self.deferrable_imports.contains(&orig) {
                return self.emit_context.new_not_emitted_statement(node);
            }
        }
        node
    }
}

pub(crate) fn collect_lexical_idents_in_wrapped(
    node: P<Node>,
    parent: Option<P<Node>>,
    out: &mut FxHashSet<String>,
) {
    if tsrs_ast::is_identifier(node) {
        let is_non_lexical = parent.is_some_and(|p| {
            (p.kind() == Kind::PropertyAccessExpression
                && p.as_property_access_expression().name() == node)
                || (p.kind() == Kind::PropertyAssignment
                    && p.as_property_assignment().name() == node)
        });
        if !is_non_lexical {
            out.insert(node.text().to_owned());
        }
    }
    node.for_each_child(&mut |child| {
        collect_lexical_idents_in_wrapped(child, Some(node), out);
        false
    });
}

struct PostLowerIvySpliceVisitor<'a> {
    orig_file: P<SourceFile>,
    class_compilation_map: &'a FxHashMap<P<Node>, Vec<super::api::CompileResult>>,
    import_manager: &'a mut ImportManager,
    used_default_imports: &'a RefCell<Vec<P<Node>>>,
    wrapped_ident_names: &'a RefCell<FxHashSet<String>>,
    emit_context: P<EmitContext>,
}

impl Visitor for PostLowerIvySpliceVisitor<'_> {
    fn visit_class_declaration(
        &mut self,
        node: P<Node>,
        factory: &NodeFactory,
    ) -> VisitListEntryResult {
        let original = self
            .emit_context
            .most_original(Some(node))
            .filter(|&n| tsrs_ast::is_class_declaration(n))
            .unwrap_or(node);
        let Some(compile_results) = self
            .class_compilation_map
            .get(&node)
            .or_else(|| self.class_compilation_map.get(&original))
        else {
            return VisitListEntryResult::unchanged(node);
        };

        let mut after_statements = Vec::new();
        let mut members = node.members().to_vec();

        for field in compile_results {
            let Some(initializer) = field.initializer.as_ref() else {
                continue;
            };
            let used_imports = self.used_default_imports;
            let wrapped_idents = self.wrapped_ident_names;
            let expr_opts = TranslatorOptions {
                record_wrapped_node: Some(Box::new(move |wrapped| {
                    if let Some(import_decl) = get_default_import_declaration(wrapped)
                        .or_else(|| get_alias_import_declaration(wrapped))
                    {
                        used_imports.borrow_mut().push(import_decl);
                    }
                    if let Some(wn) =
                        crate::translator::typescript_ast_factory::unwrap_node_from_wrapped(
                            &wrapped.node,
                        )
                    {
                        collect_lexical_idents_in_wrapped(
                            wn,
                            None,
                            &mut wrapped_idents.borrow_mut(),
                        );
                    }
                })),
                annotate_for_closure_compiler: false,
                emit_context: Some(self.emit_context),
                ..TranslatorOptions::default()
            };
            let expr_node = translate_expression(
                self.orig_file,
                initializer,
                &mut *self.import_manager,
                expr_opts,
            );
            let prop_name = if is_unsafe_object_key(&field.name) {
                factory.new_string_literal(factory.alloc_text(&field.name), TokenFlags::None)
            } else {
                factory.new_identifier(factory.alloc_text(&field.name))
            };
            let property = factory.new_property_declaration(
                Some(factory.new_modifier_list(vec![factory.new_modifier(Kind::StaticKeyword)])),
                prop_name,
                None,
                None,
                Some(expr_node),
            );
            for stmt in &field.statements {
                let stmt_opts = TranslatorOptions {
                    record_wrapped_node: Some(Box::new(move |wrapped| {
                        if let Some(import_decl) = get_default_import_declaration(wrapped)
                            .or_else(|| get_alias_import_declaration(wrapped))
                        {
                            used_imports.borrow_mut().push(import_decl);
                        }
                        if let Some(wn) =
                            crate::translator::typescript_ast_factory::unwrap_node_from_wrapped(
                                &wrapped.node,
                            )
                        {
                            collect_lexical_idents_in_wrapped(
                                wn,
                                None,
                                &mut wrapped_idents.borrow_mut(),
                            );
                        }
                    })),
                    annotate_for_closure_compiler: false,
                    emit_context: Some(self.emit_context),
                    ..TranslatorOptions::default()
                };
                let stmt_node = translate_statement(
                    self.orig_file,
                    stmt,
                    &mut *self.import_manager,
                    stmt_opts,
                );
                mark_synthetic_ivy_statement_no_sourcemap(stmt_node, self.emit_context);
                after_statements.push(stmt_node);
            }
            members.push(property);
        }

        let cd = node.as_class_declaration();
        let updated_class = factory.update_class_declaration(
            node,
            node.modifiers(),
            cd.name(),
            cd.type_parameters(),
            cd.heritage_clauses(),
            factory.new_node_list(members),
        );
        self.emit_context
            .add_emit_flags(updated_class, EmitFlags::NoTokenTrailingSourceMaps);
        VisitListEntryResult::with_after(updated_class, after_statements)
    }
}

#[inline]
fn mark_synthetic_ivy_statement_no_sourcemap(stmt_node: P<Node>, emit_ctx: P<EmitContext>) {
    emit_ctx.add_emit_flags(
        stmt_node,
        EmitFlags::NoSourceMap | EmitFlags::NoNestedSourceMaps | EmitFlags::NoTokenSourceMaps,
    );
}

fn adjust_stripped_class_source_map_range(
    orig_file: Option<P<SourceFile>>,
    orig_class: P<Node>,
    updated_class: P<Node>,
    removed_decorators: &[P<Node>],
    emit_ctx: P<EmitContext>,
) {
    emit_ctx.add_emit_flags(updated_class, EmitFlags::NoTokenTrailingSourceMaps);
    if removed_decorators.is_empty() {
        return;
    }
    let (Some(cls_start), Some(cls_end)) = (
        orig_class.pos().source_offset(),
        orig_class.end().source_offset(),
    ) else {
        return;
    };
    let max_dec_end = removed_decorators
        .iter()
        .filter_map(|d| d.end().source_offset())
        .max()
        .unwrap_or(cls_start);
    if max_dec_end <= cls_start || max_dec_end >= cls_end {
        return;
    }
    let mut new_start = max_dec_end as usize;
    if let Some(sf) = orig_file {
        let bytes = sf.text().as_bytes();
        let limit = (cls_end as usize).min(bytes.len());
        while new_start < limit && bytes[new_start].is_ascii_whitespace() {
            new_start += 1;
        }
    }
    if let Ok(start_u32) = u32::try_from(new_start)
        && start_u32 < cls_end
    {
        emit_ctx.set_source_map_range(updated_class, TextRange::new(start_u32, cls_end));
    }
}

impl PreparedIvyTransform {
    /// Compiles any deferred [`super::api::PreparedComponentPrecompile`]s on the current worker
    /// thread right before AST translation so `ConstantPool` and `R3CompiledExpression` stay
    /// thread-local and L1-cache-hot, and resolves deferred `verified_signal_calls`.
    pub fn materialize_streaming_components(&mut self) {
        if self.verified_signal_calls.is_none() {
            self.verified_signal_calls = Some(
                super::implicit_signal_debug_name_transform::try_collect_verified_angular_signal_calls_parallel(
                    self.file,
                )
                .unwrap_or_default(),
            );
        }
        if self.streaming_components.is_empty() {
            return;
        }
        use ngrs_compiler::render3::view::compiler::compile_component_from_metadata;
        use ngrs_compiler::render3::view::template::make_binding_parser;

        let streamed = std::mem::take(&mut self.streaming_components);
        for (class_node, mut prep) in streamed {
            let shell = prep
                .streaming_shell
                .take()
                .expect("streaming_shell present");
            let (fac, class_metadata_stmt, debug_info_stmt, input_transform_fields, deferrable_imports) =
                match shell {
                    super::api::StreamingComponentShell::Eager {
                        fac,
                        class_metadata_stmt,
                        debug_info_stmt,
                        input_transform_fields,
                        deferrable_imports,
                    } => (
                        fac,
                        class_metadata_stmt,
                        debug_info_stmt,
                        input_transform_fields,
                        deferrable_imports,
                    ),
                    super::api::StreamingComponentShell::Deferred {
                        mut class_metadata,
                        class_debug_info,
                        input_transform_fields,
                        deferrable_imports,
                    } => {
                        let fac = crate::annotations::common::compile_ng_factory_def_field(
                            &crate::annotations::component::to_factory_metadata(
                                &prep.meta.directive,
                                ngrs_compiler::render3::FactoryTarget::Component,
                            ),
                        );
                        if let (Some(cm), Some(def_deps)) =
                            (&mut class_metadata, &prep.per_component_deferred_deps)
                        {
                            crate::annotations::component::handler::remove_deferrable_types_from_class_metadata(
                                cm, def_deps,
                            );
                        }
                        let class_metadata_stmt = class_metadata.as_ref().map(|cm| {
                            ngrs_compiler::render3::r3_class_metadata_compiler::compile_component_class_metadata(
                                cm,
                                prep.per_component_deferred_deps.as_deref(),
                            )
                            .to_stmt()
                        });
                        let debug_info_stmt = class_debug_info
                            .as_ref()
                            .map(|di| ngrs_compiler::render3::compile_class_debug_info(di).to_stmt());
                        (
                            fac,
                            class_metadata_stmt,
                            debug_info_stmt,
                            input_transform_fields,
                            deferrable_imports,
                        )
                    }
                };
            let mut binding_parser = make_binding_parser();
            let def = compile_component_from_metadata(
                &prep.meta,
                &mut self.constant_pool,
                &mut binding_parser,
            );
            let results = crate::annotations::common::compile_results(
                fac,
                def,
                class_metadata_stmt,
                "ɵcmp",
                Some(input_transform_fields),
                deferrable_imports,
                debug_info_stmt,
                None,
            );
            self.class_compilation_map.insert(class_node, results);
        }
    }

    /// Returns `true` when all `ConstantPool` and `CompileResult` Output AST expressions contain
    /// pure ES2022+ JavaScript `WrappedNodeExpr`s, allowing TypeScript type erasure + ES transforms
    /// to run on the small user `.ts` AST BEFORE splicing synthetic Ivy declarations.
    pub fn can_defer_ivy_splice_after_type_erase(
        &self,
        const_enum_names: &FxHashSet<&'static str>,
    ) -> bool {
        if self.class_compilation_map.is_empty()
            || self.is_closure_compiler_enabled
            || self.target < ScriptTarget::ES2022
        {
            return false;
        }
        if self
            .constant_pool
            .statements
            .iter()
            .any(|s| output_stmt_wrapped_needs_lowering(s, const_enum_names))
        {
            return false;
        }
        for results in self.class_compilation_map.values() {
            for res in results {
                if res
                    .initializer
                    .as_ref()
                    .is_some_and(|e| output_expr_wrapped_needs_lowering(e, const_enum_names))
                {
                    return false;
                }
                if res
                    .statements
                    .iter()
                    .any(|s| output_stmt_wrapped_needs_lowering(s, const_enum_names))
                {
                    return false;
                }
            }
        }
        true
    }

    /// Runs `signal_metadata_transform_preverified`, strips Angular class/member decorators, and
    /// drops `deferrable_imports` on `self.file` WITHOUT translating or splicing synthetic Ivy fields.
    pub fn strip_decorators_and_signals_only(&self, ctx: P<EmitContext>) -> P<SourceFile> {
        let empty_signals = FxHashSet::default();
        let verified_signals = self
            .verified_signal_calls
            .as_ref()
            .unwrap_or(&empty_signals);
        let pre_signal_sf =
            super::implicit_signal_debug_name_transform::signal_metadata_transform_preverified(
                self.file,
                verified_signals,
                Some(ctx),
            );
        let mut visitor = StripOnlyVisitor {
            class_compilation_map: &self.class_compilation_map,
            class_decorators_to_remove: &self.class_decorators_to_remove,
            core_decorators_by_decl: &self.core_decorators_by_decl,
            deferrable_imports: &self.deferrable_imports,
            emit_context: ctx,
        };
        let mut sf =
            visit_with_emit_context(pre_signal_sf.as_node(), &mut visitor, ctx).as_source_file_p();
        if !self.deferrable_imports.is_empty() {
            let factory = ctx.factory.as_node_factory();
            let orig_len = sf.statements().nodes().len();
            let kept_stmts: Vec<P<Node>> = sf
                .statements()
                .nodes()
                .iter()
                .copied()
                .filter(|&stmt| !tsrs_ast::is_not_emitted_statement(stmt))
                .collect();
            if kept_stmts.len() != orig_len {
                sf = factory
                    .update_source_file(
                        sf.as_node(),
                        factory.new_node_list(kept_stmts),
                        sf.end_of_file_token,
                    )
                    .as_source_file_p();
            }
        }
        sf
    }

    /// Translates and splices `ConstantPool`, `static ɵfac` / `static ɵcmp`, `ɵsetClassMetadata`,
    /// and namespace imports directly onto an already-type-erased JavaScript `SourceFile`, also
    /// returning the exact set of user lexical identifier names referenced via `WrappedNodeExpr`s.
    pub fn splice_ivy_into_lowered_js(
        self,
        lowered_sf: P<SourceFile>,
        ctx: P<EmitContext>,
    ) -> (P<SourceFile>, Vec<P<Node>>, FxHashSet<String>) {
        let factory = ctx.factory.as_node_factory().clone();
        let im_config = preset_import_manager_force_namespace_imports();
        let mut import_manager = ImportManager::with_factory(im_config, factory);
        let used_default_imports: RefCell<Vec<P<Node>>> = RefCell::new(Vec::new());
        let wrapped_ident_names: RefCell<FxHashSet<String>> =
            RefCell::new(FxHashSet::default());

        let mut splice_visitor = PostLowerIvySpliceVisitor {
            orig_file: self.file,
            class_compilation_map: &self.class_compilation_map,
            import_manager: &mut import_manager,
            used_default_imports: &used_default_imports,
            wrapped_ident_names: &wrapped_ident_names,
            emit_context: ctx,
        };
        let mut sf =
            visit_with_emit_context(lowered_sf.as_node(), &mut splice_visitor, ctx).as_source_file_p();

        let mut constants = Vec::with_capacity(self.constant_pool.statements.len());
        for stmt in &self.constant_pool.statements {
            let used_ref = &used_default_imports;
            let wrapped_ref = &wrapped_ident_names;
            let const_opts = TranslatorOptions {
                record_wrapped_node: Some(Box::new(move |wrapped| {
                    if let Some(import_decl) = get_default_import_declaration(wrapped) {
                        used_ref.borrow_mut().push(import_decl);
                    }
                    if let Some(wn) =
                        crate::translator::typescript_ast_factory::unwrap_node_from_wrapped(
                            &wrapped.node,
                        )
                    {
                        collect_lexical_idents_in_wrapped(
                            wn,
                            None,
                            &mut wrapped_ref.borrow_mut(),
                        );
                    }
                })),
                downlevel_tagged_templates: false,
                downlevel_variable_declarations: false,
                annotate_for_closure_compiler: false,
                emit_context: Some(ctx),
            };
            constants.push(translate_statement(
                self.file,
                stmt,
                &mut import_manager,
                const_opts,
            ));
        }

        for module_name in &self.extra_side_effect_imports {
            import_manager.add_side_effect_import(sf, module_name);
        }

        let mut referenced_aliases = ReferencedAliasDeclarations::new();
        sf = import_manager.transform_ts_file_with_aliases(
            sf,
            &constants,
            &mut referenced_aliases,
            Some(ctx),
        );

        (
            sf,
            used_default_imports.into_inner(),
            wrapped_ident_names.into_inner(),
        )
    }
}

/// Erases TypeScript type annotations and lowers TypeScript runtime syntax (parameter properties,
/// enums, namespaces, unused decorator-only imports) from an Ivy-transformed `SourceFile` and
/// emits clean JavaScript text via `tsrs_transformers` + `tsrs_printer`.
pub fn emit_ivy_js(
    transformed_sf: P<SourceFile>,
    compiler_options: Option<P<CompilerOptions>>,
    emit_context: Option<P<EmitContext>>,
) -> String {
    let ctx = emit_context.unwrap_or_else(default_translator_emit_context);
    let opts = compiler_options.unwrap_or_else(|| {
        P::new(CompilerOptions {
            target: ScriptTarget::ES2022,
            module: ModuleKind::ES_NEXT,
            ..CompilerOptions::default()
        })
    });

    let reference_resolver = ReferenceResolverRef::Plain(tsrs_binder::new_reference_resolver(
        opts,
        tsrs_binder::ReferenceResolverHooks::<()>::default(),
    ));

    let tx_opts = TransformOptions {
        context: ctx,
        compiler_options: opts,
        resolver: reference_resolver,
        emit_resolver: None,
        get_emit_module_format_of_file: Rc::new(|_| ModuleKind::ES_NEXT),
        content_mapper_extension_rewrites: Vec::new(),
        content_mapper_extension_for_file_name: None,
        use_case_sensitive_file_names: true,
    };

    let mut js_sf = transformed_sf;
    if let Some(legacy_decorators) = tstransforms::new_legacy_decorators_transformer(&tx_opts) {
        js_sf = legacy_decorators.transform_source_file(js_sf);
    }
    if let Some(type_eraser) = tstransforms::new_type_eraser_transformer(&tx_opts) {
        js_sf = type_eraser.transform_source_file(js_sf);
    }
    if let Some(runtime_syntax) = tstransforms::new_runtime_syntax_transformer(&tx_opts) {
        js_sf = runtime_syntax.transform_source_file(js_sf);
    }
    if opts.target != ScriptTarget::default()
        && opts.target < ScriptTarget::ES2022
        && let Some(es_tx) = tsrs_transformers::estransforms::get_es_transformer(&tx_opts)
    {
        js_sf = es_tx.transform_source_file(js_sf);
    }

    js_sf = elide_unused_named_imports(js_sf, ctx);

    propagate_tracked_synthetic_comments(js_sf.as_node(), ctx);
    let printer_opts = PrinterOptions {
        never_ascii_escape: true,
        terminate_unterminated_literals: true,
        target: opts.target,
        ..PrinterOptions::default()
    };
    let mut printer = new_printer(printer_opts, PrintHandlers::default(), Some(ctx));
    let printed = printer.emit_source_file(js_sf);
    clear_tracked_synthetic_comments();
    crate::translator::typescript_ast_factory::apply_raw_template_overrides(printed)
}

type SyntheticCommentRecord = (Kind, String, bool);

thread_local! {
    static TRACKED_SYNTHETIC_COMMENTS: RefCell<FxHashMap<P<Node>, Vec<SyntheticCommentRecord>>> =
        RefCell::new(FxHashMap::default());
}

/// Attaches a synthetic leading comment to `node` on `ctx` and tracks it so downstream `tsrs`
/// class-field lowering (`PropertyDeclaration` -> `ExpressionStatement`) preserves `JSDoc` comments
/// (`tsrs_printer`'s `EmitNode::copy_from` does not copy `leading_comments` across `set_original`).
pub(crate) fn add_tracked_synthetic_leading_comment(
    ctx: P<EmitContext>,
    node: P<Node>,
    kind: Kind,
    text: &str,
    has_trailing_new_line: bool,
) {
    crate::translator::typescript_ast_factory::record_synthetic_leading_comment(
        node,
        kind,
        text,
        has_trailing_new_line,
    );
    ctx.add_synthetic_leading_comment(node, kind, text, has_trailing_new_line);
    TRACKED_SYNTHETIC_COMMENTS.with(|cell| {
        cell.borrow_mut()
            .entry(node)
            .or_default()
            .push((kind, text.to_owned(), has_trailing_new_line));
    });
}

fn propagate_tracked_synthetic_comments(node: P<Node>, ctx: P<EmitContext>) {
    let is_empty = TRACKED_SYNTHETIC_COMMENTS.with(|cell| cell.borrow().is_empty());
    if is_empty {
        return;
    }
    propagate_tracked_synthetic_comments_rec(node, ctx);
}

fn propagate_tracked_synthetic_comments_rec(node: P<Node>, ctx: P<EmitContext>) {
    if matches!(node.kind(), Kind::PropertyDeclaration | Kind::ExpressionStatement) {
        let matched = TRACKED_SYNTHETIC_COMMENTS.with(|cell| {
            let map = cell.borrow();
            if map.contains_key(&node) {
                return None;
            }
            let mut cur = ctx.original(node);
            while let Some(orig) = cur {
                if let Some(records) = map.get(&orig) {
                    return Some(records.clone());
                }
                cur = ctx.original(orig);
            }
            None
        });
        if let Some(records) = matched {
            for (kind, text, has_trailing_new_line) in records {
                ctx.add_synthetic_leading_comment(node, kind, &text, has_trailing_new_line);
            }
        }
    }
    node.for_each_child(&mut |child| {
        propagate_tracked_synthetic_comments_rec(child, ctx);
        false
    });
}

pub(crate) fn clear_tracked_synthetic_comments() {
    TRACKED_SYNTHETIC_COMMENTS.with(|cell| cell.borrow_mut().clear());
}

/// Runs the complete TypeScript 7 (`tsrs_transformers`) JS emit pipeline (`metadata` ->
/// `type_eraser` -> `import_elision` -> `runtime_syntax` -> `legacy_decorators` ->
/// `estransforms` -> `use_strict` -> `moduletransforms` -> `const_enum_inlining`) against
/// `transformed_sf` backed by `program`'s `EmitResolver`, returning the printed JavaScript text.
pub fn emit_transformed_js_with_program(
    program: &'static tsrs_compiler::Program,
    transformed_sf: P<SourceFile>,
    emit_context: P<EmitContext>,
) -> String {
    let options = program.options();
    let js_sf = {
        let mut checker_handle = program.get_type_checker(&tsrs_compiler::Context::default());
        let checker: &mut tsrs_checker::Checker = &mut checker_handle;
        let emit_resolver = checker.new_emit_resolver(emit_context);
        let checker_slot = P::new(tsrs_checker::CheckerSlot::default());
        let resolver = tsrs_transformers::Resolver::new(emit_resolver, checker_slot);

        checker_slot.lend(checker, || {
            let import_elision_enabled = !options.verbatim_module_syntax.is_true()
                && !tsrs_ast::is_in_js_file(Some(transformed_sf.as_node()));
            let reference_resolver = if import_elision_enabled
                || !options.get_isolated_modules()
                || options.emit_decorator_metadata.is_true()
            {
                ReferenceResolverRef::Emit(resolver)
            } else {
                ReferenceResolverRef::Plain(tsrs_binder::new_reference_resolver(
                    options,
                    tsrs_binder::ReferenceResolverHooks::<()>::default(),
                ))
            };

            let tx_opts = TransformOptions {
                context: emit_context,
                compiler_options: options,
                resolver: reference_resolver,
                emit_resolver: Some(resolver),
                get_emit_module_format_of_file: Rc::new(move |file| {
                    let orig_file = emit_context
                        .most_original(Some(file.as_node()))
                        .map_or(file, |n| n.as_source_file_p());
                    program.get_emit_module_format_of_file(orig_file)
                }),
                content_mapper_extension_rewrites:
                    tsrs_tsoptions::outputpaths::OutputPathsHost::content_mapper_extension_rewrites(
                        program,
                    ),
                content_mapper_extension_for_file_name: Some(Rc::new(move |file_name| {
                    program.content_mapper_extension_for_file_name(file_name)
                })),
                use_case_sensitive_file_names: program.use_case_sensitive_file_names(),
            };

            let mut tx: Vec<P<tsrs_transformers::Transformer>> = Vec::new();
            if options.emit_decorator_metadata.is_true() {
                tx.extend(tstransforms::new_metadata_transformer(&tx_opts));
            }
            tx.extend(tstransforms::new_type_eraser_transformer(&tx_opts));
            if import_elision_enabled {
                tx.extend(tstransforms::new_import_elision_transformer(&tx_opts));
            }
            tx.extend(tstransforms::new_runtime_syntax_transformer(&tx_opts));
            if options.experimental_decorators.is_true() {
                tx.extend(tstransforms::new_legacy_decorators_transformer(&tx_opts));
            }
            if let Some(es_tx) = tsrs_transformers::estransforms::get_es_transformer(&tx_opts) {
                tx.push(es_tx);
            }
            tx.extend(tsrs_transformers::estransforms::new_use_strict_transformer(&tx_opts));
            let module_tx = match options.get_emit_module_kind() {
                ModuleKind::PRESERVE => {
                    tsrs_transformers::moduletransforms::new_es_module_transformer(&tx_opts)
                }
                ModuleKind::ES_NEXT
                | ModuleKind::ES2022
                | ModuleKind::ES2020
                | ModuleKind::ES2015
                | ModuleKind::NODE20
                | ModuleKind::NODE18
                | ModuleKind::NODE16
                | ModuleKind::NODE_NEXT
                | ModuleKind::COMMON_JS => {
                    tsrs_transformers::moduletransforms::new_implied_module_transformer(&tx_opts)
                }
                _ => tsrs_transformers::moduletransforms::new_common_js_module_transformer(&tx_opts),
            };
            tx.extend(module_tx);
            if !options.get_isolated_modules() {
                tx.extend(tsrs_transformers::inliners::new_const_enum_inlining_transformer(
                    &tx_opts,
                ));
            }

            let mut current = transformed_sf;
            for transformer in tx {
                current = transformer.transform_source_file(current);
            }
            current
        })
    };

    propagate_tracked_synthetic_comments(js_sf.as_node(), emit_context);
    let printer_opts = PrinterOptions {
        never_ascii_escape: true,
        terminate_unterminated_literals: true,
        target: options.target,
        ..PrinterOptions::default()
    };
    let mut printer = new_printer(printer_opts, PrintHandlers::default(), Some(emit_context));
    let printed = printer.emit_source_file(js_sf);
    clear_tracked_synthetic_comments();
    crate::translator::typescript_ast_factory::apply_raw_template_overrides(printed)
}

/// Transforms a `.d.ts` `SourceFile` with [`DtsTransformRegistry`] (`IvyDeclarationDtsTransform`)
/// and prints the resulting `.d.ts` text via `tsrs_printer`.
pub fn emit_ivy_dts(
    dts_sf: P<SourceFile>,
    dts_transforms: &DtsTransformRegistry,
    reflector: &dyn ReflectionHost,
    ref_emitter: &ReferenceEmitter<'_>,
    import_rewriter: Option<Box<dyn ImportRewriter>>,
    emit_context: Option<P<EmitContext>>,
) -> String {
    let ctx = emit_context.unwrap_or_else(default_translator_emit_context);
    let transformed = transform_dts_source_file(
        dts_sf,
        dts_transforms,
        reflector,
        ref_emitter,
        import_rewriter,
        Some(ctx),
    );
    print_source_file(transformed, Some(ctx))
}

/// Collects all identifier strings referenced outside `ImportDeclaration`s in `sf` and strips
/// unreferenced named import specifiers (such as `@Component`, `@Directive`, `@Injectable`,
/// `@Input` after Angular decorator removal) while keeping namespace, default, and side-effect
/// imports intact.
fn elide_unused_named_imports(sf: P<SourceFile>, ctx: P<EmitContext>) -> P<SourceFile> {
    let mut used_identifiers: FxHashSet<&str> = FxHashSet::default();
    for &stmt in sf.statements().nodes() {
        if is_import_declaration(stmt) || tsrs_ast::is_not_emitted_statement(stmt) {
            continue;
        }
        collect_identifiers_in_subtree(stmt, &mut used_identifiers);
    }

    let factory = ctx.factory.as_node_factory();
    let mut changed = false;
    let mut new_stmts = Vec::with_capacity(sf.statements().nodes().len());

    for &stmt in sf.statements().nodes() {
        if !is_import_declaration(stmt) {
            new_stmts.push(stmt);
            continue;
        }
        let id = stmt.as_import_declaration();
        let Some(clause) = id.import_clause() else {
            // Side-effect import `import 'foo';` — always preserve.
            new_stmts.push(stmt);
            continue;
        };
        let ic = clause.as_import_clause();
        if ic.phase_modifier() == Kind::TypeKeyword {
            changed = true;
            continue;
        }
        let default_name = ic.name().filter(|&n| used_identifiers.contains(n.text()));
        if ic.name().is_some() && default_name.is_none() {
            changed = true;
        }

        let mut new_named_bindings = ic.named_bindings();
        if let Some(bindings) = ic.named_bindings() {
            if tsrs_ast::is_named_imports(bindings) {
                let elems = bindings.as_named_imports().elements().nodes();
                let kept: Vec<P<Node>> = elems
                    .iter()
                    .copied()
                    .filter(|&spec| {
                        let es = spec.as_import_specifier();
                        !es.is_type_only() && used_identifiers.contains(es.name().text())
                    })
                    .collect();
                if kept.len() != elems.len() {
                    changed = true;
                    new_named_bindings = (!kept.is_empty())
                        .then(|| factory.new_named_imports(factory.new_node_list(kept)));
                }
            } else if tsrs_ast::is_namespace_import(bindings) {
                let ns_name = bindings.as_namespace_import().name().text();
                if !used_identifiers.contains(ns_name) {
                    changed = true;
                    new_named_bindings = None;
                }
            }
        }

        if default_name.is_none() && new_named_bindings.is_none() {
            changed = true;
            continue;
        }

        if default_name != ic.name() || new_named_bindings != ic.named_bindings() {
            let updated_clause =
                factory.update_import_clause(clause, Kind::Unknown, default_name, new_named_bindings);
            new_stmts.push(factory.update_import_declaration(
                stmt,
                id.modifiers(),
                Some(updated_clause),
                id.module_specifier(),
                id.attributes(),
            ));
        } else {
            new_stmts.push(stmt);
        }
    }

    if !changed {
        return sf;
    }

    factory
        .update_source_file(
            sf.as_node(),
            factory.new_node_list(new_stmts),
            sf.end_of_file_token,
        )
        .as_source_file_p()
}

fn collect_identifiers_in_subtree(node: P<Node>, out: &mut FxHashSet<&str>) {
    if tsrs_ast::is_not_emitted_statement(node) {
        return;
    }
    if tsrs_ast::is_identifier(node) {
        out.insert(node.text());
    }
    node.for_each_child(&mut |child| {
        collect_identifiers_in_subtree(child, out);
        false
    });
}

fn is_from_angular_core(decorator: &Decorator) -> bool {
    decorator
        .import
        .as_ref()
        .is_some_and(|imp| imp.from == "@angular/core")
}

fn replace_node_modifiers(
    node: P<Node>,
    modifiers_vec: Vec<P<Node>>,
    factory: &NodeFactory,
    ctx: P<EmitContext>,
) -> P<Node> {
    let modifiers = (!modifiers_vec.is_empty()).then(|| factory.new_modifier_list(modifiers_vec));
    let updated = match node.kind() {
        Kind::PropertyDeclaration => {
            let pd = node.as_property_declaration();
            factory.update_property_declaration(
                node,
                modifiers,
                pd.name(),
                pd.postfix_token(),
                pd.type_(),
                pd.initializer(),
            )
        }
        Kind::MethodDeclaration => {
            let md = node.as_method_declaration();
            factory.update_method_declaration(
                node,
                modifiers,
                md.asterisk_token(),
                md.name(),
                md.postfix_token(),
                md.type_parameters(),
                md.parameters(),
                md.type_(),
                None,
                md.body(),
            )
        }
        Kind::GetAccessor => {
            let ga = node.as_get_accessor_declaration();
            factory.update_get_accessor_declaration(
                node,
                modifiers,
                ga.name(),
                ga.type_parameters(),
                ga.parameters(),
                ga.type_(),
                None,
                ga.body(),
            )
        }
        Kind::SetAccessor => {
            let sa = node.as_set_accessor_declaration();
            factory.update_set_accessor_declaration(
                node,
                modifiers,
                sa.name(),
                sa.type_parameters(),
                sa.parameters(),
                sa.type_(),
                None,
                sa.body(),
            )
        }
        Kind::Parameter => {
            let pd = node.as_parameter_declaration();
            factory.update_parameter_declaration(
                node,
                modifiers,
                pd.dot_dot_dot_token(),
                pd.name(),
                pd.question_token(),
                pd.type_(),
                pd.initializer(),
            )
        }
        Kind::Constructor => {
            let cd = node.as_constructor_declaration();
            factory.update_constructor_declaration(
                node,
                modifiers,
                cd.type_parameters(),
                cd.parameters(),
                cd.type_(),
                None,
                cd.body(),
            )
        }
        _ => return node,
    };
    if updated != node {
        ctx.set_original_ex(updated, node, true);
    }
    updated
}
