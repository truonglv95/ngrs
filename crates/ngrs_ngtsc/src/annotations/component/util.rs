//! Component annotation utilities: legacy animation trigger resolution, `imports` /
//! `deferredImports` / `foreignImports` extraction, directive base metadata extraction,
//! enum evaluation, host directives validation, and debug info generation.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/component/src/util.ts` plus component-side
//! directive/common extraction helpers.

use std::sync::Arc;

use indexmap::{IndexMap, IndexSet};
use ngrs_compiler::core::{ChangeDetectionStrategy, ViewEncapsulation};
use ngrs_compiler::output::output_ast::{
    self as o, Expression, ExpressionType, ExternalExpr, TransplantedType, Type,
    TypeModifier, WrappedNodeExpr,
};
use ngrs_compiler::property_mapping::{ClassPropertyMapping, InputOrOutput, MappedPropertyValue};
use ngrs_compiler::render3::r3_class_debug_info_compiler::R3ClassDebugInfo;
use ngrs_compiler::render3::r3_factory::{
    FactoryTarget, R3ConstructorFactoryMetadata, R3DependencyMetadata as R3FactoryDepMeta,
    R3FactoryDeps, R3FactoryMetadata,
};
use ngrs_compiler::render3::util::{
    ForwardRefHandling, R3Reference, create_may_be_forward_ref_expression,
};
use ngrs_compiler::render3::view::api::{
    R3ControlCreateMetadata, R3DirectiveDeps, R3DirectiveMetadata, R3HostDirectiveMetadata,
    R3HostMetadata, R3InputMetadata, R3LifecycleMetadata, R3QueryMetadata, R3QueryPredicate,
};
use ngrs_compiler::render3::view::compiler::{
    HostBindingValue, parse_host_bindings, verify_host_bindings,
};
use ngrs_compiler::render3::view::t2_api::LegacyAnimationTriggerNames;
use ngrs_compiler::typecheck::host_bindings::{
    HostBindingDecorator, HostListenerDecorator, HostObjectLiteralBinding, SourceNode,
    StaticSourceNode, StaticSourceNodeKind,
};
use ngrs_compiler::util::{ParseLocation, ParseSourceFile, ParseSourceSpan};
use tsrs_ast::{
    Kind, ModifierFlags, Node, SourceFile, get_source_file_of_node, has_syntactic_modifier,
    is_array_literal_expression, is_call_expression, is_identifier, is_object_literal_expression,
    is_property_assignment, is_spread_assignment, is_spread_element, is_string_literal,
    is_string_literal_like,
};
use tsrs_core::P;

use super::super::ng_module::handler::{
    AsReflectionHost, CompilationMode, CompileResult, InjectableClassRegistry, ReferencesRegistry,
    create_value_has_wrong_type_error, get_constructor_dependencies,
    is_angular_core_reference_with_potential_aliasing, is_angular_decorator,
    is_expression_forward_reference, to_r3_reference, unwrap_constructor_dependencies,
    validate_constructor_dependencies, wrap_function_expressions_in_parens, wrap_type_reference,
};
use super::super::ng_module::module_with_providers::{
    as_resolved_module_with_providers, is_resolved_module_with_providers,
    promote_to_class_reference,
};
use super::metadata::{ForeignComponentMeta, HostBindingNodes};
use super::resources::assert_local_compilation_unresolved_const;
use crate::diagnostics::{
    ErrorCode, FatalDiagnosticError, NgDiagnostic, make_diagnostic, make_related_information,
};
use crate::imports::{
    CORE_MODULE, ImportedFile, ImportedSymbolsTracker, ModuleResolver, Reference, ReferenceEmitter,
};
use crate::metadata::{
    DecoratorInputTransform, DirectiveMeta, HostDirectiveMeta, HostDirectiveTarget, InputMapping,
    MetadataReader, Resource, flatten_inherited_directive_metadata,
    is_host_directive_meta_for_global_mode, read_base_class,
};
use crate::partial_evaluator::{
    DynamicValue, ForeignFunctionResolver, PartialEvaluator, ResolvedValue, ResolvedValueMap,
    create_forward_ref_resolver, try_unwrap_forward_ref, unwrap_expression,
};
use crate::reflection::{
    ClassDeclaration, ClassMember, ClassMemberKind, Decorator, ReflectionHost,
    reflect_object_literal,
};
use crate::scope::{DeclarationData, LocalModuleScopeRegistry};
use crate::util::path::get_project_relative_path;
use crate::util::typescript::{
    get_source_file, line_and_character_of_position, node_start,
};
use crate::validation::{
    INPUT_INITIALIZER_FN, MODEL_INITIALIZER_FN, OUTPUT_INITIALIZER_FNS, QUERY_INITIALIZER_FNS,
    try_parse_initializer_api,
};

// ============================================================================
// Port of `annotations/component/src/util.ts`
// ============================================================================

/// Collects static animation trigger names and dynamic flags from `value`.
///
/// Mirrors `collectLegacyAnimationNames` in
/// `@angular/compiler-cli/src/ngtsc/annotations/component/src/util.ts`.
pub fn collect_legacy_animation_names(
    value: &ResolvedValue,
    legacy_animation_trigger_names: &mut LegacyAnimationTriggerNames,
) {
    match value {
        ResolvedValue::Map(map) => {
            if let Some(name) = map.get("name").and_then(ResolvedValue::as_string) {
                legacy_animation_trigger_names
                    .static_trigger_names
                    .push(name.to_owned());
            } else {
                legacy_animation_trigger_names.includes_dynamic_animations = true;
            }
        }
        ResolvedValue::Array(items) => {
            for item in items {
                collect_legacy_animation_names(item, legacy_animation_trigger_names);
            }
        }
        _ => {
            legacy_animation_trigger_names.includes_dynamic_animations = true;
        }
    }
}

/// Returns `true` if `reference` points to `symbol_name` owned by `@angular/animations`.
///
/// Mirrors `isLegacyAngularAnimationsReference` in `util.ts`.
#[inline]
pub fn is_legacy_angular_animations_reference(reference: &Reference, symbol_name: &str) -> bool {
    reference.owned_by_module_guess() == Some("@angular/animations")
        && reference.debug_name() == Some(symbol_name)
}

/// [`ForeignFunctionResolver`] resolving `@angular/animations`'s `trigger('name', ...)` calls to
/// `{ name: <resolved> }`.
///
/// Mirrors `legacyAnimationTriggerResolver` in `util.ts`.
#[derive(Debug, Clone, Copy, Default)]
pub struct LegacyAnimationTriggerResolver;

impl ForeignFunctionResolver for LegacyAnimationTriggerResolver {
    fn resolve(
        &self,
        fn_ref: &Reference,
        call_expr: P<Node>,
        resolve_expr: &mut dyn FnMut(P<Node>) -> ResolvedValue,
        unresolvable: DynamicValue,
    ) -> ResolvedValue {
        if !is_legacy_angular_animations_reference(fn_ref, "trigger")
            || !is_call_expression(call_expr)
        {
            return ResolvedValue::Dynamic(Box::new(unresolvable));
        }
        let args = call_expr.as_call_expression().arguments().nodes();
        let Some(&trigger_name_expr) = args.first() else {
            return ResolvedValue::Dynamic(Box::new(unresolvable));
        };
        let mut res = ResolvedValueMap::new();
        res.insert("name".to_owned(), resolve_expr(trigger_name_expr));
        ResolvedValue::Map(res)
    }
}

/// Returns a [`LegacyAnimationTriggerResolver`].
#[inline]
pub const fn legacy_animation_trigger_resolver() -> LegacyAnimationTriggerResolver {
    LegacyAnimationTriggerResolver
}

/// Output of [`validate_and_flatten_component_imports`].
///
/// Mirrors `FlattenedImports` in `util.ts`.
#[derive(Debug, Clone)]
pub struct FlattenedImports {
    pub imports: Vec<Reference<ClassDeclaration>>,
    pub imports_by_block: Option<IndexMap<String, Vec<Reference<ClassDeclaration>>>>,
    pub diagnostics: Vec<NgDiagnostic>,
}

/// Validates and flattens `@Component.imports` (array of classes/nested arrays) or
/// `@Component.deferredImports` (object mapping block names to arrays, or array).
///
/// Mirrors `validateAndFlattenComponentImports` in `util.ts`.
pub fn validate_and_flatten_component_imports(
    imports: &ResolvedValue,
    expr: P<Node>,
    is_deferred: bool,
) -> FlattenedImports {
    let mut flattened: Vec<Reference<ClassDeclaration>> = Vec::new();
    let mut diagnostics: Vec<NgDiagnostic> = Vec::new();

    let error_message = if is_deferred {
        "'deferredImports' must be an object mapping block names to dependency arrays."
    } else {
        "'imports' must be an array of components, directives, pipes, or NgModules."
    };

    if is_deferred {
        if let ResolvedValue::Map(map) = imports {
            let mut imports_by_block: IndexMap<String, Vec<Reference<ClassDeclaration>>> =
                IndexMap::new();
            for (block_name, block_value) in map {
                let mut prop_expr = expr;
                if is_object_literal_expression(expr) {
                    for &prop in expr.as_object_literal_expression().properties().nodes() {
                        if is_property_assignment(prop) {
                            let name_node = prop.as_property_assignment().name();
                            if (is_identifier(name_node) || is_string_literal(name_node))
                                && name_node.text() == block_name
                            {
                                prop_expr = prop.as_property_assignment().initializer();
                                break;
                            }
                        }
                    }
                }

                let sub = validate_and_flatten_component_imports(block_value, prop_expr, false);
                diagnostics.extend(sub.diagnostics);
                for block_imp in &sub.imports {
                    if !flattened.iter().any(|existing| existing.node == block_imp.node) {
                        flattened.push(block_imp.clone());
                    }
                }
                imports_by_block.insert(block_name.clone(), sub.imports);
            }

            return FlattenedImports {
                imports: flattened,
                imports_by_block: Some(imports_by_block),
                diagnostics,
            };
        }

        let err = create_value_has_wrong_type_error(expr, imports, error_message).to_diagnostic();
        return FlattenedImports {
            imports: Vec::new(),
            imports_by_block: None,
            diagnostics: vec![err],
        };
    }

    let ResolvedValue::Array(items) = imports else {
        let err = create_value_has_wrong_type_error(expr, imports, error_message).to_diagnostic();
        return FlattenedImports {
            imports: Vec::new(),
            imports_by_block: None,
            diagnostics: vec![err],
        };
    };

    let direct_array_elems = if is_array_literal_expression(expr) {
        let elems = expr.as_array_literal_expression().elements().nodes();
        if elems.len() == items.len() && !elems.iter().copied().any(is_spread_assignment) && !elems.iter().copied().any(is_spread_element) {
            Some(elems)
        } else {
            None
        }
    } else {
        None
    };

    for (idx, item) in items.iter().enumerate() {
        let ref_expr = direct_array_elems.map_or(expr, |elems| elems[idx]);

        match item {
            ResolvedValue::Array(_) => {
                let child = validate_and_flatten_component_imports(item, ref_expr, is_deferred);
                flattened.extend(child.imports);
                diagnostics.extend(child.diagnostics);
            }
            ResolvedValue::Reference(raw_ref) => {
                if let Some(cls) = ClassDeclaration::try_from_node(raw_ref.node) {
                    flattened.push(promote_to_class_reference(raw_ref, cls, false));
                } else {
                    diagnostics.push(
                        create_value_has_wrong_type_error(
                            raw_ref.get_origin_for_diagnostics(expr, None),
                            item,
                            error_message,
                        )
                        .to_diagnostic(),
                    );
                }
            }
            other if is_likely_module_with_providers(other) => {
                let mut origin = expr;
                if let ResolvedValue::Synthetic(sv) = other
                    && let Some(mwp) = as_resolved_module_with_providers(sv)
                {
                    origin = get_origin_node_for_diagnostics(mwp.mwp_call, expr);
                }
                diagnostics.push(make_diagnostic(
                    ErrorCode::ComponentUnknownImport,
                    origin,
                    "Component imports contains a ModuleWithProviders value, likely the result of a 'Module.forRoot()'-style call. \
                     These calls are not used to configure components and are not valid in standalone component imports - \
                     consider importing them in the application bootstrap instead.",
                    None,
                ));
            }
            other => {
                let (diag_node, diag_val) = get_diagnostic_origin(other, expr, ref_expr, imports);
                diagnostics.push(
                    create_value_has_wrong_type_error(diag_node, diag_val, error_message)
                        .to_diagnostic(),
                );
            }
        }
    }

    FlattenedImports {
        imports: flattened,
        imports_by_block: None,
        diagnostics,
    }
}

