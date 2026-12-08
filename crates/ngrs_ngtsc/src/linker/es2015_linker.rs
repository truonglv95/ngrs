//! High-level ES2015 / ESM / TypeScript file-level linker pipeline (`link_file`,
//! `LinkerPluginOptions`, `LinkFileResult`, `Es2015LinkerPlugin`, `create_es2015_linker_plugin`,
//! `default_linker_plugin`).
//!
//! 1:1 port of:
//! - `@angular/compiler-cli/linker/babel/src/es2015_linker_plugin.ts`
//! - `@angular/compiler-cli/linker/babel/src/babel_plugin.ts`
//! - `@angular/compiler-cli/linker/babel/src/linker_plugin_options.ts`

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use indexmap::IndexSet;
use rustc_hash::FxHashMap;
use tsrs_ast::{
    Kind, Node, NodeFactory, SourceFile, SourceFileParseOptions, TokenFlags, is_call_expression,
    is_element_access_expression, is_function_declaration, is_function_expression, is_identifier,
    is_import_declaration, is_named_imports, is_property_access_expression, is_spread_element,
    is_string_literal,
};
use tsrs_core::tspath::ComparePathsOptions;
use tsrs_core::{P, ScriptKind, ScriptTarget};
use tsrs_parser::parse_source_file;
use tsrs_printer::{
    EmitContext, PrintHandlers, PrinterOptions, SourceMapSource, new_emit_context, new_printer,
    new_text_writer,
};
use tsrs_sourcemap::new_generator;

use super::ast::TypeScriptAstHost;
use super::fatal_linker_error::{FatalLinkerError, LinkerError};
use super::file_linker::declaration_scope::{
    ConstantScopePath, SourceType, TsrsDeclarationScope, is_source_file_es_module,
};
use super::file_linker::file_linker::{ConstantStatementsEntry, FileLinker};
use super::file_linker::linker_environment::LinkerEnvironment;
use super::file_linker::linker_options::{
    PartialLinkerOptions, UnknownDeclarationVersionHandling,
};
use super::file_linker::partial_linkers::{
    DECLARATION_FUNCTIONS, LinkerRange, PartialLinkerSelector,
};
use crate::file_system::{AbsoluteFsPath, OsFileSystem, ReadonlyFileSystem};
use crate::logging::{ConsoleLogger, LogLevel, Logger};
use crate::sourcemaps::{
    MapAndPath, RawSourceMap, SpliceMapRegion, SynthSpliceSeg, compute_start_of_line_positions,
    decode_vlq_mappings, merge_immediate_and_upstream_map_to_json,
    merge_spliced_upstream_map_to_json,
};
use crate::translator::typescript_ast_factory::{
    ExternalSourceMapSource, TypeScriptAstFactory, apply_raw_template_overrides,
    apply_raw_template_overrides_list, clear_recorded_synthetic_comments,
    take_raw_template_overrides,
};
use crate::util::typescript::{line_and_character_of_position, node_start};

/// Configuration options for the ES2015 file linker plugin (`link_file` /
/// [`create_es2015_linker_plugin`]).
///
/// Mirrors `LinkerPluginOptions` in
/// `@angular/compiler-cli/linker/babel/src/linker_plugin_options.ts`.
#[derive(Clone)]
pub struct LinkerPluginOptions {
    /// File system used to resolve paths and load upstream source maps / external templates.
    pub file_system: Arc<dyn ReadonlyFileSystem>,
    /// Logger used to report linker warnings (such as unknown declaration version warnings).
    pub logger: Arc<dyn Logger>,
    /// Whether to load upstream source maps and generate an output [`RawSourceMap`] (default:
    /// `true`).
    pub source_mapping: Option<bool>,
    /// Whether to emit JIT scope metadata inline on `NgModule` definitions (default: `false`).
    pub linker_jit_mode: Option<bool>,
    /// How to handle unsupported `minVersion` values on partial declarations (default: `Error`).
    pub unknown_declaration_version_handling: Option<UnknownDeclarationVersionHandling>,
    /// How to detect whether the input file is an ES module (`Unambiguous` by default).
    pub source_type: SourceType,
    /// Optional explicit working directory used when resolving relative `filename` inputs.
    pub cwd: Option<String>,
    /// Whether to emit `/** @pureOrBreakMyCode */` Closure Compiler comments instead of
    /// `/*@__PURE__*/` (default: `false`).
    pub annotate_for_closure_compiler: bool,
    /// When `true` (or when `@angular/core` is already imported for `ɵɵngDeclare*` named bindings
    /// while `ngImport` is an unbound identifier), emits `import * as <ngImport> from '@angular/core';`.
    pub ensure_core_import: bool,
    /// When `true` (used for production bundler linking in `@ngrs/vite` / `@ngrs/build`), elides
    /// top-level `ɵsetClassMetadata` / `ɵsetClassDebugInfo` dev-mode IIFEs and wraps top-level
    /// Angular `ɵ*` classes in `/*@__PURE__*/ (() => { class X { ... } return X; })()` so bundlers
    /// (Rolldown / Rollup / esbuild) tree-shake unused framework classes cleanly.
    pub optimize_for_bundling: bool,
    /// Optional explicit override for Angular 22+ `%NS%` CSS variable namespacing. When `None`,
    /// auto-detected from the workspace's installed `@angular/platform-browser` version (`false` on
    /// Angular `<= 21`).
    pub enable_css_var_namespacing: Option<bool>,
}

impl Default for LinkerPluginOptions {
    fn default() -> Self {
        Self::with_defaults(PartialLinkerOptions::default())
    }
}

impl LinkerPluginOptions {
    /// Creates [`LinkerPluginOptions`] with an explicit `file_system` and `logger`.
    pub fn new(file_system: Arc<dyn ReadonlyFileSystem>, logger: Arc<dyn Logger>) -> Self {
        Self {
            file_system,
            logger,
            source_mapping: None,
            linker_jit_mode: None,
            unknown_declaration_version_handling: None,
            source_type: SourceType::Unambiguous,
            cwd: None,
            annotate_for_closure_compiler: false,
            ensure_core_import: false,
            optimize_for_bundling: false,
            enable_css_var_namespacing: None,
        }
    }

    /// Creates [`LinkerPluginOptions`] backed by [`OsFileSystem`] and [`ConsoleLogger`] at
    /// [`LogLevel::Info`], mirroring `defaultLinkerPlugin` in `babel_plugin.ts`.
    pub fn with_defaults(options: PartialLinkerOptions) -> Self {
        Self {
            file_system: Arc::new(OsFileSystem::new()),
            logger: Arc::new(ConsoleLogger::new(LogLevel::Info)),
            source_mapping: options.source_mapping,
            linker_jit_mode: options.linker_jit_mode,
            unknown_declaration_version_handling: options.unknown_declaration_version_handling,
            source_type: SourceType::Unambiguous,
            cwd: None,
            annotate_for_closure_compiler: false,
            ensure_core_import: false,
            optimize_for_bundling: false,
            enable_css_var_namespacing: options.enable_css_var_namespacing,
        }
    }

    #[must_use]
    pub const fn with_source_mapping(mut self, enabled: bool) -> Self {
        self.source_mapping = Some(enabled);
        self
    }

    #[must_use]
    pub const fn with_linker_jit_mode(mut self, jit_mode: bool) -> Self {
        self.linker_jit_mode = Some(jit_mode);
        self
    }

    #[must_use]
    pub const fn with_unknown_declaration_version_handling(
        mut self,
        handling: UnknownDeclarationVersionHandling,
    ) -> Self {
        self.unknown_declaration_version_handling = Some(handling);
        self
    }

    #[must_use]
    pub const fn with_source_type(mut self, source_type: SourceType) -> Self {
        self.source_type = source_type;
        self
    }

    #[must_use]
    pub fn with_cwd(mut self, cwd: impl Into<String>) -> Self {
        self.cwd = Some(cwd.into());
        self
    }

    #[must_use]
    pub const fn with_ensure_core_import(mut self, ensure: bool) -> Self {
        self.ensure_core_import = ensure;
        self
    }

    #[must_use]
    pub const fn with_optimize_for_bundling(mut self, optimize: bool) -> Self {
        self.optimize_for_bundling = optimize;
        self
    }

    #[must_use]
    pub const fn with_css_var_namespacing(mut self, enable: bool) -> Self {
        self.enable_css_var_namespacing = Some(enable);
        self
    }

    /// Extracts [`PartialLinkerOptions`] from this plugin configuration.
    #[inline]
    pub const fn partial_linker_options(&self) -> PartialLinkerOptions {
        PartialLinkerOptions {
            source_mapping: self.source_mapping,
            linker_jit_mode: self.linker_jit_mode,
            unknown_declaration_version_handling: self.unknown_declaration_version_handling,
            enable_css_var_namespacing: self.enable_css_var_namespacing,
            enable_dom_only: None,
        }
    }
}

/// Output produced by [`link_file`] / [`Es2015LinkerPlugin::link_file`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkFileResult {
    /// Transformed JavaScript/ESM/TypeScript source code.
    pub code: String,
    /// Generated (and upstream-flattened, when applicable) Source Map v3, when `source_mapping` is
    /// enabled and at least one declaration was linked.
    pub map: Option<RawSourceMap>,
    /// `true` if at least one `ɵɵngDeclare*` partial declaration call was linked in the file.
    pub has_linked_declarations: bool,
}

/// Output produced by [`link_file_to_json`], returning the flattened Source Map v3 directly as a
/// compact JSON string (avoiding redundant `RawSourceMap` deserialization/re-serialization across
/// N-API and CLI boundaries).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkFileJsonResult {
    /// Transformed JavaScript/ESM/TypeScript source code.
    pub code: String,
    /// Serialized Source Map v3 JSON string, when `source_mapping` is enabled and declarations
    /// were linked.
    pub map_json: Option<String>,
    /// `true` if at least one `ɵɵngDeclare*` partial declaration call was linked in the file.
    pub has_linked_declarations: bool,
}

/// Reusable ES2015/ESM file-linker plugin instance.
///
/// Mirrors the plugin created by `createEs2015LinkerPlugin` in
/// `@angular/compiler-cli/linker/babel/src/es2015_linker_plugin.ts`.
#[derive(Clone)]
pub struct Es2015LinkerPlugin {
    options: LinkerPluginOptions,
}

impl Es2015LinkerPlugin {
    /// Creates a new [`Es2015LinkerPlugin`] with `options`.
    pub fn new(options: LinkerPluginOptions) -> Self {
        Self { options }
    }

    /// Borrows the plugin options.
    #[inline]
    pub const fn options(&self) -> &LinkerPluginOptions {
        &self.options
    }

    /// Links all `ɵɵngDeclare*` partial declarations in `code` for `filename`.
    pub fn link_file(&self, filename: &str, code: &str) -> Result<LinkFileResult, LinkerError> {
        link_file(filename, code, &self.options)
    }
}

/// Creates an [`Es2015LinkerPlugin`] from `options`.
///
/// Mirrors `createEs2015LinkerPlugin` in `es2015_linker_plugin.ts`.
pub fn create_es2015_linker_plugin(options: LinkerPluginOptions) -> Es2015LinkerPlugin {
    Es2015LinkerPlugin::new(options)
}

/// Creates an [`Es2015LinkerPlugin`] using [`OsFileSystem`] and [`ConsoleLogger`].
///
/// Mirrors `defaultLinkerPlugin` in `babel_plugin.ts`.
pub fn default_linker_plugin(options: PartialLinkerOptions) -> Es2015LinkerPlugin {
    Es2015LinkerPlugin::new(LinkerPluginOptions::with_defaults(options))
}

/// Observer invoked for every `CallExpression` with a static callee name before checking
/// [`FileLinker::is_partial_declaration`].
pub type IsPartialDeclarationObserver<'a> = Box<dyn FnMut(&str) + 'a>;

/// Custom override for [`FileLinker::link_partial_declaration`] used in plugin pipeline tests.
pub type LinkPartialDeclarationOverride<'a> =
    Box<dyn FnMut(&str, &[P<Node>], P<EmitContext>) -> Result<P<Node>, LinkerError> + 'a>;

/// Factory constructing a custom partial-linker version map for [`FileLinker`].
pub type CustomLinkerMapBuilder<'a> = Box<
    dyn FnOnce(
            &LinkerEnvironment,
            &AbsoluteFsPath,
            &str,
        ) -> indexmap::IndexMap<String, Vec<LinkerRange<P<Node>>>>
        + 'a,
>;

/// Additional AST pass run after partial declarations and constant pool statements are emitted.
pub type PostLinkerAstPass<'a> = Box<dyn FnMut(P<SourceFile>, P<EmitContext>) -> P<SourceFile> + 'a>;

