//! Parallel Rayon `@Component` metadata & resource analysis worker for
//! [`super::handler::ComponentDecoratorHandler`].

use std::cell::RefCell;

use ngrs_compiler::core::{SchemaMetadata, ViewEncapsulation};
use ngrs_compiler::output::output_ast::{Expression, WrappedNodeExpr};
use ngrs_compiler::render3::view::api::{
    DeclarationListEmitMode, R3ChangeDetectionMetadata, R3ComponentDeferMetadata,
    R3ComponentMetadata,
};
use tsrs_ast::is_array_literal_expression;
use tsrs_core::tspath::get_canonical_file_name;

use super::super::directive::shared::{
    DirectiveMetadataResult, ExtractDirectiveConfig, extract_directive_metadata,
    get_directive_undecorated_metadata_extractor,
};
use super::super::ng_module::handler::{
    AnalysisOutput, AsReflectionHost, ReferencesRegistry, extract_class_metadata, extract_schemas,
    resolve_providers_requiring_factory, wrap_function_expressions_in_parens,
};
use super::super::ng_module::module_with_providers::create_module_with_providers_resolver;
use super::animations::analyze_template_for_animations;
use super::diagnostics::check_custom_element_selector_for_errors;
use super::foreign_component::analyze_foreign_component_features;
use super::handler::ComponentHandlerOptions;
use super::metadata::ComponentAnalysisData;
use super::resources::{
    ComponentResourceLoader, ParsedTemplateWithSource, extract_component_resources, safe_abs_path,
    transform_decorator_resources,
};
use super::util::{
    collect_legacy_animation_names, extract_class_debug_info, extract_foreign_imports_from_ast,
    extract_host_binding_resources, legacy_animation_trigger_resolver,
    num_to_change_detection_strategy, num_to_view_encapsulation, resolve_enum_value,
    validate_and_flatten_component_imports,
};
use crate::diagnostics::{
    ErrorCode, FatalDiagnosticError, NgDiagnostic, make_diagnostic, make_related_information,
};
use crate::file_system::{is_file_system_configured, posix_relative, relative};
use crate::imports::{ImportedSymbolsTracker, ReferenceEmitter};
use crate::metadata::{
    create_foreign_component_matcher, extract_directive_type_check_meta, read_base_class,
};
use crate::partial_evaluator::{
    DependencyTracker, PartialEvaluator, combine_resolvers, create_forward_ref_resolver,
};
use crate::reflection::{ClassDeclaration, Decorator, ReflectionHost};
use crate::util::path::get_project_relative_path;