/// Output of [`extract_foreign_imports_from_ast`].
#[derive(Debug, Clone)]
pub struct ExtractedForeignImports {
    pub foreign_imports: Vec<ForeignComponentMeta>,
    pub diagnostics: Vec<NgDiagnostic>,
}

/// Syntactically extracts `foreignImports: [myImport(MyComponent)]` entries.
///
/// Mirrors `extractForeignImportsFromAst` in `util.ts`.
pub fn extract_foreign_imports_from_ast(expr: P<Node>) -> ExtractedForeignImports {
    let mut foreign_imports = Vec::new();
    let mut diagnostics = Vec::new();

    let unwrapped_expr = unwrap_expression(expr);
    if !is_array_literal_expression(unwrapped_expr) {
        diagnostics.push(make_diagnostic(
            ErrorCode::ValueHasWrongType,
            expr,
            "'foreignImports' must be an array of foreign imports, e.g. 'foreignImports: [myImport(MyComponent)]'.",
            None,
        ));
        return ExtractedForeignImports {
            foreign_imports,
            diagnostics,
        };
    }

    for &element in unwrapped_expr
        .as_array_literal_expression()
        .elements()
        .nodes()
    {
        let unwrapped_el = unwrap_expression(element);
        if !is_call_expression(unwrapped_el) {
            diagnostics.push(make_diagnostic(
                ErrorCode::ValueHasWrongType,
                element,
                "Each foreign import must be a call expression, e.g. 'myImport(MyComponent)'.",
                None,
            ));
            continue;
        }

        let call = unwrapped_el.as_call_expression();
        let callee = unwrap_expression(call.expression());
        if !is_identifier(callee) {
            diagnostics.push(make_diagnostic(
                ErrorCode::ValueHasWrongType,
                call.expression(),
                "The foreign import function must be a simple identifier, e.g. 'myImport(MyComponent)'.",
                None,
            ));
            continue;
        }

        let args = call.arguments().nodes();
        if args.len() != 1 {
            diagnostics.push(make_diagnostic(
                ErrorCode::ValueHasWrongType,
                element,
                "Foreign import calls must receive exactly one argument, e.g. 'myImport(MyComponent)'.",
                None,
            ));
            continue;
        }

        let arg = unwrap_expression(args[0]);
        if !is_identifier(arg) {
            diagnostics.push(make_diagnostic(
                ErrorCode::ValueHasWrongType,
                args[0],
                "The component reference passed to the foreign import must be a simple identifier, e.g. 'myImport(MyComponent)'.",
                None,
            ));
            continue;
        }

        foreign_imports.push(ForeignComponentMeta::new(arg.text(), element));
    }

    ExtractedForeignImports {
        foreign_imports,
        diagnostics,
    }
}

fn get_diagnostic_origin<'a>(
    ref_val: &'a ResolvedValue,
    expr: P<Node>,
    ref_expr: P<Node>,
    fallback_val: &'a ResolvedValue,
) -> (P<Node>, &'a ResolvedValue) {
    if let ResolvedValue::Dynamic(dyn_val) = ref_val
        && is_within_expression(dyn_val.node, expr)
    {
        (dyn_val.node, ref_val)
    } else if ref_expr != expr {
        (ref_expr, ref_val)
    } else {
        (expr, fallback_val)
    }
}

fn is_within_expression(node: P<Node>, expr: P<Node>) -> bool {
    let mut current = Some(node);
    while let Some(curr) = current {
        if curr == expr {
            return true;
        }
        current = curr.parent();
    }
    false
}

fn is_likely_module_with_providers(value: &ResolvedValue) -> bool {
    match value {
        ResolvedValue::Synthetic(sv) => is_resolved_module_with_providers(sv),
        ResolvedValue::Map(map) => map.contains_key("ngModule"),
        _ => false,
    }
}

pub fn get_origin_node_for_diagnostics(expr: P<Node>, container: P<Node>) -> P<Node> {
    let expr_sf = get_source_file_of_node(expr);
    let container_sf = get_source_file_of_node(container);
    if expr_sf.is_some()
        && expr_sf == container_sf
        && let (Some(ep), Some(ee), Some(cp), Some(ce)) = (
            expr.pos().source_offset(),
            expr.end().source_offset(),
            container.pos().source_offset(),
            container.end().source_offset(),
        )
        && ep >= cp
        && ee <= ce
    {
        expr
    } else {
        container
    }
}

// ============================================================================
// Component Directive Base Metadata, Enum, Host & Diagnostic Helpers
// ============================================================================

/// Extracted base directive metadata for `@Component`.
#[derive(Debug, Clone)]
pub enum ExtractedDirectiveOutcome {
    JitForced,
    Analyzed(Box<ExtractedDirectiveData>),
}

/// Base `@Directive` fields extracted from a `@Component` class and decorator.
#[derive(Debug, Clone)]
pub struct ExtractedDirectiveData {
    pub decorator_fields: IndexMap<String, P<Node>>,
    pub metadata: R3DirectiveMetadata,
    pub inputs: ClassPropertyMapping<InputMapping>,
    pub outputs: ClassPropertyMapping<InputOrOutput>,
    pub is_structural: bool,
    pub host_directives: Option<Vec<HostDirectiveMeta>>,
    pub raw_host_directives: Option<P<Node>>,
    pub input_field_names_from_metadata_array: IndexSet<String>,
    pub host_binding_nodes: HostBindingNodes,
    pub diagnostics: Option<Vec<NgDiagnostic>>,
}