/// Optional instrumentation and customization hooks for [`link_file_with_hooks`].
#[derive(Default)]
pub struct Es2015LinkerHooks<'a> {
    /// Observer notified of each `CallExpression` callee name inspected by the plugin.
    pub on_is_partial_declaration: Option<IsPartialDeclarationObserver<'a>>,
    /// Optional replacement override called instead of [`FileLinker::link_partial_declaration`].
    pub link_partial_declaration_override: Option<LinkPartialDeclarationOverride<'a>>,
    /// Optional custom linker map builder passed to [`FileLinker::with_selector`].
    pub custom_linker_map: Option<CustomLinkerMapBuilder<'a>>,
    /// Additional AST passes executed after linking and constant statement insertion.
    pub post_passes: Vec<PostLinkerAstPass<'a>>,
}

impl<'a> Es2015LinkerHooks<'a> {
    /// Creates an empty set of [`Es2015LinkerHooks`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers an observer invoked on every inspected `CallExpression` callee name.
    #[must_use]
    pub fn with_is_partial_declaration_observer(mut self, f: impl FnMut(&str) + 'a) -> Self {
        self.on_is_partial_declaration = Some(Box::new(f));
        self
    }

    /// Overrides [`FileLinker::link_partial_declaration`] with `f`.
    #[must_use]
    pub fn with_link_override(
        mut self,
        f: impl FnMut(&str, &[P<Node>], P<EmitContext>) -> Result<P<Node>, LinkerError> + 'a,
    ) -> Self {
        self.link_partial_declaration_override = Some(Box::new(f));
        self
    }

    /// Supplies a custom partial-linker map builder for [`FileLinker`].
    #[must_use]
    pub fn with_custom_linker_map(
        mut self,
        f: impl FnOnce(
            &LinkerEnvironment,
            &AbsoluteFsPath,
            &str,
        ) -> indexmap::IndexMap<String, Vec<LinkerRange<P<Node>>>>
        + 'a,
    ) -> Self {
        self.custom_linker_map = Some(Box::new(f));
        self
    }

    /// Appends a post-link AST transformation pass (mirroring subsequent Babel plugins in a single
    /// `transformSync` pipeline).
    #[must_use]
    pub fn with_post_pass(
        mut self,
        f: impl FnMut(P<SourceFile>, P<EmitContext>) -> P<SourceFile> + 'a,
    ) -> Self {
        self.post_passes.push(Box::new(f));
        self
    }
}

/// Parses `code` as JS/MJS/TS with `tsrs_parser`, visits all `CallExpression` nodes to link
/// `ɵɵngDeclare*` partial declarations via [`FileLinker`], inserts shared `ConstantPool`
/// statements into module/function scopes, emits any missing `@angular/core` namespace imports
/// when required, and prints clean JS output (plus an optional [`RawSourceMap`] when
/// `source_mapping` is enabled).
pub fn link_file(
    filename: &str,
    code: &str,
    options: &LinkerPluginOptions,
) -> Result<LinkFileResult, LinkerError> {
    link_file_with_hooks(filename, code, options, Es2015LinkerHooks::default())
}

/// Links `code` and returns the flattened Source Map v3 directly as a serialized JSON string
/// without intermediate [`RawSourceMap`] materialization on the fast path.
pub fn link_file_to_json(
    filename: &str,
    code: &str,
    options: &LinkerPluginOptions,
) -> Result<LinkFileJsonResult, LinkerError> {
    let (out_code, map_opt, map_json_opt, has_linked) =
        link_file_internal(filename, code, options, Es2015LinkerHooks::default(), false)?;
    let final_json = map_json_opt.or_else(|| map_opt.map(|m| m.to_json()));
    Ok(LinkFileJsonResult {
        code: out_code,
        map_json: final_json,
        has_linked_declarations: has_linked,
    })
}

/// Variant of [`link_file`] accepting [`Es2015LinkerHooks`] for observing call visitation,
/// supplying custom partial linkers, or chaining post-linker AST passes.
pub fn link_file_with_hooks(
    filename: &str,
    code: &str,
    options: &LinkerPluginOptions,
    hooks: Es2015LinkerHooks<'_>,
) -> Result<LinkFileResult, LinkerError> {
    let (out_code, map_opt, map_json_opt, has_linked) =
        link_file_internal(filename, code, options, hooks, true)?;
    let final_map =
        map_opt.or_else(|| map_json_opt.and_then(|j| RawSourceMap::from_json(&j).ok()));
    Ok(LinkFileResult {
        code: out_code,
        map: final_map,
        has_linked_declarations: has_linked,
    })
}

#[derive(Clone)]
struct RecordedCallSplice {
    start_byte: usize,
    end_byte: usize,
    replacement: P<Node>,
    is_stmt_expr: bool,
}

fn link_file_internal(
    filename: &str,
    code: &str,
    options: &LinkerPluginOptions,
    mut hooks: Es2015LinkerHooks<'_>,
    want_parsed_map: bool,
) -> Result<(String, Option<RawSourceMap>, Option<String>, bool), LinkerError> {
    if filename.trim().is_empty() {
        return Err(LinkerError::message(
            "No filename (nor filenameRelative) provided by Babel. This is required for the linking of partially compiled directives and components.",
        ));
    }

    let _ = take_raw_template_overrides();
    clear_recorded_synthetic_comments();

    let has_any_hooks = hooks.on_is_partial_declaration.is_some()
        || hooks.link_partial_declaration_override.is_some()
        || hooks.custom_linker_map.is_some()
        || !hooks.post_passes.is_empty();
    let can_prune_subtrees = !has_any_hooks;
    let can_record_splices = !has_any_hooks && !options.optimize_for_bundling;

    // Route all parsed `.mjs`/`.js` AST nodes, synthesized Ivy `ɵɵdefine*` expressions, and
    // `EmitContext` allocations into a per-file scratch region so linking `node_modules` packages
    // returns 100% of AST arena memory immediately when `link_file` finishes.
    let scratch_region =
        (!has_any_hooks).then(|| tsrs_core::arena::Region::new_scratch(64 << 10));
    let _scratch_guard = scratch_region
        .as_ref()
        .map(tsrs_core::arena::Region::enter_scratch);

    let source_url = match &options.cwd {
        Some(cwd) => options.file_system.resolve(&[cwd.as_str(), filename]),
        None => options.file_system.resolve(&[filename]),
    };

    let script_kind = infer_script_kind(source_url.as_str());
    let parse_opts = SourceFileParseOptions {
        file_name: source_url.as_str().to_owned(),
        path: tsrs_core::tspath::Path::new(source_url.as_str()),
        ..SourceFileParseOptions::default()
    };
    let sf = parse_source_file(parse_opts, code, script_kind);

    let emit_context = new_emit_context();
    let ast_factory = Rc::new(RefCell::new(
        TypeScriptAstFactory::with_emit_context(options.annotate_for_closure_compiler, emit_context)
            .with_record_source_maps(options.source_mapping.unwrap_or(true)),
    ));
    let ast_host = Rc::new(TypeScriptAstHost::with_source_text(code));

    let mut partial_opts = options.partial_linker_options();
    if partial_opts.enable_css_var_namespacing.is_none() {
        partial_opts.enable_css_var_namespacing = Some(
            crate::perform_compile::detect_css_var_namespacing_for_path(
                &source_url,
                &*options.file_system,
            ),
        );
    }
    if partial_opts.enable_dom_only.is_none() {
        partial_opts.enable_dom_only = Some(
            crate::perform_compile::detect_dom_only_support_for_path(
                &source_url,
                &*options.file_system,
            ),
        );
    }

    let linker_env = LinkerEnvironment::create(
        Arc::clone(&options.file_system),
        Arc::clone(&options.logger),
        ast_host,
        Rc::clone(&ast_factory),
        partial_opts,
    )
    .with_context_file(sf);

    let source_mapping_enabled = linker_env.options.source_mapping;
    let mut file_linker = if let Some(builder) = hooks.custom_linker_map.take() {
        let custom_map = builder(&linker_env, &source_url, code);
        let selector = PartialLinkerSelector::new(
            custom_map,
            Arc::clone(&linker_env.logger),
            linker_env.options.unknown_declaration_version_handling,
        );
        FileLinker::with_selector(linker_env, selector)
    } else {
        FileLinker::new(linker_env, &source_url, code)
    };

    let file_has_named_core_declare_import = has_named_core_declare_import(sf);
    let is_es_module = is_source_file_es_module(sf, options.source_type);

    // Pre-order transformation of `CallExpression` nodes matching Babel's visitor:
    // - When a `CallExpression` is a `ɵɵngDeclare*` partial declaration, replace it with the
    //   linked definition expression WITHOUT visiting its inner arguments or the newly synthesized
    //   replacement subtree.
    // - When a `CallExpression` is NOT a partial declaration, recursively transform its children.
    let mut missing_core_namespaces: IndexSet<String> = IndexSet::new();
    let mut linked_count = 0usize;
    let mut first_error: Option<LinkerError> = None;
    let mut recorded_splices: Vec<RecordedCallSplice> = Vec::new();

    let transformed_sf = transform_partial_calls(
        sf,
        code,
        emit_context,
        options.source_type,
        is_es_module,
        options.ensure_core_import || file_has_named_core_declare_import,
        can_prune_subtrees,
        can_record_splices,
        &mut file_linker,
        &mut hooks.on_is_partial_declaration,
        &mut hooks.link_partial_declaration_override,
        &mut missing_core_namespaces,
        &mut linked_count,
        &mut first_error,
        &mut recorded_splices,
    );

    if let Some(err) = first_error {
        return Err(err);
    }

    if linked_count == 0 && hooks.post_passes.is_empty() {
        if options.optimize_for_bundling {
            let is_safe_angular_pkg = source_url.as_str().contains("/node_modules/@angular/");
            let erased_sf = erase_types_for_linker_emit(sf, emit_context);
            let (optimized_sf, pure_annotated_stmts) =
                optimize_linked_sf_for_bundling(erased_sf, emit_context, is_safe_angular_pkg);
            if optimized_sf != erased_sf {
                if !source_mapping_enabled
                    && !has_any_hooks
                    && let Some(spliced_opt_js) = emit_spliced_bundling_statements(
                        optimized_sf,
                        sf,
                        code,
                        emit_context,
                        &pure_annotated_stmts,
                    )
                {
                    return Ok((spliced_opt_js, None, None, true));
                }
                let (printed_code, generated_map, generated_map_json) = emit_linked_output(
                    optimized_sf,
                    sf,
                    &source_url,
                    emit_context,
                    source_mapping_enabled,
                    want_parsed_map,
                    &*options.file_system,
                    file_linker.environment().source_file_loader.as_deref(),
                    FxHashMap::default(),
                );
                return Ok((printed_code, generated_map, generated_map_json, true));
            }
        }
        return Ok((code.to_owned(), None, None, false));
    }

    let constant_entries = file_linker.get_constant_statements()?;

    let external_sources: FxHashMap<P<Node>, P<ExternalSourceMapSource>> = ast_factory
        .borrow()
        .external_source_ranges()
        .iter()
        .filter(|(_, r)| r.url() != source_url.as_str())
        .map(|(&node, r)| {
            (
                node,
                P::new(ExternalSourceMapSource::new(
                    r.url().to_owned(),
                    r.content().to_owned(),
                )),
            )
        })
        .collect();

    // Surgical Span-Splicer Fast Path: when no custom hooks or `optimize_for_bundling` rewrites are
    // active and no external `.html` template source files are referenced, print ONLY the linked
    // replacement expressions + shared `ConstantPool` statements and `memcpy` the untouched ~96%
    // of `.mjs` code & `.mjs.map` segments directly!
    if can_record_splices && external_sources.is_empty() && recorded_splices.len() == linked_count {
        if !source_mapping_enabled {
            if let Some(spliced_js) = emit_spliced_js_only(
                code,
                sf,
                emit_context,
                &constant_entries,
                &missing_core_namespaces,
                &recorded_splices,
            ) {
                return Ok((spliced_js, None, None, true));
            }
        } else if let Some(loader) = file_linker.environment().source_file_loader.as_deref()
            && let Some((map_path, upstream_map_json)) =
                loader.try_load_external_or_implied_map_json(&source_url, code)
            && let Some((spliced_js, merged_map_json)) = emit_spliced_js_and_merged_map(
                code,
                sf,
                &source_url,
                &map_path,
                &upstream_map_json,
                emit_context,
                &*options.file_system,
                &constant_entries,
                &missing_core_namespaces,
                &recorded_splices,
            )
        {
            let parsed_opt = if want_parsed_map {
                RawSourceMap::from_json(&merged_map_json).ok()
            } else {
                None
            };
            return Ok((spliced_js, parsed_opt, Some(merged_map_json), true));
        }
    }

    let mut final_sf = insert_all_constant_statements(transformed_sf, emit_context, constant_entries);

    if !missing_core_namespaces.is_empty() {
        final_sf = prepend_missing_core_namespace_imports(
            final_sf,
            emit_context,
            &missing_core_namespaces,
        );
    }

    for pass in &mut hooks.post_passes {
        final_sf = pass(final_sf, emit_context);
    }

    final_sf = erase_types_for_linker_emit(final_sf, emit_context);

    if options.optimize_for_bundling {
        let is_safe_angular_pkg = source_url.as_str().contains("/node_modules/@angular/");
        let (opt_sf, annotated) =
            optimize_linked_sf_for_bundling(final_sf, emit_context, is_safe_angular_pkg);
        final_sf = opt_sf;
        if !source_mapping_enabled
            && !has_any_hooks
            && external_sources.is_empty()
            && let Some(spliced_opt_js) = emit_spliced_bundling_statements(
                final_sf,
                sf,
                code,
                emit_context,
                &annotated,
            )
        {
            return Ok((spliced_opt_js, None, None, linked_count > 0));
        }
    }

    let (printed_code, generated_map, generated_map_json) = emit_linked_output(
        final_sf,
        sf,
        &source_url,
        emit_context,
        source_mapping_enabled,
        want_parsed_map,
        &*options.file_system,
        file_linker.environment().source_file_loader.as_deref(),
        external_sources,
    );

    Ok((printed_code, generated_map, generated_map_json, linked_count > 0))
}