#[allow(clippy::too_many_arguments)]
pub(super) fn analyze_component_parallel_worker<H: ReflectionHost + ?Sized>(
    node: &ClassDeclaration,
    decorator: &Decorator,
    containing_file: &str,
    reflector: &H,
    evaluator: &PartialEvaluator<'_, H>,
    ref_emitter: &ReferenceEmitter<'_>,
    references_registry: &dyn ReferencesRegistry,
    dep_tracker: Option<&dyn DependencyTracker>,
    resource_loader: &dyn ComponentResourceLoader,
    import_tracker: &ImportedSymbolsTracker,
    options: &ComponentHandlerOptions,
    default_selector: &str,
    preanalyzed_tpl: ParsedTemplateWithSource,
) -> Result<AnalysisOutput<ComponentAnalysisData>, FatalDiagnosticError> {
    let extract_cfg = ExtractDirectiveConfig {
        is_core: options.is_core,
        annotate_for_closure_compiler: options.annotate_for_closure_compiler,
        compilation_mode: options.compilation_mode,
        default_selector: Some(default_selector.to_owned()),
        strict_standalone: options.strict_standalone,
        implicit_standalone_value: options.implicit_standalone_value,
        emit_declaration_only: options.emit_declaration_only,
        legacy_optional_chaining: options.legacy_optional_chaining,
        enable_css_var_namespacing: options.enable_css_var_namespacing,
    };
    let directive_outcome = extract_directive_metadata(
        node,
        decorator,
        reflector.as_reflection_host(),
        import_tracker,
        evaluator,
        ref_emitter,
        references_registry,
        &extract_cfg,
    )?;

    let dir_data = match directive_outcome {
        DirectiveMetadataResult::JitForced => {
            return Ok(AnalysisOutput::default());
        }
        DirectiveMetadataResult::Extracted(data) => *data,
    };

    let mut diagnostics: Vec<NgDiagnostic> = dir_data.diagnostics;
    let mut is_poisoned = false;
    let component = dir_data.decorator;
    let directive_meta = dir_data.metadata;

    let encapsulation = resolve_enum_value(
        evaluator,
        &component,
        "encapsulation",
        "ViewEncapsulation",
        options.is_core,
    )?
    .map_or(ViewEncapsulation::Emulated, num_to_view_encapsulation);

    let change_detection = resolve_enum_value(
        evaluator,
        &component,
        "changeDetection",
        "ChangeDetectionStrategy",
        options.is_core,
    )?
    .map(|n| R3ChangeDetectionMetadata::Strategy(num_to_change_detection_strategy(n)));

    let mut animations: Option<Expression> = None;
    let mut legacy_animation_trigger_names = None;
    if let Some(&anim_expr) = component.get("animations") {
        animations = Some(Expression::WrappedNode(WrappedNodeExpr::new(anim_expr)));
        let anim_resolver = legacy_animation_trigger_resolver();
        let anim_val = evaluator.evaluate_with_resolver(anim_expr, Some(&anim_resolver));
        let mut names = ngrs_compiler::render3::view::t2_api::LegacyAnimationTriggerNames {
            includes_dynamic_animations: false,
            static_trigger_names: Vec::new(),
        };
        collect_legacy_animation_names(&anim_val, &mut names);
        legacy_animation_trigger_names = Some(names);
    }

    let containing_abs = safe_abs_path(containing_file);
    let relative_context_file_path = options
        .root_dirs
        .iter()
        .fold(None::<String>, |prev, root_dir| {
            let candidate = if is_file_system_configured() {
                relative(&safe_abs_path(root_dir), &containing_abs).into_string()
            } else {
                posix_relative(root_dir, containing_abs.as_str()).into_string()
            };
            match prev {
                None => Some(candidate),
                Some(p) if candidate.len() < p.len() => Some(candidate),
                Some(p) => Some(p),
            }
        })
        .unwrap_or_else(|| containing_file.to_owned());

    let mut view_providers_requiring_factory = None;
    let mut wrapped_view_providers = None;
    if let Some(&vp_expr) = component.get("viewProviders") {
        view_providers_requiring_factory = Some(resolve_providers_requiring_factory(
            vp_expr,
            reflector,
            evaluator,
        ));
        let wrapped = if options.annotate_for_closure_compiler {
            wrap_function_expressions_in_parens(vp_expr, &tsrs_ast::NodeFactory::default())
        } else {
            vp_expr
        };
        wrapped_view_providers = Some(Expression::WrappedNode(WrappedNodeExpr::new(wrapped)));
    }

    let providers_requiring_factory = component
        .get("providers")
        .map(|&p_expr| resolve_providers_requiring_factory(p_expr, reflector, evaluator));

    let mut resolved_imports = None;
    let mut foreign_imports = None;
    let raw_imports = component.get("imports").copied();
    let raw_foreign_imports = component.get("foreignImports").copied();

    if (raw_imports.is_some() || raw_foreign_imports.is_some()) && !directive_meta.is_standalone {
        let (field_name, field_expr) = if let Some(e) = raw_imports {
            ("imports", e)
        } else {
            ("foreignImports", raw_foreign_imports.unwrap())
        };
        diagnostics.push(make_diagnostic(
            ErrorCode::ComponentNotStandalone,
            field_expr,
            format!("'{field_name}' is only valid on a component that is standalone."),
            Some(vec![make_related_information(
                node.name_node,
                "Did you forget to add 'standalone: true' to this @Component?",
            )]),
        ));
        is_poisoned = true;
    } else if raw_imports.is_some() || raw_foreign_imports.is_some() {
        let mut import_diags: Vec<NgDiagnostic> = Vec::new();

        if let Some(raw_foreign) = raw_foreign_imports
            && !options.emit_declaration_only
        {
            let extracted = extract_foreign_imports_from_ast(raw_foreign);
            import_diags.extend(extracted.diagnostics);
            foreign_imports = Some(extracted.foreign_imports);
        }

        if let Some(expr) = raw_imports {
            let mut fast_cached_ok = false;
            if is_array_literal_expression(expr) {
                let elems = expr.as_array_literal_expression().elements().nodes();
                if elems.iter().all(|&el| tsrs_ast::is_identifier(el)) {
                    let mut fast_vals = Vec::with_capacity(elems.len());
                    let mut all_cls_or_arr = true;
                    for &el in elems {
                        let v = evaluator.evaluate(el);
                        match &v {
                            crate::partial_evaluator::ResolvedValue::Reference(r)
                                if reflector.is_class(r.node) =>
                            {
                                fast_vals.push(v);
                            }
                            crate::partial_evaluator::ResolvedValue::Array(arr)
                                if arr.iter().all(|item| {
                                    matches!(
                                        item,
                                        crate::partial_evaluator::ResolvedValue::Reference(r)
                                            if reflector.is_class(r.node)
                                    )
                                }) =>
                            {
                                fast_vals.push(v);
                            }
                            _ => {
                                all_cls_or_arr = false;
                                break;
                            }
                        }
                    }
                    if all_cls_or_arr {
                        let flat = validate_and_flatten_component_imports(
                            &crate::partial_evaluator::ResolvedValue::Array(fast_vals),
                            expr,
                            false,
                        );
                        import_diags.extend(flat.diagnostics);
                        resolved_imports = Some(flat.imports);
                        fast_cached_ok = true;
                    }
                }
            }
            if !fast_cached_ok {
                let mwp_resolver =
                    create_module_with_providers_resolver(reflector, options.is_core);
                let ffr = create_forward_ref_resolver(options.is_core);
                let import_resolvers = combine_resolvers(vec![&mwp_resolver, &ffr]);
                let imported = evaluator.evaluate_with_resolver(expr, Some(&import_resolvers));
                if let Some(fatal) = mwp_resolver.take_fatal_error() {
                    return Err(fatal);
                }
                let flat = validate_and_flatten_component_imports(&imported, expr, false);
                import_diags.extend(flat.diagnostics);
                resolved_imports = Some(flat.imports);
            }
        }

        if !import_diags.is_empty() {
            is_poisoned = true;
            diagnostics.extend(import_diags);
        }
    }

    let schemas: Option<Vec<SchemaMetadata>> = if let Some(&schemas_expr) = component.get("schemas")
    {
        if !directive_meta.is_standalone {
            diagnostics.push(make_diagnostic(
                ErrorCode::ComponentNotStandalone,
                schemas_expr,
                "'schemas' is only valid on a component that is standalone.",
                None,
            ));
            None
        } else {
            Some(extract_schemas(schemas_expr, evaluator, "Component")?)
        }
    } else if directive_meta.is_standalone {
        Some(Vec::new())
    } else {
        None
    };

    let host_binding_nodes = super::metadata::HostBindingNodes {
        host_object_literal_bindings: dir_data.host_binding_nodes.host_object_literal_bindings,
        host_binding_decorators: dir_data.host_binding_nodes.host_binding_decorators,
        host_listener_decorators: dir_data.host_binding_nodes.host_listener_decorators,
        raw_nodes: dir_data.host_binding_nodes.raw_nodes,
    };
    let host_binding_resources = extract_host_binding_resources(&host_binding_nodes);

    let preanalyzed_styles = if !options.strip_styles && resource_loader.can_preprocess() {
        let mut processed_list: Option<Vec<String>> = None;
        let mut order_offset = 0usize;
        if component.contains_key("styles")
            && let Some(raw_styles) = super::resources::parse_directive_styles(
                &component,
                evaluator,
                options.compilation_mode,
            )?
            && !raw_styles.is_empty()
        {
            let mut processed = Vec::with_capacity(raw_styles.len());
            for style in raw_styles {
                let style_ctx = crate::resource::ResourceLoaderContext::new(
                    crate::resource::ComponentResourceType::Style,
                    containing_file,
                    node.name.clone(),
                )
                .with_order(order_offset);
                order_offset += 1;
                let compiled = resource_loader
                    .preprocess_inline(&style, &style_ctx)
                    .map_err(|msg| {
                        FatalDiagnosticError::new(
                            ErrorCode::ComponentResourceNotFound,
                            decorator.node,
                            msg,
                        )
                    })?;
                processed.push(compiled);
            }
            processed_list = Some(processed);
        }
        if !preanalyzed_tpl.parsed.styles.is_empty() {
            let list = processed_list.get_or_insert_with(Vec::new);
            let tpl_containing = match &preanalyzed_tpl.source_mapping {
                super::resources::SourceMapping::External { template_url, .. } => {
                    template_url.as_str()
                }
                _ => containing_file,
            };
            for style in &preanalyzed_tpl.parsed.styles {
                let style_ctx = crate::resource::ResourceLoaderContext::new(
                    crate::resource::ComponentResourceType::Style,
                    tpl_containing,
                    node.name.clone(),
                )
                .with_order(order_offset);
                order_offset += 1;
                let compiled = resource_loader
                    .preprocess_inline(style, &style_ctx)
                    .map_err(|msg| {
                        FatalDiagnosticError::new(
                            ErrorCode::ComponentResourceNotFound,
                            decorator.node,
                            msg,
                        )
                    })?;
                list.push(compiled);
            }
        }
        Some(processed_list)
    } else {
        None
    };

    let extracted_res = extract_component_resources(
        node,
        decorator,
        &component,
        containing_file,
        evaluator,
        dep_tracker,
        resource_loader,
        None,
        Some(host_binding_resources),
        options.default_preserve_whitespaces,
        options.extract_template_options(),
        options.compilation_mode,
        options.external_runtime_styles,
        options.strip_styles,
        Some(preanalyzed_tpl),
        preanalyzed_styles,
    )?;

    diagnostics.extend(extracted_res.diagnostics);
    is_poisoned |= extracted_res.is_poisoned;

    let template = extracted_res.template;
    let styles = extracted_res.styles;
    let external_styles = extracted_res.external_styles;

    if let Some(&anim_expr) = component.get("animations") {
        let anim_analysis = analyze_template_for_animations(template.nodes());
        if anim_analysis.has_animations {
            diagnostics.push(make_diagnostic(
                ErrorCode::ComponentAnimationsConflict,
                anim_expr,
                "A component cannot have both the '@Component.animations' property (legacy animations) and use 'animate.enter' or 'animate.leave' in the template.",
                None,
            ));
            is_poisoned = true;
        }
    }

    let foreign_matcher = create_foreign_component_matcher(foreign_imports.as_deref());
    let foreign_diags = analyze_foreign_component_features(&template, foreign_matcher.as_ref());
    if !foreign_diags.is_empty() {
        is_poisoned = true;
        diagnostics.extend(foreign_diags);
    }

    if (encapsulation == ViewEncapsulation::ShadowDom
        || encapsulation == ViewEncapsulation::ExperimentalIsolatedShadowDom)
        && let Some(sel) = directive_meta.selector.as_deref()
        && let Some(sel_error) = check_custom_element_selector_for_errors(sel)
    {
        diagnostics.push(make_diagnostic(
            ErrorCode::ComponentInvalidShadowDomSelector,
            component.get("selector").copied().unwrap_or(decorator.node),
            sel_error,
            None,
        ));
    }

    let tpl_path_for_rel = extracted_res
        .resources
        .template
        .as_ref()
        .and_then(|r| r.path.as_ref().map(|p| p.as_str().to_owned()))
        .unwrap_or_else(|| containing_file.to_owned());
    let canonical_fn =
        |p: &str| get_canonical_file_name(p, options.use_case_sensitive_file_names);
    let relative_template_path =
        get_project_relative_path(&tpl_path_for_rel, &options.root_dirs, canonical_fn);

    let class_metadata = if options.include_class_metadata {
        let undecorated_extractor = get_directive_undecorated_metadata_extractor(
            reflector.as_reflection_host(),
            import_tracker,
        );
        let undecorated_err: RefCell<Option<FatalDiagnosticError>> = RefCell::new(None);
        let res = extract_class_metadata(
            node,
            reflector,
            options.is_core,
            options.annotate_for_closure_compiler,
            |dec| transform_decorator_resources(dec, &component, &styles, &template),
            |member| match undecorated_extractor(member) {
                Ok(v) => v,
                Err(e) => {
                    if undecorated_err.borrow().is_none() {
                        *undecorated_err.borrow_mut() = Some(e);
                    }
                    None
                }
            },
        )?;
        if let Some(err) = undecorated_err.into_inner() {
            return Err(err);
        }
        res
    } else {
        None
    };

    let class_debug_info = extract_class_debug_info(
        node,
        options.effective_hmr_root_dirs(),
        canonical_fn,
        options.forbid_orphan_rendering,
    );

    let type_check_meta =
        extract_directive_type_check_meta(node, &dir_data.inputs, reflector.as_reflection_host());
    let base_class = read_base_class(node, reflector.as_reflection_host());

    let meta = R3ComponentMetadata {
        directive: directive_meta,
        template: template.to_r3_template_metadata(),
        declarations: Vec::new(),
        defer: R3ComponentDeferMetadata::PerBlock { blocks: Vec::new() },
        declaration_list_emit_mode: DeclarationListEmitMode::Direct,
        styles,
        external_styles: Some(external_styles),
        encapsulation,
        animations,
        view_providers: wrapped_view_providers,
        relative_context_file_path,
        i18n_use_external_ids: options.i18n_use_external_ids,
        change_detection,
        relative_template_path,
        has_directive_dependencies: true,
        raw_imports: raw_imports.map(|e| Expression::WrappedNode(WrappedNodeExpr::new(e))),
        foreign_imports: None,
        enable_template_source_locations: Some(options.enable_template_source_locations),
    };

    let is_standalone = meta.directive.is_standalone;

    Ok(AnalysisOutput {
        analysis: Some(ComponentAnalysisData {
            meta,
            base_class,
            type_check_meta,
            template,
            class_metadata,
            class_debug_info,
            inputs: dir_data.inputs,
            input_field_names_from_metadata_array: dir_data.input_field_names_from_metadata_array,
            outputs: dir_data.outputs,
            providers_requiring_factory,
            view_providers_requiring_factory,
            resources: extracted_res.resources,
            style_urls: Some(extracted_res.style_urls),
            inline_styles: extracted_res.inline_styles,
            is_poisoned,
            legacy_animation_trigger_names,
            raw_imports,
            resolved_imports,
            foreign_imports,
            raw_deferred_imports: None,
            resolved_deferred_imports: None,
            resolved_deferred_imports_by_block: None,
            explicitly_deferred_types: None,
            explicitly_deferred_types_by_block: None,
            schemas,
            decorator: Some(decorator.node),
            decorator_fields: component,
            host_directives: dir_data.host_directives,
            raw_host_directives: dir_data.raw_host_directives,
            host_binding_nodes,
        }),
        diagnostics: (!diagnostics.is_empty()).then_some(diagnostics),
        is_standalone,
    })
}