/// Extracts all `@Directive`-inherited metadata (`selector`, `inputs`, `outputs`, `queries`,
/// `viewQueries`, `host`, `exportAs`, `providers`, `standalone`, `hostDirectives`, `ngOnChanges`,
/// `usesInheritance`, constructor DI) for a `@Component` class.
#[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
pub fn extract_component_directive_metadata<H: ReflectionHost + ?Sized>(
    clazz: &ClassDeclaration,
    decorator: &Decorator,
    reflector: &H,
    import_tracker: &ImportedSymbolsTracker,
    evaluator: &PartialEvaluator<'_, H>,
    ref_emitter: &ReferenceEmitter<'_>,
    references_registry: &dyn ReferencesRegistry,
    is_core: bool,
    annotate_for_closure_compiler: bool,
    compilation_mode: CompilationMode,
    default_selector: Option<&str>,
    strict_standalone: bool,
    implicit_standalone_value: bool,
    emit_declaration_only: bool,
    legacy_optional_chaining: bool,
) -> Result<ExtractedDirectiveOutcome, FatalDiagnosticError> {
    let directive_map = match decorator.args.as_deref() {
        None | Some([]) => IndexMap::new(),
        Some([single]) => {
            let meta = unwrap_expression(*single);
            if !is_object_literal_expression(meta) {
                return Err(FatalDiagnosticError::new(
                    ErrorCode::DecoratorArgNotLiteral,
                    meta,
                    format!("@{} argument must be an object literal", decorator.name),
                ));
            }
            reflect_object_literal(meta)
        }
        Some(_) => {
            return Err(FatalDiagnosticError::new(
                ErrorCode::DecoratorArityWrong,
                decorator.node,
                format!("Incorrect number of arguments to @{} decorator", decorator.name),
            ));
        }
    };

    if directive_map.contains_key("jit") {
        return Ok(ExtractedDirectiveOutcome::JitForced);
    }

    let members = reflector.get_members_of_class(clazz);

    // 1. Parse inputs + outputs + signal initializers
    let (inputs_from_meta, input_field_names_from_metadata_array) =
        parse_inputs_array(clazz, &directive_map, evaluator, reflector, compilation_mode, emit_declaration_only)?;
    let mut all_inputs = inputs_from_meta.clone();

    let mut all_outputs = parse_outputs_array(&directive_map, evaluator)?;
    let outputs_from_meta_keys: IndexSet<String> = all_outputs.keys().cloned().collect();

    let mut content_queries: Vec<R3QueryMetadata> = Vec::new();
    let mut view_queries: Vec<R3QueryMetadata> = Vec::new();

    parse_member_bindings_and_queries(
        clazz,
        decorator,
        &members,
        reflector,
        import_tracker,
        evaluator,
        is_core,
        compilation_mode,
        emit_declaration_only,
        &inputs_from_meta,
        &outputs_from_meta_keys,
        &mut all_inputs,
        &mut all_outputs,
        &mut content_queries,
        &mut view_queries,
    )?;

    if let Some(&queries_expr) = directive_map.get("queries") {
        let signal_query_names: IndexSet<String> = view_queries
            .iter()
            .chain(content_queries.iter())
            .filter(|q| q.is_signal)
            .map(|q| q.property_name.clone())
            .collect();
        let (dec_content, dec_view) =
            extract_queries_from_decorator(queries_expr, reflector, evaluator, is_core);
        for (q_expr, q_meta) in dec_content {
            if signal_query_names.contains(&q_meta.property_name) {
                return Err(FatalDiagnosticError::new(
                    ErrorCode::InitializerApiDecoratorMetadataCollision,
                    q_expr,
                    format!(
                        "Query is declared multiple times. \"@{}\" declares a query for the same property.",
                        decorator.name
                    ),
                ));
            }
            content_queries.push(q_meta);
        }
        for (q_expr, q_meta) in dec_view {
            if signal_query_names.contains(&q_meta.property_name) {
                return Err(FatalDiagnosticError::new(
                    ErrorCode::InitializerApiDecoratorMetadataCollision,
                    q_expr,
                    format!(
                        "Query is declared multiple times. \"@{}\" declares a query for the same property.",
                        decorator.name
                    ),
                ));
            }
            view_queries.push(q_meta);
        }
    }

    let inputs = ClassPropertyMapping::from_mapped_object(
        all_inputs
            .into_iter()
            .map(|(k, v)| (k, MappedPropertyValue::Entry(v))),
    );
    let outputs = ClassPropertyMapping::from_mapped_object(
        all_outputs
            .into_iter()
            .map(|(k, v)| (k, MappedPropertyValue::Entry(v))),
    );

    // 2. Selector
    let mut selector: Option<String> = default_selector.map(str::to_owned);
    if let Some(&sel_expr) = directive_map.get("selector") {
        let resolved = evaluator.evaluate(sel_expr);
        assert_local_compilation_unresolved_const(
            compilation_mode,
            &resolved,
            None,
            "Unresolved identifier found for @Component.selector field! Did you \
             import this identifier from a file outside of the compilation unit? \
             This is not allowed when Angular compiler runs in local mode. Possible \
             solutions: 1) Move the declarations into a file within the compilation \
             unit, 2) Inline the selector",
        )?;
        let Some(s) = resolved.as_string() else {
            return Err(create_value_has_wrong_type_error(
                sel_expr,
                &resolved,
                "selector must be a string",
            ));
        };
        selector = if s.is_empty() {
            default_selector.map(str::to_owned)
        } else {
            Some(s.to_owned())
        };
        if selector.is_none() {
            return Err(FatalDiagnosticError::new(
                ErrorCode::DirectiveMissingSelector,
                sel_expr,
                format!("Directive {} has no selector, please add it!", clazz.name),
            ));
        }
    }

    // 3. Host bindings
    let mut host_binding_nodes = HostBindingNodes::default();
    let host = extract_host_bindings(
        clazz,
        &members,
        evaluator,
        is_core,
        compilation_mode,
        &mut host_binding_nodes,
        &directive_map,
    )?;

    // 4. Providers
    let providers = directive_map.get("providers").map(|&prov_expr| {
        let wrapped = if annotate_for_closure_compiler {
            wrap_function_expressions_in_parens(prov_expr, &tsrs_ast::NodeFactory::default())
        } else {
            prov_expr
        };
        Expression::WrappedNode(WrappedNodeExpr::new(wrapped))
    });

    // 5. Lifecycle & controlCreate
    let uses_on_changes = members
        .iter()
        .any(|m| !m.is_static && m.kind == ClassMemberKind::Method && m.name == "ngOnChanges");
    let control_create = extract_control_directive_definition(&members);

    // 6. exportAs
    let mut export_as: Option<Vec<String>> = None;
    if let Some(&export_expr) = directive_map.get("exportAs") {
        let resolved = evaluator.evaluate(export_expr);
        assert_local_compilation_unresolved_const(
            compilation_mode,
            &resolved,
            None,
            "Unresolved identifier found for exportAs field!",
        )?;
        let Some(s) = resolved.as_string() else {
            return Err(create_value_has_wrong_type_error(
                export_expr,
                &resolved,
                "exportAs must be a string",
            ));
        };
        export_as = Some(s.split(',').map(|p| p.trim().to_owned()).collect());
    }

    // 7. Constructor DI
    let raw_ctor_deps = get_constructor_dependencies(clazz, reflector, is_core)?;
    let deps = if selector.is_some() {
        match validate_constructor_dependencies(clazz, raw_ctor_deps)? {
            Some(valid) => R3DirectiveDeps::Valid(valid),
            None => R3DirectiveDeps::None,
        }
    } else {
        unwrap_constructor_dependencies(raw_ctor_deps)
    };

    let is_structural = matches!(&deps, R3DirectiveDeps::Valid(list) if list.iter().any(|dep| {
        matches!(
            &dep.token,
            Some(Expression::External(ext))
                if ext.value.module_name.as_deref() == Some(CORE_MODULE)
                    && ext.value.name.as_deref() == Some("TemplateRef")
        )
    }));

    // 8. Standalone
    let mut is_standalone = implicit_standalone_value;
    let mut diagnostics: Vec<NgDiagnostic> = Vec::new();
    if let Some(&sa_expr) = directive_map.get("standalone") {
        let resolved = evaluator.evaluate(sa_expr);
        let Some(b) = resolved.as_bool() else {
            return Err(create_value_has_wrong_type_error(
                sa_expr,
                &resolved,
                "standalone flag must be a boolean",
            ));
        };
        is_standalone = b;
        if !is_standalone && strict_standalone {
            diagnostics.push(make_diagnostic(
                ErrorCode::NonStandaloneNotAllowed,
                sa_expr,
                "Only standalone components/directives are allowed when 'strictStandalone' is enabled.",
                None,
            ));
        }
    }

    // 9. Inheritance & hostDirectives
    let uses_inheritance = reflector.has_base_class(clazz);
    let source_file = get_source_file(clazz.node)
        .expect("ClassDeclaration must belong to a SourceFile");
    let type_ref = wrap_type_reference(clazz);

    let raw_host_directives = directive_map.get("hostDirectives").copied();
    let host_directives = if let Some(raw_hd) = raw_host_directives {
        if emit_declaration_only {
            None
        } else {
            let hd_list = extract_host_directives(raw_hd, evaluator, compilation_mode)?;
            if compilation_mode != CompilationMode::Local && !hd_list.is_empty() {
                let refs: Vec<Reference<ClassDeclaration>> = hd_list
                    .iter()
                    .filter_map(|hd| hd.directive.as_reference().cloned())
                    .collect();
                references_registry.add_class_references(clazz.node, &refs);
            }
            Some(hd_list)
        }
    } else {
        None
    };

    let r3_host_directives = if let Some(hd_list) = &host_directives {
        let mut r3_list = Vec::with_capacity(hd_list.len());
        for hd in hd_list {
            r3_list.push(to_r3_host_directive_metadata(
                hd,
                source_file,
                ref_emitter,
                raw_host_directives.unwrap_or(clazz.node),
            )?);
        }
        Some(r3_list)
    } else {
        None
    };

    let r3_inputs: IndexMap<String, R3InputMetadata> = inputs
        .iter()
        .map(|entry: &InputMapping| {
            (
                entry.class_property_name.clone(),
                R3InputMetadata {
                    class_property_name: entry.class_property_name.clone(),
                    binding_property_name: entry.binding_property_name.clone(),
                    required: entry.required,
                    is_signal: entry.is_signal,
                    transform_function: entry
                        .transform
                        .as_ref()
                        .map(|t| Expression::WrappedNode(WrappedNodeExpr::new(t.node))),
                },
            )
        })
        .collect();

    let r3_outputs: IndexMap<String, String> = outputs
        .iter()
        .map(|entry: &InputOrOutput| {
            (
                entry.class_property_name.clone(),
                entry.binding_property_name.clone(),
            )
        })
        .collect();

    let type_argument_count = reflector.get_generic_arity_of_class(clazz).unwrap_or(0);
    let type_source_span = create_source_span(clazz.name_node);

    let metadata = R3DirectiveMetadata {
        name: clazz.name.clone(),
        r#type: type_ref,
        type_argument_count,
        type_source_span,
        deps,
        selector,
        queries: content_queries,
        view_queries,
        host,
        lifecycle: R3LifecycleMetadata { uses_on_changes },
        inputs: r3_inputs,
        outputs: r3_outputs,
        uses_inheritance,
        control_create,
        export_as,
        providers,
        is_standalone,
        host_directives: r3_host_directives,
        legacy_optional_chaining,
        enable_css_var_namespacing: false,
    };

    Ok(ExtractedDirectiveOutcome::Analyzed(Box::new(
        ExtractedDirectiveData {
            decorator_fields: directive_map,
            metadata,
            inputs,
            outputs,
            is_structural,
            host_directives,
            raw_host_directives,
            input_field_names_from_metadata_array,
            host_binding_nodes,
            diagnostics: (!diagnostics.is_empty()).then_some(diagnostics),
        },
    )))
}

fn parse_inputs_array<H: ReflectionHost + ?Sized>(
    clazz: &ClassDeclaration,
    directive_map: &IndexMap<String, P<Node>>,
    evaluator: &PartialEvaluator<'_, H>,
    reflector: &H,
    compilation_mode: CompilationMode,
    emit_declaration_only: bool,
) -> Result<(IndexMap<String, InputMapping>, IndexSet<String>), FatalDiagnosticError> {
    let mut out = IndexMap::new();
    let mut field_names = IndexSet::new();
    let Some(&inputs_expr) = directive_map.get("inputs") else {
        return Ok((out, field_names));
    };

    let evaluated = evaluator.evaluate(inputs_expr);
    let ResolvedValue::Array(items) = &evaluated else {
        return Err(create_value_has_wrong_type_error(
            inputs_expr,
            &evaluated,
            "Failed to resolve @Component.inputs to a list",
        ));
    };

    for item in items {
        match item {
            ResolvedValue::String(s) => {
                let (class_prop, binding_prop) = split_colon_pair(s);
                field_names.insert(class_prop.clone());
                out.insert(
                    class_prop.clone(),
                    InputMapping::new(class_prop, binding_prop, false, false, None),
                );
            }
            ResolvedValue::Map(map) => {
                let Some(name_val) = map.get("name") else {
                    return Err(create_value_has_wrong_type_error(
                        inputs_expr,
                        item,
                        "Inputs array object entries must specify a 'name' string property",
                    ));
                };
                let Some(class_prop) = name_val.as_string() else {
                    return Err(create_value_has_wrong_type_error(
                        inputs_expr,
                        name_val,
                        "Value must be a string",
                    ));
                };
                let binding_prop = match map.get("alias") {
                    Some(alias_val) => alias_val.as_string().ok_or_else(|| {
                        create_value_has_wrong_type_error(
                            inputs_expr,
                            alias_val,
                            "Alias must be a string",
                        )
                    })?,
                    None => class_prop,
                };
                let required = match map.get("required") {
                    Some(req_val) => req_val.as_bool().ok_or_else(|| {
                        create_value_has_wrong_type_error(
                            inputs_expr,
                            req_val,
                            "required must be a boolean",
                        )
                    })?,
                    None => false,
                };
                let transform = if !emit_declaration_only
                    && compilation_mode != CompilationMode::Local
                    && let Some(tf_val) = map.get("transform")
                {
                    parse_decorator_input_transform(clazz, class_prop, tf_val, inputs_expr, reflector)
                } else {
                    None
                };

                field_names.insert(class_prop.to_owned());
                out.insert(
                    class_prop.to_owned(),
                    InputMapping::new(class_prop, binding_prop, false, required, transform),
                );
            }
            other => {
                return Err(create_value_has_wrong_type_error(
                    inputs_expr,
                    other,
                    "Failed to resolve @Component.inputs entry",
                ));
            }
        }
    }

    Ok((out, field_names))
}