fn infer_script_kind(path: &str) -> ScriptKind {
    let Some(ext) = std::path::Path::new(path).extension() else {
        return ScriptKind::JS;
    };
    if ext.eq_ignore_ascii_case("ts")
        || ext.eq_ignore_ascii_case("mts")
        || ext.eq_ignore_ascii_case("cts")
    {
        ScriptKind::TS
    } else if ext.eq_ignore_ascii_case("tsx") {
        ScriptKind::TSX
    } else if ext.eq_ignore_ascii_case("jsx") {
        ScriptKind::JSX
    } else {
        ScriptKind::JS
    }
}

fn get_callee_name(call: P<Node>) -> Option<String> {
    let callee = call.as_call_expression().expression();
    if is_identifier(callee) {
        Some(callee.text().to_owned())
    } else if is_property_access_expression(callee) {
        let name = callee.as_property_access_expression().name();
        is_identifier(name).then(|| name.text().to_owned())
    } else if is_element_access_expression(callee) {
        let arg = callee.as_element_access_expression().argument_expression();
        is_string_literal(arg).then(|| arg.text().to_owned())
    } else {
        None
    }
}

fn is_expression_argument_slice(args: &[P<Node>]) -> bool {
    args.iter().all(|&arg| !is_spread_element(arg))
}

fn has_named_core_declare_import(sf: P<SourceFile>) -> bool {
    for &stmt in sf.statements().nodes() {
        if !is_import_declaration(stmt) {
            continue;
        }
        let id = stmt.as_import_declaration();
        let spec = id.module_specifier();
        if !is_string_literal(spec) || spec.text() != "@angular/core" {
            continue;
        }
        if let Some(clause) = id.import_clause()
            && let Some(bindings) = clause.as_import_clause().named_bindings()
            && is_named_imports(bindings)
        {
            for &elem in bindings.as_named_imports().elements().nodes() {
                let es = elem.as_import_specifier();
                let imported = es
                    .property_name()
                    .map_or_else(|| es.name().text(), |p| p.text());
                if DECLARATION_FUNCTIONS.contains(&imported) {
                    return true;
                }
            }
        }
    }
    false
}

