//! Render3 component and directive full compiler (`ɵɵdefineComponent`, `ɵɵdefineDirective`).
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/view/compiler.ts`

use indexmap::IndexMap;

use crate::constant_pool::ConstantPool;
use crate::core::{
    ChangeDetectionStrategy, ViewEncapsulation, parse_selector_to_r3_selector,
};
use crate::output::output_ast as o;
use crate::render3::r3_identifiers::Identifiers as R3;
use crate::render3::util::{R3CompiledExpression, ts_ignore_comment, type_with_parameters};
use crate::shadow_css::{ShadowCss, namespace_css_variables};
use crate::template::pipeline::{
    CompilationJobKind, HostBindingInput, TemplateCompilationMode, emit_host_binding_function,
    emit_template_fn, ingest_component, ingest_host_binding, transform,
};
use crate::template_parser::binding_parser::BindingParser;
use crate::util::{ParseError, ParseSourceSpan};

use super::api::{
    DeclarationListEmitMode, R3ChangeDetectionMetadata, R3ComponentDeferMetadata,
    R3ComponentMetadata, R3DeferResolverFunctionMetadata, R3DirectiveMetadata,
    R3HostDirectiveMetadata, R3HostMetadata, R3HostSpecialAttributes, R3TemplateDependency,
};
use super::config::ENABLE_TEMPLATE_SOURCE_LOCATIONS;
use super::query_generation::{create_content_queries_function, create_view_queries_function};
use super::template::make_binding_parser;
use super::util::{
    DefinitionMap, DirectiveBindingEntry, as_literal,
    conditionally_create_directive_binding_literal,
};

const COMPONENT_VARIABLE: &str = "%COMP%";
const HOST_ATTR: &str = "_nghost-%COMP%";
const CONTENT_ATTR: &str = "_ngcontent-%COMP%";

const MAX_SHIMMED_CSS_CACHE_ENTRIES: usize = 4096;

static EMULATED_SHIMMED_CSS_CACHE: std::sync::LazyLock<
    std::sync::RwLock<rustc_hash::FxHashMap<(bool, String), String>>,
> = std::sync::LazyLock::new(Default::default);

fn compile_emulated_style_cached(raw_css: &str, enable_css_var_namespacing: bool) -> String {
    let key = (enable_css_var_namespacing, raw_css.to_owned());
    if let Some(cached) = EMULATED_SHIMMED_CSS_CACHE.read().unwrap().get(&key) {
        return cached.clone();
    }
    let shimmed = if enable_css_var_namespacing {
        let namespaced = namespace_css_variables(raw_css);
        ShadowCss::new().shim_css_text(&namespaced, CONTENT_ATTR, HOST_ATTR)
    } else {
        ShadowCss::new().shim_css_text(raw_css, CONTENT_ATTR, HOST_ATTR)
    };
    let mut guard = EMULATED_SHIMMED_CSS_CACHE.write().unwrap();
    if guard.len() >= MAX_SHIMMED_CSS_CACHE_ENTRIES {
        guard.clear();
    }
    guard.insert(key, shimmed.clone());
    shimmed
}

fn base_directive_fields(
    meta: &R3DirectiveMetadata,
    constant_pool: &mut ConstantPool,
    binding_parser: &mut BindingParser<'_>,
) -> DefinitionMap {
    binding_parser.set_enable_css_var_namespacing(meta.enable_css_var_namespacing);
    let mut definition_map = DefinitionMap::new();
    let selectors = parse_selector_to_r3_selector(meta.selector.as_deref());

    // e.g. `type: MyDirective`
    definition_map.set("type", Some(meta.r#type.value.clone()));

    // e.g. `selectors: [['', 'someDir', '']]`
    if !selectors.is_empty() {
        definition_map.set("selectors", Some(as_literal(selectors)));
    }

    if !meta.queries.is_empty() {
        definition_map.set(
            "contentQueries",
            Some(create_content_queries_function(
                &meta.queries,
                constant_pool,
                Some(&meta.name),
            )),
        );
    }

    if !meta.view_queries.is_empty() {
        definition_map.set(
            "viewQuery",
            Some(create_view_queries_function(
                &meta.view_queries,
                constant_pool,
                Some(&meta.name),
            )),
        );
    }

    let host_bindings_fn = create_host_bindings_function(
        &meta.host,
        &meta.type_source_span,
        binding_parser,
        constant_pool,
        meta.selector.as_deref().unwrap_or(""),
        &meta.name,
        &mut definition_map,
        meta.legacy_optional_chaining,
        meta.enable_css_var_namespacing,
    );
    definition_map.set("hostBindings", host_bindings_fn);

    let input_entries: IndexMap<String, DirectiveBindingEntry> = meta
        .inputs
        .iter()
        .map(|(k, v)| (k.clone(), DirectiveBindingEntry::Input(v.clone())))
        .collect();
    definition_map.set(
        "inputs",
        conditionally_create_directive_binding_literal(&input_entries, true),
    );

    let output_entries: IndexMap<String, DirectiveBindingEntry> = meta
        .outputs
        .iter()
        .map(|(k, v)| (k.clone(), DirectiveBindingEntry::PublicName(v.clone())))
        .collect();
    definition_map.set(
        "outputs",
        conditionally_create_directive_binding_literal(&output_entries, false),
    );

    if let Some(export_as) = &meta.export_as {
        definition_map.set(
            "exportAs",
            Some(o::literal_arr(
                export_as.iter().map(|e| o::literal(e.as_str())).collect(),
            )),
        );
    }

    if !meta.is_standalone {
        definition_map.set("standalone", Some(o::literal(false)));
    }

    definition_map
}

fn add_features(
    definition_map: &mut DefinitionMap,
    meta: &R3DirectiveMetadata,
    view_providers: Option<&o::Expression>,
    external_styles: Option<&[String]>,
) {
    let mut features: Vec<o::Expression> = Vec::new();

    if meta.providers.is_some() || view_providers.is_some() {
        let mut args = vec![
            meta.providers
                .clone()
                .unwrap_or_else(|| o::literal_arr(Vec::new())),
        ];
        if let Some(vp) = view_providers {
            args.push(vp.clone());
        }
        features.push(o::import_expr(R3::providers_feature()).call_fn(args));
    }

    // Host directives feature must precede InheritDefinitionFeature for proper execution order.
    if let Some(host_directives) = meta.host_directives.as_deref().filter(|hd| !hd.is_empty()) {
        features.push(
            o::import_expr(R3::host_directives_feature())
                .call_fn(vec![create_host_directives_feature_arg(host_directives)]),
        );
    }

    if meta.uses_inheritance {
        features.push(o::import_expr(R3::inherit_definition_feature()));
    }

    if meta.lifecycle.uses_on_changes {
        features.push(o::import_expr(R3::ng_on_changes_feature()));
    }

    if let Some(control_create) = &meta.control_create {
        let pass_through = match &control_create.pass_through_input {
            Some(input) => o::literal(input.as_str()),
            None => o::NULL_EXPR,
        };
        features.push(o::import_expr(R3::control_feature()).call_fn(vec![pass_through]));
    }

    if let Some(ext_styles) = external_styles.filter(|s| !s.is_empty()) {
        let external_style_nodes: Vec<o::Expression> = ext_styles
            .iter()
            .map(|s| o::literal(s.as_str()))
            .collect();
        features.push(
            o::import_expr(R3::external_styles_feature())
                .call_fn(vec![o::literal_arr(external_style_nodes)]),
        );
    }

    if !features.is_empty() {
        definition_map.set("features", Some(o::literal_arr(features)));
    }
}

/// Compiles a directive for the Render3 runtime (`ɵɵdefineDirective`) from [`R3DirectiveMetadata`].
pub fn compile_directive_from_metadata(
    meta: &R3DirectiveMetadata,
    constant_pool: &mut ConstantPool,
    binding_parser: &mut BindingParser<'_>,
) -> R3CompiledExpression {
    let mut definition_map = base_directive_fields(meta, constant_pool, binding_parser);
    add_features(&mut definition_map, meta, None, None);

    let expression = o::import_expr(R3::define_directive()).call_fn_with_options(
        vec![definition_map.to_literal_map_expr()],
        None,
        true,
        Vec::new(),
    );
    let r#type = create_directive_type(meta);

    R3CompiledExpression {
        expression,
        r#type,
        statements: Vec::new(),
    }
}

/// Compiles a component for the Render3 runtime (`ɵɵdefineComponent`) from [`R3ComponentMetadata`].
pub fn compile_component_from_metadata<D: R3TemplateDependency>(
    meta: &R3ComponentMetadata<D>,
    constant_pool: &mut ConstantPool,
    binding_parser: &mut BindingParser<'_>,
) -> R3CompiledExpression {
    let mut definition_map = base_directive_fields(&meta.directive, constant_pool, binding_parser);
    add_features(
        &mut definition_map,
        &meta.directive,
        meta.view_providers.as_ref(),
        meta.external_styles.as_deref(),
    );

    let all_deferrable_deps_fn = match &meta.defer {
        R3ComponentDeferMetadata::PerComponent {
            dependencies_fn: Some(deps_fn),
        } => {
            let fn_name = format!("{}_DeferFn", meta.directive.name);
            constant_pool
                .statements
                .push(o::Statement::DeclareVar(o::DeclareVarStmt::new(
                    fn_name.clone(),
                    Some(deps_fn.clone()),
                    None,
                    o::StmtModifier::Final,
                    None,
                    Vec::new(),
                )));
            Some(o::ReadVarExpr::new(fn_name))
        }
        _ => None,
    };

    let compilation_mode = if meta.directive.is_standalone && !meta.has_directive_dependencies {
        TemplateCompilationMode::DomOnly
    } else {
        TemplateCompilationMode::Full
    };

    let (content_selectors, decls, vars, consts, consts_initializers, template_fn) = {
        let mut tpl = ingest_component(
            meta.directive.name.clone(),
            &meta.template.nodes,
            constant_pool,
            compilation_mode,
            meta.relative_context_file_path.clone(),
            meta.i18n_use_external_ids,
            meta.defer.clone(),
            all_deferrable_deps_fn,
            meta.relative_template_path.clone(),
            meta.enable_template_source_locations
                .unwrap_or(ENABLE_TEMPLATE_SOURCE_LOCATIONS),
            meta.directive.legacy_optional_chaining,
            meta.foreign_imports.clone(),
        );

        transform(&mut tpl, CompilationJobKind::Tmpl);

        let template_fn = emit_template_fn(&mut tpl);
        let (decls, vars) = {
            let root = tpl.root();
            (root.decls.unwrap_or(0), root.vars.unwrap_or(0))
        };
        (
            tpl.content_selectors.take(),
            decls,
            vars,
            std::mem::take(&mut tpl.consts),
            std::mem::take(&mut tpl.consts_initializers),
            template_fn,
        )
    };

    if let Some(cs) = content_selectors {
        definition_map.set("ngContentSelectors", Some(cs));
    }

    definition_map.set("decls", Some(o::literal(decls as i64)));
    definition_map.set("vars", Some(o::literal(vars as i64)));
    if !consts.is_empty() {
        if !consts_initializers.is_empty() {
            let mut stmts = consts_initializers;
            stmts.push(o::Statement::Return(o::ReturnStmt::new(
                o::literal_arr(consts),
                None,
                Vec::new(),
            )));
            definition_map.set(
                "consts",
                Some(o::Expression::ArrowFunction(o::ArrowFunctionExpr::new(
                    Vec::new(),
                    stmts,
                    Some(o::DYNAMIC_TYPE),
                    None,
                ))),
            );
        } else {
            definition_map.set("consts", Some(o::literal_arr(consts)));
        }
    }
    definition_map.set("template", Some(o::Expression::Function(template_fn)));

    if meta.declaration_list_emit_mode != DeclarationListEmitMode::RuntimeResolved
        && !meta.declarations.is_empty()
    {
        let decl_types: Vec<o::Expression> =
            meta.declarations.iter().map(|d| d.r#type().clone()).collect();
        let list = o::LiteralArrayExpr::new(decl_types, None, None);
        definition_map.set(
            "dependencies",
            Some(compile_declaration_list(list, meta.declaration_list_emit_mode)),
        );
    } else if meta.declaration_list_emit_mode == DeclarationListEmitMode::RuntimeResolved {
        let mut args = vec![meta.directive.r#type.value.clone()];
        if let Some(raw_imports) = &meta.raw_imports {
            args.push(raw_imports.clone());
        }
        definition_map.set(
            "dependencies",
            Some(o::import_expr(R3::get_component_deps_factory()).call_fn(args)),
        );
    }

    let mut encapsulation = meta.encapsulation;
    let mut has_styles = meta
        .external_styles
        .as_ref()
        .is_some_and(|s| !s.is_empty());

    if !meta.styles.is_empty() {
        let enable_css_ns = meta.directive.enable_css_var_namespacing;
        let style_values: Vec<String> = if encapsulation == ViewEncapsulation::Emulated {
            meta.styles
                .iter()
                .map(|s| compile_emulated_style_cached(s, enable_css_ns))
                .collect()
        } else if enable_css_ns {
            meta.styles
                .iter()
                .map(|s| namespace_css_variables(s))
                .collect()
        } else {
            meta.styles.clone()
        };

        let mut style_nodes: Vec<o::Expression> = Vec::new();
        for style in style_values {
            if !style.trim().is_empty() {
                style_nodes.push(constant_pool.get_const_literal(o::literal(style), false));
            }
        }

        if !style_nodes.is_empty() {
            has_styles = true;
            definition_map.set("styles", Some(o::literal_arr(style_nodes)));
        }
    }

    if !has_styles && encapsulation == ViewEncapsulation::Emulated {
        encapsulation = ViewEncapsulation::None;
    }

    if encapsulation != ViewEncapsulation::Emulated {
        definition_map.set("encapsulation", Some(o::literal(i64::from(encapsulation as u8))));
    }

    if let Some(animations) = &meta.animations {
        definition_map.set(
            "data",
            Some(o::literal_map(vec![(
                "animation".to_string(),
                animations.clone(),
                false,
            )])),
        );
    }

    if let Some(cd) = &meta.change_detection {
        match cd {
            R3ChangeDetectionMetadata::Strategy(strategy) => {
                if *strategy != ChangeDetectionStrategy::OnPush {
                    definition_map.set(
                        "changeDetection",
                        Some(o::literal(i64::from(*strategy as u8))),
                    );
                }
            }
            R3ChangeDetectionMetadata::Expression(expr) => {
                definition_map.set("changeDetection", Some(expr.clone()));
            }
        }
    }

    let expression = o::import_expr(R3::define_component()).call_fn_with_options(
        vec![definition_map.to_literal_map_expr()],
        None,
        true,
        Vec::new(),
    );
    let r#type = create_component_type(meta);

    R3CompiledExpression {
        expression,
        r#type,
        statements: Vec::new(),
    }
}

/// Creates the `ɵɵComponentDeclaration<...>` output [`o::Type`] from [`R3ComponentMetadata`].
pub fn create_component_type<D>(meta: &R3ComponentMetadata<D>) -> o::Type {
    let mut type_params = create_base_directive_type_params(&meta.directive);
    type_params.push(string_array_as_type(&meta.template.ng_content_selectors));
    type_params.push(o::expression_type(
        o::literal(meta.directive.is_standalone),
        o::TypeModifier::None,
        None,
    ));
    type_params.push(create_host_directives_type(&meta.directive));
    o::expression_type(
        o::import_expr_with_params(R3::component_declaration(), Some(type_params), None),
        o::TypeModifier::None,
        None,
    )
}

/// Creates the `ɵɵDirectiveDeclaration<...>` output [`o::Type`] from [`R3DirectiveMetadata`].
pub fn create_directive_type(meta: &R3DirectiveMetadata) -> o::Type {
    let mut type_params = create_base_directive_type_params(meta);
    type_params.push(o::NONE_TYPE);
    type_params.push(o::expression_type(
        o::literal(meta.is_standalone),
        o::TypeModifier::None,
        None,
    ));
    type_params.push(create_host_directives_type(meta));
    o::expression_type(
        o::import_expr_with_params(R3::directive_declaration(), Some(type_params), None),
        o::TypeModifier::None,
        None,
    )
}

fn compile_declaration_list(
    list: o::LiteralArrayExpr,
    mode: DeclarationListEmitMode,
) -> o::Expression {
    let list_expr = o::Expression::LiteralArray(list);
    match mode {
        DeclarationListEmitMode::Direct => list_expr,
        DeclarationListEmitMode::Closure => o::Expression::ArrowFunction(o::ArrowFunctionExpr::new(
            Vec::new(),
            list_expr,
            Some(o::DYNAMIC_TYPE),
            None,
        )),
        DeclarationListEmitMode::ClosureResolved => {
            let resolved = list_expr
                .prop("map")
                .call_fn(vec![o::import_expr(R3::resolve_forward_ref())]);
            o::Expression::ArrowFunction(o::ArrowFunctionExpr::new(
                Vec::new(),
                resolved,
                Some(o::DYNAMIC_TYPE),
                None,
            ))
        }
        DeclarationListEmitMode::RuntimeResolved => {
            panic!("Unsupported with an array of pre-resolved dependencies")
        }
    }
}

fn string_as_type(s: &str) -> o::Type {
    o::expression_type(o::literal(s), o::TypeModifier::None, None)
}

fn string_map_as_literal_expression(map: &IndexMap<String, String>) -> o::Expression {
    let entries = map
        .iter()
        .map(|(k, v)| (k.clone(), o::literal(v.as_str()), true))
        .collect();
    o::literal_map(entries)
}

fn string_array_as_type<S: AsRef<str>>(arr: &[S]) -> o::Type {
    if arr.is_empty() {
        o::NONE_TYPE
    } else {
        o::expression_type(
            o::literal_arr(arr.iter().map(|v| o::literal(v.as_ref())).collect()),
            o::TypeModifier::None,
            None,
        )
    }
}

fn create_base_directive_type_params(meta: &R3DirectiveMetadata) -> Vec<o::Type> {
    let selector_for_type = meta.selector.as_ref().map(|s| s.replace('\n', ""));
    let query_names: Vec<&str> = meta
        .queries
        .iter()
        .map(|q| q.property_name.as_str())
        .collect();

    vec![
        type_with_parameters(meta.r#type.r#type.clone(), meta.type_argument_count),
        selector_for_type
            .as_deref()
            .map_or(o::NONE_TYPE, string_as_type),
        meta.export_as
            .as_deref()
            .map_or(o::NONE_TYPE, string_array_as_type),
        o::expression_type(
            get_inputs_type_expression(meta),
            o::TypeModifier::None,
            None,
        ),
        o::expression_type(
            string_map_as_literal_expression(&meta.outputs),
            o::TypeModifier::None,
            None,
        ),
        string_array_as_type(&query_names),
    ]
}

fn get_inputs_type_expression(meta: &R3DirectiveMetadata) -> o::Expression {
    let entries = meta
        .inputs
        .iter()
        .map(|(key, value)| {
            let mut inner = vec![
                (
                    "alias".to_string(),
                    o::literal(value.binding_property_name.as_str()),
                    true,
                ),
                ("required".to_string(), o::literal(value.required), true),
            ];
            if value.is_signal {
                inner.push(("isSignal".to_string(), o::literal(value.is_signal), true));
            }
            (key.clone(), o::literal_map(inner), true)
        })
        .collect();
    o::literal_map(entries)
}

#[allow(clippy::too_many_arguments)]
fn create_host_bindings_function(
    host_bindings_metadata: &R3HostMetadata,
    type_source_span: &ParseSourceSpan,
    binding_parser: &mut BindingParser<'_>,
    constant_pool: &mut ConstantPool,
    selector: &str,
    name: &str,
    definition_map: &mut DefinitionMap,
    legacy_optional_chaining: bool,
    enable_css_var_namespacing: bool,
) -> Option<o::Expression> {
    let bindings = binding_parser
        .create_bound_host_properties(&host_bindings_metadata.properties, type_source_span);
    let event_bindings = binding_parser
        .create_directive_host_event_asts(&host_bindings_metadata.listeners, type_source_span);

    let mut attributes = host_bindings_metadata.attributes.clone();
    if let Some(style_attr) = host_bindings_metadata
        .special_attributes
        .style_attr
        .as_deref()
        .filter(|s| !s.is_empty())
    {
        attributes.insert("style".to_string(), o::literal(style_attr));
    }
    if let Some(class_attr) = host_bindings_metadata
        .special_attributes
        .class_attr
        .as_deref()
        .filter(|s| !s.is_empty())
    {
        attributes.insert("class".to_string(), o::literal(class_attr));
    }

    let mut host_job = ingest_host_binding(
        HostBindingInput {
            component_name: name.to_string(),
            component_selector: selector.to_string(),
            properties: bindings,
            attributes,
            events: event_bindings,
            legacy_optional_chaining,
            enable_css_var_namespacing,
        },
        binding_parser,
        constant_pool,
    );
    transform(&mut host_job, CompilationJobKind::Host);

    if let Some(attrs) = host_job.root.attributes.clone() {
        definition_map.set("hostAttrs", Some(o::Expression::LiteralArray(attrs)));
    }

    if let Some(var_count) = host_job.root.vars.filter(|&v| v > 0) {
        definition_map.set("hostVars", Some(o::literal(var_count as i64)));
    }

    emit_host_binding_function(&host_job).map(o::Expression::Function)
}

/// Value in an unparsed `host` object map passed to [`parse_host_bindings`].
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum HostBindingValue {
    Str(String),
    Expr(o::Expression),
}

impl From<&str> for HostBindingValue {
    fn from(s: &str) -> Self {
        Self::Str(s.to_owned())
    }
}

impl From<String> for HostBindingValue {
    fn from(s: String) -> Self {
        Self::Str(s)
    }
}

impl From<o::Expression> for HostBindingValue {
    fn from(e: o::Expression) -> Self {
        Self::Expr(e)
    }
}

/// Host bindings structure parsed from a directive/component `host` map (`R3HostMetadata`).
pub type ParsedHostBindings = R3HostMetadata;

/// Parses a raw `host` metadata map into [`ParsedHostBindings`] (`attributes`, `listeners`,
/// `properties`, `special_attributes`).
pub fn parse_host_bindings<I, K, V>(host: I) -> Result<ParsedHostBindings, String>
where
    I: IntoIterator<Item = (K, V)>,
    K: Into<String>,
    V: Into<HostBindingValue>,
{
    let mut attributes: IndexMap<String, o::Expression> = IndexMap::new();
    let mut listeners: IndexMap<String, String> = IndexMap::new();
    let mut properties: IndexMap<String, String> = IndexMap::new();
    let mut special_attributes = R3HostSpecialAttributes::default();

    for (raw_key, raw_value) in host {
        let key = raw_key.into();
        let value = raw_value.into();

        if key.starts_with('(') && key.ends_with(')') && key.len() >= 2 {
            let HostBindingValue::Str(s) = value else {
                return Err("Event binding must be string".to_string());
            };
            listeners.insert(key[1..key.len() - 1].to_string(), s);
        } else if key.starts_with('[') && key.ends_with(']') && key.len() >= 2 {
            let HostBindingValue::Str(s) = value else {
                return Err("Property binding must be string".to_string());
            };
            properties.insert(key[1..key.len() - 1].to_string(), s);
        } else {
            match key.as_str() {
                "class" => {
                    let HostBindingValue::Str(s) = value else {
                        return Err("Class binding must be string".to_string());
                    };
                    special_attributes.class_attr = Some(s);
                }
                "style" => {
                    let HostBindingValue::Str(s) = value else {
                        return Err("Style binding must be string".to_string());
                    };
                    special_attributes.style_attr = Some(s);
                }
                _ => {
                    let expr = match value {
                        HostBindingValue::Str(s) => o::literal(s),
                        HostBindingValue::Expr(e) => e,
                    };
                    attributes.insert(key, expr);
                }
            }
        }
    }

    Ok(ParsedHostBindings {
        attributes,
        listeners,
        properties,
        special_attributes,
    })
}

/// Verifies host bindings and returns any [`ParseError`]s found.
pub fn verify_host_bindings(
    bindings: &ParsedHostBindings,
    source_span: &ParseSourceSpan,
) -> Vec<ParseError> {
    let mut binding_parser = make_binding_parser();
    binding_parser.create_directive_host_event_asts(&bindings.listeners, source_span);
    binding_parser.create_bound_host_properties(&bindings.properties, source_span);
    validate_no_event_bindings(bindings, &mut binding_parser, source_span);
    binding_parser.errors
}

fn validate_no_event_bindings(
    bindings: &ParsedHostBindings,
    binding_parser: &mut BindingParser<'_>,
    source_span: &ParseSourceSpan,
) {
    for prop in bindings.properties.keys() {
        if prop.starts_with("class.")
            || prop.starts_with("style.")
            || prop.starts_with("class!")
            || prop.starts_with("style!")
        {
            continue;
        }
        let is_attr = prop.starts_with("attr.");
        let bound_name = if is_attr { &prop[5..] } else { prop.as_str() };
        if bound_name.starts_with(':') {
            let kind = if is_attr { "attribute" } else { "property" };
            let cap_kind = if is_attr { "Attribute" } else { "Property" };
            binding_parser.errors.push(ParseError::new(
                source_span.clone(),
                format!(
                    "Invalid {kind} name '{bound_name}'. {cap_kind} names cannot start with a colon."
                ),
            ));
            continue;
        }
        let local_name = match bound_name.rfind(':') {
            Some(idx) => &bound_name[idx + 1..],
            None => bound_name,
        };

        if local_name.to_ascii_lowercase().starts_with("on") {
            let error_type = if is_attr { "attribute" } else { "property" };
            let suggestion = format!("({})=", &local_name[2..]);
            let mut msg = format!(
                "Binding to event {error_type} '{bound_name}' is disallowed for security reasons, please use {suggestion}..."
            );
            if !is_attr {
                use std::fmt::Write as _;
                let _ = write!(
                    msg,
                    "\nIf '{prop}' is a directive input, make sure the directive is imported by the current module."
                );
            }
            binding_parser
                .errors
                .push(ParseError::new(source_span.clone(), msg));
        }
    }
}

/// Shims an array of CSS stylesheets with `ShadowCss` for `ViewEncapsulation::Emulated`.
pub fn compile_styles(styles: &[String], selector: &str, host_selector: &str) -> Vec<String> {
    let shadow_css = ShadowCss::new();
    styles
        .iter()
        .map(|style| shadow_css.shim_css_text(style, selector, host_selector))
        .collect()
}

/// Encapsulates a single CSS stylesheet with `ViewEncapsulation::Emulated` selectors.
pub fn encapsulate_style(style: &str, component_identifier: Option<&str>) -> String {
    let shadow_css = ShadowCss::new();
    let selector = match component_identifier {
        Some(id) => CONTENT_ATTR.replacen(COMPONENT_VARIABLE, id, 1),
        None => CONTENT_ATTR.to_string(),
    };
    let host_selector = match component_identifier {
        Some(id) => HOST_ATTR.replacen(COMPONENT_VARIABLE, id, 1),
        None => HOST_ATTR.to_string(),
    };
    shadow_css.shim_css_text(style, &selector, &host_selector)
}

fn create_host_directives_type(meta: &R3DirectiveMetadata) -> o::Type {
    let Some(host_directives) = meta.host_directives.as_deref().filter(|hd| !hd.is_empty()) else {
        return o::NONE_TYPE;
    };

    let empty_map: IndexMap<String, String> = IndexMap::new();
    let entries: Vec<o::Expression> = host_directives
        .iter()
        .map(|host_meta| {
            o::literal_map(vec![
                (
                    "directive".to_string(),
                    o::typeof_expr(host_meta.directive.r#type.clone()),
                    false,
                ),
                (
                    "inputs".to_string(),
                    string_map_as_literal_expression(
                        host_meta.inputs.as_ref().unwrap_or(&empty_map),
                    ),
                    false,
                ),
                (
                    "outputs".to_string(),
                    string_map_as_literal_expression(
                        host_meta.outputs.as_ref().unwrap_or(&empty_map),
                    ),
                    false,
                ),
            ])
        })
        .collect();

    o::expression_type(o::literal_arr(entries), o::TypeModifier::None, None)
}

fn create_host_directives_feature_arg(
    host_directives: &[R3HostDirectiveMetadata],
) -> o::Expression {
    let mut expressions: Vec<o::Expression> = Vec::new();
    let mut has_forward_ref = false;

    for current in host_directives {
        if current.inputs.is_none() && current.outputs.is_none() {
            expressions.push(current.directive.r#type.clone());
        } else {
            let mut keys = vec![(
                "directive".to_string(),
                current.directive.r#type.clone(),
                false,
            )];

            if let Some(inputs) = &current.inputs
                && let Some(inputs_literal) = create_host_directives_mapping_array(inputs)
            {
                keys.push((
                    "inputs".to_string(),
                    o::Expression::LiteralArray(inputs_literal),
                    false,
                ));
            }

            if let Some(outputs) = &current.outputs
                && let Some(outputs_literal) = create_host_directives_mapping_array(outputs)
            {
                keys.push((
                    "outputs".to_string(),
                    o::Expression::LiteralArray(outputs_literal),
                    false,
                ));
            }

            expressions.push(o::literal_map(keys));
        }

        if current.is_forward_reference {
            has_forward_ref = true;
        }
    }

    if has_forward_ref {
        o::fn_expr_full(
            Vec::new(),
            vec![o::Statement::Return(o::ReturnStmt::new(
                o::literal_arr(expressions),
                None,
                Vec::new(),
            ))],
            Some(o::DYNAMIC_TYPE),
            None,
            None,
        )
    } else {
        o::literal_arr(expressions)
    }
}

/// Converts a host-directive input/output mapping into a flat `[publicName, aliasName, ...]`
/// [`o::LiteralArrayExpr`], or `None` if empty.
pub fn create_host_directives_mapping_array(
    mapping: &IndexMap<String, String>,
) -> Option<o::LiteralArrayExpr> {
    if mapping.is_empty() {
        return None;
    }

    let mut elements: Vec<o::Expression> = Vec::with_capacity(mapping.len() * 2);
    for (public_name, aliased_name) in mapping {
        elements.push(o::literal(public_name.as_str()));
        elements.push(o::literal(aliased_name.as_str()));
    }
    Some(o::LiteralArrayExpr::new(elements, None, None))
}

/// Compiles the dependency resolver arrow function (`() => [import('./a').then(m => m.Cmp), ...]`)
/// for a `@defer` block.
pub fn compile_defer_resolver_function(
    meta: &R3DeferResolverFunctionMetadata,
) -> o::ArrowFunctionExpr {
    let mut dep_expressions: Vec<o::Expression> = Vec::new();

    match meta {
        R3DeferResolverFunctionMetadata::PerBlock { dependencies } => {
            for dep in dependencies {
                if dep.is_deferrable {
                    let prop_name = if dep.is_default_import {
                        "default"
                    } else {
                        dep.symbol_name.as_str()
                    };
                    let inner_fn = o::Expression::ArrowFunction(o::ArrowFunctionExpr::new(
                        vec![o::FnParam::new("m", Some(o::DYNAMIC_TYPE))],
                        o::variable("m").prop(prop_name),
                        Some(o::DYNAMIC_TYPE),
                        None,
                    ));
                    let import_path = dep
                        .import_path
                        .as_deref()
                        .expect("Deferrable dependency must have an import_path");
                    let import_expr =
                        o::Expression::DynamicImport(o::DynamicImportExpr::new(import_path, None, None))
                            .prop("then")
                            .call_fn_with_options(
                                vec![inner_fn],
                                None,
                                false,
                                vec![ts_ignore_comment()],
                            );
                    dep_expressions.push(import_expr);
                } else {
                    dep_expressions.push(dep.type_reference.clone());
                }
            }
        }
        R3DeferResolverFunctionMetadata::PerComponent { dependencies } => {
            for dep in dependencies {
                let prop_name = if dep.is_default_import {
                    "default"
                } else {
                    dep.symbol_name.as_str()
                };
                let inner_fn = o::Expression::ArrowFunction(o::ArrowFunctionExpr::new(
                    vec![o::FnParam::new("m", Some(o::DYNAMIC_TYPE))],
                    o::variable("m").prop(prop_name),
                    Some(o::DYNAMIC_TYPE),
                    None,
                ));
                let import_expr = o::Expression::DynamicImport(o::DynamicImportExpr::new(
                    dep.import_path.as_str(),
                    None,
                    None,
                ))
                .prop("then")
                .call_fn_with_options(vec![inner_fn], None, false, vec![ts_ignore_comment()]);
                dep_expressions.push(import_expr);
            }
        }
    }

    o::ArrowFunctionExpr::new(
        Vec::new(),
        o::literal_arr(dep_expressions),
        Some(o::DYNAMIC_TYPE),
        None,
    )
}