fn parse_outputs_array<H: ReflectionHost + ?Sized>(
    directive_map: &IndexMap<String, P<Node>>,
    evaluator: &PartialEvaluator<'_, H>,
) -> Result<IndexMap<String, InputOrOutput>, FatalDiagnosticError> {
    let mut out = IndexMap::new();
    let Some(&outputs_expr) = directive_map.get("outputs") else {
        return Ok(out);
    };

    let evaluated = evaluator.evaluate(outputs_expr);
    let ResolvedValue::Array(items) = &evaluated else {
        return Err(create_value_has_wrong_type_error(
            outputs_expr,
            &evaluated,
            "Failed to resolve @Component.outputs to a list of strings",
        ));
    };

    for item in items {
        let Some(s) = item.as_string() else {
            return Err(create_value_has_wrong_type_error(
                outputs_expr,
                item,
                "Failed to resolve @Component.outputs entry to a string",
            ));
        };
        let (class_prop, binding_prop) = split_colon_pair(s);
        out.insert(
            class_prop.clone(),
            InputOrOutput::new(class_prop, binding_prop, false),
        );
    }

    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn parse_member_bindings_and_queries<H: ReflectionHost + ?Sized>(
    clazz: &ClassDeclaration,
    class_decorator: &Decorator,
    members: &[ClassMember],
    reflector: &H,
    import_tracker: &ImportedSymbolsTracker,
    evaluator: &PartialEvaluator<'_, H>,
    is_core: bool,
    compilation_mode: CompilationMode,
    emit_declaration_only: bool,
    inputs_from_meta: &IndexMap<String, InputMapping>,
    outputs_from_meta_keys: &IndexSet<String>,
    all_inputs: &mut IndexMap<String, InputMapping>,
    all_outputs: &mut IndexMap<String, InputOrOutput>,
    content_queries: &mut Vec<R3QueryMetadata>,
    view_queries: &mut Vec<R3QueryMetadata>,
) -> Result<(), FatalDiagnosticError> {
    for member in members {
        if member.is_static {
            continue;
        }

        // 1) Decorator-based @Input / @Output / @ViewChild / @ViewChildren / @ContentChild / @ContentChildren
        if let Some(decorators) = &member.decorators {
            for dec in decorators {
                if is_angular_decorator(dec, "Input", is_core) {
                    let (binding_prop, required, transform) = parse_input_decorator(
                        clazz,
                        &member.name,
                        dec,
                        evaluator,
                        reflector,
                        compilation_mode,
                        emit_declaration_only,
                    )?;
                    all_inputs.insert(
                        member.name.clone(),
                        InputMapping::new(
                            member.name.clone(),
                            binding_prop,
                            false,
                            required,
                            transform,
                        ),
                    );
                } else if is_angular_decorator(dec, "Output", is_core) {
                    let binding_prop = parse_output_decorator(&member.name, dec, evaluator)?;
                    all_outputs.insert(
                        member.name.clone(),
                        InputOrOutput::new(member.name.clone(), binding_prop, false),
                    );
                } else if is_angular_decorator(dec, "ViewChild", is_core) {
                    view_queries.push(parse_query_decorator(
                        &member.name,
                        dec,
                        true,
                        reflector,
                        evaluator,
                        is_core,
                    )?);
                } else if is_angular_decorator(dec, "ViewChildren", is_core) {
                    view_queries.push(parse_query_decorator(
                        &member.name,
                        dec,
                        false,
                        reflector,
                        evaluator,
                        is_core,
                    )?);
                } else if is_angular_decorator(dec, "ContentChild", is_core) {
                    content_queries.push(parse_query_decorator(
                        &member.name,
                        dec,
                        true,
                        reflector,
                        evaluator,
                        is_core,
                    )?);
                } else if is_angular_decorator(dec, "ContentChildren", is_core) {
                    content_queries.push(parse_query_decorator(
                        &member.name,
                        dec,
                        false,
                        reflector,
                        evaluator,
                        is_core,
                    )?);
                }
            }
        }

        // 2) Signal / initializer APIs: `input()`, `model()`, `output()`, `viewChild()`, `contentChild()`, etc.
        let Some(init_expr) = member.value else {
            continue;
        };

        if let Some(init_meta) = try_parse_initializer_api(
            &[INPUT_INITIALIZER_FN],
            init_expr,
            reflector.as_reflection_host(),
            import_tracker,
        ) {
            if inputs_from_meta.contains_key(&member.name) {
                return Err(FatalDiagnosticError::new(
                    ErrorCode::InitializerApiDecoratorMetadataCollision,
                    member.node.unwrap_or(init_meta.call),
                    format!(
                        "Input is declared multiple times. \"@{}\" declares an input for the same property.",
                        class_decorator.name
                    ),
                ));
            }
            let call_args = init_meta.call.as_call_expression().arguments().nodes();
            let options_node = if init_meta.is_required {
                call_args.first().copied()
            } else {
                call_args.get(1).copied()
            };
            let alias = extract_alias_option(options_node, evaluator)?;
            let public_name = alias.unwrap_or_else(|| member.name.clone());
            all_inputs.insert(
                member.name.clone(),
                InputMapping::new(
                    member.name.clone(),
                    public_name,
                    true,
                    init_meta.is_required,
                    None,
                ),
            );
            continue;
        }

        if let Some(model_meta) = try_parse_initializer_api(
            &[MODEL_INITIALIZER_FN],
            init_expr,
            reflector.as_reflection_host(),
            import_tracker,
        ) {
            if inputs_from_meta.contains_key(&member.name)
                || outputs_from_meta_keys.contains(&member.name)
            {
                return Err(FatalDiagnosticError::new(
                    ErrorCode::InitializerApiDecoratorMetadataCollision,
                    member.node.unwrap_or(model_meta.call),
                    format!(
                        "Model is declared multiple times in \"@{}\" metadata.",
                        class_decorator.name
                    ),
                ));
            }
            let call_args = model_meta.call.as_call_expression().arguments().nodes();
            let options_node = if model_meta.is_required {
                call_args.first().copied()
            } else {
                call_args.get(1).copied()
            };
            let alias = extract_alias_option(options_node, evaluator)?;
            let public_name = alias.unwrap_or_else(|| member.name.clone());
            let output_name = format!("{public_name}Change");
            all_inputs.insert(
                member.name.clone(),
                InputMapping::new(
                    member.name.clone(),
                    public_name,
                    true,
                    model_meta.is_required,
                    None,
                ),
            );
            all_outputs.insert(
                member.name.clone(),
                InputOrOutput::new(member.name.clone(), output_name, true),
            );
            continue;
        }

        if let Some(out_meta) = try_parse_initializer_api(
            OUTPUT_INITIALIZER_FNS,
            init_expr,
            reflector.as_reflection_host(),
            import_tracker,
        ) {
            if outputs_from_meta_keys.contains(&member.name) {
                return Err(FatalDiagnosticError::new(
                    ErrorCode::InitializerApiDecoratorMetadataCollision,
                    member.node.unwrap_or(out_meta.call),
                    format!(
                        "Output is declared multiple times. \"@{}\" declares an output for the same property.",
                        class_decorator.name
                    ),
                ));
            }
            let call_args = out_meta.call.as_call_expression().arguments().nodes();
            let options_node = if out_meta.api.function_name == "outputFromObservable" {
                call_args.get(1).copied()
            } else {
                call_args.first().copied()
            };
            let alias = extract_alias_option(options_node, evaluator)?;
            let public_name = alias.unwrap_or_else(|| member.name.clone());
            all_outputs.insert(
                member.name.clone(),
                InputOrOutput::new(member.name.clone(), public_name, false),
            );
            continue;
        }

        if let Some(query_meta) = try_parse_initializer_api(
            QUERY_INITIALIZER_FNS,
            init_expr,
            reflector.as_reflection_host(),
            import_tracker,
        ) {
            let call_args = query_meta.call.as_call_expression().arguments().nodes();
            if call_args.is_empty() {
                return Err(FatalDiagnosticError::new(
                    ErrorCode::DecoratorArityWrong,
                    query_meta.call,
                    format!(
                        "Unexpected number of arguments to {}().",
                        query_meta.api.function_name
                    ),
                ));
            }
            let predicate = extract_query_predicate(call_args[0], reflector, evaluator, is_core);
            let is_view = query_meta.api.function_name.starts_with("view");
            let first = query_meta.api.function_name.ends_with("Child");
            let default_descendants = is_view || first;
            let (descendants, read) =
                extract_signal_query_options(call_args.get(1).copied(), default_descendants, evaluator);

            let r3_query = R3QueryMetadata {
                property_name: member.name.clone(),
                first,
                predicate,
                descendants,
                emit_distinct_changes_only: true,
                read,
                r#static: false,
                is_signal: true,
            };
            if is_view {
                view_queries.push(r3_query);
            } else {
                content_queries.push(r3_query);
            }
        }
    }

    Ok(())
}

fn extract_alias_option<H: ReflectionHost + ?Sized>(
    options_node: Option<P<Node>>,
    evaluator: &PartialEvaluator<'_, H>,
) -> Result<Option<String>, FatalDiagnosticError> {
    let Some(opts_expr) = options_node else {
        return Ok(None);
    };
    let resolved = evaluator.evaluate(opts_expr);
    let ResolvedValue::Map(map) = &resolved else {
        return Ok(None);
    };
    let Some(alias_val) = map.get("alias") else {
        return Ok(None);
    };
    let Some(s) = alias_val.as_string() else {
        return Err(create_value_has_wrong_type_error(
            opts_expr,
            alias_val,
            "Alias must be a string",
        ));
    };
    Ok(Some(s.to_owned()))
}

fn parse_input_decorator<H: ReflectionHost + ?Sized>(
    clazz: &ClassDeclaration,
    member_name: &str,
    dec: &Decorator,
    evaluator: &PartialEvaluator<'_, H>,
    reflector: &H,
    compilation_mode: CompilationMode,
    emit_declaration_only: bool,
) -> Result<(String, bool, Option<DecoratorInputTransform>), FatalDiagnosticError> {
    let Some(args) = dec.args.as_deref() else {
        return Ok((member_name.to_owned(), false, None));
    };
    if args.is_empty() {
        return Ok((member_name.to_owned(), false, None));
    }
    if args.len() > 1 {
        return Err(FatalDiagnosticError::new(
            ErrorCode::DecoratorArityWrong,
            dec.node,
            "@Input can have at most one argument",
        ));
    }

    let arg_expr = args[0];
    let resolved = evaluator.evaluate(arg_expr);
    match &resolved {
        ResolvedValue::Undefined => Ok((member_name.to_owned(), false, None)),
        ResolvedValue::String(alias) => Ok((alias.clone(), false, None)),
        ResolvedValue::Map(map) => {
            let alias = match map.get("alias") {
                Some(v) => v
                    .as_string()
                    .ok_or_else(|| {
                        create_value_has_wrong_type_error(arg_expr, v, "Alias must be a string")
                    })?
                    .to_owned(),
                None => member_name.to_owned(),
            };
            let required = match map.get("required") {
                Some(v) => v.as_bool().ok_or_else(|| {
                    create_value_has_wrong_type_error(arg_expr, v, "required must be a boolean")
                })?,
                None => false,
            };
            let transform = if !emit_declaration_only
                && compilation_mode != CompilationMode::Local
                && let Some(tf_val) = map.get("transform")
            {
                parse_decorator_input_transform(clazz, member_name, tf_val, arg_expr, reflector)
            } else {
                None
            };
            Ok((alias, required, transform))
        }
        _ => Err(create_value_has_wrong_type_error(
            arg_expr,
            &resolved,
            "@Input argument must be a string or an options object",
        )),
    }
}

fn parse_decorator_input_transform<H: ReflectionHost + ?Sized>(
    _clazz: &ClassDeclaration,
    _member_name: &str,
    tf_val: &ResolvedValue,
    fallback_expr: P<Node>,
    reflector: &H,
) -> Option<DecoratorInputTransform> {
    let tf_expr = extract_transform_value_node(fallback_expr);
    if let ResolvedValue::Reference(fn_ref) = tf_val
        && let Some(fn_def) = reflector.get_definition_of_function(fn_ref.node)
        && let Some(first_param) = fn_def.parameters.first()
        && let Some(param_type_node) = first_param.type_node
    {
        let type_ref = Reference::with_owning_module(
            param_type_node,
            fn_ref.best_guess_owning_module.clone(),
        );
        return Some(DecoratorInputTransform {
            node: tf_expr,
            r#type: type_ref,
        });
    }
    None
}

fn extract_transform_value_node(container: P<Node>) -> P<Node> {
    let unwrapped = unwrap_expression(container);
    if is_object_literal_expression(unwrapped) {
        for &prop in unwrapped.as_object_literal_expression().properties().nodes() {
            if is_property_assignment(prop) {
                let pa = prop.as_property_assignment();
                if is_identifier(pa.name()) && pa.name().text() == "transform" {
                    return pa.initializer();
                }
            }
        }
    }
    container
}

fn parse_output_decorator<H: ReflectionHost + ?Sized>(
    member_name: &str,
    dec: &Decorator,
    evaluator: &PartialEvaluator<'_, H>,
) -> Result<String, FatalDiagnosticError> {
    let Some(args) = dec.args.as_deref() else {
        return Ok(member_name.to_owned());
    };
    if args.is_empty() {
        return Ok(member_name.to_owned());
    }
    if args.len() > 1 {
        return Err(FatalDiagnosticError::new(
            ErrorCode::DecoratorArityWrong,
            dec.node,
            "@Output can have at most one argument",
        ));
    }
    let resolved = evaluator.evaluate(args[0]);
    match &resolved {
        ResolvedValue::Undefined => Ok(member_name.to_owned()),
        ResolvedValue::String(alias) => Ok(alias.clone()),
        _ => Err(create_value_has_wrong_type_error(
            args[0],
            &resolved,
            "@Output argument must be a string",
        )),
    }
}

fn parse_query_decorator<H: ReflectionHost + ?Sized>(
    property_name: &str,
    dec: &Decorator,
    first: bool,
    reflector: &H,
    evaluator: &PartialEvaluator<'_, H>,
    is_core: bool,
) -> Result<R3QueryMetadata, FatalDiagnosticError> {
    let Some(args) = dec.args.as_deref() else {
        return Err(FatalDiagnosticError::new(
            ErrorCode::DecoratorNotCalled,
            dec.node,
            format!("@{} must be called", dec.name),
        ));
    };
    if args.is_empty() || args.len() > 2 {
        return Err(FatalDiagnosticError::new(
            ErrorCode::DecoratorArityWrong,
            dec.node,
            format!("@{} expects 1 or 2 arguments", dec.name),
        ));
    }

    let is_view = dec.name.starts_with("View")
        || dec
            .import
            .as_ref()
            .is_some_and(|imp| imp.name.starts_with("View"));
    let predicate = extract_query_predicate(args[0], reflector, evaluator, is_core);
    let default_descendants = is_view || first;

    let mut descendants = default_descendants;
    let mut emit_distinct_changes_only = true;
    let mut r#static = false;
    let mut read: Option<Expression> = None;

    if let Some(&opts_expr) = args.get(1) {
        let resolved_opts = evaluator.evaluate(opts_expr);
        if let ResolvedValue::Map(map) = &resolved_opts {
            if let Some(d_val) = map.get("descendants")
                && let Some(b) = d_val.as_bool()
            {
                descendants = b;
            }
            if let Some(e_val) = map.get("emitDistinctChangesOnly")
                && let Some(b) = e_val.as_bool()
            {
                emit_distinct_changes_only = b;
            }
            if let Some(s_val) = map.get("static")
                && let Some(b) = s_val.as_bool()
            {
                r#static = b;
            }
            if map.contains_key("read")
                && let Some(read_node) = find_object_property_initializer(opts_expr, "read")
            {
                read = Some(Expression::WrappedNode(WrappedNodeExpr::new(read_node)));
            }
        }
    }

    Ok(R3QueryMetadata {
        property_name: property_name.to_owned(),
        first,
        predicate,
        descendants,
        emit_distinct_changes_only,
        read,
        r#static,
        is_signal: false,
    })
}

fn extract_signal_query_options<H: ReflectionHost + ?Sized>(
    opts_node: Option<P<Node>>,
    default_descendants: bool,
    evaluator: &PartialEvaluator<'_, H>,
) -> (bool, Option<Expression>) {
    let mut descendants = default_descendants;
    let mut read: Option<Expression> = None;
    let Some(opts_expr) = opts_node else {
        return (descendants, read);
    };
    let resolved = evaluator.evaluate(opts_expr);
    if let ResolvedValue::Map(map) = &resolved {
        if let Some(d_val) = map.get("descendants")
            && let Some(b) = d_val.as_bool()
        {
            descendants = b;
        }
        if map.contains_key("read")
            && let Some(read_node) = find_object_property_initializer(opts_expr, "read")
        {
            read = Some(Expression::WrappedNode(WrappedNodeExpr::new(read_node)));
        }
    }
    (descendants, read)
}

fn extract_queries_from_decorator<H: ReflectionHost + ?Sized>(
    queries_expr: P<Node>,
    reflector: &H,
    evaluator: &PartialEvaluator<'_, H>,
    is_core: bool,
) -> (
    Vec<(P<Node>, R3QueryMetadata)>,
    Vec<(P<Node>, R3QueryMetadata)>,
) {
    let mut content = Vec::new();
    let mut view = Vec::new();
    let unwrapped = unwrap_expression(queries_expr);
    if !is_object_literal_expression(unwrapped) {
        return (content, view);
    }

    for &prop in unwrapped.as_object_literal_expression().properties().nodes() {
        if !is_property_assignment(prop) {
            continue;
        }
        let pa = prop.as_property_assignment();
        let prop_name = pa.name().text().to_owned();
        let init = unwrap_expression(pa.initializer());
        if init.kind() != Kind::NewExpression {
            continue;
        }
        let new_expr = init.as_new_expression();
        let callee = new_expr.expression();
        let dec_name = if is_identifier(callee) {
            callee.text()
        } else {
            continue;
        };
        let args = new_expr
            .arguments()
            .map_or(&[][..], |list| list.nodes());
        if args.is_empty() {
            continue;
        }
        let first = dec_name.ends_with("Child");
        let is_view = dec_name.starts_with("View");
        let predicate = extract_query_predicate(args[0], reflector, evaluator, is_core);
        let default_descendants = is_view || first;
        let (descendants, read) =
            extract_signal_query_options(args.get(1).copied(), default_descendants, evaluator);

        let meta = R3QueryMetadata {
            property_name: prop_name,
            first,
            predicate,
            descendants,
            emit_distinct_changes_only: true,
            read,
            r#static: false,
            is_signal: false,
        };
        if is_view {
            view.push((init, meta));
        } else {
            content.push((init, meta));
        }
    }

    (content, view)
}

fn extract_query_predicate<H: ReflectionHost + ?Sized>(
    expr: P<Node>,
    reflector: &H,
    evaluator: &PartialEvaluator<'_, H>,
    is_core: bool,
) -> R3QueryPredicate {
    let ffr = create_forward_ref_resolver(is_core);
    let resolved = evaluator.evaluate_with_resolver(expr, Some(&ffr));
    if let ResolvedValue::String(s) = &resolved {
        let selectors = s.split(',').map(|part| part.trim().to_owned()).collect();
        return R3QueryPredicate::Selectors(selectors);
    }

    if let Some(inner) = try_unwrap_forward_ref(expr, reflector.as_reflection_host()) {
        let sf = get_source_file_of_node(expr);
        let forward_handling = if sf.is_some_and(|f| {
            is_expression_forward_reference(
                &Expression::WrappedNode(WrappedNodeExpr::new(inner)),
                expr,
                f,
            )
        }) {
            ForwardRefHandling::Unwrapped
        } else {
            ForwardRefHandling::None
        };
        return R3QueryPredicate::Expression(
            create_may_be_forward_ref_expression(
                Expression::WrappedNode(WrappedNodeExpr::new(inner)),
                forward_handling,
            ),
        );
    }

    R3QueryPredicate::Expression(
        create_may_be_forward_ref_expression(
            Expression::WrappedNode(WrappedNodeExpr::new(expr)),
            ForwardRefHandling::None,
        ),
    )
}

fn find_object_property_initializer(expr: P<Node>, prop_name: &str) -> Option<P<Node>> {
    let unwrapped = unwrap_expression(expr);
    if !is_object_literal_expression(unwrapped) {
        return None;
    }
    for &prop in unwrapped.as_object_literal_expression().properties().nodes() {
        if is_property_assignment(prop) {
            let pa = prop.as_property_assignment();
            if (is_identifier(pa.name()) || is_string_literal_like(pa.name()))
                && pa.name().text() == prop_name
            {
                return Some(pa.initializer());
            }
        }
    }
    None
}

fn extract_host_bindings<H: ReflectionHost + ?Sized>(
    clazz: &ClassDeclaration,
    members: &[ClassMember],
    evaluator: &PartialEvaluator<'_, H>,
    is_core: bool,
    compilation_mode: CompilationMode,
    host_binding_nodes: &mut HostBindingNodes,
    directive_map: &IndexMap<String, P<Node>>,
) -> Result<R3HostMetadata, FatalDiagnosticError> {
    let mut raw_entries: Vec<(String, HostBindingValue)> = Vec::new();

    if let Some(&host_expr) = directive_map.get("host") {
        let unwrapped_host = unwrap_expression(host_expr);
        if is_object_literal_expression(unwrapped_host) {
            for &prop in unwrapped_host
                .as_object_literal_expression()
                .properties()
                .nodes()
            {
                if is_property_assignment(prop) {
                    let pa = prop.as_property_assignment();
                    let k_node = pa.name();
                    let v_node = pa.initializer();
                    host_binding_nodes.raw_nodes.push(v_node);
                    host_binding_nodes
                        .host_object_literal_bindings
                        .push(HostObjectLiteralBinding {
                            key: to_source_node(k_node),
                            value: to_source_node(v_node),
                            source_span: create_source_span(prop),
                        });
                }
            }
        }

        let resolved_host = evaluator.evaluate(host_expr);
        assert_local_compilation_unresolved_const(
            compilation_mode,
            &resolved_host,
            Some(host_expr),
            "Unresolved identifier found for host field!",
        )?;
        let ResolvedValue::Map(map) = &resolved_host else {
            return Err(create_value_has_wrong_type_error(
                host_expr,
                &resolved_host,
                "host must be an object",
            ));
        };
        for (key, val) in map {
            match val {
                ResolvedValue::String(s) => {
                    raw_entries.push((key.clone(), HostBindingValue::Str(s.clone())));
                }
                ResolvedValue::Dynamic(dyn_val) => {
                    raw_entries.push((
                        key.clone(),
                        HostBindingValue::Expr(Expression::WrappedNode(WrappedNodeExpr::new(
                            dyn_val.node,
                        ))),
                    ));
                }
                other => {
                    return Err(create_value_has_wrong_type_error(
                        host_expr,
                        other,
                        "host binding value must be a string",
                    ));
                }
            }
        }
    }

    let mut host = parse_host_bindings(raw_entries).map_err(|msg| {
        FatalDiagnosticError::new(
            ErrorCode::HostBindingParseError,
            directive_map.get("host").copied().unwrap_or(clazz.node),
            msg,
        )
    })?;

    // Member @HostBinding and @HostListener decorators
    for member in members {
        if member.is_static {
            continue;
        }
        let Some(decs) = &member.decorators else {
            continue;
        };
        for dec in decs {
            if is_angular_decorator(dec, "HostBinding", is_core) {
                let args = dec.args.as_deref().unwrap_or(&[]);
                if args.len() > 1 {
                    return Err(FatalDiagnosticError::new(
                        ErrorCode::DecoratorArityWrong,
                        dec.node,
                        "@HostBinding can have at most one argument",
                    ));
                }
                let host_prop_name = if let Some(&arg0) = args.first() {
                    host_binding_nodes.raw_nodes.push(arg0);
                    let evaluated = evaluator.evaluate(arg0);
                    evaluated
                        .as_string()
                        .ok_or_else(|| {
                            create_value_has_wrong_type_error(
                                arg0,
                                &evaluated,
                                "@HostBinding parameter must be a string",
                            )
                        })?
                        .to_owned()
                } else {
                    member.name.clone()
                };

                if let Some(member_name_node) = member.name_node {
                    host_binding_nodes
                        .host_binding_decorators
                        .push(HostBindingDecorator {
                            member_name: to_static_source_node(member_name_node, &member.name),
                            member_span: create_source_span(member.node.unwrap_or(member_name_node)),
                            arguments: args.iter().copied().map(to_source_node).collect(),
                            decorator_span: create_source_span(dec.node),
                        });
                }

                let safe_expr = format!("this.{}", member.name);
                host.properties.insert(host_prop_name, safe_expr);
            } else if is_angular_decorator(dec, "HostListener", is_core) {
                let args = dec.args.as_deref().unwrap_or(&[]);
                if args.is_empty() || args.len() > 2 {
                    return Err(FatalDiagnosticError::new(
                        ErrorCode::DecoratorArityWrong,
                        dec.node,
                        "@HostListener expects 1 or 2 arguments",
                    ));
                }
                let event_eval = evaluator.evaluate(args[0]);
                let Some(event_name) = event_eval.as_string() else {
                    return Err(create_value_has_wrong_type_error(
                        args[0],
                        &event_eval,
                        "@HostListener event name must be a string",
                    ));
                };
                let mut listener_args: Vec<String> = Vec::new();
                if let Some(&args_arr_expr) = args.get(1) {
                    let evaluated_args = evaluator.evaluate(args_arr_expr);
                    let ResolvedValue::Array(items) = &evaluated_args else {
                        return Err(create_value_has_wrong_type_error(
                            args_arr_expr,
                            &evaluated_args,
                            "@HostListener second argument must be a string array",
                        ));
                    };
                    for item in items {
                        let Some(s) = item.as_string() else {
                            return Err(create_value_has_wrong_type_error(
                                args_arr_expr,
                                item,
                                "@HostListener argument must be a string",
                            ));
                        };
                        listener_args.push(s.to_owned());
                    }
                }

                if let Some(member_name_node) = member.name_node {
                    host_binding_nodes
                        .host_listener_decorators
                        .push(HostListenerDecorator {
                            event_name: Some(to_source_node(args[0])),
                            member_name: to_static_source_node(member_name_node, &member.name),
                            member_span: create_source_span(member.node.unwrap_or(member_name_node)),
                            arguments: args[1..].iter().copied().map(to_source_node).collect(),
                            decorator_span: create_source_span(dec.node),
                        });
                }

                let call_expr = format!("{}({})", member.name, listener_args.join(","));
                host.listeners.insert(event_name.to_owned(), call_expr);
            }
        }
    }

    let host_span = create_source_span(directive_map.get("host").copied().unwrap_or(clazz.name_node));
    let parse_errors = verify_host_bindings(&host, &host_span);
    if let Some(first_err) = parse_errors.first() {
        return Err(FatalDiagnosticError::new(
            ErrorCode::HostBindingParseError,
            directive_map.get("host").copied().unwrap_or(clazz.name_node),
            first_err.msg.clone(),
        ));
    }

    Ok(host)
}

fn extract_control_directive_definition(
    members: &[ClassMember],
) -> Option<R3ControlCreateMetadata> {
    let member = members
        .iter()
        .find(|m| !m.is_static && m.name == "ɵngControlCreate")?;
    let mut pass_through_input: Option<String> = None;
    if let Some(init) = member.value {
        let unwrapped = unwrap_expression(init);
        if is_object_literal_expression(unwrapped)
            && let Some(pt_node) = find_object_property_initializer(unwrapped, "passThroughInput")
            && is_string_literal_like(pt_node)
        {
            pass_through_input = Some(pt_node.text().to_owned());
        }
    }
    Some(R3ControlCreateMetadata { pass_through_input })
}

fn extract_host_directives<H: ReflectionHost + ?Sized>(
    raw_host_directives: P<Node>,
    evaluator: &PartialEvaluator<'_, H>,
    compilation_mode: CompilationMode,
) -> Result<Vec<HostDirectiveMeta>, FatalDiagnosticError> {
    if compilation_mode == CompilationMode::Local {
        let unwrapped = unwrap_expression(raw_host_directives);
        if !is_array_literal_expression(unwrapped) {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for &elem in unwrapped.as_array_literal_expression().elements().nodes() {
            let elem_unwrapped = unwrap_expression(elem);
            if is_object_literal_expression(elem_unwrapped) {
                if let Some(dir_node) = find_object_property_initializer(elem_unwrapped, "directive")
                {
                    let inputs = find_object_property_initializer(elem_unwrapped, "inputs")
                        .and_then(|n| parse_host_directive_mapping_locally(n, evaluator));
                    let outputs = find_object_property_initializer(elem_unwrapped, "outputs")
                        .and_then(|n| parse_host_directive_mapping_locally(n, evaluator));
                    out.push(HostDirectiveMeta {
                        directive: HostDirectiveTarget::Expression(Expression::WrappedNode(
                            WrappedNodeExpr::new(dir_node),
                        )),
                        is_forward_reference: false,
                        inputs,
                        outputs,
                    });
                }
            } else {
                out.push(HostDirectiveMeta {
                    directive: HostDirectiveTarget::Expression(Expression::WrappedNode(
                        WrappedNodeExpr::new(elem_unwrapped),
                    )),
                    is_forward_reference: false,
                    inputs: None,
                    outputs: None,
                });
            }
        }
        return Ok(out);
    }

    let ffr = create_forward_ref_resolver(false);
    let evaluated = evaluator.evaluate_with_resolver(raw_host_directives, Some(&ffr));
    let ResolvedValue::Array(items) = &evaluated else {
        return Err(create_value_has_wrong_type_error(
            raw_host_directives,
            &evaluated,
            "hostDirectives must be an array",
        ));
    };

    let mut results = Vec::with_capacity(items.len());
    for item in items {
        match item {
            ResolvedValue::Reference(raw_ref) => {
                let Some(cls) = ClassDeclaration::try_from_node(raw_ref.node) else {
                    return Err(create_value_has_wrong_type_error(
                        raw_host_directives,
                        item,
                        "Host directive must be a class reference",
                    ));
                };
                let is_forward = raw_ref.synthetic;
                results.push(HostDirectiveMeta::for_reference(
                    promote_to_class_reference(raw_ref, cls, false),
                    is_forward,
                    None,
                    None,
                ));
            }
            ResolvedValue::Map(map) => {
                let Some(dir_val) = map.get("directive") else {
                    return Err(create_value_has_wrong_type_error(
                        raw_host_directives,
                        item,
                        "Host directive object must specify 'directive'",
                    ));
                };
                let ResolvedValue::Reference(raw_ref) = dir_val else {
                    return Err(create_value_has_wrong_type_error(
                        raw_host_directives,
                        dir_val,
                        "Host directive must be a class reference",
                    ));
                };
                let Some(cls) = ClassDeclaration::try_from_node(raw_ref.node) else {
                    return Err(create_value_has_wrong_type_error(
                        raw_host_directives,
                        dir_val,
                        "Host directive must be a class reference",
                    ));
                };
                let inputs = match map.get("inputs") {
                    Some(v) => Some(parse_host_directive_mapping_value(
                        v,
                        raw_host_directives,
                        "inputs",
                    )?),
                    None => None,
                };
                let outputs = match map.get("outputs") {
                    Some(v) => Some(parse_host_directive_mapping_value(
                        v,
                        raw_host_directives,
                        "outputs",
                    )?),
                    None => None,
                };
                let is_forward = raw_ref.synthetic;
                results.push(HostDirectiveMeta::for_reference(
                    promote_to_class_reference(raw_ref, cls, false),
                    is_forward,
                    inputs,
                    outputs,
                ));
            }
            other => {
                return Err(create_value_has_wrong_type_error(
                    raw_host_directives,
                    other,
                    "Host directive must be a standalone directive class or configuration object",
                ));
            }
        }
    }

    Ok(results)
}

fn parse_host_directive_mapping_locally<H: ReflectionHost + ?Sized>(
    node: P<Node>,
    evaluator: &PartialEvaluator<'_, H>,
) -> Option<IndexMap<String, String>> {
    let val = evaluator.evaluate(node);
    parse_host_directive_mapping_value(&val, node, "mapping").ok()
}

fn parse_host_directive_mapping_value(
    val: &ResolvedValue,
    origin: P<Node>,
    field_name: &str,
) -> Result<IndexMap<String, String>, FatalDiagnosticError> {
    let ResolvedValue::Array(items) = val else {
        return Err(create_value_has_wrong_type_error(
            origin,
            val,
            format!("hostDirectives.{field_name} must be an array of strings"),
        ));
    };
    let mut map = IndexMap::new();
    for item in items {
        let Some(s) = item.as_string() else {
            return Err(create_value_has_wrong_type_error(
                origin,
                item,
                format!("hostDirectives.{field_name} must contain strings"),
            ));
        };
        let (public_name, alias_name) = split_colon_pair(s);
        map.insert(public_name, alias_name);
    }
    Ok(map)
}

fn to_r3_host_directive_metadata(
    meta: &HostDirectiveMeta,
    context: P<SourceFile>,
    ref_emitter: &ReferenceEmitter<'_>,
    origin: P<Node>,
) -> Result<R3HostDirectiveMetadata, FatalDiagnosticError> {
    let directive = match &meta.directive {
        HostDirectiveTarget::Reference(cls_ref) => {
            let mut r3_ref = to_r3_reference(origin, cls_ref, context, ref_emitter)?;
            if meta.is_forward_reference {
                r3_ref.r#type = r3_ref.value.clone();
            }
            r3_ref
        }
        HostDirectiveTarget::Expression(expr) => R3Reference {
            value: expr.clone(),
            r#type: expr.clone(),
        },
        HostDirectiveTarget::ExternalReference(ext) => {
            let e = o::import_expr(ext.clone());
            R3Reference {
                value: e.clone(),
                r#type: e,
            }
        }
    };

    Ok(R3HostDirectiveMetadata {
        directive,
        is_forward_reference: meta.is_forward_reference,
        inputs: meta.inputs.clone(),
        outputs: meta.outputs.clone(),
    })
}

/// Extracts string-literal [`Resource`]s from `HostBindingNodes`.
pub fn extract_host_binding_resources(host_binding_nodes: &HostBindingNodes) -> IndexSet<Resource> {
    let mut resources = IndexSet::new();
    for &raw_node in &host_binding_nodes.raw_nodes {
        if is_string_literal_like(raw_node) {
            resources.insert(Resource::inline(raw_node));
        }
    }
    resources
}

/// Resolves an `@angular/core` enum value (`ViewEncapsulation` or `ChangeDetectionStrategy`).
pub fn resolve_enum_value<H: ReflectionHost + ?Sized>(
    evaluator: &PartialEvaluator<'_, H>,
    metadata: &IndexMap<String, P<Node>>,
    field: &str,
    enum_symbol_name: &str,
    is_core: bool,
) -> Result<Option<i32>, FatalDiagnosticError> {
    let Some(&expr) = metadata.get(field) else {
        return Ok(None);
    };
    let value = evaluator.evaluate(expr);
    if let ResolvedValue::Enum(enum_val) = &value
        && is_angular_core_reference_with_potential_aliasing(&enum_val.enum_ref, enum_symbol_name, is_core)
        && let Some(num) = enum_val.resolved.as_number()
    {
        return Ok(Some(num as i32));
    }
    Err(create_value_has_wrong_type_error(
        expr,
        &value,
        format!("{field} must be a member of {enum_symbol_name} enum from @angular/core"),
    ))
}

/// Converts a numeric discriminant into [`ViewEncapsulation`].
pub fn num_to_view_encapsulation(n: i32) -> ViewEncapsulation {
    match n {
        2 => ViewEncapsulation::None,
        3 => ViewEncapsulation::ShadowDom,
        4 => ViewEncapsulation::ExperimentalIsolatedShadowDom,
        _ => ViewEncapsulation::Emulated,
    }
}

/// Converts a numeric discriminant into [`ChangeDetectionStrategy`].
pub fn num_to_change_detection_strategy(n: i32) -> ChangeDetectionStrategy {
    match n {
        0 => ChangeDetectionStrategy::OnPush,
        _ => ChangeDetectionStrategy::Default,
    }
}

/// Best-effort local syntactic resolution of `ViewEncapsulation.*` for `CompilationMode::Local`.
pub fn resolve_encapsulation_enum_value_locally(expr: Option<P<Node>>) -> Option<ViewEncapsulation> {
    let expr = expr?;
    let sf = get_source_file_of_node(expr)?;
    let start = node_start(expr, Some(sf))? as usize;
    let end = (expr.end().source_offset()? as usize).min(sf.text().len());
    let expr_text = sf.text().get(start..end)?.trim();

    for (key, variant) in [
        ("Emulated", ViewEncapsulation::Emulated),
        ("None", ViewEncapsulation::None),
        ("ShadowDom", ViewEncapsulation::ShadowDom),
        (
            "ExperimentalIsolatedShadowDom",
            ViewEncapsulation::ExperimentalIsolatedShadowDom,
        ),
    ] {
        let suffix = format!("ViewEncapsulation.{key}");
        if expr_text == suffix || expr_text.ends_with(&format!(".{suffix}")) {
            return Some(variant);
        }
    }
    None
}

/// Extracts [`R3ClassDebugInfo`] (`ɵsetClassDebugInfo`) for `clazz`.
pub fn extract_class_debug_info<S, F>(
    clazz: &ClassDeclaration,
    root_dirs: &[S],
    get_canonical_file_name: F,
    forbid_orphan_rendering: bool,
) -> Option<R3ClassDebugInfo>
where
    S: AsRef<str>,
    F: Fn(&str) -> String,
{
    let src_file = get_source_file(clazz.node)?;
    let maybe_rel_path =
        get_project_relative_path(src_file.file_name(), root_dirs, get_canonical_file_name);
    let name_pos = clazz.name_node.pos().source_offset().unwrap_or(0);
    let (line, _) = line_and_character_of_position(&src_file, name_pos);

    Some(R3ClassDebugInfo {
        r#type: Expression::WrappedNode(WrappedNodeExpr::new(clazz.name_node)),
        class_name: o::literal(clazz.name.as_str()),
        file_path: maybe_rel_path.map(o::literal),
        line_number: o::literal((line + 1) as i64),
        forbid_orphan_rendering,
    })
}

/// Generates static `ngAcceptInputType_<prop>` coercion fields for decorator `@Input({ transform })`
/// mappings.
///
/// Mirrors `compileInputTransformFields` in `annotations/common/src/input_transforms.ts`.
pub fn compile_input_transform_fields(
    inputs: &ClassPropertyMapping<InputMapping>,
) -> Vec<CompileResult> {
    let mut extra_fields = Vec::new();
    for input in inputs {
        let Some(transform) = &input.transform else {
            continue;
        };
        let r#type = if transform.r#type.synthetic {
            Type::Expression(ExpressionType::new(
                Expression::WrappedNode(WrappedNodeExpr::new(transform.r#type.node)),
                TypeModifier::None,
                None,
            ))
        } else {
            Type::Transplanted(TransplantedType::new(
                transform.r#type.clone(),
                TypeModifier::None,
            ))
        };

        extra_fields.push(CompileResult::type_only(
            format!("ngAcceptInputType_{}", input.class_property_name),
            r#type,
        ));
    }
    extra_fields
}

/// Converts [`R3DirectiveMetadata`] into [`R3FactoryMetadata`] for `target`.
pub fn to_factory_metadata(meta: &R3DirectiveMetadata, target: FactoryTarget) -> R3FactoryMetadata {
    let deps = match &meta.deps {
        R3DirectiveDeps::Valid(list) => {
            R3FactoryDeps::Valid(list.iter().cloned().map(R3FactoryDepMeta::from).collect())
        }
        R3DirectiveDeps::Invalid => R3FactoryDeps::Invalid,
        R3DirectiveDeps::None => R3FactoryDeps::None,
    };
    R3FactoryMetadata::Constructor(R3ConstructorFactoryMetadata {
        name: meta.name.clone(),
        r#type: meta.r#type.clone(),
        type_argument_count: meta.type_argument_count,
        deps,
        target,
    })
}

/// Checks duplicate `NgModule` declarations and inherited constructor compatibility for a
/// `@Directive` or `@Component`.
pub fn get_directive_diagnostics<H: ReflectionHost + ?Sized>(
    node: &ClassDeclaration,
    injectable_registry: &InjectableClassRegistry<'_, H>,
    evaluator: &PartialEvaluator<'_, H>,
    reflector: &H,
    scope_registry: &LocalModuleScopeRegistry<'_>,
    strict_injection_parameters: bool,
    kind: &str,
) -> Option<Vec<NgDiagnostic>> {
    let mut diagnostics: Vec<NgDiagnostic> = Vec::new();

    if let Some(dups) = scope_registry.get_duplicate_declarations(node) {
        diagnostics.push(make_duplicate_declaration_error(node, &dups, kind));
    }

    if reflector.has_base_class(node)
        && let Some(inh_diag) = check_inheritance_of_injectable(
            node,
            injectable_registry,
            reflector,
            evaluator,
            strict_injection_parameters,
            kind,
        )
    {
        diagnostics.push(inh_diag);
    }

    (!diagnostics.is_empty()).then_some(diagnostics)
}

fn make_duplicate_declaration_error(
    node: &ClassDeclaration,
    data: &[DeclarationData],
    kind: &str,
) -> NgDiagnostic {
    let mut context = Vec::new();
    for decl in data {
        let Some(raw_decls) = decl.raw_declarations else {
            continue;
        };
        let ctx_node = decl
            .r#ref
            .get_origin_for_diagnostics(raw_decls, Some(decl.ng_module.name_node));
        context.push(make_related_information(
            ctx_node,
            format!(
                "'{}' is listed in the declarations of the NgModule '{}'.",
                node.name, decl.ng_module.name
            ),
        ));
    }

    make_diagnostic(
        ErrorCode::NgModuleDeclarationNotUnique,
        node.name_node,
        format!(
            "The {kind} '{}' is declared by more than one NgModule.",
            node.name
        ),
        Some(context),
    )
}

fn check_inheritance_of_injectable<H: ReflectionHost + ?Sized>(
    node: &ClassDeclaration,
    injectable_registry: &InjectableClassRegistry<'_, H>,
    reflector: &H,
    evaluator: &PartialEvaluator<'_, H>,
    strict_injection_parameters: bool,
    kind: &str,
) -> Option<NgDiagnostic> {
    let current_meta = injectable_registry.get_injectable_meta(node)?;
    if !matches!(current_meta.ctor_deps, R3FactoryDeps::None) {
        return None;
    }

    let mut current_class = node.clone();
    loop {
        let _ = evaluator;
        let base_info = read_base_class(&current_class, reflector.as_reflection_host())?;
        let base_ref = base_info.as_reference()?;
        let base_cls = &base_ref.node;

        if let Some(base_meta) = injectable_registry.get_injectable_meta(base_cls) {
            if matches!(base_meta.ctor_deps, R3FactoryDeps::Invalid) {
                if !strict_injection_parameters || is_abstract_class(node) {
                    return None;
                }
                return Some(make_diagnostic(
                    ErrorCode::InjectableInheritsInvalidConstructor,
                    node.name_node,
                    format!(
                        "The {kind} {} inherits its constructor from {}, confirmation of its dependency injection parameters failed.",
                        node.name, base_cls.name
                    ),
                    Some(vec![make_related_information(
                        base_cls.name_node,
                        format!("{} has invalid constructor parameters.", base_cls.name),
                    )]),
                ));
            }
            if !matches!(base_meta.ctor_deps, R3FactoryDeps::None) {
                return None;
            }
        } else if let Some(ctor_params) = reflector.get_constructor_parameters(base_cls) {
            if ctor_params.is_empty() {
                return None;
            }
            return Some(make_diagnostic(
                ErrorCode::DirectiveInheritsUndecoratedCtor,
                node.name_node,
                format!(
                    "The {kind} {} inherits its constructor from {}, but the latter does not have an Angular decorator of its own. Dependency injection will not be able to resolve the parameters of {}'s constructor. Either add a @Directive decorator to {}, or add an explicit constructor to {}.",
                    node.name, base_cls.name, base_cls.name, base_cls.name, node.name
                ),
                None,
            ));
        }

        current_class = base_cls.clone();
    }
}

fn is_abstract_class(clazz: &ClassDeclaration) -> bool {
    has_syntactic_modifier(clazz.node, ModifierFlags::Abstract)
}

/// Validates `hostDirectives` against [`MetadataReader`].
pub fn validate_host_directives(
    origin: P<Node>,
    host_directives: &[HostDirectiveMeta],
    meta_reader: &dyn MetadataReader,
) -> Vec<NgDiagnostic> {
    let mut diagnostics = Vec::new();

    for current in host_directives {
        if !is_host_directive_meta_for_global_mode(current) {
            continue;
        }
        let dir_ref = current
            .directive
            .as_reference()
            .expect("checked global mode");
        let Some(host_meta) = flatten_inherited_directive_metadata(meta_reader, dir_ref) else {
            let debug_name = dir_ref.debug_name().unwrap_or(dir_ref.node.name.as_str());
            diagnostics.push(make_diagnostic(
                ErrorCode::HostDirectiveInvalid,
                dir_ref.get_origin_for_diagnostics(origin, None),
                format!("{debug_name} must be a standalone directive to be used as a host directive"),
                None,
            ));
            continue;
        };

        if !host_meta.is_standalone {
            diagnostics.push(make_diagnostic(
                ErrorCode::HostDirectiveNotStandalone,
                dir_ref.get_origin_for_diagnostics(origin, None),
                format!("Host directive {} must be standalone", host_meta.name),
                None,
            ));
        }

        if host_meta.is_component {
            diagnostics.push(make_diagnostic(
                ErrorCode::HostDirectiveComponent,
                dir_ref.get_origin_for_diagnostics(origin, None),
                format!("Host directive {} cannot be a component", host_meta.name),
                None,
            ));
        }

        let required_input_names: IndexSet<String> = host_meta
            .inputs
            .iter()
            .filter(|i| i.required)
            .map(|i| i.class_property_name.clone())
            .collect();

        validate_host_directive_mappings(
            "input",
            current,
            &host_meta,
            origin,
            &mut diagnostics,
            (!required_input_names.is_empty()).then_some(&required_input_names),
        );
        validate_host_directive_mappings("output", current, &host_meta, origin, &mut diagnostics, None);
    }

    diagnostics
}

fn validate_host_directive_mappings(
    binding_type: &str,
    host_directive_meta: &HostDirectiveMeta,
    meta: &DirectiveMeta,
    origin: P<Node>,
    diagnostics: &mut Vec<NgDiagnostic>,
    required_bindings: Option<&IndexSet<String>>,
) {
    let dir_ref = host_directive_meta
        .directive
        .as_reference()
        .expect("global mode");
    let mappings = if binding_type == "input" {
        host_directive_meta.inputs.as_ref()
    } else {
        host_directive_meta.outputs.as_ref()
    };

    let mut exposed_required = IndexSet::new();
    if let Some(map) = mappings {
        for (public_name, alias_name) in map {
            let has_binding = if binding_type == "input" {
                if let Some(entries) = meta.inputs.get_by_binding_property_name(public_name) {
                    if let Some(req_set) = required_bindings {
                        for entry in entries {
                            if req_set.contains(&entry.class_property_name) {
                                exposed_required.insert(entry.class_property_name.clone());
                            }
                        }
                    }
                    true
                } else {
                    false
                }
            } else {
                meta.outputs
                    .get_by_binding_property_name(public_name)
                    .is_some()
            };

            if !has_binding {
                diagnostics.push(make_diagnostic(
                    ErrorCode::HostDirectiveUndefinedBinding,
                    dir_ref.get_origin_for_diagnostics(origin, None),
                    format!(
                        "Directive {} does not have an {binding_type} with a public name of {public_name}.",
                        meta.name
                    ),
                    None,
                ));
                continue;
            }

            let existing_same_alias = if binding_type == "input" {
                meta.inputs.get_by_binding_property_name(alias_name)
            } else {
                None
            };
            if alias_name != public_name && existing_same_alias.is_some() {
                diagnostics.push(make_diagnostic(
                    ErrorCode::HostDirectiveConflictingAlias,
                    dir_ref.get_origin_for_diagnostics(origin, None),
                    format!(
                        "Cannot alias {binding_type} {public_name} of host directive {} to {alias_name}, because it already has a different {binding_type} with the same public name.",
                        meta.name
                    ),
                    None,
                ));
            }
        }
    }

    if let Some(req_set) = required_bindings
        && exposed_required.len() < req_set.len()
    {
        let missing: Vec<String> = req_set
            .iter()
            .filter(|name| !exposed_required.contains(*name))
            .filter_map(|field_name| {
                meta.inputs
                    .get_by_class_property_name(field_name)
                    .map(|entry| format!("'{}'", entry.binding_property_name))
            })
            .collect();
        if !missing.is_empty() {
            diagnostics.push(make_diagnostic(
                ErrorCode::HostDirectiveMissingRequiredBinding,
                dir_ref.get_origin_for_diagnostics(origin, None),
                format!(
                    "Required {binding_type} {} from host directive {} must be exposed.",
                    missing.join(", "),
                    meta.name
                ),
                None,
            ));
        }
    }
}

/// Resolves an [`ImportedFile`] + Output AST [`Expression`] to a target [`SourceFile`], if external.
pub fn resolve_imported_file(
    module_resolver: &ModuleResolver,
    imported_file: ImportedFile,
    expr: &Expression,
    origin: P<SourceFile>,
) -> Option<P<SourceFile>> {
    match imported_file {
        ImportedFile::SourceFile(sf) => Some(sf),
        ImportedFile::None => None,
        ImportedFile::Unknown => {
            let Expression::External(ExternalExpr { value, .. }) = expr else {
                return None;
            };
            let module_name = value.module_name.as_deref()?;
            module_resolver.resolve_module(module_name, origin.file_name())
        }
    }
}

/// Creates a 1-indexed [`ParseSourceSpan`] from a TypeScript AST node.
pub fn create_source_span(node: P<Node>) -> ParseSourceSpan {
    if let Some(sf) = get_source_file_of_node(node) {
        let start_offset = node_start(node, Some(sf)).unwrap_or(0) as usize;
        let end_offset = (node.end().source_offset().unwrap_or(0) as usize).min(sf.text().len());
        let (start_line, start_col) = line_and_character_of_position(&sf, start_offset as u32);
        let (end_line, end_col) = line_and_character_of_position(&sf, end_offset as u32);
        let parse_sf = Arc::new(ParseSourceFile::new(sf.text(), sf.file_name()));
        ParseSourceSpan::new(
            ParseLocation::new(
                Arc::clone(&parse_sf),
                start_offset,
                start_line + 1,
                (start_col + 1) as usize,
            ),
            ParseLocation::new(
                parse_sf,
                end_offset,
                end_line + 1,
                (end_col + 1) as usize,
            ),
        )
    } else {
        let parse_sf = Arc::new(ParseSourceFile::new("", "<synthetic>"));
        ParseSourceSpan::new(
            ParseLocation::new(Arc::clone(&parse_sf), 0, 1, 1),
            ParseLocation::new(parse_sf, 0, 1, 1),
        )
    }
}

fn to_source_node(node: P<Node>) -> SourceNode {
    if is_string_literal_like(node) || is_identifier(node) {
        SourceNode::Static(to_static_source_node(node, node.text()))
    } else {
        SourceNode::Unspecified {
            source_span: create_source_span(node),
        }
    }
}

fn to_static_source_node(node: P<Node>, text: &str) -> StaticSourceNode {
    let kind = if is_string_literal_like(node) {
        StaticSourceNodeKind::String
    } else {
        StaticSourceNodeKind::Identifier
    };
    let span = create_source_span(node);
    let source = if let Some(sf) = get_source_file_of_node(node)
        && let Some(s) = sf.text().get(span.start.offset..span.end.offset)
    {
        s.to_owned()
    } else {
        text.to_owned()
    };
    StaticSourceNode {
        kind,
        source,
        text: text.to_owned(),
        source_span: span,
    }
}

fn split_colon_pair(raw: &str) -> (String, String) {
    if let Some((lhs, rhs)) = raw.split_once(':') {
        (lhs.trim().to_owned(), rhs.trim().to_owned())
    } else {
        let trimmed = raw.trim().to_owned();
        (trimmed.clone(), trimmed)
    }
}