fn extract_ng_import_identifier(arg0: P<Node>) -> Option<String> {
    if !tsrs_ast::is_object_literal_expression(arg0) {
        return None;
    }
    for &prop in arg0.as_object_literal_expression().properties().nodes() {
        if tsrs_ast::is_property_assignment(prop) {
            let pa = prop.as_property_assignment();
            let key = pa.name();
            if (is_identifier(key) || is_string_literal(key))
                && key.text() == "ngImport"
                && is_identifier(pa.initializer())
            {
                return Some(pa.initializer().text().to_owned());
            }
        } else if tsrs_ast::is_shorthand_property_assignment(prop) {
            let ident = prop.as_shorthand_property_assignment().name();
            if ident.text() == "ngImport" {
                return Some("ngImport".to_owned());
            }
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn transform_partial_calls<'h>(
    sf: P<SourceFile>,
    code: &str,
    emit_context: P<EmitContext>,
    source_type: SourceType,
    is_es_module: bool,
    allow_auto_core_import: bool,
    can_prune_subtrees: bool,
    can_record_splices: bool,
    file_linker: &mut FileLinker<ConstantScopePath>,
    on_is_partial: &mut Option<IsPartialDeclarationObserver<'h>>,
    link_override: &mut Option<LinkPartialDeclarationOverride<'h>>,
    missing_core_namespaces: &mut IndexSet<String>,
    linked_count: &mut usize,
    first_error: &mut Option<LinkerError>,
    recorded_splices: &mut Vec<RecordedCallSplice>,
) -> P<SourceFile> {
    struct CallTransformState<'a, 'h> {
        sf: P<SourceFile>,
        code: &'a str,
        emit_context: P<EmitContext>,
        source_type: SourceType,
        is_es_module: bool,
        allow_auto_core_import: bool,
        can_prune_subtrees: bool,
        can_record_splices: bool,
        file_linker: &'a mut FileLinker<ConstantScopePath>,
        on_is_partial: &'a mut Option<IsPartialDeclarationObserver<'h>>,
        link_override: &'a mut Option<LinkPartialDeclarationOverride<'h>>,
        missing_core_namespaces: &'a mut IndexSet<String>,
        linked_count: &'a mut usize,
        first_error: &'a mut Option<LinkerError>,
        recorded_splices: &'a mut Vec<RecordedCallSplice>,
    }

    // SAFETY: `state_static` is strictly scoped to this synchronous visitor walk and dropped
    // before returning from `transform_partial_calls`.
    let state = CallTransformState {
        sf,
        code,
        emit_context,
        source_type,
        is_es_module,
        allow_auto_core_import,
        can_prune_subtrees,
        can_record_splices,
        file_linker,
        on_is_partial,
        link_override,
        missing_core_namespaces,
        linked_count,
        first_error,
        recorded_splices,
    };
    let state_static: Rc<RefCell<CallTransformState<'static, 'static>>> =
        Rc::new(RefCell::new(unsafe {
            std::mem::transmute::<CallTransformState<'_, '_>, CallTransformState<'static, 'static>>(
                state,
            )
        }));

    let cb_state = Rc::clone(&state_static);
    let visit_fn: tsrs_ast::VisitFn = Rc::new(move |ts_visitor, current| {
        {
            let st_ref = cb_state.borrow();
            if st_ref.first_error.is_some() {
                return Some(current);
            }
            if st_ref.can_prune_subtrees
                && current.kind() != Kind::SourceFile
                && let (Some(pos), Some(end)) =
                    (current.pos().source_offset(), current.end().source_offset())
                && let Some(slice) = st_ref.code.get(pos as usize..end as usize)
                && !slice.contains("ngDeclare")
            {
                return Some(current);
            }
        }

        if is_call_expression(current) {
            let orig_call = cb_state
                .borrow()
                .emit_context
                .most_original(Some(current))
                .unwrap_or(current);

            if let Some(callee_name) = get_callee_name(orig_call) {
                let args: Vec<P<Node>> = orig_call.as_call_expression().arguments().nodes().to_vec();
                let should_link = {
                    let mut st = cb_state.borrow_mut();
                    if let Some(obs) = st.on_is_partial.as_mut() {
                        obs(&callee_name);
                    }
                    st.file_linker.is_partial_declaration(&callee_name)
                        && is_expression_argument_slice(&args)
                };

                if should_link {
                    let mut st = cb_state.borrow_mut();
                    let emit_ctx = st.emit_context;
                    let link_res = if let Some(override_fn) = st.link_override.as_mut() {
                        override_fn(&callee_name, &args, emit_ctx)
                    } else {
                        let decl_scope = TsrsDeclarationScope::from_node(orig_call, st.source_type);

                        // If `ensure_core_import` (or named `ɵɵngDeclare*` import from `@angular/core`)
                        // is active in an ES module and `ngImport` is an unbound identifier, record it
                        // so `import * as <ident> from '@angular/core';` is emitted and top-level
                        // `Program` constant scope can be shared.
                        let use_program_fallback = if st.allow_auto_core_import
                            && st.is_es_module
                            && args.len() == 1
                            && let Some(ident_name) = extract_ng_import_identifier(args[0])
                            && tsrs_ast::is_identifier(args[0].as_object_literal_expression().properties().nodes().iter().find_map(|&p| {
                                if tsrs_ast::is_property_assignment(p) && p.as_property_assignment().name().text() == "ngImport" {
                                    Some(p.as_property_assignment().initializer())
                                } else {
                                    None
                                }
                            }).unwrap_or(orig_call))
                        {
                            use super::file_linker::declaration_scope::DeclarationScope as _;
                            let probe_ident = st
                                .emit_context
                                .factory
                                .as_node_factory()
                                .new_identifier(st.emit_context.factory.as_node_factory().alloc_text(&ident_name));
                            if decl_scope.get_constant_scope_ref(probe_ident).is_none() {
                                st.missing_core_namespaces.insert(ident_name);
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        };

                        if use_program_fallback {
                            let prog_scope = ProgramFallbackScope(st.sf.as_node());
                            st.file_linker
                                .link_partial_declaration(&callee_name, &args, &prog_scope)
                        } else {
                            st.file_linker
                                .link_partial_declaration(&callee_name, &args, &decl_scope)
                        }
                    };

                    match link_res {
                        Ok(replacement) => {
                            *st.linked_count += 1;
                            if st.can_record_splices
                                && let (Some(start), Some(end)) =
                                    (node_start(orig_call, Some(st.sf)), orig_call.end().source_offset())
                            {
                                let is_stmt_expr = orig_call.parent().is_some_and(|p| {
                                    p.kind() == Kind::ExpressionStatement
                                        && p.as_expression_statement().expression() == orig_call
                                });
                                st.recorded_splices.push(RecordedCallSplice {
                                    start_byte: start as usize,
                                    end_byte: end as usize,
                                    replacement,
                                    is_stmt_expr,
                                });
                            }
                            // Do NOT recurse into `replacement` or `args` (skips nested
                            // declarations inside metadata and skips newly synthesized calls).
                            return Some(replacement);
                        }
                        Err(err) => {
                            let framed = format_code_frame_error(st.sf, orig_call, err);
                            *st.first_error = Some(framed);
                            return Some(current);
                        }
                    }
                }
            }
        }

        ts_visitor.visit_each_child(Some(current))
    });

    let mut node_visitor = emit_context.new_node_visitor(visit_fn);
    let visited = node_visitor
        .visit_node(Some(sf.as_node()))
        .expect("SourceFile visit returns a node")
        .as_source_file_p();
    drop(node_visitor);
    drop(state_static);
    visited
}

struct ProgramFallbackScope(P<Node>);

impl super::file_linker::declaration_scope::DeclarationScope<ConstantScopePath, P<Node>>
    for ProgramFallbackScope
{
    fn get_constant_scope_ref(&self, _expression: P<Node>) -> Option<ConstantScopePath> {
        Some(ConstantScopePath::Program(self.0))
    }
}

fn format_code_frame_error(
    sf: P<SourceFile>,
    call_node: P<Node>,
    err: LinkerError,
) -> LinkerError {
    let target_node = match &err {
        LinkerError::Fatal(fatal) => fatal.node.unwrap_or(call_node),
        LinkerError::Error(_) => call_node,
    };

    let file_name = if sf.file_name().is_empty() {
        "(unknown file)"
    } else {
        sf.file_name()
    };

    let location_suffix = if let Some(start) = node_start(target_node, Some(sf)) {
        let (line, col) = line_and_character_of_position(&sf, start);
        let snippet = build_line_frame(sf.text(), line, col as usize);
        format!(" ({}:{}){}", line + 1, col + 1, snippet)
    } else {
        String::new()
    };

    let full_msg = format!("{file_name}: {}{location_suffix}", err.as_str());
    match err {
        LinkerError::Fatal(fatal) => {
            LinkerError::Fatal(FatalLinkerError::new(fatal.node, full_msg))
        }
        LinkerError::Error(_) => LinkerError::Error(full_msg),
    }
}

fn build_line_frame(source: &str, zero_based_line: usize, zero_based_col: usize) -> String {
    let Some(line_text) = source.split('\n').nth(zero_based_line) else {
        return String::new();
    };
    let clean_line = line_text.trim_end_matches('\r');
    let line_num = zero_based_line + 1;
    let gutter_width = line_num.to_string().len();
    let caret_pad = " ".repeat(zero_based_col.min(clean_line.len()));
    let blank_gutter = " ".repeat(gutter_width);
    format!("\n> {line_num} | {clean_line}\n  {blank_gutter} | {caret_pad}^")
}

fn insert_all_constant_statements(
    mut sf: P<SourceFile>,
    emit_context: P<EmitContext>,
    entries: Vec<ConstantStatementsEntry<ConstantScopePath>>,
) -> P<SourceFile> {
    let mut program_stmts: Vec<P<Node>> = Vec::new();
    let mut fn_stmts: FxHashMap<P<Node>, Vec<P<Node>>> = FxHashMap::default();

    for entry in entries {
        if entry.statements.is_empty() {
            continue;
        }
        match entry.constant_scope {
            ConstantScopePath::Program(_) => {
                program_stmts.extend(entry.statements);
            }
            ConstantScopePath::Function(fn_node) => {
                fn_stmts
                    .entry(fn_node)
                    .or_default()
                    .extend(entry.statements);
            }
        }
    }

    if !fn_stmts.is_empty() {
        sf = insert_into_functions(sf, emit_context, &fn_stmts);
    }

    if !program_stmts.is_empty() {
        sf = insert_into_program(sf, emit_context.factory.as_node_factory(), program_stmts);
    }

    sf
}

/// Inserts `statements` at the top of `sf`, right below the first contiguous group of
/// `ImportDeclaration` statements (matching `insertIntoProgram` in `es2015_linker_plugin.ts`).
fn insert_into_program(
    sf: P<SourceFile>,
    factory: &NodeFactory,
    statements: Vec<P<Node>>,
) -> P<SourceFile> {
    let existing = sf.statements().nodes();
    let insert_before_idx = existing
        .iter()
        .position(|&stmt| !is_import_declaration(stmt));

    let mut updated = Vec::with_capacity(existing.len() + statements.len());
    match insert_before_idx {
        None => {
            // Matches Babel: `if (insertBeforeIndex === -1) program.unshiftContainer('body', statements);`
            updated.extend(statements);
            updated.extend_from_slice(existing);
        }
        Some(idx) => {
            updated.extend_from_slice(&existing[..idx]);
            updated.extend(statements);
            updated.extend_from_slice(&existing[idx..]);
        }
    }

    factory
        .update_source_file(
            sf.as_node(),
            factory.new_node_list(updated),
            sf.end_of_file_token,
        )
        .as_source_file_p()
}

/// Inserts shared constant statements at the start of matching `FunctionDeclaration` /
/// `FunctionExpression` bodies.
fn insert_into_functions(
    sf: P<SourceFile>,
    emit_context: P<EmitContext>,
    fn_stmts: &FxHashMap<P<Node>, Vec<P<Node>>>,
) -> P<SourceFile> {
    // SAFETY: `fn_stmts` does not escape this synchronous AST pass.
    let map_static: &'static FxHashMap<P<Node>, Vec<P<Node>>> = unsafe {
        std::mem::transmute::<
            &FxHashMap<P<Node>, Vec<P<Node>>>,
            &'static FxHashMap<P<Node>, Vec<P<Node>>>,
        >(fn_stmts)
    };

    let visit_fn: tsrs_ast::VisitFn = Rc::new(move |ts_visitor, current| {
        let visited = ts_visitor.visit_each_child(Some(current))?;
        if !is_function_declaration(visited) && !is_function_expression(visited) {
            return Some(visited);
        }

        let orig = emit_context.most_original(Some(visited)).unwrap_or(visited);
        let Some(prepend) = map_static.get(&orig).or_else(|| map_static.get(&visited)) else {
            return Some(visited);
        };

        let factory = emit_context.factory.as_node_factory();
        if is_function_declaration(visited) {
            let fd = visited.as_function_declaration();
            let Some(body) = fd.body() else {
                return Some(visited);
            };
            let mut combined = Vec::with_capacity(prepend.len() + body.statements().len());
            combined.extend_from_slice(prepend);
            combined.extend_from_slice(body.statements());
            let new_body = factory.update_block(
                body,
                factory.new_node_list(combined),
                body.as_block().multi_line(),
            );
            Some(factory.update_function_declaration(
                visited,
                visited.modifiers(),
                fd.asterisk_token(),
                fd.name(),
                fd.type_parameters(),
                fd.parameters(),
                fd.type_(),
                None,
                Some(new_body),
            ))
        } else {
            let fe = visited.as_function_expression();
            let Some(body) = fe.body() else {
                return Some(visited);
            };
            let mut combined = Vec::with_capacity(prepend.len() + body.statements().len());
            combined.extend_from_slice(prepend);
            combined.extend_from_slice(body.statements());
            let new_body = factory.update_block(
                body,
                factory.new_node_list(combined),
                body.as_block().multi_line(),
            );
            Some(factory.update_function_expression(
                visited,
                visited.modifiers(),
                fe.asterisk_token(),
                fe.name(),
                fe.type_parameters(),
                fe.parameters(),
                fe.type_(),
                None,
                Some(new_body),
            ))
        }
    });

    let mut visitor = emit_context.new_node_visitor(visit_fn);
    visitor
        .visit_node(Some(sf.as_node()))
        .expect("SourceFile visit returns a node")
        .as_source_file_p()
}

fn prepend_missing_core_namespace_imports(
    sf: P<SourceFile>,
    emit_context: P<EmitContext>,
    namespaces: &IndexSet<String>,
) -> P<SourceFile> {
    let f = emit_context.factory.as_node_factory();
    let mut new_imports = Vec::with_capacity(namespaces.len());
    for ns in namespaces {
        let ident = f.new_identifier(f.alloc_text(ns));
        let ns_import = f.new_namespace_import(ident);
        let clause = f.new_import_clause(Kind::Unknown, None, Some(ns_import));
        let mod_spec = f.new_string_literal("@angular/core", TokenFlags::SingleQuote);
        new_imports.push(f.new_import_declaration(None, Some(clause), mod_spec, None));
    }

    let existing = sf.statements().nodes();
    let mut combined = Vec::with_capacity(new_imports.len() + existing.len());
    combined.extend(new_imports);
    combined.extend_from_slice(existing);

    f.update_source_file(
        sf.as_node(),
        f.new_node_list(combined),
        sf.end_of_file_token,
    )
    .as_source_file_p()
}

/// Production bundler optimization pass mirroring `@angular/build`'s
/// `elide-angular-metadata` + `adjust-static-class-members` Babel plugins:
/// 1. Elides top-level `ɵsetClassMetadata` / `ɵsetClassMetadataAsync` / `ɵsetClassDebugInfo`
///    dev-mode IIFEs so they never pin otherwise-unused classes against bundler tree-shaking.
/// 2. Wraps top-level Angular `ɵ*` classes (plus any contiguous `Class.ɵ* = ...;` static property
///    assignments) in `let Class = /*@__PURE__*/ (() => { class Class { ... } return Class; })();`
///    so Rolldown / Rollup / esbuild can tree-shake unused framework classes whose static `ɵprov` /
///    `ɵfac` / `ɵcmp` / `ɵdir` fields reference `Class.ɵfac` or `new Optional()`.
fn optimize_linked_sf_for_bundling(
    sf: P<SourceFile>,
    emit_context: P<EmitContext>,
    is_safe_angular_pkg: bool,
) -> (P<SourceFile>, rustc_hash::FxHashSet<P<Node>>) {
    use rustc_hash::FxHashSet;
    use tsrs_ast::{ModifierFlags, NodeFlags};

    fn unwrap_parens(mut expr: P<Node>) -> P<Node> {
        while expr.kind() == Kind::ParenthesizedExpression {
            expr = expr.as_parenthesized_expression().expression();
        }
        expr
    }

    fn has_leading_pure_trivia(node: P<Node>, sf_text: &str) -> bool {
        let Some(pos_u32) = node.pos().source_offset() else {
            return false;
        };
        let Some(end_u32) = node.end().source_offset() else {
            return false;
        };
        let pos = pos_u32 as usize;
        let end = end_u32 as usize;
        if end <= pos || pos >= sf_text.len() {
            return false;
        }
        let window_end = end.min(sf_text.len()).min(pos.saturating_add(160));
        sf_text
            .get(pos..window_end)
            .is_some_and(|s| s.contains("@__PURE__") || s.contains("#__PURE__") || s.contains("@pureOrBreakMyCode"))
    }

    fn is_set_metadata_call(expr: P<Node>) -> bool {
        let e = unwrap_parens(expr);
        let inner = if e.kind() == Kind::VoidExpression {
            unwrap_parens(e.as_void_expression().expression())
        } else {
            e
        };
        if !is_call_expression(inner) {
            return false;
        }
        let args = inner.as_call_expression().arguments().nodes();
        match get_callee_name(inner).as_deref() {
            Some("ɵsetClassMetadata" | "setClassMetadata") => {
                args.len() == 4 && is_identifier(args[0])
            }
            Some("ɵsetClassMetadataAsync" | "setClassMetadataAsync") => {
                args.len() == 3 && is_identifier(args[0])
            }
            Some("ɵsetClassDebugInfo" | "setClassDebugInfo") => {
                args.len() == 2 && is_identifier(args[0])
            }
            _ => false,
        }
    }

    fn is_angular_metadata_expr(expr: P<Node>) -> bool {
        let e = unwrap_parens(expr);
        if is_set_metadata_call(e) {
            return true;
        }
        if e.kind() == Kind::BinaryExpression {
            let bin = e.as_binary_expression();
            if bin.operator_token().kind() == Kind::AmpersandAmpersandToken {
                return is_set_metadata_call(bin.right());
            }
        }
        false
    }

    fn is_top_level_metadata_iife_stmt(stmt: P<Node>) -> bool {
        if stmt.kind() != Kind::ExpressionStatement {
            return false;
        }
        let expr = unwrap_parens(stmt.as_expression_statement().expression());
        let target = if expr.kind() == Kind::VoidExpression {
            unwrap_parens(expr.as_void_expression().expression())
        } else {
            expr
        };
        if !is_call_expression(target) {
            return false;
        }
        let call = target.as_call_expression();
        if !call.arguments().nodes().is_empty() {
            return false;
        }
        let callee = unwrap_parens(call.expression());
        if !matches!(callee.kind(), Kind::ArrowFunction | Kind::FunctionExpression) {
            return false;
        }
        if !callee.parameters().is_empty() {
            return false;
        }
        let Some(body) = callee.body() else {
            return false;
        };
        if body.kind() == Kind::Block {
            let stmts = body.statements();
            if stmts.len() != 1 || stmts[0].kind() != Kind::ExpressionStatement {
                return false;
            }
            is_angular_metadata_expr(stmts[0].as_expression_statement().expression())
        } else {
            is_angular_metadata_expr(body)
        }
    }

    fn is_pure_expr(expr: P<Node>, sf_text: &str) -> bool {
        let e = unwrap_parens(expr);
        if has_leading_pure_trivia(expr, sf_text) || has_leading_pure_trivia(e, sf_text) {
            return true;
        }
        match e.kind() {
            Kind::NumericLiteral
            | Kind::BigIntLiteral
            | Kind::StringLiteral
            | Kind::NoSubstitutionTemplateLiteral
            | Kind::RegularExpressionLiteral
            | Kind::TrueKeyword
            | Kind::FalseKeyword
            | Kind::NullKeyword
            | Kind::UndefinedKeyword
            | Kind::VoidExpression
            | Kind::Identifier
            | Kind::ArrowFunction
            | Kind::FunctionExpression => true,
            Kind::PrefixUnaryExpression => {
                let p = e.as_prefix_unary_expression();
                matches!(
                    p.operator(),
                    Kind::PlusToken | Kind::MinusToken | Kind::TildeToken | Kind::ExclamationToken
                ) && is_pure_expr(p.operand(), sf_text)
            }
            Kind::BinaryExpression => {
                let b = e.as_binary_expression();
                !tsrs_ast::is_assignment_operator(b.operator_token().kind())
                    && is_pure_expr(b.left(), sf_text)
                    && is_pure_expr(b.right(), sf_text)
            }
            Kind::ArrayLiteralExpression => e
                .as_array_literal_expression()
                .elements()
                .nodes()
                .iter()
                .all(|&el| el.kind() != Kind::SpreadElement && is_pure_expr(el, sf_text)),
            Kind::ObjectLiteralExpression => e
                .as_object_literal_expression()
                .properties()
                .nodes()
                .iter()
                .all(|&prop| {
                    prop.kind() == Kind::PropertyAssignment
                        && prop
                            .name()
                            .is_some_and(|n| matches!(n.kind(), Kind::Identifier | Kind::StringLiteral | Kind::NumericLiteral))
                        && is_pure_expr(prop.as_property_assignment().initializer(), sf_text)
                }),
            Kind::NewExpression => {
                let ne = e.as_new_expression();
                let callee = ne.expression();
                is_identifier(callee)
                    && callee.text() == "InjectionToken"
                    && ne
                        .arguments()
                        .is_none_or(|al| al.nodes().iter().all(|&a| is_pure_expr(a, sf_text)))
            }
            Kind::CallExpression => {
                matches!(
                    get_callee_name(e).as_deref(),
                    Some(
                        "ɵɵdefineComponent"
                            | "__defineComponent"
                            | "ɵɵdefineDirective"
                            | "__defineDirective"
                            | "ɵɵdefinePipe"
                            | "__definePipe"
                            | "ɵɵdefineInjectable"
                            | "__defineInjectable"
                            | "ɵɵdefineInjector"
                            | "__defineInjector"
                            | "ɵɵdefineNgModule"
                            | "__defineNgModule"
                            | "forwardRef"
                    )
                )
            }
            _ => false,
        }
    }

    fn is_wrappable_angular_static_name(name: &str) -> bool {
        name.starts_with('ɵ') || name == "INJECTOR_KEY"
    }

    fn is_elidable_jit_static_assignment(stmt: P<Node>, class_name: &str) -> bool {
        if stmt.kind() != Kind::ExpressionStatement {
            return false;
        }
        let expr = stmt.as_expression_statement().expression();
        if expr.kind() != Kind::BinaryExpression {
            return false;
        }
        let bin = expr.as_binary_expression();
        if bin.operator_token().kind() != Kind::EqualsToken {
            return false;
        }
        let lhs = bin.left();
        if !is_property_access_expression(lhs) {
            return false;
        }
        let pae = lhs.as_property_access_expression();
        if !is_identifier(pae.expression())
            || pae.expression().text() != class_name
            || !is_identifier(pae.name())
        {
            return false;
        }
        let rhs = unwrap_parens(bin.right());
        match pae.name().text() {
            "ctorParameters" => matches!(rhs.kind(), Kind::FunctionExpression | Kind::ArrowFunction),
            "decorators" => rhs.kind() == Kind::ArrayLiteralExpression,
            "propDecorators" => rhs.kind() == Kind::ObjectLiteralExpression,
            _ => false,
        }
    }

    fn is_safe_static_assignment_for(stmt: P<Node>, class_name: &str, sf_text: &str) -> bool {
        if stmt.kind() != Kind::ExpressionStatement {
            return false;
        }
        let expr = stmt.as_expression_statement().expression();
        if expr.kind() != Kind::BinaryExpression {
            return false;
        }
        let bin = expr.as_binary_expression();
        if bin.operator_token().kind() != Kind::EqualsToken {
            return false;
        }
        let lhs = bin.left();
        if !is_property_access_expression(lhs) {
            return false;
        }
        let pae = lhs.as_property_access_expression();
        is_identifier(pae.expression())
            && pae.expression().text() == class_name
            && is_identifier(pae.name())
            && (is_wrappable_angular_static_name(pae.name().text())
                || is_pure_expr(bin.right(), sf_text))
    }

    fn analyze_class_static_members(cls: P<Node>, sf_text: &str) -> (bool, bool) {
        let mut should_wrap = false;
        for &m in cls.members() {
            if m.kind() == Kind::ClassStaticBlockDeclaration {
                let body_stmts = m.as_class_static_block_declaration().body().statements();
                if body_stmts.len() > 1 {
                    return (false, true);
                }
                if let Some(&only_stmt) = body_stmts.first() {
                    if only_stmt.kind() != Kind::ExpressionStatement {
                        return (false, true);
                    }
                    let expr = only_stmt.as_expression_statement().expression();
                    if expr.kind() != Kind::BinaryExpression {
                        return (false, true);
                    }
                    let bin = expr.as_binary_expression();
                    if bin.operator_token().kind() != Kind::EqualsToken
                        || !is_property_access_expression(bin.left())
                    {
                        return (false, true);
                    }
                    let pae = bin.left().as_property_access_expression();
                    if pae.expression().kind() != Kind::ThisKeyword
                        || !is_identifier(pae.name())
                        || !(is_wrappable_angular_static_name(pae.name().text())
                            || is_pure_expr(bin.right(), sf_text))
                    {
                        return (false, true);
                    }
                    should_wrap = true;
                }
                continue;
            }
            if !tsrs_ast::has_static_modifier(m) || m.kind() != Kind::PropertyDeclaration {
                continue;
            }
            let Some(name_node) = m.name().filter(|&n| is_identifier(n)) else {
                return (false, true);
            };
            let prop_name = name_node.text();
            if is_wrappable_angular_static_name(prop_name)
                || m.initializer().is_none_or(|init| is_pure_expr(init, sf_text))
            {
                should_wrap = true;
            } else {
                return (false, true);
            }
        }
        (should_wrap, false)
    }

    fn try_wrap_ts_enum(
        var_stmt: P<Node>,
        next_stmt: P<Node>,
        f: &tsrs_ast::NodeFactory,
        emit_context: P<EmitContext>,
        sf_text: &str,
        pure_nodes: &mut FxHashSet<P<Node>>,
    ) -> Option<P<Node>> {
        if var_stmt.kind() != Kind::VariableStatement || next_stmt.kind() != Kind::ExpressionStatement {
            return None;
        }
        let decl_list = var_stmt.as_variable_statement().declaration_list();
        if decl_list
            .flags()
            .intersects(NodeFlags::Let | NodeFlags::Const)
        {
            return None;
        }
        let decls = decl_list.as_variable_declaration_list().declarations().nodes();
        if decls.len() != 1 {
            return None;
        }
        let decl = decls[0].as_variable_declaration();
        if decl.initializer().is_some() || !is_identifier(decl.name()) {
            return None;
        }
        let enum_name = decl.name().text();

        let call_node = unwrap_parens(next_stmt.as_expression_statement().expression());
        if !is_call_expression(call_node) {
            return None;
        }
        let call = call_node.as_call_expression();
        if call.arguments().nodes().len() != 1 {
            return None;
        }
        let arg0 = call.arguments().nodes()[0];
        if arg0.kind() != Kind::BinaryExpression {
            return None;
        }
        let or_bin = arg0.as_binary_expression();
        if or_bin.operator_token().kind() != Kind::BarBarToken
            || !is_identifier(or_bin.left())
            || or_bin.left().text() != enum_name
        {
            return None;
        }
        let right_unwrapped = unwrap_parens(or_bin.right());
        if right_unwrapped.kind() != Kind::BinaryExpression {
            return None;
        }
        let assign_bin = right_unwrapped.as_binary_expression();
        if assign_bin.operator_token().kind() != Kind::EqualsToken
            || !is_identifier(assign_bin.left())
            || unwrap_parens(assign_bin.right()).kind() != Kind::ObjectLiteralExpression
        {
            return None;
        }

        let callee = unwrap_parens(call.expression());
        if callee.kind() != Kind::FunctionExpression || callee.parameters().len() != 1 {
            return None;
        }
        let param_name = callee.parameters()[0].name()?;
        if !is_identifier(param_name) {
            return None;
        }
        let body = callee.body()?;
        if body.kind() != Kind::Block {
            return None;
        }
        let body_stmts = body.statements();
        if body_stmts.is_empty() {
            return None;
        }
        for &es in body_stmts {
            if es.kind() != Kind::ExpressionStatement {
                return None;
            }
            let inner = es.as_expression_statement().expression();
            if inner.kind() != Kind::BinaryExpression {
                return None;
            }
            let b = inner.as_binary_expression();
            if b.operator_token().kind() != Kind::EqualsToken || !is_pure_expr(b.right(), sf_text) {
                return None;
            }
        }

        let mut new_body_stmts = Vec::with_capacity(body_stmts.len() + 1);
        new_body_stmts.extend_from_slice(body_stmts);
        new_body_stmts.push(
            f.new_return_statement(Some(f.new_identifier(f.alloc_text(param_name.text())))),
        );
        let fn_expr = callee.as_function_expression();
        let new_fn = f.new_function_expression(
            fn_expr.modifiers(),
            fn_expr.asterisk_token(),
            fn_expr.name(),
            fn_expr.type_parameters(),
            fn_expr.parameters(),
            fn_expr.type_(),
            None,
            Some(f.new_block(f.new_node_list(new_body_stmts), true)),
        );
        let new_arg = f.new_binary_expression(
            None,
            f.new_identifier(f.alloc_text(enum_name)),
            None,
            f.new_token(Kind::BarBarToken),
            f.new_object_literal_expression(f.new_node_list(Vec::new()), false),
        );
        let enum_iife = f.new_call_expression(
            f.new_parenthesized_expression(new_fn),
            None,
            None,
            f.new_node_list(vec![new_arg]),
            NodeFlags::None,
        );
        emit_context.add_synthetic_leading_comment(
            enum_iife,
            Kind::MultiLineCommentTrivia,
            "@__PURE__",
            false,
        );
        pure_nodes.insert(enum_iife);

        let new_var_decl = f.new_variable_declaration(
            f.new_identifier(f.alloc_text(enum_name)),
            None,
            None,
            Some(enum_iife),
        );
        let new_decl_list = f.new_variable_declaration_list(
            f.new_node_list(vec![new_var_decl]),
            NodeFlags::None,
        );
        Some(f.new_variable_statement(var_stmt.as_variable_statement().modifiers(), new_decl_list))
    }

    fn annotate_top_level_pure_rec(
        node: P<Node>,
        is_safe_angular_pkg: bool,
        sf_text: &str,
        emit_context: P<EmitContext>,
        pure_nodes: &mut FxHashSet<P<Node>>,
        changed: &mut bool,
    ) {
        if matches!(
            node.kind(),
            Kind::FunctionDeclaration
                | Kind::FunctionExpression
                | Kind::ArrowFunction
                | Kind::MethodDeclaration
                | Kind::Constructor
                | Kind::GetAccessor
                | Kind::SetAccessor
                | Kind::ClassDeclaration
                | Kind::ClassExpression
                | Kind::ClassStaticBlockDeclaration
        ) {
            return;
        }

        if node.kind() == Kind::CallExpression {
            let call = node.as_call_expression();
            let callee = unwrap_parens(call.expression());
            let is_nonempty_iife = matches!(callee.kind(), Kind::FunctionExpression | Kind::ArrowFunction)
                && !call.arguments().nodes().is_empty();
            let is_helper = is_identifier(callee)
                && (callee.text().starts_with("__") || callee.text() == "_defineProperty");
            let is_forward_ref =
                matches!(get_callee_name(node).as_deref(), Some("forwardRef"));

            if !is_nonempty_iife
                && !is_helper
                && (is_safe_angular_pkg || is_forward_ref)
                && !pure_nodes.contains(&node)
                && !has_leading_pure_trivia(node, sf_text)
            {
                emit_context.add_synthetic_leading_comment(
                    node,
                    Kind::MultiLineCommentTrivia,
                    "@__PURE__",
                    false,
                );
                pure_nodes.insert(node);
                *changed = true;
            }
        } else if node.kind() == Kind::NewExpression {
            let callee = unwrap_parens(node.as_new_expression().expression());
            let is_safe_ctor = is_safe_angular_pkg
                || (is_identifier(callee) && callee.text() == "InjectionToken")
                || (is_property_access_expression(callee)
                    && is_identifier(callee.as_property_access_expression().name())
                    && callee.as_property_access_expression().name().text() == "InjectionToken");
            if is_safe_ctor
                && !pure_nodes.contains(&node)
                && !has_leading_pure_trivia(node, sf_text)
            {
                emit_context.add_synthetic_leading_comment(
                    node,
                    Kind::MultiLineCommentTrivia,
                    "@__PURE__",
                    false,
                );
                pure_nodes.insert(node);
                *changed = true;
            }
        }

        node.for_each_child(&mut |child| {
            annotate_top_level_pure_rec(
                child,
                is_safe_angular_pkg,
                sf_text,
                emit_context,
                pure_nodes,
                changed,
            );
            false
        });
    }

    let sf_text = sf.text();
    let f = emit_context.factory.as_node_factory();
    let stmts = sf.statements().nodes();
    let mut out_stmts: Vec<P<Node>> = Vec::with_capacity(stmts.len());
    let mut pure_nodes: FxHashSet<P<Node>> = FxHashSet::default();
    let mut changed = false;
    let mut idx = 0usize;

    while idx < stmts.len() {
        let stmt = stmts[idx];
        if is_top_level_metadata_iife_stmt(stmt) {
            changed = true;
            idx += 1;
            continue;
        }

        if idx + 1 < stmts.len()
            && let Some(wrapped_enum) = try_wrap_ts_enum(
                stmt,
                stmts[idx + 1],
                f,
                emit_context,
                sf_text,
                &mut pure_nodes,
            )
        {
            changed = true;
            out_stmts.push(wrapped_enum);
            idx += 2;
            continue;
        }

        if stmt.kind() == Kind::ClassDeclaration
            && stmt.decorators().is_empty()
            && !tsrs_ast::has_syntactic_modifier(stmt, ModifierFlags::Default)
            && !tsrs_ast::has_syntactic_modifier(stmt, ModifierFlags::Ambient)
            && let Some(name_ident) = stmt.name().filter(|&n| is_identifier(n))
        {
            let class_name = name_ident.text();
            let mut next_idx = idx + 1;
            let mut trailing_ivy_stmts: Vec<P<Node>> = Vec::new();
            let mut sibling_unsafe = false;
            while next_idx < stmts.len() {
                if is_top_level_metadata_iife_stmt(stmts[next_idx])
                    || is_elidable_jit_static_assignment(stmts[next_idx], class_name)
                {
                    changed = true;
                    next_idx += 1;
                    continue;
                }
                if is_safe_static_assignment_for(stmts[next_idx], class_name, sf_text) {
                    trailing_ivy_stmts.push(stmts[next_idx]);
                    next_idx += 1;
                    continue;
                }
                // Check if this is an unsafe `ClassName.other = <side-effect>` assignment
                if stmts[next_idx].kind() == Kind::ExpressionStatement {
                    let expr = stmts[next_idx].as_expression_statement().expression();
                    if expr.kind() == Kind::BinaryExpression {
                        let bin = expr.as_binary_expression();
                        if bin.operator_token().kind() == Kind::EqualsToken
                            && is_property_access_expression(bin.left())
                            && is_identifier(bin.left().as_property_access_expression().expression())
                            && bin.left().as_property_access_expression().expression().text()
                                == class_name
                        {
                            sibling_unsafe = true;
                        }
                    }
                }
                break;
            }

            let (should_wrap_statics, has_unsafe_statics) =
                analyze_class_static_members(stmt, sf_text);

            if !sibling_unsafe
                && !has_unsafe_statics
                && (should_wrap_statics || !trailing_ivy_stmts.is_empty())
            {
                changed = true;
                let was_exported = tsrs_ast::has_syntactic_modifier(stmt, ModifierFlags::Export);
                let inner_cls = if was_exported {
                    let cd = stmt.as_class_declaration();
                    let kept_mods: Vec<P<Node>> = stmt
                        .modifier_nodes()
                        .iter()
                        .copied()
                        .filter(|&m| m.kind() != Kind::ExportKeyword)
                        .collect();
                    let mod_list =
                        (!kept_mods.is_empty()).then(|| f.new_modifier_list(kept_mods));
                    f.update_class_declaration(
                        stmt,
                        mod_list,
                        cd.name(),
                        cd.type_parameters(),
                        cd.heritage_clauses(),
                        cd.members(),
                    )
                } else {
                    stmt
                };

                let mut iife_stmts = Vec::with_capacity(2 + trailing_ivy_stmts.len());
                iife_stmts.push(inner_cls);
                iife_stmts.extend(trailing_ivy_stmts);
                let ret_ident = f.new_identifier(f.alloc_text(class_name));
                iife_stmts.push(f.new_return_statement(Some(ret_ident)));

                let block = f.new_block(f.new_node_list(iife_stmts), true);
                let arrow = f.new_arrow_function(
                    None,
                    None,
                    Some(f.new_node_list(Vec::new())),
                    None,
                    None,
                    Some(f.new_token(Kind::EqualsGreaterThanToken)),
                    Some(block),
                );
                let paren_arrow = f.new_parenthesized_expression(arrow);
                let iife_call = f.new_call_expression(
                    paren_arrow,
                    None,
                    None,
                    f.new_node_list(Vec::new()),
                    NodeFlags::None,
                );
                emit_context.add_synthetic_leading_comment(
                    iife_call,
                    Kind::MultiLineCommentTrivia,
                    "@__PURE__",
                    false,
                );
                pure_nodes.insert(iife_call);

                let binding_ident = f.new_identifier(f.alloc_text(class_name));
                let var_decl =
                    f.new_variable_declaration(binding_ident, None, None, Some(iife_call));
                let var_list =
                    f.new_variable_declaration_list(f.new_node_list(vec![var_decl]), NodeFlags::Let);
                let var_stmt = f.new_variable_statement(None, var_list);
                out_stmts.push(var_stmt);

                if was_exported {
                    let exp_ident = f.new_identifier(f.alloc_text(class_name));
                    let exp_spec = f.new_export_specifier(false, None, exp_ident);
                    let named_exports = f.new_named_exports(f.new_node_list(vec![exp_spec]));
                    let exp_decl =
                        f.new_export_declaration(None, false, Some(named_exports), None, None);
                    out_stmts.push(exp_decl);
                }

                idx = next_idx;
                continue;
            }
        }

        out_stmts.push(stmt);
        idx += 1;
    }

    let mut pure_annotated_stmts: FxHashSet<P<Node>> = FxHashSet::default();
    for &stmt in &out_stmts {
        let mut stmt_changed = false;
        annotate_top_level_pure_rec(
            stmt,
            is_safe_angular_pkg,
            sf_text,
            emit_context,
            &mut pure_nodes,
            &mut stmt_changed,
        );
        if stmt_changed {
            changed = true;
            pure_annotated_stmts.insert(stmt);
        }
    }

    if !changed {
        return (sf, pure_annotated_stmts);
    }

    let updated = f
        .update_source_file(
            sf.as_node(),
            f.new_node_list(out_stmts),
            sf.end_of_file_token,
        )
        .as_source_file_p();
    (updated, pure_annotated_stmts)
}

/// Strips TypeScript syntax and JSDoc-rehydrated type annotations (`@return`, `@template`,
/// `@param`, `@type`, `@satisfies`, `@implements`, `@typedef`, etc. attached onto JS AST nodes by
/// `tsrs_parser`'s JSDoc reparser) before `tsrs_printer` emits linked JavaScript.
fn erase_types_for_linker_emit(sf: P<SourceFile>, emit_context: P<EmitContext>) -> P<SourceFile> {
    if !sf
        .as_node()
        .subtree_facts()
        .intersects(tsrs_ast::SubtreeFacts::ContainsTypeScript)
    {
        return sf;
    }

    let ts_options = P::new(tsrs_core::CompilerOptions {
        target: ScriptTarget::ES2022,
        ..tsrs_core::CompilerOptions::default()
    });
    let reference_resolver = tsrs_transformers::ReferenceResolverRef::Plain(
        tsrs_binder::new_reference_resolver(
            ts_options,
            tsrs_binder::ReferenceResolverHooks::<()>::default(),
        ),
    );
    let tx_opts = tsrs_transformers::TransformOptions {
        context: emit_context,
        compiler_options: ts_options,
        resolver: reference_resolver,
        emit_resolver: None,
        get_emit_module_format_of_file: Rc::new(|_| tsrs_core::ModuleKind::ES_NEXT),
        content_mapper_extension_rewrites: Vec::new(),
        content_mapper_extension_for_file_name: None,
        use_case_sensitive_file_names: true,
    };
    if let Some(type_eraser) = tsrs_transformers::tstransforms::new_type_eraser_transformer(&tx_opts)
    {
        type_eraser.transform_source_file(sf)
    } else {
        sf
    }
}

fn emit_spliced_bundling_statements(
    final_sf: P<SourceFile>,
    original_sf: P<SourceFile>,
    code: &str,
    emit_context: P<EmitContext>,
    pure_annotated_stmts: &rustc_hash::FxHashSet<P<Node>>,
) -> Option<String> {
    let mut orig_spans: FxHashMap<P<Node>, (usize, usize)> =
        FxHashMap::with_capacity_and_hasher(original_sf.statements().nodes().len(), Default::default());
    for &orig_stmt in original_sf.statements().nodes() {
        if orig_stmt.flags().intersects(tsrs_ast::NodeFlags::Reparsed) {
            continue;
        }
        if let (Some(start), Some(end)) = (
            node_start(orig_stmt, Some(original_sf)),
            orig_stmt.end().source_offset(),
        ) && (start as usize) <= (end as usize)
            && (end as usize) <= code.len()
        {
            orig_spans.insert(orig_stmt, (start as usize, end as usize));
        }
    }

    let printer_opts = PrinterOptions {
        never_ascii_escape: true,
        terminate_unterminated_literals: true,
        target: ScriptTarget::ES2022,
        ..PrinterOptions::default()
    };
    let mut printer = new_printer(printer_opts, PrintHandlers::default(), Some(emit_context));
    let raw_overrides = take_raw_template_overrides();
    let mut out = String::with_capacity(code.len() + 2048);

    for &stmt in final_sf.statements().nodes() {
        if stmt.kind() == Kind::NotEmittedStatement
            || stmt.flags().intersects(tsrs_ast::NodeFlags::Reparsed)
        {
            continue;
        }
        if !pure_annotated_stmts.contains(&stmt)
            && let Some(&(start, end)) = orig_spans.get(&stmt)
            && let Some(slice) = code.get(start..end)
        {
            out.push_str(slice);
            out.push('\n');
            continue;
        }
        let mut writer = new_text_writer("\n", 0);
        printer.write(stmt, Some(final_sf), &mut *writer, None);
        let raw = apply_raw_template_overrides_list(writer.string(), &raw_overrides);
        let (esc, _) = escape_replacement_and_astral_chars_with_map(raw, None);
        out.push_str(esc.trim_end_matches(['\n', '\r']));
        out.push('\n');
    }

    Some(out)
}

#[derive(Clone)]
struct PreparedTextSplice {
    start_byte: usize,
    end_byte: usize,
    order: u8,
    leading_nl: bool,
    body: String,
    trailing_nl: bool,
    rel_segs: Vec<(u32, u32, u32)>,
}

#[inline]
fn utf16_len_fast(s: &str) -> usize {
    if s.is_ascii() {
        s.len()
    } else {
        s.encode_utf16().count()
    }
}

#[inline]
fn advance_line_col_u16(line: &mut u32, col: &mut u32, text: &str) {
    if text.is_empty() {
        return;
    }
    let bytes = text.as_bytes();
    let nl_count = memchr::memchr_iter(b'\n', bytes).count();
    if nl_count == 0 {
        *col += utf16_len_fast(text) as u32;
    } else {
        *line += nl_count as u32;
        let last_nl = text.rfind('\n').unwrap_or(0);
        *col = utf16_len_fast(&text[last_nl + 1..]) as u32;
    }
}

fn collect_non_call_splices(
    code: &str,
    sf: P<SourceFile>,
    emit_context: P<EmitContext>,
    constant_entries: &[ConstantStatementsEntry<ConstantScopePath>],
    missing_core_namespaces: &IndexSet<String>,
    raw_overrides: &[(String, String)],
    out_splices: &mut Vec<PreparedTextSplice>,
) -> bool {
    let printer_opts = PrinterOptions {
        never_ascii_escape: true,
        terminate_unterminated_literals: true,
        target: ScriptTarget::ES2022,
        ..PrinterOptions::default()
    };

    if !missing_core_namespaces.is_empty() {
        let mut import_lines = String::new();
        for (idx, ns) in missing_core_namespaces.iter().enumerate() {
            if idx > 0 {
                import_lines.push('\n');
            }
            import_lines.push_str("import * as ");
            import_lines.push_str(ns);
            import_lines.push_str(" from '@angular/core';");
        }
        out_splices.push(PreparedTextSplice {
            start_byte: 0,
            end_byte: 0,
            order: 0,
            leading_nl: false,
            body: import_lines,
            trailing_nl: true,
            rel_segs: Vec::new(),
        });
    }

    let mut program_stmts: Vec<P<Node>> = Vec::new();
    let mut fn_stmts: FxHashMap<P<Node>, Vec<P<Node>>> = FxHashMap::default();
    for entry in constant_entries {
        if entry.statements.is_empty() {
            continue;
        }
        match entry.constant_scope {
            ConstantScopePath::Program(_) => program_stmts.extend_from_slice(&entry.statements),
            ConstantScopePath::Function(fn_node) => {
                fn_stmts
                    .entry(fn_node)
                    .or_default()
                    .extend_from_slice(&entry.statements);
            }
        }
    }

    let mut printer = new_printer(printer_opts, PrintHandlers::default(), Some(emit_context));
    let render_stmt_list = |stmts: &[P<Node>], printer: &mut tsrs_printer::Printer| -> String {
        let mut buf = String::new();
        for (idx, &stmt) in stmts.iter().enumerate() {
            if idx > 0 {
                buf.push('\n');
            }
            let mut w = new_text_writer("\n", 0);
            printer.write(stmt, Some(sf), &mut *w, None);
            let raw = apply_raw_template_overrides_list(w.string(), raw_overrides);
            let (esc, _) = escape_replacement_and_astral_chars_with_map(raw, None);
            buf.push_str(esc.trim_end_matches(['\n', '\r']));
        }
        buf
    };

    if !program_stmts.is_empty() {
        let rendered = render_stmt_list(&program_stmts, &mut printer);
        let existing = sf.statements().nodes();
        let insert_before_idx = existing
            .iter()
            .position(|&stmt| !is_import_declaration(stmt));
        if existing.is_empty() {
            out_splices.push(PreparedTextSplice {
                start_byte: 0,
                end_byte: 0,
                order: 1,
                leading_nl: false,
                body: rendered,
                trailing_nl: true,
                rel_segs: Vec::new(),
            });
        } else if insert_before_idx == Some(0) {
            let Some(first_start) = node_start(existing[0], Some(sf)) else {
                return false;
            };
            out_splices.push(PreparedTextSplice {
                start_byte: first_start as usize,
                end_byte: first_start as usize,
                order: 1,
                leading_nl: false,
                body: rendered,
                trailing_nl: true,
                rel_segs: Vec::new(),
            });
        } else {
            let last_imp_idx = insert_before_idx.unwrap_or(existing.len()) - 1;
            let Some(imp_end) = existing[last_imp_idx].end().source_offset() else {
                return false;
            };
            out_splices.push(PreparedTextSplice {
                start_byte: imp_end as usize,
                end_byte: imp_end as usize,
                order: 1,
                leading_nl: true,
                body: rendered,
                trailing_nl: false,
                rel_segs: Vec::new(),
            });
        }
    }

    for (fn_node, stmts) in fn_stmts {
        let body_opt = if is_function_declaration(fn_node) {
            fn_node.as_function_declaration().body()
        } else if is_function_expression(fn_node) {
            fn_node.as_function_expression().body()
        } else {
            None
        };
        let Some(body_node) = body_opt else {
            return false;
        };
        let (Some(b_pos), Some(b_end)) = (
            body_node.pos().source_offset(),
            body_node.end().source_offset(),
        ) else {
            return false;
        };
        let Some(body_slice) = code.get(b_pos as usize..b_end as usize) else {
            return false;
        };
        let Some(rel_brace) = body_slice.find('{') else {
            return false;
        };
        let insert_at = b_pos as usize + rel_brace + 1;
        let rendered = render_stmt_list(&stmts, &mut printer);
        out_splices.push(PreparedTextSplice {
            start_byte: insert_at,
            end_byte: insert_at,
            order: 1,
            leading_nl: true,
            body: rendered,
            trailing_nl: false,
            rel_segs: Vec::new(),
        });
    }

    true
}

fn emit_spliced_js_only(
    code: &str,
    sf: P<SourceFile>,
    emit_context: P<EmitContext>,
    constant_entries: &[ConstantStatementsEntry<ConstantScopePath>],
    missing_core_namespaces: &IndexSet<String>,
    recorded_splices: &[RecordedCallSplice],
) -> Option<String> {
    let raw_overrides = take_raw_template_overrides();
    let mut splices = Vec::with_capacity(recorded_splices.len() + constant_entries.len() + 2);
    if !collect_non_call_splices(
        code,
        sf,
        emit_context,
        constant_entries,
        missing_core_namespaces,
        &raw_overrides,
        &mut splices,
    ) {
        return None;
    }

    let printer_opts = PrinterOptions {
        never_ascii_escape: true,
        terminate_unterminated_literals: true,
        target: ScriptTarget::ES2022,
        ..PrinterOptions::default()
    };
    let mut printer = new_printer(printer_opts, PrintHandlers::default(), Some(emit_context));
    let f = emit_context.factory.as_node_factory();

    for call in recorded_splices {
        let node_to_print = if call.is_stmt_expr {
            f.new_expression_statement(call.replacement)
        } else {
            call.replacement
        };
        let mut writer = new_text_writer("\n", 0);
        printer.write(node_to_print, Some(sf), &mut *writer, None);
        let raw = apply_raw_template_overrides_list(writer.string(), &raw_overrides);
        let (esc, _) = escape_replacement_and_astral_chars_with_map(raw, None);
        let trimmed = esc.trim_end_matches(['\n', '\r', ' ']);
        let body = if call.is_stmt_expr {
            trimmed.strip_suffix(';').unwrap_or(trimmed).to_owned()
        } else {
            trimmed.to_owned()
        };
        splices.push(PreparedTextSplice {
            start_byte: call.start_byte,
            end_byte: call.end_byte,
            order: 2,
            leading_nl: false,
            body,
            trailing_nl: false,
            rel_segs: Vec::new(),
        });
    }

    splices.sort_by_key(|s| (s.start_byte, s.order));
    if splices.windows(2).any(|w| w[0].end_byte > w[1].start_byte)
        || splices.last().is_some_and(|s| s.end_byte > code.len())
    {
        return None;
    }

    let mut out = String::with_capacity(code.len() + 2048);
    let mut cursor = 0usize;
    for s in &splices {
        out.push_str(code.get(cursor..s.start_byte)?);
        if s.leading_nl {
            out.push('\n');
        }
        out.push_str(&s.body);
        if s.trailing_nl {
            out.push('\n');
        }
        cursor = s.end_byte;
    }
    out.push_str(code.get(cursor..)?);
    Some(out)
}

#[allow(clippy::too_many_arguments)]
fn emit_spliced_js_and_merged_map(
    code: &str,
    sf: P<SourceFile>,
    source_url: &AbsoluteFsPath,
    map_path: &AbsoluteFsPath,
    upstream_map_json: &str,
    emit_context: P<EmitContext>,
    fs: &dyn ReadonlyFileSystem,
    constant_entries: &[ConstantStatementsEntry<ConstantScopePath>],
    missing_core_namespaces: &IndexSet<String>,
    recorded_splices: &[RecordedCallSplice],
) -> Option<(String, String)> {
    if upstream_map_json.contains("sourceMappingURL=") {
        return None;
    }

    let raw_overrides = take_raw_template_overrides();
    let mut splices = Vec::with_capacity(recorded_splices.len() + constant_entries.len() + 2);
    if !collect_non_call_splices(
        code,
        sf,
        emit_context,
        constant_entries,
        missing_core_namespaces,
        &raw_overrides,
        &mut splices,
    ) {
        return None;
    }

    let mjs_line_starts = compute_start_of_line_positions(code);
    let fallback_mjs_start = mjs_line_starts.last().copied().unwrap_or(0);
    let source_dir = fs.dirname_str(source_url.as_str());
    let map_dir = fs.dirname_str(map_path.as_str());
    let file_basename = fs
        .relative_str(&source_dir, source_url.as_str())
        .into_string();

    let printer_opts = PrinterOptions {
        never_ascii_escape: true,
        terminate_unterminated_literals: true,
        target: ScriptTarget::ES2022,
        ..PrinterOptions::default()
    };
    let mut printer = new_printer(printer_opts, PrintHandlers::default(), Some(emit_context));
    let f = emit_context.factory.as_node_factory();
    let cmp_opts = ComparePathsOptions {
        use_case_sensitive_file_names: fs.is_case_sensitive(),
        current_directory: source_dir.clone(),
    };

    for call in recorded_splices {
        let node_to_print = if call.is_stmt_expr {
            f.new_expression_statement(call.replacement)
        } else {
            call.replacement
        };
        let mut sm_gen = new_generator(&file_basename, "", &source_dir, cmp_opts.clone());
        let _ = sm_gen.add_source(source_url.as_str());
        let mut writer = new_text_writer("\n", 0);
        printer.write(node_to_print, Some(sf), &mut *writer, Some(&mut sm_gen));
        let raw_js = apply_raw_template_overrides_list(writer.string(), &raw_overrides);
        let tsrs_raw = sm_gen.raw_source_map();
        let raw_snip_map = RawSourceMap {
            version: tsrs_raw.version,
            file: None,
            source_root: None,
            sources: tsrs_raw.sources,
            names: tsrs_raw.names,
            sources_content: None,
            mappings: tsrs_raw.mappings,
        };
        let (esc, Some(adj_map)) =
            escape_replacement_and_astral_chars_with_map(raw_js, Some(raw_snip_map))
        else {
            unreachable!()
        };

        let trimmed = esc.trim_end_matches(['\n', '\r', ' ']);
        let body = if call.is_stmt_expr {
            trimmed.strip_suffix(';').unwrap_or(trimmed).to_owned()
        } else {
            trimmed.to_owned()
        };

        let mut rel_segs: Vec<(u32, u32, u32)> = Vec::new();
        if let Ok(decoded_lines) = decode_vlq_mappings(&adj_map.mappings) {
            for (r_line, segs) in decoded_lines.into_iter().enumerate() {
                for seg in segs {
                    let (Some(0), Some(orig_line), Some(orig_col)) =
                        (seg.source_index, seg.source_line, seg.source_column)
                    else {
                        continue;
                    };
                    let mjs_pos = mjs_line_starts
                        .get(orig_line)
                        .copied()
                        .unwrap_or(fallback_mjs_start)
                        + orig_col;
                    rel_segs.push((r_line as u32, seg.generated_column as u32, mjs_pos as u32));
                }
            }
        }

        splices.push(PreparedTextSplice {
            start_byte: call.start_byte,
            end_byte: call.end_byte,
            order: 2,
            leading_nl: false,
            body,
            trailing_nl: false,
            rel_segs,
        });
    }

    splices.sort_by_key(|s| (s.start_byte, s.order));
    if splices.windows(2).any(|w| w[0].end_byte > w[1].start_byte)
        || splices.last().is_some_and(|s| s.end_byte > code.len())
    {
        return None;
    }

    let mut out_js = String::with_capacity(code.len() + 2048);
    let mut regions: Vec<SpliceMapRegion> = Vec::with_capacity(splices.len());
    let mut cursor = 0usize;
    let mut orig_line: u32 = 0;
    let mut orig_col: u32 = 0;
    let mut out_line: u32 = 0;
    let mut out_col: u32 = 0;

    for s in &splices {
        let untouched = code.get(cursor..s.start_byte)?;
        out_js.push_str(untouched);
        advance_line_col_u16(&mut orig_line, &mut orig_col, untouched);
        advance_line_col_u16(&mut out_line, &mut out_col, untouched);

        let orig_start_line = orig_line;
        let orig_start_col = orig_col;
        let replaced = code.get(s.start_byte..s.end_byte)?;
        advance_line_col_u16(&mut orig_line, &mut orig_col, replaced);
        let orig_end_line = orig_line;
        let orig_end_col = orig_col;

        if s.leading_nl {
            out_js.push('\n');
            out_line += 1;
            out_col = 0;
        }
        let body_start_line = out_line;
        let body_start_col = out_col;
        out_js.push_str(&s.body);
        advance_line_col_u16(&mut out_line, &mut out_col, &s.body);
        if s.trailing_nl {
            out_js.push('\n');
            out_line += 1;
            out_col = 0;
        }

        let mut synth_segments = Vec::with_capacity(s.rel_segs.len());
        for &(r_line, r_col, orig_mjs_pos) in &s.rel_segs {
            let (abs_out_line, abs_out_col) = if r_line == 0 {
                (body_start_line, body_start_col + r_col)
            } else {
                (body_start_line + r_line, r_col)
            };
            synth_segments.push(SynthSpliceSeg {
                out_line: abs_out_line,
                out_col: abs_out_col,
                orig_mjs_pos,
            });
        }

        regions.push(SpliceMapRegion {
            orig_start_line,
            orig_start_col,
            orig_end_line,
            orig_end_col,
            out_end_line: out_line,
            out_end_col: out_col,
            synth_segments,
        });

        cursor = s.end_byte;
    }

    out_js.push_str(code.get(cursor..)?);

    let merged_json = merge_spliced_upstream_map_to_json(
        &regions,
        code,
        upstream_map_json,
        &file_basename,
        &source_dir,
        &map_dir,
        fs,
    )?;

    Some((out_js, merged_json))
}

#[allow(clippy::too_many_arguments)]
fn emit_linked_output(
    final_sf: P<SourceFile>,
    original_sf: P<SourceFile>,
    source_url: &AbsoluteFsPath,
    emit_context: P<EmitContext>,
    source_mapping_enabled: bool,
    want_parsed_map: bool,
    fs: &dyn ReadonlyFileSystem,
    source_file_loader: Option<&crate::sourcemaps::SourceFileLoader>,
    external_sources: FxHashMap<P<Node>, P<ExternalSourceMapSource>>,
) -> (String, Option<RawSourceMap>, Option<String>) {
    let printer_opts = PrinterOptions {
        never_ascii_escape: true,
        terminate_unterminated_literals: true,
        target: ScriptTarget::ES2022,
        ..PrinterOptions::default()
    };

    if !source_mapping_enabled {
        let mut printer = new_printer(printer_opts, PrintHandlers::default(), Some(emit_context));
        let raw_js = apply_raw_template_overrides(printer.emit_source_file(final_sf));
        let (escaped_js, _) = escape_replacement_and_astral_chars_with_map(raw_js, None);
        return (escaped_js, None, None);
    }

    let has_external_sources = !external_sources.is_empty();
    let active_ext_stack: Rc<RefCell<Vec<Option<P<ExternalSourceMapSource>>>>> =
        Rc::new(RefCell::new(Vec::new()));

    let handlers = if !has_external_sources {
        PrintHandlers::default()
    } else {
        let before_map = external_sources;
        let stack_before = Rc::clone(&active_ext_stack);
        let stack_after = Rc::clone(&active_ext_stack);
        let stack_mapper = Rc::clone(&active_ext_stack);

        PrintHandlers {
            on_before_emit_node: Some(Box::new(move |opt_node| {
                let pushed = opt_node.and_then(|n| before_map.get(&n).copied());
                stack_before.borrow_mut().push(pushed);
            })),
            on_after_emit_node: Some(Box::new(move |_| {
                let _ = stack_after.borrow_mut().pop();
            })),
            map_source_position: Some(Box::new(move |default_source: SourceMapSource, pos: u32| {
                if let Some(ext_src) = stack_mapper
                    .borrow()
                    .iter()
                    .rev()
                    .find_map(|entry| *entry)
                {
                    let dyn_src: SourceMapSource = ext_src.get();
                    return Some((dyn_src, pos));
                }
                Some((default_source, pos))
            })),
            ..PrintHandlers::default()
        }
    };

    let source_dir = fs.dirname_str(source_url.as_str());
    let file_basename = fs
        .relative_str(&source_dir, source_url.as_str())
        .into_string();
    let mut sm_gen = new_generator(
        &file_basename,
        "",
        &source_dir,
        ComparePathsOptions {
            use_case_sensitive_file_names: fs.is_case_sensitive(),
            current_directory: source_dir.clone(),
        },
    );
    let src_idx = sm_gen.add_source(source_url.as_str());
    let _ = sm_gen.set_source_content(src_idx, original_sf.text());

    let mut writer = new_text_writer("\n", 0);
    let mut printer = new_printer(printer_opts, handlers, Some(emit_context));
    printer.write(
        final_sf.as_node(),
        Some(final_sf),
        &mut *writer,
        Some(&mut sm_gen),
    );

    let raw_printed_js = apply_raw_template_overrides(writer.string());
    let tsrs_raw = sm_gen.raw_source_map();
    let raw_immediate_map = RawSourceMap {
        version: tsrs_raw.version,
        file: (!tsrs_raw.file.is_empty()).then_some(tsrs_raw.file),
        source_root: (!tsrs_raw.source_root.is_empty()).then_some(tsrs_raw.source_root),
        sources: tsrs_raw.sources,
        names: tsrs_raw.names,
        sources_content: tsrs_raw.sources_content,
        mappings: tsrs_raw.mappings,
    };
    let (printed_js, Some(immediate_map)) =
        escape_replacement_and_astral_chars_with_map(raw_printed_js, Some(raw_immediate_map))
    else {
        unreachable!()
    };

    // Fast zero-copy `&RawValue` 2-hop flattener when no external template sources exist
    if let Some(loader) = source_file_loader {
        let orig_text = original_sf.text();
        if !has_external_sources
            && immediate_map.sources.iter().all(|s| s == source_url.as_str())
            && let Some((map_path, upstream_json)) =
                loader.try_load_external_or_implied_map_json(source_url, orig_text)
        {
            let map_dir = fs.dirname_str(map_path.as_str());
            if let Some(fast_json) = merge_immediate_and_upstream_map_to_json(
                &immediate_map.mappings,
                &printed_js,
                orig_text,
                &upstream_json,
                &file_basename,
                &source_dir,
                &map_dir,
                fs,
            ) {
                let parsed = if want_parsed_map {
                    RawSourceMap::from_json(&fast_json).ok()
                } else {
                    None
                };
                return (printed_js, parsed, Some(fast_json));
            }
        }

        // General multi-hop / external-template flattener via `SourceFileLoader`
        let may_have_upstream_map = !immediate_map.sources.iter().all(|s| s == source_url.as_str())
            || orig_text.contains("sourceMappingURL=")
            || fs.exists(&fs.resolve(&[&format!("{source_url}.map")]));
        if may_have_upstream_map
            && let Some(loaded_sf) = loader.load_source_file(
                source_url,
                Some(printed_js.clone()),
                Some(MapAndPath {
                    map: immediate_map.clone(),
                    map_path: None,
                }),
            ) && !loaded_sf.flattened_mappings.is_empty()
            {
                let flattened = loaded_sf.render_flattened_source_map(fs);
                return (printed_js, Some(flattened), None);
            }
    }

    (printed_js, Some(immediate_map), None)
}

/// Escapes `U+FFFD` (`\uFFFD`, used in Angular i18n placeholder values) and supplementary-plane
/// astral characters (`c > U+FFFF`, encoded as UTF-16 surrogate pairs `\uXXXX\uYYYY`) to match
/// Angular's JS emitter (`jsescOption: { minimal: false }`) while keeping BMP identifiers like `ɵ`
/// unescaped, updating generated column offsets on any affected source-map lines.
fn escape_replacement_and_astral_chars_with_map(
    js: String,
    map: Option<RawSourceMap>,
) -> (String, Option<RawSourceMap>) {
    use std::fmt::Write as _;
    // Fast byte scan: `U+FFFD` is `[0xEF, 0xBF, 0xBD]` and supplementary-plane chars `> U+FFFF`
    // are 4-byte UTF-8 sequences starting with `>= 0xF0` (whereas ASCII and `ɵ` `[0xC9, 0xB5]`
    // are all `< 0xEF`).
    if !js.as_bytes().iter().any(|&b| b >= 0xEF)
        || !js.chars().any(|ch| ch == '\u{FFFD}' || ch > '\u{FFFF}')
    {
        return (js, map);
    }
    let mut out = String::with_capacity(js.len() + 32);
    for ch in js.chars() {
        if ch == '\u{FFFD}' {
            out.push_str("\\uFFFD");
        } else if ch > '\u{FFFF}' {
            let mut buf = [0u16; 2];
            for code_unit in ch.encode_utf16(&mut buf) {
                let _ = write!(out, "\\u{code_unit:04X}");
            }
        } else {
            out.push(ch);
        }
    }

    let adjusted_map = map.map(|mut m| {
        if let Ok(mut lines) = m.decode_mappings() {
            for (line_idx, raw_line) in js.split('\n').enumerate() {
                if !raw_line.chars().any(|ch| ch == '\u{FFFD}' || ch > '\u{FFFF}') {
                    continue;
                }
                let Some(segs) = lines.get_mut(line_idx) else {
                    continue;
                };
                let mut col_pairs: Vec<(usize, usize)> = vec![(0, 0)];
                let mut orig_u16 = 0usize;
                let mut new_u16 = 0usize;
                for ch in raw_line.chars() {
                    orig_u16 += ch.len_utf16();
                    new_u16 += if ch == '\u{FFFD}' {
                        6
                    } else if ch > '\u{FFFF}' {
                        12
                    } else {
                        ch.len_utf16()
                    };
                    col_pairs.push((orig_u16, new_u16));
                }
                for seg in segs {
                    if let Ok(idx) =
                        col_pairs.binary_search_by_key(&seg.generated_column, |&(o, _)| o)
                    {
                        seg.generated_column = col_pairs[idx].1;
                    } else if let Some(&(_, last_new)) = col_pairs
                        .iter()
                        .rfind(|&&(o, _)| o <= seg.generated_column)
                    {
                        seg.generated_column = last_new;
                    }
                }
            }
            m.mappings = crate::sourcemaps::encode_vlq_mappings(&lines);
        }
        m
    });

    (out, adjusted_map)
}

#[cfg(test)]
mod jsdoc_type_erasure_tests {
    use super::*;

    fn assert_valid_plain_js(code: &str, mode_label: &str) {
        assert!(
            !code.contains(": number")
                && !code.contains("<T,")
                && !code.contains("<T>")
                && !code.contains("<T, R>")
                && !code.contains("value: T")
                && !code.contains("): T")
                && !code.contains("\ntype "),
            "linked JS ({mode_label}) must not contain JSDoc-rehydrated TypeScript syntax:\n{code}"
        );
        let parse_opts = SourceFileParseOptions {
            file_name: "/out/linked.mjs".to_owned(),
            path: tsrs_core::tspath::Path::new("/out/linked.mjs"),
            ..SourceFileParseOptions::default()
        };
        let parsed = parse_source_file(parse_opts, code, ScriptKind::JS);
        assert!(
            parsed.diagnostics().is_empty(),
            "linked JS ({mode_label}) failed plain JS parse with diagnostics: {:#?}\nCode:\n{code}",
            parsed.diagnostics()
        );
    }

    #[test]
    fn linker_never_emits_jsdoc_rehydrated_typescript_syntax_in_any_mode() {
        let mjs_src = r#"import * as i0 from '@angular/core';

/** @typedef {{ id: string }} EntryMeta */

/**
 * @template T
 * @param {T} args
 */
const typeEventArgs = (args) => args;

/**
 * @template T
 * @param {T} value
 * @return {T}
 */
export function _makeNull(value) {
    return value;
}

class ActivityService {
    /**
     * @return {number}
     */
    get lastActivityTime() {
        return 42;
    }
}

/**
 * @template T, R
 */
export class DropdownLoaderDirective {
    static { this.ɵfac = i0.ɵɵngDeclareFactory({ minVersion: "12.0.0", version: "19.0.0", ngImport: i0, type: DropdownLoaderDirective, deps: [], target: i0.ɵɵFactoryTarget.Directive }); }
    static { this.ɵdir = i0.ɵɵngDeclareDirective({ minVersion: "14.0.0", version: "19.0.0", type: DropdownLoaderDirective, isStandalone: true, selector: "[dropdownLoader]", ngImport: i0 }); }
}

export class TableGridComponent {
    static { this.ɵfac = i0.ɵɵngDeclareFactory({ minVersion: "12.0.0", version: "19.0.0", ngImport: i0, type: TableGridComponent, deps: [], target: i0.ɵɵFactoryTarget.Component }); }
    static { this.ɵcmp = i0.ɵɵngDeclareComponent({ minVersion: "14.0.0", version: "19.0.0", type: TableGridComponent, isStandalone: true, selector: "lib-table-grid", ngImport: i0, template: "<div>grid</div>", isInline: false }); }
}

export { ActivityService, typeEventArgs };
"#;

        for (opt_bundling, source_mapping) in [
            (false, false),
            (false, true),
            (true, false),
            (true, true),
        ] {
            let opts = LinkerPluginOptions {
                optimize_for_bundling: opt_bundling,
                source_mapping: Some(source_mapping),
                ..LinkerPluginOptions::default()
            };
            let res = link_file_to_json(
                "/node_modules/private-ui-lib/fesm2022/private-ui-lib.mjs",
                mjs_src,
                &opts,
            )
            .expect("link_file_to_json should succeed");
            assert!(res.has_linked_declarations);
            assert!(res.code.contains("ɵɵdefineDirective"));
            assert!(res.code.contains("ɵɵdefineComponent"));
            assert_valid_plain_js(
                &res.code,
                &format!("optimizeForBundling={opt_bundling}, sourceMapping={source_mapping}"),
            );
        }
    }
}
