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
use tsrs_core::{CompilerOptions, ModuleKind, P, ScriptTarget};
use tsrs_printer::{
    EmitContext, PrintHandlers, PrinterOptions, SynthesizedComment, new_printer,
};
use tsrs_transformers::{ReferenceResolverRef, TransformOptions, tstransforms};

use crate::imports::{
    DefaultImportTracker, ImportRewriter, LocalCompilationExtraImportsTracker, ReferenceEmitter,
    ReferencedAliasDeclarations, get_default_import_declaration,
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
    deferrable_imports: &'a FxHashSet<P<Node>>,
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
                    if let Some(import_decl) = get_default_import_declaration(wrapped) {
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
                        if let Some(import_decl) = get_default_import_declaration(wrapped) {
                            used_imports.borrow_mut().push(import_decl);
                        }
                    })),
                    annotate_for_closure_compiler: self.is_closure_compiler_enabled,
                    emit_context: Some(self.emit_context),
                    ..TranslatorOptions::default()
                };
                after_statements.push(translate_statement(
                    source_file,
                    stmt,
                    &mut *self.import_manager,
                    stmt_opts,
                ));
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

        VisitListEntryResult::with_after(updated_class, after_statements)
    }

    fn visit_other_node(&mut self, node: P<Node>, _factory: &NodeFactory) -> P<Node> {
        if is_import_declaration(node) {
            let orig = self.emit_context.most_original(Some(node)).unwrap_or(node);
            if self.deferrable_imports.contains(&node) || self.deferrable_imports.contains(&orig) {
                return self.emit_context.new_not_emitted_statement(node);
            }
        }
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
        deferrable_imports: &deferrable_imports,
        ref_emitter: options.ref_emitter,
        enable_type_reification: options.enable_type_reification,
        emit_context: ctx,
    };
    let mut sf = visit_with_emit_context(file.as_node(), &mut transformation_visitor, ctx)
        .as_source_file_p();

    // Filter out any top-level `NotEmittedStatement` placeholders produced for elided deferrable imports.
    if !deferrable_imports.is_empty() {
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

    // Translate `ConstantPool` statements.
    let downlevel_translated = options.target == ScriptTarget::ES5;
    let mut constants = Vec::with_capacity(constant_pool.statements.len());
    for stmt in &constant_pool.statements {
        let used_ref = &used_default_imports;
        let const_opts = TranslatorOptions {
            record_wrapped_node: Some(Box::new(move |wrapped| {
                if let Some(import_decl) = get_default_import_declaration(wrapped) {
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
    pub deferrable_imports: FxHashSet<P<Node>>,
    pub class_decorators_to_remove: FxHashMap<P<Node>, Vec<P<Node>>>,
    pub core_decorators_by_decl: FxHashMap<P<Node>, FxHashSet<P<Node>>>,
    pub verified_signal_calls: FxHashSet<P<Node>>,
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
    let mut constant_pool =
        precomputed_constant_pool.unwrap_or_else(|| ConstantPool::new(is_closure_compiler_enabled));
    let mut class_compilation_map = FxHashMap::default();
    let mut deferrable_imports = FxHashSet::default();
    let mut class_decorators_to_remove = FxHashMap::default();
    let mut core_decorators_by_decl = FxHashMap::default();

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
                collect_core_decorators_of_decl(member, reflector, is_core, core_decorators_by_decl);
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

    let verified_signal_calls =
        super::implicit_signal_debug_name_transform::collect_verified_angular_signal_calls(
            file, reflector,
        );

    let extra_side_effect_imports = local_extra_imports_tracker
        .map(|tracker| tracker.get_imports_for_file(file))
        .unwrap_or_default();

    PreparedIvyTransform {
        file,
        constant_pool,
        class_compilation_map,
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
    deferrable_imports: &'a FxHashSet<P<Node>>,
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
                    if let Some(import_decl) = get_default_import_declaration(wrapped) {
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
                        if let Some(import_decl) = get_default_import_declaration(wrapped) {
                            used_imports.borrow_mut().push(import_decl);
                        }
                    })),
                    annotate_for_closure_compiler: self.is_closure_compiler_enabled,
                    emit_context: Some(self.emit_context),
                    ..TranslatorOptions::default()
                };
                after_statements.push(translate_statement(
                    source_file,
                    stmt,
                    &mut *self.import_manager,
                    stmt_opts,
                ));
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

        VisitListEntryResult::with_after(updated_class, after_statements)
    }

    fn visit_other_node(&mut self, node: P<Node>, _factory: &NodeFactory) -> P<Node> {
        if is_import_declaration(node) {
            let orig = self.emit_context.most_original(Some(node)).unwrap_or(node);
            if self.deferrable_imports.contains(&node) || self.deferrable_imports.contains(&orig) {
                return self.emit_context.new_not_emitted_statement(node);
            }
        }
        node
    }
}

/// Executes Output-AST -> `tsrs_ast` translation, decorator stripping, `ConstantPool` insertion,
/// `ImportManager` splicing, and `signal_metadata_transform_preverified` on a worker thread,
/// returning `(transformed_sf, used_default_imports)`.
pub fn execute_prepared_ivy_source_file_transform(
    prepared: PreparedIvyTransform,
    ctx: P<EmitContext>,
) -> (P<SourceFile>, Vec<P<Node>>) {
    let PreparedIvyTransform {
        file,
        constant_pool,
        class_compilation_map,
        deferrable_imports,
        class_decorators_to_remove,
        core_decorators_by_decl,
        verified_signal_calls,
        extra_side_effect_imports,
        is_closure_compiler_enabled,
        is_core: _,
        target,
    } = prepared;

    if class_compilation_map.is_empty() && deferrable_imports.is_empty() {
        let out = super::implicit_signal_debug_name_transform::signal_metadata_transform_preverified(
            file,
            &verified_signal_calls,
            Some(ctx),
        );
        return (out, Vec::new());
    }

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
        deferrable_imports: &deferrable_imports,
        emit_context: ctx,
    };
    let mut sf = visit_with_emit_context(file.as_node(), &mut transformation_visitor, ctx)
        .as_source_file_p();

    if !deferrable_imports.is_empty() {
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

    let downlevel_translated = target == ScriptTarget::ES5;
    let mut constants = Vec::with_capacity(constant_pool.statements.len());
    for stmt in &constant_pool.statements {
        let used_ref = &used_default_imports;
        let const_opts = TranslatorOptions {
            record_wrapped_node: Some(Box::new(move |wrapped| {
                if let Some(import_decl) = get_default_import_declaration(wrapped) {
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

    sf = super::implicit_signal_debug_name_transform::signal_metadata_transform_preverified(
        sf,
        &verified_signal_calls,
        Some(ctx),
    );

    (sf, used_default_imports.into_inner())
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
