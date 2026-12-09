//! Shared `@Directive` and `@Component` metadata extraction, DI/class-metadata helpers,
//! host bindings, queries, input transforms, and `hostDirectives` resolution & validation.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/directive/src/shared.ts` and shared
//! annotation utilities (`common/`).

use indexmap::{IndexMap, IndexSet};
use ngrs_compiler::output::output_ast::{
    ArrowFunctionExpr, DYNAMIC_TYPE, Expression, ExternalReference, LiteralArrayExpr,
    LiteralMapEntry, LiteralMapExpr, Statement, WrappedNodeExpr,
    import_expr, literal, literal_arr, literal_map,
};
use ngrs_compiler::property_mapping::{
    ClassPropertyMapping, InputOrOutput,
};
use ngrs_compiler::render3::r3_class_metadata_compiler::{
    R3ClassMetadata, R3ClassMetadataCtorParameter, R3CtorParameters,
};
use ngrs_compiler::render3::r3_factory::{
    R3DependencyMetadata, R3FactoryDeps,
};
use ngrs_compiler::render3::r3_identifiers::Identifiers as R3;
use ngrs_compiler::render3::util::{
    ForwardRefHandling, R3CompiledExpression, R3Reference, create_may_be_forward_ref_expression,
    get_safe_property_access_string,
};
use ngrs_compiler::render3::view::api::{
    R3ControlCreateMetadata, R3DependencyMetadata as R3ViewDependencyMetadata, R3DirectiveDeps,
    R3DirectiveMetadata, R3HostDirectiveMetadata, R3HostMetadata, R3HostSpecialAttributes,
    R3InputMetadata, R3LifecycleMetadata, R3QueryMetadata, R3QueryPredicate,
};
use ngrs_compiler::render3::view::compiler::{
    HostBindingValue, ParsedHostBindings, parse_host_bindings, verify_host_bindings,
};
use ngrs_compiler::render3::view::t2_api::MatchSource;
use ngrs_compiler::typecheck::{
    HostBindingDecorator, HostListenerDecorator, HostObjectLiteralBinding, SourceNode,
    StaticSourceNode, StaticSourceNodeKind,
};
use ngrs_compiler::util::ParseError;
use rustc_hash::FxHashSet;
use tsrs_ast::{
    Kind, Node, NodeFactory, SourceFile, TokenFlags,
    is_array_literal_expression, is_arrow_function, is_call_expression,
    is_decorator, is_function_expression, is_identifier, is_literal_type_node,
    is_method_declaration, is_new_expression, is_object_literal_expression,
    is_property_access_expression, is_property_assignment, is_property_declaration,
    is_string_literal, is_type_reference_node,
};
use tsrs_core::P;

use crate::diagnostics::{
    ErrorCode, FatalDiagnosticError, NgDiagnostic, make_diagnostic, make_diagnostic_chain,
    make_related_information,
};
use crate::imports::{
    CORE_MODULE, ImportFlags, ImportedSymbolsTracker, OwningModule, Reference,
    ReferenceEmitter, assert_successful_reference_emit,
};
use crate::metadata::{
    DecoratorInputTransform, DirectiveMeta, HostDirectiveMeta, HostDirectiveTarget,
    InputMapping, MetaKind, Resource, extract_directive_type_check_meta,
    read_base_class,
};
use crate::partial_evaluator::{
    ForeignFunctionResolver, PartialEvaluator, ResolvedValue,
};
use crate::reflection::{
    ClassDeclaration, ClassMember, ClassMemberAccessLevel, ClassMemberKind, CtorParameter,
    DeclarationNode, Decorator, ReflectionHost, TypeValueReference, UnavailableValue, ViaModule,
    filter_to_members_with_decorator, is_named_class_declaration, reflect_object_literal,
};
use crate::scope::LocalModuleScopeRegistry;
use crate::util::typescript::{
    get_source_file, node_start,
};

pub use super::initializer_functions::{
    expand_forward_ref, try_unwrap_forward_ref_with_core, unwrap_expression,
};
use super::input_function::try_parse_signal_input_mapping;
use super::input_output_parse_options::is_string_literal_like;
use super::model_function::try_parse_signal_model_mapping;
use super::output_function::{ParsedInitializerOutput, try_parse_initializer_based_output};
use super::query_functions::{QueryFunctionName, try_parse_signal_query_from_initializer};

/// Known decorator query names (`@ViewChild`, `@ViewChildren`, `@ContentChild`, `@ContentChildren`).
pub const QUERY_DECORATOR_NAMES: &[&str] = &[
    "ViewChild",
    "ViewChildren",
    "ContentChild",
    "ContentChildren",
];

// ============================================================================
// Handler Pipeline & Shared Registry Types (re-exported from `transform` & `common`)
// ============================================================================

pub use crate::annotations::common::{
    InjectableClassRegistry, InjectableKind, InjectableMeta, InjectableRegistry,
    JitDeclarationRegistry, NoopReferencesRegistry, ReferencesRegistry,
    compile_declare_factory, compile_input_transform_fields, compile_ng_factory_def_field,
    create_source_span, create_value_has_wrong_type_error, find_angular_decorator,
    get_provider_diagnostics, get_undecorated_class_with_angular_features_diagnostic,
    is_abstract_class_declaration, is_angular_core,
    is_angular_core_reference_with_potential_aliasing, is_angular_decorator,
    make_duplicate_declaration_error, parse_standalone_option,
    resolve_providers_requiring_factory, to_factory_metadata, to_r3_reference,
    validate_host_directives, value_reference_to_expression, wrap_type_reference,
};
pub use crate::transform::{
    AnalysisOutput, CompilationMode, CompileResult, DecoratorHandler, DetectResult,
    HandlerPrecedence, ResolveResult,
};

// ============================================================================
// Common Decorator, Reference, Factory & Class Metadata Helpers
// ============================================================================

/// Filters `decorators` to Angular decorators matching any name in `names`.
pub fn get_angular_decorators(
    decorators: &[Decorator],
    names: &[&str],
    is_core: bool,
) -> Vec<Decorator> {
    crate::annotations::common::get_angular_decorators(decorators, names, is_core)
        .into_iter()
        .cloned()
        .collect()
}

/// Foreign function resolver unwrapping `forwardRef(() => T)` calls during static evaluation
/// and marking the resulting [`Reference`] as `synthetic = true` when unwrapped.
pub fn create_forward_ref_resolver(is_core: bool) -> impl ForeignFunctionResolver {
    crate::annotations::common::create_forward_ref_resolver(is_core)
}

// ============================================================================
// Constructor Dependency Injection (`common/src/di.ts`)
// ============================================================================

/// Error describing an unresolvable constructor parameter token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstructorDepError {
    pub index: usize,
    pub param: CtorParameter,
    pub reason: UnavailableValue,
}

/// Result of reflecting constructor DI parameters on a class.
#[derive(Debug, Clone, PartialEq)]
pub enum ConstructorDeps {
    Valid(Vec<R3DependencyMetadata>),
    Invalid(Vec<ConstructorDepError>),
}

/// Reflects constructor parameters and DI parameter decorators (`@Inject`, `@Optional`, `@Self`,
/// `@SkipSelf`, `@Host`, `@Attribute`) on `clazz`.
///
/// Mirrors `getConstructorDependencies` in `common/src/di.ts`.
pub fn get_constructor_dependencies(
    clazz: &ClassDeclaration,
    reflector: &dyn ReflectionHost,
    is_core: bool,
) -> Result<Option<ConstructorDeps>, FatalDiagnosticError> {
    let ctor_params = if let Some(params) = reflector.get_constructor_parameters(clazz) {
        params
    } else {
        if reflector.has_base_class(clazz) {
            return Ok(None);
        }
        Vec::new()
    };

    let mut deps = Vec::with_capacity(ctor_params.len());
    let mut errors = Vec::new();
    let factory = NodeFactory::default();

    for (idx, param) in ctor_params.into_iter().enumerate() {
        let mut token = value_reference_to_expression(&param.type_value_reference);
        let mut attribute_name_type: Option<Expression> = None;
        let mut optional = false;
        let mut self_ = false;
        let mut skip_self = false;
        let mut host = false;

        if let Some(decorators) = &param.decorators {
            for dec in decorators {
                if !is_core && !is_angular_core(dec) {
                    continue;
                }
                let name = if is_core || dec.import.is_none() {
                    dec.name.as_str()
                } else {
                    dec.import.as_ref().map_or(dec.name.as_str(), |i| i.name.as_str())
                };

                match name {
                    "Inject" => {
                        let Some(args) = dec.args.as_ref().filter(|a| a.len() == 1) else {
                            return Err(FatalDiagnosticError::new(
                                ErrorCode::DecoratorArityWrong,
                                dec.node,
                                "Unexpected number of arguments to @Inject().",
                            ));
                        };
                        token = Some(Expression::WrappedNode(WrappedNodeExpr::new(args[0])));
                    }
                    "Optional" => optional = true,
                    "SkipSelf" => skip_self = true,
                    "Self" => self_ = true,
                    "Host" => host = true,
                    "Attribute" => {
                        let Some(args) = dec.args.as_ref().filter(|a| a.len() == 1) else {
                            return Err(FatalDiagnosticError::new(
                                ErrorCode::DecoratorArityWrong,
                                dec.node,
                                "Unexpected number of arguments to @Attribute().",
                            ));
                        };
                        let attr_name = args[0];
                        token = Some(Expression::WrappedNode(WrappedNodeExpr::new(attr_name)));
                        attribute_name_type = if is_string_literal_like(attr_name) {
                            Some(literal(attr_name.text()))
                        } else {
                            let unknown_tn = factory.new_keyword_type_node(Kind::UnknownKeyword);
                            Some(Expression::WrappedNode(WrappedNodeExpr::new(unknown_tn)))
                        };
                    }
                    _ => {
                        return Err(FatalDiagnosticError::new(
                            ErrorCode::DecoratorUnexpected,
                            dec.node,
                            format!("Unexpected decorator {name} on parameter."),
                        ));
                    }
                }
            }
        }

        if let Some(tok) = token {
            deps.push(R3DependencyMetadata {
                token: Some(tok),
                attribute_name_type,
                host,
                optional,
                self_,
                skip_self,
            });
        } else {
            let reason = param
                .type_value_reference
                .unavailable_reason()
                .cloned()
                .unwrap_or(UnavailableValue::MissingType);
            errors.push(ConstructorDepError {
                index: idx,
                param,
                reason,
            });
        }
    }

    if errors.is_empty() {
        Ok(Some(ConstructorDeps::Valid(deps)))
    } else {
        Ok(Some(ConstructorDeps::Invalid(errors)))
    }
}

/// Converts [`ConstructorDeps`] into [`R3FactoryDeps`] without failing on invalid parameters.
pub fn unwrap_constructor_dependencies(deps: Option<ConstructorDeps>) -> R3FactoryDeps {
    match deps {
        None => R3FactoryDeps::None,
        Some(ConstructorDeps::Valid(list)) => R3FactoryDeps::Valid(list),
        Some(ConstructorDeps::Invalid(_)) => R3FactoryDeps::Invalid,
    }
}

/// Validates [`ConstructorDeps`], raising `ErrorCode::ParamMissingToken` if any parameter token is
/// unresolvable.
pub fn validate_constructor_dependencies(
    clazz: &ClassDeclaration,
    deps: Option<ConstructorDeps>,
) -> Result<Option<Vec<R3DependencyMetadata>>, FatalDiagnosticError> {
    match deps {
        None => Ok(None),
        Some(ConstructorDeps::Valid(list)) => Ok(Some(list)),
        Some(ConstructorDeps::Invalid(errs)) => {
            Err(create_unsuitable_injection_token_error(clazz, &errs[0]))
        }
    }
}

/// Convenience helper combining [`get_constructor_dependencies`] +
/// [`validate_constructor_dependencies`].
pub fn get_valid_constructor_dependencies(
    clazz: &ClassDeclaration,
    reflector: &dyn ReflectionHost,
    is_core: bool,
) -> Result<Option<Vec<R3DependencyMetadata>>, FatalDiagnosticError> {
    let raw = get_constructor_dependencies(clazz, reflector, is_core)?;
    validate_constructor_dependencies(clazz, raw)
}

/// Converts [`R3FactoryDeps`] to [`R3DirectiveDeps`].
pub fn factory_deps_to_directive_deps(deps: R3FactoryDeps) -> R3DirectiveDeps {
    match deps {
        R3FactoryDeps::Valid(list) => {
            R3DirectiveDeps::Valid(list.into_iter().map(R3ViewDependencyMetadata::from).collect())
        }
        R3FactoryDeps::Invalid => R3DirectiveDeps::Invalid,
        R3FactoryDeps::None => R3DirectiveDeps::None,
    }
}

/// Converts [`R3DirectiveDeps`] to [`R3FactoryDeps`].
pub fn directive_deps_to_factory_deps(deps: &R3DirectiveDeps) -> R3FactoryDeps {
    match deps {
        R3DirectiveDeps::Valid(list) => {
            R3FactoryDeps::Valid(list.iter().cloned().map(R3DependencyMetadata::from).collect())
        }
        R3DirectiveDeps::Invalid => R3FactoryDeps::Invalid,
        R3DirectiveDeps::None => R3FactoryDeps::None,
    }
}

fn create_unsuitable_injection_token_error(
    clazz: &ClassDeclaration,
    error: &ConstructorDepError,
) -> FatalDiagnosticError {
    let param_label = error
        .param
        .name
        .clone()
        .unwrap_or_else(|| error.index.to_string());
    let mut hints = Vec::new();

    let chain_msg = match &error.reason {
        UnavailableValue::UnsupportedTypeNode { type_node } => {
            hints.push(make_related_information(
                *type_node,
                "This type is not supported as injection token.",
            ));
            "Consider using the @Inject decorator to specify an injection token."
        }
        UnavailableValue::NoValueDeclaration { type_node, decl } => {
            hints.push(make_related_information(
                *type_node,
                "This type does not have a value, so it cannot be used as injection token.",
            ));
            if let Some(d) = decl {
                hints.push(make_related_information(*d, "The type is declared here."));
            }
            "Consider using the @Inject decorator to specify an injection token."
        }
        UnavailableValue::TypeOnlyImport { type_node, node } => {
            hints.push(make_related_information(
                *type_node,
                "This type is imported using a type-only import, which prevents it from being usable as an injection token.",
            ));
            hints.push(make_related_information(
                *node,
                "The type-only import occurs here.",
            ));
            "Consider changing the type-only import to a regular import, or use the @Inject decorator to specify an injection token."
        }
        UnavailableValue::NamespaceImport {
            type_node,
            import_clause,
        } => {
            hints.push(make_related_information(
                *type_node,
                "This type corresponds with a namespace, which cannot be used as injection token.",
            ));
            hints.push(make_related_information(
                *import_clause,
                "The namespace import occurs here.",
            ));
            "Consider using the @Inject decorator to specify an injection token."
        }
        UnavailableValue::UnknownReference { type_node } => {
            hints.push(make_related_information(
                *type_node,
                "This type could not be resolved.",
            ));
            "The type should reference a known declaration."
        }
        UnavailableValue::ValueNotExported { type_node, decl } => {
            hints.push(make_related_information(
                *type_node,
                "This type's value declaration is not exported.",
            ));
            if let Some(d) = decl {
                hints.push(make_related_information(*d, "The declaration is here."));
            }
            "Consider exporting the value declaration or using the @Inject decorator."
        }
        UnavailableValue::MissingType => {
            "Consider adding a type to the parameter or use the @Inject decorator to specify an injection token."
        }
    };

    let chain = make_diagnostic_chain(
        format!(
            "No suitable injection token for parameter '{param_label}' of class '{}'.",
            clazz.name
        ),
        Some(vec![make_diagnostic_chain(chain_msg, None)]),
    );

    FatalDiagnosticError::with_related_information(
        ErrorCode::ParamMissingToken,
        error.param.name_node,
        chain,
        hints,
    )
}

// ============================================================================
// Factory, Class Metadata, Input Transforms & Compile Results
// ============================================================================

/// Collates `ɵfac`, definition (`ɵdir`/`ɵpipe`/`ɵcmp`), `setClassMetadata` statement, and extra
/// fields into a `Vec<CompileResult>`.
#[allow(clippy::implicit_hasher)]
pub fn compile_results(
    fac: CompileResult,
    def: R3CompiledExpression,
    metadata_stmt: Option<Statement>,
    prop_name: &str,
    additional_fields: Option<Vec<CompileResult>>,
    deferrable_imports: Option<FxHashSet<P<Node>>>,
) -> Vec<CompileResult> {
    crate::annotations::common::compile_results(
        fac,
        def,
        metadata_stmt,
        prop_name,
        additional_fields,
        deferrable_imports,
        None,
        None,
    )
}

/// Callback extracting synthetic `setClassMetadata` decorator arrays from undecorated class members
/// (such as signal `input()`, `output()`, `model()`, and signal queries).
pub type UndecoratedMetadataExtractor<'a> =
    dyn Fn(&ClassMember) -> Result<Option<LiteralArrayExpr>, FatalDiagnosticError> + 'a;

/// Extracts [`R3ClassMetadata`] for `setClassMetadata` / `ɵɵngDeclareClassMetadata`.
///
/// Mirrors `extractClassMetadata` in `common/src/metadata.ts`.
pub fn extract_class_metadata(
    clazz: &ClassDeclaration,
    reflection: &dyn ReflectionHost,
    is_core: bool,
    annotate_for_closure_compiler: bool,
    undecorated_extractor: Option<&UndecoratedMetadataExtractor<'_>>,
) -> Result<Option<R3ClassMetadata>, FatalDiagnosticError> {
    if !reflection.is_class(clazz.node) {
        return Ok(None);
    }

    let Some(class_decorators) = reflection.get_decorators_of_declaration(clazz.node) else {
        return Ok(None);
    };

    let ng_class_decorators: Vec<Expression> = class_decorators
        .iter()
        .filter(|dec| is_core || is_angular_core(dec))
        .map(|dec| decorator_to_metadata_expr(dec, annotate_for_closure_compiler))
        .collect();

    if ng_class_decorators.is_empty() {
        return Ok(None);
    }

    let meta_decorators = literal_arr(ng_class_decorators);

    let ctor_parameters = reflection.get_constructor_parameters(clazz).map(|params| {
        R3CtorParameters::Params(
            params
                .iter()
                .map(|p| ctor_parameter_to_metadata(p, is_core))
                .collect(),
        )
    });

    let class_members: Vec<ClassMember> = reflection
        .get_members_of_class(clazz)
        .into_iter()
        .filter(|m| !m.is_static && m.access_level != ClassMemberAccessLevel::EcmaScriptPrivate)
        .collect();

    let mut decorated_members: Vec<(String, Expression, bool)> = Vec::new();
    let mut seen_member_names: IndexSet<String> = IndexSet::new();
    let mut duplicate_members: Vec<ClassMember> = Vec::new();

    for member in &class_members {
        let should_quote = member.name_node.is_some_and(is_string_literal_like);

        if let Some(decs) = member.decorators.as_ref().filter(|d| !d.is_empty()) {
            let ng_decs: Vec<Expression> = decs
                .iter()
                .filter(|d| is_core || is_angular_core(d))
                .map(|d| decorator_to_metadata_expr(d, false))
                .collect();
            decorated_members.push((member.name.clone(), literal_arr(ng_decs), should_quote));

            if !seen_member_names.insert(member.name.clone()) {
                duplicate_members.push(member.clone());
            }
        } else if let Some(extractor) = undecorated_extractor
            && let Some(undecorated) = extractor(member)?
        {
            decorated_members.push((
                member.name.clone(),
                Expression::LiteralArray(undecorated),
                should_quote,
            ));
        }
    }

    if !duplicate_members.is_empty() {
        let names = duplicate_members
            .iter()
            .map(|m| m.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let anchor = duplicate_members[0]
            .name_node
            .or(duplicate_members[0].node)
            .unwrap_or(clazz.node);
        return Err(FatalDiagnosticError::new(
            ErrorCode::DuplicateDecoratedProperties,
            anchor,
            format!(
                "Duplicate decorated properties found on class '{}': {names}",
                clazz.name
            ),
        ));
    }

    let prop_decorators = (!decorated_members.is_empty()).then(|| literal_map(decorated_members));

    Ok(Some(R3ClassMetadata {
        r#type: Expression::WrappedNode(WrappedNodeExpr::new(clazz.name_node)),
        decorators: meta_decorators,
        ctor_parameters,
        prop_decorators,
    }))
}

fn ctor_parameter_to_metadata(param: &CtorParameter, is_core: bool) -> R3ClassMetadataCtorParameter {
    let (r#type, suppress_type_errors) = match &param.type_value_reference {
        TypeValueReference::Unresolved { .. } => (None, false),
        TypeValueReference::Local {
            value_unverified, ..
        }
        | TypeValueReference::Imported {
            value_unverified, ..
        } => (
            value_reference_to_expression(&param.type_value_reference),
            *value_unverified,
        ),
    };

    let decorators = param.decorators.as_ref().map(|decs| {
        let ng_decs: Vec<Expression> = decs
            .iter()
            .filter(|d| is_core || is_angular_core(d))
            .map(|d| decorator_to_metadata_expr(d, false))
            .collect();
        literal_arr(ng_decs)
    });

    R3ClassMetadataCtorParameter {
        r#type,
        decorators,
        suppress_type_errors,
    }
}

fn decorator_to_metadata_expr(decorator: &Decorator, _wrap_fns_in_parens: bool) -> Expression {
    let mut entries = vec![(
        "type".to_owned(),
        Expression::WrappedNode(WrappedNodeExpr::new(decorator.identifier)),
        false,
    )];
    if let Some(args) = decorator.args.as_ref().filter(|a| !a.is_empty()) {
        let arg_exprs: Vec<Expression> = args
            .iter()
            .map(|&a| Expression::WrappedNode(WrappedNodeExpr::new(a)))
            .collect();
        entries.push(("args".to_owned(), literal_arr(arg_exprs), false));
    }
    literal_map(entries)
}

// ============================================================================
// Common Diagnostics (`common/src/diagnostics.ts`)
// ============================================================================

fn parse_injectable_kind(kind: &str) -> InjectableKind {
    match kind {
        "Component" | "component" => InjectableKind::Component,
        "Pipe" | "pipe" => InjectableKind::Pipe,
        "Injectable" | "injectable" => InjectableKind::Injectable,
        _ => InjectableKind::Directive,
    }
}

/// Raises `ErrorCode::LocalCompilationUnresolvedConst` when `compilation_mode == Local` and
/// `value` is an unresolved external identifier.
pub fn assert_local_compilation_unresolved_const(
    compilation_mode: CompilationMode,
    value: &ResolvedValue,
    node_to_highlight: Option<P<Node>>,
    error_message: &str,
) -> Result<(), FatalDiagnosticError> {
    crate::annotations::common::assert_local_compilation_unresolved_const(
        compilation_mode,
        value,
        node_to_highlight,
        error_message,
    )
}

/// Validates inherited constructors for `@Directive`, `@Component`, `@Pipe`, and `@Injectable`.
///
/// Mirrors `checkInheritanceOfInjectable` in `common/src/diagnostics.ts`.
pub fn check_inheritance_of_injectable(
    node: &ClassDeclaration,
    injectable_registry: &dyn InjectableRegistry,
    reflector: &dyn ReflectionHost,
    strict_injection_parameters: bool,
    kind: &str,
) -> Option<NgDiagnostic> {
    crate::annotations::common::check_inheritance_of_injectable(
        node,
        injectable_registry,
        reflector,
        strict_injection_parameters,
        parse_injectable_kind(kind),
    )
}

/// Collects duplicate-NgModule-declaration and inherited-constructor diagnostics for a directive
/// or component.
pub fn get_directive_diagnostics(
    node: &ClassDeclaration,
    injectable_registry: &dyn InjectableRegistry,
    reflector: &dyn ReflectionHost,
    scope_registry: Option<&LocalModuleScopeRegistry<'_>>,
    strict_injection_parameters: bool,
    kind: &str,
) -> Vec<NgDiagnostic> {
    if let Some(scope_reg) = scope_registry {
        return crate::annotations::common::get_directive_diagnostics(
            node,
            injectable_registry,
            reflector,
            scope_reg,
            strict_injection_parameters,
            parse_injectable_kind(kind),
        );
    }
    check_inheritance_of_injectable(
        node,
        injectable_registry,
        reflector,
        strict_injection_parameters,
        kind,
    )
    .into_iter()
    .collect()
}

// ============================================================================
// Directive & Component Shared Metadata Extraction (`directive/src/shared.ts`)
// ============================================================================

/// AST nodes captured from `host: {...}`, `@HostBinding`, and `@HostListener` for host-binding
/// type-checking and resource tracking.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostBindingNodes {
    pub host_object_literal_bindings: Vec<HostObjectLiteralBinding>,
    pub host_binding_decorators: Vec<HostBindingDecorator>,
    pub host_listener_decorators: Vec<HostListenerDecorator>,
    pub raw_nodes: Vec<P<Node>>,
}

/// Configuration flags for [`extract_directive_metadata`].
#[derive(Debug, Clone)]
pub struct ExtractDirectiveConfig {
    pub is_core: bool,
    pub annotate_for_closure_compiler: bool,
    pub compilation_mode: CompilationMode,
    pub default_selector: Option<String>,
    pub strict_standalone: bool,
    /// Defaults to `true` per modern Angular (`standalone: true` unless `standalone: false`).
    pub implicit_standalone_value: bool,
    pub emit_declaration_only: bool,
    pub legacy_optional_chaining: bool,
    pub enable_css_var_namespacing: bool,
}

impl Default for ExtractDirectiveConfig {
    fn default() -> Self {
        Self {
            is_core: false,
            annotate_for_closure_compiler: false,
            compilation_mode: CompilationMode::Full,
            default_selector: None,
            strict_standalone: false,
            implicit_standalone_value: true,
            emit_declaration_only: false,
            legacy_optional_chaining: false,
            enable_css_var_namespacing: false,
        }
    }
}

/// Full extracted metadata for an `@Directive` or `@Component`.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtractedDirectiveMetadata {
    /// Reflected key-value pairs of the `@Directive({...})` / `@Component({...})` object literal.
    pub decorator: IndexMap<String, P<Node>>,
    /// Render3 [`R3DirectiveMetadata`] for `compile_directive_from_metadata` / `compile_declare_directive_from_metadata`.
    pub metadata: R3DirectiveMetadata,
    /// Scope/TCB [`DirectiveMeta`] ready for registration in [`crate::metadata::MetadataRegistry`].
    pub directive_meta: DirectiveMeta,
    /// Class property -> [`InputMapping`] table.
    pub inputs: ClassPropertyMapping<InputMapping>,
    /// Class property -> [`InputOrOutput`] table.
    pub outputs: ClassPropertyMapping<InputOrOutput>,
    /// Whether the directive injects `TemplateRef` from `@angular/core`.
    pub is_structural: bool,
    /// Whether any signal inputs, signal models, or signal queries are declared on the class.
    pub has_signals: bool,
    /// Extracted `hostDirectives` metadata, if present.
    pub host_directives: Option<Vec<HostDirectiveMeta>>,
    /// Raw AST expression for `hostDirectives`, if present.
    pub raw_host_directives: Option<P<Node>>,
    /// Input class field names declared via the `inputs: [...]` decorator array.
    pub input_field_names_from_metadata_array: IndexSet<String>,
    /// Captured host binding AST nodes for TCB and resource tracking.
    pub host_binding_nodes: HostBindingNodes,
    /// Non-fatal diagnostics collected during extraction (e.g. `strictStandalone` violation).
    pub diagnostics: Vec<NgDiagnostic>,
}

/// Outcome of [`extract_directive_metadata`]: either normal extracted metadata or `jit: true` skip.
#[derive(Debug, Clone, PartialEq)]
pub enum DirectiveMetadataResult {
    JitForced,
    Extracted(Box<ExtractedDirectiveMetadata>),
}

impl DirectiveMetadataResult {
    /// Returns the [`ExtractedDirectiveMetadata`] if not `jit: true`.
    pub fn into_extracted(self) -> Option<ExtractedDirectiveMetadata> {
        match self {
            Self::JitForced => None,
            Self::Extracted(inner) => Some(*inner),
        }
    }

    /// Borrows the [`ExtractedDirectiveMetadata`] if not `jit: true`.
    pub fn as_extracted(&self) -> Option<&ExtractedDirectiveMetadata> {
        match self {
            Self::JitForced => None,
            Self::Extracted(inner) => Some(inner),
        }
    }
}

/// Extracts full [`R3DirectiveMetadata`] + [`DirectiveMeta`] from an `@Directive` or `@Component`
/// decorator and class members.
///
/// Mirrors `extractDirectiveMetadata` in
/// `@angular/compiler-cli/src/ngtsc/annotations/directive/src/shared.ts`.
pub fn extract_directive_metadata<H: ReflectionHost + ?Sized>(
    clazz: &ClassDeclaration,
    decorator: &Decorator,
    reflector: &dyn ReflectionHost,
    import_tracker: &ImportedSymbolsTracker,
    evaluator: &PartialEvaluator<'_, H>,
    ref_emitter: &ReferenceEmitter<'_>,
    references_registry: &dyn ReferencesRegistry,
    config: &ExtractDirectiveConfig,
) -> Result<DirectiveMetadataResult, FatalDiagnosticError> {
    let directive_map: IndexMap<String, P<Node>> = match &decorator.args {
        None => IndexMap::new(),
        Some(args) if args.is_empty() => IndexMap::new(),
        Some(args) if args.len() != 1 => {
            return Err(FatalDiagnosticError::new(
                ErrorCode::DecoratorArityWrong,
                decorator.node,
                format!(
                    "Incorrect number of arguments to @{} decorator",
                    decorator.name
                ),
            ));
        }
        Some(args) => {
            let meta = unwrap_expression(args[0]);
            if !is_object_literal_expression(meta) {
                return Err(FatalDiagnosticError::new(
                    ErrorCode::DecoratorArgNotLiteral,
                    meta,
                    format!("@{} argument must be an object literal", decorator.name),
                ));
            }
            reflect_object_literal(meta)
        }
    };

    if directive_map.contains_key("jit") {
        return Ok(DirectiveMetadataResult::JitForced);
    }

    let members = reflector.get_members_of_class(clazz);
    let decorated_elements: Vec<ClassMember> = members
        .iter()
        .filter(|m| !m.is_static && m.decorators.is_some())
        .cloned()
        .collect();

    let core_module = (!config.is_core).then_some(CORE_MODULE);

    // 1. Parse inputs (from `inputs: [...]` metadata array + `@Input`, `input()`, `model()` fields)
    let inputs_from_meta = parse_inputs_array(
        clazz,
        &directive_map,
        evaluator,
        reflector,
        ref_emitter,
        config.compilation_mode,
        config.emit_declaration_only,
    )?;
    let inputs_from_fields = parse_input_fields(
        clazz,
        &members,
        evaluator,
        reflector,
        import_tracker,
        ref_emitter,
        config.is_core,
        config.compilation_mode,
        &inputs_from_meta,
        decorator,
        config.emit_declaration_only,
    )?;

    let input_field_names_from_metadata_array: IndexSet<String> = inputs_from_meta
        .values()
        .map(|i| i.class_property_name.clone())
        .collect();

    let mut merged_inputs = inputs_from_meta;
    for (k, v) in inputs_from_fields {
        merged_inputs.insert(k, v);
    }
    let inputs = ClassPropertyMapping::from_entries(merged_inputs);

    // 2. Parse outputs (from `outputs: [...]` metadata array + `@Output`, `output()`, `model()` fields)
    let outputs_from_meta = parse_outputs_array(&directive_map, evaluator)?;
    let outputs_from_fields = parse_output_fields(
        clazz,
        decorator,
        &members,
        config.is_core,
        reflector,
        import_tracker,
        evaluator,
        &outputs_from_meta,
    )?;

    let mut merged_outputs: IndexMap<String, InputOrOutput> = IndexMap::new();
    for (class_prop, binding_prop) in outputs_from_meta {
        merged_outputs.insert(
            class_prop.clone(),
            InputOrOutput {
                class_property_name: class_prop,
                binding_property_name: binding_prop,
                is_signal: false,
            },
        );
    }
    for (class_prop, binding_prop) in outputs_from_fields {
        merged_outputs.insert(
            class_prop.clone(),
            InputOrOutput {
                class_property_name: class_prop,
                binding_property_name: binding_prop,
                is_signal: false,
            },
        );
    }
    let outputs = ClassPropertyMapping::from_entries(merged_outputs);

    // 3. Parse view & content queries (from field decorators, signal queries, and `queries: {...}`)
    let ParsedClassQueries {
        mut view_queries,
        mut content_queries,
    } = parse_queries_of_class_fields(
        &members,
        reflector,
        import_tracker,
        evaluator,
        config.is_core,
    )?;

    if let Some(&queries_expr) = directive_map.get("queries") {
        let signal_query_fields: IndexSet<String> = view_queries
            .iter()
            .chain(content_queries.iter())
            .filter(|q| q.is_signal)
            .map(|q| q.property_name.clone())
            .collect();

        let from_decorator =
            extract_queries_from_decorator(queries_expr, reflector, evaluator, config.is_core)?;

        for (expr, q) in from_decorator.content {
            if signal_query_fields.contains(&q.property_name) {
                return Err(FatalDiagnosticError::new(
                    ErrorCode::InitializerApiDecoratorMetadataCollision,
                    expr,
                    format!(
                        "Query is declared multiple times. \"@{}\" declares a query for the same property.",
                        decorator.name
                    ),
                ));
            }
            content_queries.push(q);
        }
        for (expr, q) in from_decorator.view {
            if signal_query_fields.contains(&q.property_name) {
                return Err(FatalDiagnosticError::new(
                    ErrorCode::InitializerApiDecoratorMetadataCollision,
                    expr,
                    format!(
                        "Query is declared multiple times. \"@{}\" declares a query for the same property.",
                        decorator.name
                    ),
                ));
            }
            view_queries.push(q);
        }
    }

    // 4. Parse selector
    let mut selector = config.default_selector.clone();
    if let Some(&expr) = directive_map.get("selector") {
        let resolved = evaluator.evaluate(expr);
        assert_local_compilation_unresolved_const(
            config.compilation_mode,
            &resolved,
            None,
            "Unresolved identifier found for @Component.selector field! Did you import this identifier from a file outside of the compilation unit? This is not allowed when Angular compiler runs in local mode. Possible solutions: 1) Move the declarations into a file within the compilation unit, 2) Inline the selector",
        )?;
        let Some(sel_str) = resolved.as_string() else {
            return Err(create_value_has_wrong_type_error(
                expr,
                &resolved,
                "selector must be a string",
            ));
        };
        selector = if sel_str.is_empty() {
            config.default_selector.clone()
        } else {
            Some(sel_str.to_owned())
        };
        if selector.is_none() {
            return Err(FatalDiagnosticError::new(
                ErrorCode::DirectiveMissingSelector,
                expr,
                format!("Directive {} has no selector, please add it!", clazz.name),
            ));
        }
    }

    // 5. Extract host metadata (`host: {...}` + `@HostBinding` + `@HostListener`)
    let mut host_binding_nodes = HostBindingNodes::default();
    let host = extract_host_bindings(
        &decorated_elements,
        evaluator,
        core_module,
        config.compilation_mode,
        &mut host_binding_nodes,
        &directive_map,
    )?;

    // 6. Providers, lifecycle (`ngOnChanges`), `ɵngControlCreate`, `exportAs`
    let providers = directive_map.get("providers").map(|&expr| {
        let wrapped = if config.annotate_for_closure_compiler {
            crate::annotations::common::util::wrap_function_expressions_in_parens(
                expr,
                &NodeFactory::default(),
            )
        } else {
            expr
        };
        Expression::WrappedNode(WrappedNodeExpr::new(wrapped))
    });

    let uses_on_changes = members
        .iter()
        .any(|m| !m.is_static && m.kind == ClassMemberKind::Method && m.name == "ngOnChanges");

    let control_create = extract_control_directive_definition(&members);

    let mut export_as: Option<Vec<String>> = None;
    if let Some(&expr) = directive_map.get("exportAs") {
        let resolved = evaluator.evaluate(expr);
        assert_local_compilation_unresolved_const(
            config.compilation_mode,
            &resolved,
            None,
            "Unresolved identifier found for exportAs field! Did you import this identifier from a file outside of the compilation unit? This is not allowed when Angular compiler runs in local mode. Possible solutions: 1) Move the declarations into a file within the compilation unit, 2) Inline the selector",
        )?;
        let Some(raw_export_as) = resolved.as_string() else {
            return Err(create_value_has_wrong_type_error(
                expr,
                &resolved,
                "exportAs must be a string",
            ));
        };
        export_as = Some(
            raw_export_as
                .split(',')
                .map(|part| part.trim().to_owned())
                .collect(),
        );
    }

    // 7. Constructor DI & `is_structural`
    let raw_ctor_deps = get_constructor_dependencies(clazz, reflector, config.is_core)?;
    let ctor_factory_deps = if selector.is_some() {
        match validate_constructor_dependencies(clazz, raw_ctor_deps)? {
            Some(list) => R3FactoryDeps::Valid(list),
            None => R3FactoryDeps::None,
        }
    } else {
        unwrap_constructor_dependencies(raw_ctor_deps)
    };

    let is_structural = match &ctor_factory_deps {
        R3FactoryDeps::Valid(deps) => deps.iter().any(|dep| {
            dep.token
                .as_ref()
                .is_some_and(|tok| is_template_ref_token(tok, reflector, config.is_core))
        }),
        R3FactoryDeps::Invalid | R3FactoryDeps::None => false,
    };

    // 8. `standalone` (defaults to `config.implicit_standalone_value` = `true`!)
    let mut is_standalone = config.implicit_standalone_value;
    let mut diagnostics = Vec::new();
    if let Some(&expr) = directive_map.get("standalone") {
        let resolved = evaluator.evaluate(expr);
        let Some(flag) = resolved.as_bool() else {
            return Err(create_value_has_wrong_type_error(
                expr,
                &resolved,
                "standalone flag must be a boolean",
            ));
        };
        is_standalone = flag;
        if !is_standalone && config.strict_standalone {
            diagnostics.push(make_diagnostic(
                ErrorCode::NonStandaloneNotAllowed,
                expr,
                "Only standalone components/directives are allowed when 'strictStandalone' is enabled.",
                None,
            ));
        }
    }

    // 9. Inheritance & `hostDirectives`
    let uses_inheritance = reflector.has_base_class(clazz);
    let type_ref = wrap_type_reference(clazz);
    let source_file = get_source_file(clazz.node);

    let raw_host_directives = directive_map.get("hostDirectives").copied();
    let host_directives = match raw_host_directives {
        None => None,
        Some(raw_hd) => Some(extract_host_directives(
            raw_hd,
            evaluator,
            reflector,
            config.compilation_mode,
            &create_forward_ref_resolver(config.is_core),
            config.emit_declaration_only,
        )?),
    };

    if config.compilation_mode != CompilationMode::Local
        && let Some(hds) = &host_directives
    {
        let erased_refs: Vec<Reference<DeclarationNode>> = hds
            .iter()
            .filter_map(|hd| hd.directive.as_reference().map(Reference::to_erased))
            .collect();
        if !erased_refs.is_empty() {
            references_registry.add(clazz.node, &erased_refs);
        }
    }

    let r3_host_directives: Option<Vec<R3HostDirectiveMetadata>> = match &host_directives {
        Some(hds) => {
            let mut compiled_hds = Vec::with_capacity(hds.len());
            for hd in hds {
                compiled_hds.push(to_host_directive_metadata(hd, source_file, ref_emitter)?);
            }
            Some(compiled_hds)
        }
        None => None,
    };

    let r3_inputs: IndexMap<String, R3InputMetadata> = inputs
        .iter()
        .map(|inp| (inp.class_property_name.clone(), to_r3_input_metadata(inp)))
        .collect();
    let r3_outputs: IndexMap<String, String> = outputs
        .iter()
        .map(|out| {
            (
                out.class_property_name.clone(),
                out.binding_property_name.clone(),
            )
        })
        .collect();

    let has_signals = inputs.iter().any(|i| i.is_signal)
        || content_queries.iter().any(|q| q.is_signal)
        || view_queries.iter().any(|q| q.is_signal);

    let r3_metadata = R3DirectiveMetadata {
        name: clazz.name.clone(),
        r#type: type_ref,
        type_argument_count: reflector.get_generic_arity_of_class(clazz).unwrap_or(0),
        type_source_span: create_source_span(clazz.name_node),
        deps: factory_deps_to_directive_deps(ctor_factory_deps),
        selector: selector.clone(),
        queries: content_queries.clone(),
        view_queries,
        host,
        lifecycle: R3LifecycleMetadata { uses_on_changes },
        inputs: r3_inputs,
        outputs: r3_outputs,
        uses_inheritance,
        control_create,
        export_as: export_as.clone(),
        providers,
        is_standalone,
        host_directives: r3_host_directives,
        legacy_optional_chaining: config.legacy_optional_chaining,
        enable_css_var_namespacing: config.enable_css_var_namespacing,
    };

    // Build `DirectiveMeta` for `MetadataRegistry` & TCB
    let type_check_meta = extract_directive_type_check_meta(clazz, &inputs, reflector);
    let base_class = read_base_class(clazz, reflector);
    let mut directive_meta =
        DirectiveMeta::new(Reference::new(clazz.clone())).with_type_check_meta(type_check_meta);
    directive_meta.kind = MetaKind::Directive;
    directive_meta.match_source = MatchSource::Selector;
    directive_meta.selector = selector;
    directive_meta.export_as = export_as;
    directive_meta.inputs = inputs.clone();
    directive_meta.input_field_names_from_metadata_array =
        Some(input_field_names_from_metadata_array.clone());
    directive_meta.outputs = outputs.clone();
    directive_meta.queries = content_queries
        .iter()
        .map(|q| q.property_name.clone())
        .collect();
    directive_meta.is_component = decorator.name == "Component"
        || decorator
            .import
            .as_ref()
            .is_some_and(|i| i.name == "Component");
    directive_meta.base_class = base_class;
    directive_meta.host_directives.clone_from(&host_directives);
    directive_meta.is_poisoned = false;
    directive_meta.is_structural = is_structural;
    directive_meta.is_standalone = is_standalone;
    directive_meta.decorator = Some(decorator.node);
    directive_meta.assumed_to_export_providers = false;

    Ok(DirectiveMetadataResult::Extracted(Box::new(
        ExtractedDirectiveMetadata {
            decorator: directive_map,
            metadata: r3_metadata,
            directive_meta,
            inputs,
            outputs,
            is_structural,
            has_signals,
            host_directives,
            raw_host_directives,
            input_field_names_from_metadata_array,
            host_binding_nodes,
            diagnostics,
        },
    )))
}

fn is_template_ref_token(
    token: &Expression,
    reflector: &dyn ReflectionHost,
    is_core: bool,
) -> bool {
    match token {
        Expression::External(ext) => {
            ext.value.module_name.as_deref() == Some(CORE_MODULE)
                && ext.value.name.as_deref() == Some("TemplateRef")
        }
        Expression::WrappedNode(wrapped) => {
            let Some(&node) = wrapped.node.downcast_ref::<P<Node>>() else {
                return false;
            };
            let id = if is_identifier(node) {
                node
            } else if is_property_access_expression(node) {
                node.as_property_access_expression().name()
            } else {
                return false;
            };
            if !is_identifier(id) {
                return false;
            }
            if is_core && id.text() == "TemplateRef" {
                return true;
            }
            reflector
                .get_import_of_identifier(id)
                .is_some_and(|imp| imp.from == CORE_MODULE && imp.name == "TemplateRef")
        }
        Expression::ReadProp(read_prop) => {
            if read_prop.name != "TemplateRef" {
                return false;
            }
            let Expression::WrappedNode(wrapped) = read_prop.receiver.as_ref() else {
                return false;
            };
            let Some(&node) = wrapped.node.downcast_ref::<P<Node>>() else {
                return false;
            };
            if !is_identifier(node) {
                return false;
            }
            reflector.get_import_of_identifier(node).is_some_and(|imp| {
                imp.from == CORE_MODULE
                    && tsrs_ast::is_import_declaration(imp.node)
                    && imp
                        .node
                        .as_import_declaration()
                        .import_clause()
                        .and_then(|ic| ic.as_import_clause().named_bindings())
                        .is_some_and(tsrs_ast::is_namespace_import)
            })
        }
        _ => false,
    }
}

/// Extracts [`R3QueryMetadata`] from a decorator query (`@ViewChild`, `@ViewChildren`,
/// `@ContentChild`, `@ContentChildren`, or `queries: { prop: new ViewChild(...) }`).
///
/// Mirrors `extractDecoratorQueryMetadata` in `directive/src/shared.ts`.
pub fn extract_decorator_query_metadata<H: ReflectionHost + ?Sized>(
    expr_node: P<Node>,
    name: &str,
    args: &[P<Node>],
    property_name: &str,
    reflector: &dyn ReflectionHost,
    evaluator: &PartialEvaluator<'_, H>,
    is_core: bool,
) -> Result<R3QueryMetadata, FatalDiagnosticError> {
    if args.is_empty() {
        return Err(FatalDiagnosticError::new(
            ErrorCode::DecoratorArityWrong,
            expr_node,
            format!("@{name} must have arguments"),
        ));
    }

    let first = name == "ViewChild" || name == "ContentChild";
    let forward_ref_target = try_unwrap_forward_ref_with_core(args[0], reflector, is_core);
    let node = forward_ref_target.unwrap_or(args[0]);
    let arg = evaluator.evaluate(node);

    let predicate = match &arg {
        ResolvedValue::Reference(_) | ResolvedValue::Dynamic(_) => {
            let handling = if forward_ref_target.is_some() {
                ForwardRefHandling::Unwrapped
            } else {
                ForwardRefHandling::None
            };
            R3QueryPredicate::Expression(create_may_be_forward_ref_expression(
                Expression::WrappedNode(WrappedNodeExpr::new(node)),
                handling,
            ))
        }
        ResolvedValue::String(s) => R3QueryPredicate::Selectors(vec![s.clone()]),
        ResolvedValue::Array(_) => {
            let selectors = parse_string_array_or_die(&arg, &format!("@{name} predicate"), node)?;
            R3QueryPredicate::Selectors(selectors)
        }
        _ => {
            return Err(create_value_has_wrong_type_error(
                node,
                &arg,
                format!("@{name} predicate cannot be interpreted"),
            ));
        }
    };

    let mut read: Option<Expression> = None;
    let mut descendants = name != "ContentChildren";
    let mut emit_distinct_changes_only = true;
    let mut is_static = false;

    if args.len() == 2 {
        let options_expr = unwrap_expression(args[1]);
        if !is_object_literal_expression(options_expr) {
            return Err(FatalDiagnosticError::new(
                ErrorCode::DecoratorArgNotLiteral,
                options_expr,
                format!("@{name} options must be an object literal"),
            ));
        }
        let options = reflect_object_literal(options_expr);
        if let Some(&read_expr) = options.get("read") {
            read = Some(Expression::WrappedNode(WrappedNodeExpr::new(read_expr)));
        }
        if let Some(&desc_expr) = options.get("descendants") {
            let val = evaluator.evaluate(desc_expr);
            let Some(b) = val.as_bool() else {
                return Err(create_value_has_wrong_type_error(
                    desc_expr,
                    &val,
                    format!("@{name} options.descendants must be a boolean"),
                ));
            };
            descendants = b;
        }
        if let Some(&edco_expr) = options.get("emitDistinctChangesOnly") {
            let val = evaluator.evaluate(edco_expr);
            let Some(b) = val.as_bool() else {
                return Err(create_value_has_wrong_type_error(
                    edco_expr,
                    &val,
                    format!("@{name} options.emitDistinctChangesOnly must be a boolean"),
                ));
            };
            emit_distinct_changes_only = b;
        }
        if let Some(&static_expr) = options.get("static") {
            let val = evaluator.evaluate(static_expr);
            let Some(b) = val.as_bool() else {
                return Err(create_value_has_wrong_type_error(
                    node,
                    &val,
                    format!("@{name} options.static must be a boolean"),
                ));
            };
            is_static = b;
        }
    } else if args.len() > 2 {
        return Err(FatalDiagnosticError::new(
            ErrorCode::DecoratorArityWrong,
            node,
            format!("@{name} has too many arguments"),
        ));
    }

    Ok(R3QueryMetadata {
        is_signal: false,
        property_name: property_name.to_owned(),
        predicate,
        first,
        descendants,
        read,
        r#static: is_static,
        emit_distinct_changes_only,
    })
}

/// Parses `@Component.styles` (accepting either a single string or string array).
pub fn parse_directive_styles<H: ReflectionHost + ?Sized>(
    directive: &IndexMap<String, P<Node>>,
    evaluator: &PartialEvaluator<'_, H>,
    compilation_mode: CompilationMode,
) -> Result<Option<Vec<String>>, FatalDiagnosticError> {
    let Some(&expression) = directive.get("styles") else {
        return Ok(None);
    };
    let evaluated = evaluator.evaluate(expression);
    let value = match evaluated {
        ResolvedValue::String(s) => ResolvedValue::Array(vec![ResolvedValue::String(s)]),
        other => other,
    };

    if compilation_mode == CompilationMode::Local {
        let unresolved_node = match &value {
            ResolvedValue::Array(arr) => arr.iter().find_map(|e| match e {
                ResolvedValue::Dynamic(d) if d.is_from_unknown_identifier() => Some(d.node),
                _ => None,
            }),
            ResolvedValue::Dynamic(d) if d.is_from_unknown_identifier() => Some(d.node),
            _ => None,
        };
        if let Some(unres) = unresolved_node {
            return Err(FatalDiagnosticError::new(
                ErrorCode::LocalCompilationUnresolvedConst,
                unres,
                "Unresolved identifier found for @Component.styles field! Did you import this identifier from a file outside of the compilation unit? This is not allowed when Angular compiler runs in local mode. Possible solutions: 1) Move the declarations into a file within the compilation unit, 2) Inline the styles, 3) Move the styles into separate files and include it using @Component.styleUrls",
            ));
        }
    }

    match &value {
        ResolvedValue::Array(_) => {
            let list = parse_string_array_or_die(&value, "styles", expression)?;
            Ok(Some(list))
        }
        _ => Err(create_value_has_wrong_type_error(
            expression,
            &value,
            "Failed to resolve @Component.styles to a string or an array of strings",
        )),
    }
}

/// Evaluates `directive[field]` as a `Vec<String>`, returning `None` if `field` is absent.
pub fn parse_field_string_array_value<H: ReflectionHost + ?Sized>(
    directive: &IndexMap<String, P<Node>>,
    field: &str,
    evaluator: &PartialEvaluator<'_, H>,
) -> Result<Option<Vec<String>>, FatalDiagnosticError> {
    let Some(&expression) = directive.get(field) else {
        return Ok(None);
    };
    let value = evaluator.evaluate(expression);
    if !matches!(value, ResolvedValue::Array(_)) {
        return Err(create_value_has_wrong_type_error(
            expression,
            &value,
            format!("Failed to resolve @Directive.{field} to a string array"),
        ));
    }
    Ok(Some(parse_string_array_or_die(&value, field, expression)?))
}

/// Builds an [`UndecoratedMetadataExtractor`] synthesizing `setClassMetadata` decorator entries for
/// signal `input()`, `output()`, `model()`, and signal queries.
///
/// Mirrors `getDirectiveUndecoratedMetadataExtractor` in `directive/src/shared.ts`.
pub fn get_directive_undecorated_metadata_extractor<'a>(
    reflector: &'a dyn ReflectionHost,
    import_tracker: &'a ImportedSymbolsTracker,
) -> Box<UndecoratedMetadataExtractor<'a>> {
    Box::new(move |member: &ClassMember| {
        if let Some(input) = try_parse_signal_input_mapping(member, reflector, import_tracker)? {
            return Ok(Some(get_decorator_meta_array(vec![(
                R3::input_decorator(),
                member_metadata_from_signal_input(&input),
            )])));
        }

        if let Some(output) =
            try_parse_initializer_based_output(member, reflector, import_tracker)?
        {
            return Ok(Some(get_decorator_meta_array(vec![(
                R3::output_decorator(),
                member_metadata_from_initializer_output(&output.metadata),
            )])));
        }

        if let Some(model) = try_parse_signal_model_mapping(member, reflector, import_tracker)? {
            return Ok(Some(get_decorator_meta_array(vec![
                (
                    R3::input_decorator(),
                    member_metadata_from_signal_input(&model.input),
                ),
                (
                    R3::output_decorator(),
                    member_metadata_from_initializer_output(&model.output),
                ),
            ])));
        }

        if let Some(query) =
            try_parse_signal_query_from_initializer(member, reflector, import_tracker)?
        {
            let identifier = match query.name {
                QueryFunctionName::ViewChild => R3::view_child_decorator(),
                QueryFunctionName::ViewChildren => R3::view_children_decorator(),
                QueryFunctionName::ContentChild => R3::content_child_decorator(),
                QueryFunctionName::ContentChildren => R3::content_children_decorator(),
            };
            return Ok(Some(get_decorator_meta_array(vec![(
                identifier,
                member_metadata_from_signal_query(query.call),
            )])));
        }

        Ok(None)
    })
}

/// Converts [`HostBindingNodes`] into a set of inline [`Resource`]s for [`crate::metadata::ResourceRegistry`].
pub fn extract_host_binding_resources(nodes: &HostBindingNodes) -> IndexSet<Resource> {
    nodes
        .raw_nodes
        .iter()
        .copied()
        .map(Resource::inline)
        .collect()
}

// ============================================================================
// Internal Helpers for `extract_directive_metadata`
// ============================================================================

fn get_decorator_meta_array(
    decorators: Vec<(ExternalReference, LiteralArrayExpr)>,
) -> LiteralArrayExpr {
    let items: Vec<Expression> = decorators
        .into_iter()
        .map(|(ext_ref, args)| {
            literal_map(vec![
                ("type".to_owned(), import_expr(ext_ref), false),
                ("args".to_owned(), Expression::LiteralArray(args), false),
            ])
        })
        .collect();
    LiteralArrayExpr::new(items, None, None)
}

fn member_metadata_from_signal_input(input: &InputMapping) -> LiteralArrayExpr {
    LiteralArrayExpr::new(
        vec![literal_map(vec![
            ("isSignal".to_owned(), literal(true), false),
            (
                "alias".to_owned(),
                literal(input.binding_property_name.as_str()),
                false,
            ),
            ("required".to_owned(), literal(input.required), false),
        ])],
        None,
        None,
    )
}

fn member_metadata_from_initializer_output(output: &InputOrOutput) -> LiteralArrayExpr {
    LiteralArrayExpr::new(
        vec![literal(output.binding_property_name.as_str())],
        None,
        None,
    )
}

fn member_metadata_from_signal_query(call: P<Node>) -> LiteralArrayExpr {
    let args = call.as_call_expression().arguments().nodes();
    let first_arg = args[0];
    let first_arg_meta = if is_string_literal_like(first_arg) || is_call_expression(first_arg) {
        Expression::WrappedNode(WrappedNodeExpr::new(first_arg))
    } else {
        import_expr(ExternalReference::new(Some(CORE_MODULE), Some("forwardRef"))).call_fn(vec![
            Expression::ArrowFunction(ArrowFunctionExpr::new(
                Vec::new(),
                Expression::WrappedNode(WrappedNodeExpr::new(first_arg)),
                Some(DYNAMIC_TYPE),
                None,
            )),
        ])
    };

    let mut map_entries: Vec<LiteralMapEntry> = Vec::new();
    if args.len() > 1 {
        map_entries.push(LiteralMapEntry::spread(Expression::WrappedNode(
            WrappedNodeExpr::new(args[1]),
        )));
    }
    map_entries.push(LiteralMapEntry::property("isSignal", literal(true), false));
    let second_arg = Expression::LiteralMap(LiteralMapExpr::new(map_entries, None, None));

    LiteralArrayExpr::new(vec![first_arg_meta, second_arg], None, None)
}

fn parse_string_array_or_die(
    value: &ResolvedValue,
    name: &str,
    node: P<Node>,
) -> Result<Vec<String>, FatalDiagnosticError> {
    let ResolvedValue::Array(arr) = value else {
        return Err(create_value_has_wrong_type_error(
            node,
            value,
            format!("Failed to resolve {name} to a string array"),
        ));
    };
    let mut out = Vec::with_capacity(arr.len());
    for (idx, item) in arr.iter().enumerate() {
        let Some(s) = item.as_string() else {
            return Err(create_value_has_wrong_type_error(
                node,
                item,
                format!("Failed to resolve {name} at position {idx} to a string"),
            ));
        };
        out.push(s.to_owned());
    }
    Ok(out)
}

fn parse_mapping_string(value: &str) -> (String, String) {
    let mut parts = value.split(':').take(2).map(str::trim);
    let field_name = parts.next().unwrap_or("").to_owned();
    let binding_property_name = parts
        .next()
        .map_or_else(|| field_name.clone(), str::to_owned);
    (binding_property_name, field_name)
}

fn parse_mapping_string_array(values: &[String]) -> IndexMap<String, String> {
    let mut results = IndexMap::with_capacity(values.len());
    for value in values {
        let (binding_property_name, field_name) = parse_mapping_string(value);
        results.insert(field_name, binding_property_name);
    }
    results
}

fn parse_inputs_array<H: ReflectionHost + ?Sized>(
    clazz: &ClassDeclaration,
    decorator_metadata: &IndexMap<String, P<Node>>,
    evaluator: &PartialEvaluator<'_, H>,
    reflector: &dyn ReflectionHost,
    ref_emitter: &ReferenceEmitter<'_>,
    compilation_mode: CompilationMode,
    emit_declaration_only: bool,
) -> Result<IndexMap<String, InputMapping>, FatalDiagnosticError> {
    let Some(&inputs_field) = decorator_metadata.get("inputs") else {
        return Ok(IndexMap::new());
    };

    let inputs_val = evaluator.evaluate(inputs_field);
    let ResolvedValue::Array(inputs_array) = &inputs_val else {
        return Err(create_value_has_wrong_type_error(
            inputs_field,
            &inputs_val,
            "Failed to resolve @Directive.inputs to an array",
        ));
    };

    let mut inputs = IndexMap::with_capacity(inputs_array.len());
    for (i, value) in inputs_array.iter().enumerate() {
        match value {
            ResolvedValue::String(s) => {
                let (binding_property_name, class_property_name) = parse_mapping_string(s);
                inputs.insert(
                    class_property_name.clone(),
                    InputMapping {
                        binding_property_name,
                        class_property_name,
                        required: false,
                        transform: None,
                        is_signal: false,
                    },
                );
            }
            ResolvedValue::Map(map) => {
                let name_val = map.get("name").unwrap_or(&ResolvedValue::Undefined);
                let Some(name) = name_val.as_string() else {
                    return Err(create_value_has_wrong_type_error(
                        inputs_field,
                        name_val,
                        format!(
                            "Value at position {i} of @Directive.inputs array must have a \"name\" property"
                        ),
                    ));
                };
                let alias = map
                    .get("alias")
                    .and_then(ResolvedValue::as_string)
                    .unwrap_or(name);
                let required = map.get("required") == Some(&ResolvedValue::Boolean(true));

                let transform = if let Some(transform_val) = map.get("transform") {
                    if !matches!(
                        transform_val,
                        ResolvedValue::Dynamic(_) | ResolvedValue::Reference(_)
                    ) {
                        return Err(create_value_has_wrong_type_error(
                            inputs_field,
                            transform_val,
                            format!(
                                "Transform of value at position {i} of @Directive.inputs array must be a function"
                            ),
                        ));
                    }
                    Some(parse_decorator_input_transform_function(
                        clazz,
                        name,
                        transform_val,
                        reflector,
                        ref_emitter,
                        compilation_mode,
                        emit_declaration_only,
                    )?)
                } else {
                    None
                };

                inputs.insert(
                    name.to_owned(),
                    InputMapping {
                        class_property_name: name.to_owned(),
                        binding_property_name: alias.to_owned(),
                        required,
                        is_signal: false,
                        transform,
                    },
                );
            }
            _ => {
                return Err(create_value_has_wrong_type_error(
                    inputs_field,
                    value,
                    "@Directive.inputs array can only contain strings or object literals",
                ));
            }
        }
    }

    Ok(inputs)
}

fn try_get_decorator_on_member<'a>(
    member: &'a ClassMember,
    decorator_name: &str,
    is_core: bool,
) -> Option<&'a Decorator> {
    let decorators = member.decorators.as_ref()?;
    decorators
        .iter()
        .find(|dec| is_angular_decorator(dec, decorator_name, is_core))
}

#[allow(clippy::too_many_arguments)]
fn try_parse_input_field_mapping<H: ReflectionHost + ?Sized>(
    clazz: &ClassDeclaration,
    member: &ClassMember,
    evaluator: &PartialEvaluator<'_, H>,
    reflector: &dyn ReflectionHost,
    import_tracker: &ImportedSymbolsTracker,
    is_core: bool,
    ref_emitter: &ReferenceEmitter<'_>,
    compilation_mode: CompilationMode,
    emit_declaration_only: bool,
) -> Result<Option<InputMapping>, FatalDiagnosticError> {
    let decorator = try_get_decorator_on_member(member, "Input", is_core);
    let signal_input = try_parse_signal_input_mapping(member, reflector, import_tracker)?;
    let model_input = try_parse_signal_model_mapping(member, reflector, import_tracker)?;

    if let Some(dec) = decorator {
        if signal_input.is_some() {
            return Err(FatalDiagnosticError::new(
                ErrorCode::InitializerApiWithDisallowedDecorator,
                dec.node,
                "Using @Input with a signal input is not allowed.",
            ));
        }
        if model_input.is_some() {
            return Err(FatalDiagnosticError::new(
                ErrorCode::InitializerApiWithDisallowedDecorator,
                dec.node,
                "Using @Input with a model input is not allowed.",
            ));
        }

        if let Some(args) = &dec.args
            && args.len() > 1
        {
            return Err(FatalDiagnosticError::new(
                ErrorCode::DecoratorArityWrong,
                dec.node,
                format!(
                    "@{} can have at most one argument, got {} argument(s)",
                    dec.name,
                    args.len()
                ),
            ));
        }

        let options_node = dec.args.as_ref().and_then(|a| a.first().copied());
        let options = options_node.map(|n| evaluator.evaluate(n));

        let mut alias: Option<String> = None;
        let mut required = false;
        let mut transform: Option<DecoratorInputTransform> = None;

        if let Some(opt_val) = &options {
            match opt_val {
                ResolvedValue::String(s) => {
                    alias = Some(s.clone());
                }
                ResolvedValue::Map(map) => {
                    if let Some(s) = map.get("alias").and_then(ResolvedValue::as_string) {
                        alias = Some(s.to_owned());
                    }
                    required = map.get("required") == Some(&ResolvedValue::Boolean(true));
                    if let Some(transform_val) = map.get("transform") {
                        if !matches!(
                            transform_val,
                            ResolvedValue::Dynamic(_) | ResolvedValue::Reference(_)
                        ) {
                            return Err(create_value_has_wrong_type_error(
                                options_node.unwrap_or(dec.node),
                                transform_val,
                                "Input transform must be a function",
                            ));
                        }
                        transform = Some(parse_decorator_input_transform_function(
                            clazz,
                            &member.name,
                            transform_val,
                            reflector,
                            ref_emitter,
                            compilation_mode,
                            emit_declaration_only,
                        )?);
                    }
                }
                _ => {
                    return Err(create_value_has_wrong_type_error(
                        dec.node,
                        opt_val,
                        format!(
                            "@{} decorator argument must resolve to a string or an object literal",
                            dec.name
                        ),
                    ));
                }
            }
        }

        let class_property_name = member.name.clone();
        let binding_property_name = alias.unwrap_or_else(|| class_property_name.clone());

        return Ok(Some(InputMapping {
            is_signal: false,
            class_property_name,
            binding_property_name,
            transform,
            required,
        }));
    }

    if let Some(sig) = signal_input {
        return Ok(Some(sig));
    }

    if let Some(model) = model_input {
        return Ok(Some(model.input));
    }

    Ok(None)
}

#[allow(clippy::too_many_arguments)]
fn parse_input_fields<H: ReflectionHost + ?Sized>(
    clazz: &ClassDeclaration,
    members: &[ClassMember],
    evaluator: &PartialEvaluator<'_, H>,
    reflector: &dyn ReflectionHost,
    import_tracker: &ImportedSymbolsTracker,
    ref_emitter: &ReferenceEmitter<'_>,
    is_core: bool,
    compilation_mode: CompilationMode,
    inputs_from_class_decorator: &IndexMap<String, InputMapping>,
    class_decorator: &Decorator,
    emit_declaration_only: bool,
) -> Result<IndexMap<String, InputMapping>, FatalDiagnosticError> {
    let mut inputs = IndexMap::new();
    let mut bindings: IndexMap<String, ClassMember> = IndexMap::new();

    for member in members {
        let Some(input_mapping) = try_parse_input_field_mapping(
            clazz,
            member,
            evaluator,
            reflector,
            import_tracker,
            is_core,
            ref_emitter,
            compilation_mode,
            emit_declaration_only,
        )?
        else {
            continue;
        };

        let binding_name = &input_mapping.binding_property_name;
        if let Some(first_member) = bindings.get(binding_name) {
            return Err(FatalDiagnosticError::with_related_information(
                ErrorCode::DuplicateBindingName,
                member.node.unwrap_or(clazz.node),
                format!(
                    "Input '{binding_name}' is bound to both '{}' and '{}'.",
                    first_member.name, member.name
                ),
                vec![make_related_information(
                    first_member.node.unwrap_or(clazz.node),
                    "The first binding is declared here.",
                )],
            ));
        }
        bindings.insert(binding_name.clone(), member.clone());

        if member.is_static {
            return Err(FatalDiagnosticError::new(
                ErrorCode::IncorrectlyDeclaredOnStaticMember,
                member.node.unwrap_or(clazz.node),
                format!(
                    "Input \"{}\" is incorrectly declared as static member of \"{}\".",
                    member.name, clazz.name
                ),
            ));
        }

        if input_mapping.is_signal && inputs_from_class_decorator.contains_key(&member.name) {
            return Err(FatalDiagnosticError::new(
                ErrorCode::InitializerApiDecoratorMetadataCollision,
                member.node.unwrap_or(clazz.node),
                format!(
                    "Input \"{}\" is also declared as non-signal in @{}.",
                    member.name, class_decorator.name
                ),
            ));
        }

        inputs.insert(member.name.clone(), input_mapping);
    }

    Ok(inputs)
}

/// Parses and validates a decorator `@Input({ transform })` function and extracts its write-type
/// [`Reference<P<Node>>`].
///
/// Mirrors `parseDecoratorInputTransformFunction` in `directive/src/shared.ts`.
pub fn parse_decorator_input_transform_function(
    clazz: &ClassDeclaration,
    class_property_name: &str,
    value: &ResolvedValue,
    reflector: &dyn ReflectionHost,
    ref_emitter: &ReferenceEmitter<'_>,
    compilation_mode: CompilationMode,
    emit_declaration_only: bool,
) -> Result<DecoratorInputTransform, FatalDiagnosticError> {
    let (val_node, ref_opt): (P<Node>, Option<&Reference>) = match value {
        ResolvedValue::Dynamic(d) => (d.node, None),
        ResolvedValue::Reference(r) => (r.node, Some(r)),
        _ => {
            return Err(create_value_has_wrong_type_error(
                clazz.node,
                value,
                "Input transform must be a function",
            ));
        }
    };

    let factory = NodeFactory::default();
    let clazz_sf = get_source_file(clazz.node);

    if emit_declaration_only {
        if is_arrow_function(val_node) || is_function_expression(val_node) {
            let params = val_node.parameters();
            let first_param = if params
                .first()
                .and_then(|p| p.name())
                .is_some_and(|n| is_identifier(n) && n.text() == "this")
            {
                params.get(1).copied()
            } else {
                params.first().copied()
            };

            let Some(param_node) = first_param else {
                let mut ref_ = Reference::new(factory.new_keyword_type_node(Kind::UnknownKeyword));
                ref_.synthetic = true;
                return Ok(DecoratorInputTransform {
                    node: val_node,
                    r#type: ref_,
                });
            };

            let Some(param_type) = param_node.type_node() else {
                return Err(create_value_has_wrong_type_error(
                    val_node,
                    value,
                    "Input transform function first parameter must have a type",
                ));
            };

            if param_node
                .as_parameter_declaration()
                .dot_dot_dot_token()
                .is_some()
            {
                return Err(create_value_has_wrong_type_error(
                    val_node,
                    value,
                    "Input transform function first parameter cannot be a spread parameter",
                ));
            }

            let mut ref_ = Reference::new(param_type);
            ref_.synthetic = true;
            return Ok(DecoratorInputTransform {
                node: val_node,
                r#type: ref_,
            });
        }

        let ident_node = match (ref_opt, clazz_sf) {
            (Some(r), Some(sf)) => r.get_expression_in(sf),
            _ => Some(val_node),
        };
        if let Some(expr_node) = ident_node
            && let Some(entity_name) = expression_to_entity_name(expr_node, &factory)
        {
            let type_query = factory.new_type_query_node(entity_name, None);
            let params_id = factory.new_identifier("Parameters");
            let params_type = factory.new_type_reference_node(
                params_id,
                Some(factory.new_node_list(vec![type_query])),
            );
            let zero_lit = factory
                .new_literal_type_node(factory.new_numeric_literal("0", TokenFlags::None));
            let indexed = factory.new_indexed_access_type_node(params_type, zero_lit);
            let mut ref_ = Reference::new(indexed);
            ref_.synthetic = true;
            return Ok(DecoratorInputTransform {
                node: val_node,
                r#type: ref_,
            });
        }

        return Err(create_value_has_wrong_type_error(
            val_node,
            value,
            "Input transform function could not be referenced",
        ));
    }

    if compilation_mode == CompilationMode::Local {
        let node = match (ref_opt, clazz_sf) {
            (Some(r), Some(sf)) => r.get_expression_in(sf),
            _ => Some(val_node),
        };
        let Some(node) = node else {
            return Err(create_value_has_wrong_type_error(
                val_node,
                value,
                "Input transform function could not be referenced",
            ));
        };
        return Ok(DecoratorInputTransform {
            node,
            r#type: Reference::new(factory.new_keyword_type_node(Kind::UnknownKeyword)),
        });
    }

    let Some(definition) = reflector.get_definition_of_function(val_node) else {
        return Err(create_value_has_wrong_type_error(
            val_node,
            value,
            "Input transform must be a function",
        ));
    };

    if definition
        .type_parameters
        .as_ref()
        .is_some_and(|tp| !tp.is_empty())
    {
        return Err(create_value_has_wrong_type_error(
            val_node,
            value,
            "Input transform function cannot be generic",
        ));
    }

    if definition.signature_count > 1 {
        return Err(create_value_has_wrong_type_error(
            val_node,
            value,
            "Input transform function cannot have multiple signatures",
        ));
    }

    let conflicting_name = format!("ngAcceptInputType_{class_property_name}");
    for member in reflector.get_members_of_class(clazz) {
        if member.is_static && member.name == conflicting_name {
            return Err(FatalDiagnosticError::new(
                ErrorCode::ConflictingInputTransform,
                val_node,
                format!(
                    "Class cannot have both a transform function on Input {class_property_name} and a static member called {conflicting_name}"
                ),
            ));
        }
    }

    let node = match (ref_opt, clazz_sf) {
        (Some(r), Some(sf)) => r.get_expression_in(sf),
        _ => Some(val_node),
    };
    let Some(node) = node else {
        return Err(create_value_has_wrong_type_error(
            val_node,
            value,
            "Input transform function could not be referenced",
        ));
    };

    let first_param = if definition
        .parameters
        .first()
        .is_some_and(|p| p.name.as_deref() == Some("this"))
    {
        definition.parameters.get(1)
    } else {
        definition.parameters.first()
    };

    let Some(first_param) = first_param else {
        return Ok(DecoratorInputTransform {
            node,
            r#type: Reference::new(factory.new_keyword_type_node(Kind::UnknownKeyword)),
        });
    };

    let Some(param_type) = first_param.type_node else {
        return Err(create_value_has_wrong_type_error(
            val_node,
            value,
            "Input transform function first parameter must have a type",
        ));
    };

    if first_param
        .node
        .as_parameter_declaration()
        .dot_dot_dot_token()
        .is_some()
    {
        return Err(create_value_has_wrong_type_error(
            val_node,
            value,
            "Input transform function first parameter cannot be a spread parameter",
        ));
    }

    if let Some(sf) = clazz_sf {
        assert_emittable_input_type(param_type, sf, reflector, ref_emitter)?;
    }

    let via_module: Option<OwningModule> =
        ref_opt.and_then(|r| r.best_guess_owning_module.clone());
    Ok(DecoratorInputTransform {
        node,
        r#type: Reference::with_owning_module(param_type, via_module),
    })
}

fn assert_emittable_input_type(
    root_type: P<Node>,
    context_file: P<SourceFile>,
    reflector: &dyn ReflectionHost,
    ref_emitter: &ReferenceEmitter<'_>,
) -> Result<(), FatalDiagnosticError> {
    fn walk(
        node: P<Node>,
        root_type: P<Node>,
        context_file: P<SourceFile>,
        reflector: &dyn ReflectionHost,
        ref_emitter: &ReferenceEmitter<'_>,
    ) -> Result<(), FatalDiagnosticError> {
        if is_type_reference_node(node) {
            let type_name = node.as_type_reference_node().type_name();
            if is_identifier(type_name)
                && let Some(declaration) = reflector.get_declaration_of_identifier(type_name)
            {
                let decl_sf = get_source_file(declaration.node);
                if decl_sf != Some(context_file) {
                    let type_ref = if declaration.via_module == Some(ViaModule::Ambient) {
                        Reference::ambient(declaration.node)
                    } else {
                        Reference::new(declaration.node)
                    };
                    let emitted = ref_emitter.emit(
                        &type_ref,
                        context_file,
                        ImportFlags::NO_ALIASING
                            | ImportFlags::ALLOW_TYPE_IMPORTS
                            | ImportFlags::ALLOW_RELATIVE_DTS_IMPORTS
                            | ImportFlags::ALLOW_AMBIENT_REFERENCES,
                    );
                    assert_successful_reference_emit(emitted, node, "type")?;
                } else if !reflector.is_statically_exported(declaration.node) {
                    return Err(FatalDiagnosticError::with_related_information(
                        ErrorCode::SymbolNotExported,
                        root_type,
                        "Symbol must be exported in order to be used as the type of an Input transform function",
                        vec![make_related_information(
                            declaration.node,
                            "The symbol is declared here.",
                        )],
                    ));
                }
            }
        }

        let mut err: Option<FatalDiagnosticError> = None;
        node.for_each_child(&mut |child| {
            if let Err(e) = walk(child, root_type, context_file, reflector, ref_emitter) {
                err = Some(e);
                return true;
            }
            false
        });
        if let Some(e) = err {
            return Err(e);
        }
        Ok(())
    }

    walk(root_type, root_type, context_file, reflector, ref_emitter)
}

fn parse_outputs_array<H: ReflectionHost + ?Sized>(
    directive: &IndexMap<String, P<Node>>,
    evaluator: &PartialEvaluator<'_, H>,
) -> Result<IndexMap<String, String>, FatalDiagnosticError> {
    let Some(values) = parse_field_string_array_value(directive, "outputs", evaluator)? else {
        return Ok(IndexMap::new());
    };
    Ok(parse_mapping_string_array(&values))
}

#[allow(clippy::too_many_arguments)]
fn parse_output_fields<H: ReflectionHost + ?Sized>(
    clazz: &ClassDeclaration,
    class_decorator: &Decorator,
    members: &[ClassMember],
    is_core: bool,
    reflector: &dyn ReflectionHost,
    import_tracker: &ImportedSymbolsTracker,
    evaluator: &PartialEvaluator<'_, H>,
    outputs_from_meta: &IndexMap<String, String>,
) -> Result<IndexMap<String, String>, FatalDiagnosticError> {
    let mut outputs = IndexMap::new();
    let mut bindings: IndexMap<String, ClassMember> = IndexMap::new();

    for member in members {
        let decorator_output = try_parse_decorator_output(member, evaluator, is_core)?;
        let initializer_output: Option<ParsedInitializerOutput> =
            try_parse_initializer_based_output(member, reflector, import_tracker)?;
        let model_mapping = try_parse_signal_model_mapping(member, reflector, import_tracker)?;

        if let Some((dec, _)) = &decorator_output {
            if initializer_output.is_some() {
                return Err(FatalDiagnosticError::new(
                    ErrorCode::InitializerApiWithDisallowedDecorator,
                    dec.node,
                    "Using \"@Output\" with \"output()\" is not allowed.",
                ));
            }
            if model_mapping.is_some() {
                return Err(FatalDiagnosticError::new(
                    ErrorCode::InitializerApiWithDisallowedDecorator,
                    dec.node,
                    "Using @Output with a model input is not allowed.",
                ));
            }
        }

        let origin_node = decorator_output
            .as_ref()
            .map(|(d, _)| d.node)
            .or_else(|| initializer_output.as_ref().map(|o| o.call))
            .or_else(|| model_mapping.as_ref().map(|m| m.call));

        if let Some(qnode) = origin_node
            && member.is_static
        {
            return Err(FatalDiagnosticError::new(
                ErrorCode::IncorrectlyDeclaredOnStaticMember,
                qnode,
                "Output is incorrectly declared on a static class member.",
            ));
        }

        let binding_property_name = if let Some((_, meta)) = decorator_output {
            meta.binding_property_name
        } else if let Some(init_out) = &initializer_output {
            init_out.metadata.binding_property_name.clone()
        } else if let Some(model) = &model_mapping {
            model.output.binding_property_name.clone()
        } else {
            continue;
        };

        if let Some(first_member) = bindings.get(&binding_property_name) {
            return Err(FatalDiagnosticError::with_related_information(
                ErrorCode::DuplicateBindingName,
                member.node.unwrap_or(clazz.node),
                format!(
                    "Output '{binding_property_name}' is bound to both '{}' and '{}'.",
                    first_member.name, member.name
                ),
                vec![make_related_information(
                    first_member.node.unwrap_or(clazz.node),
                    "The first binding is declared here.",
                )],
            ));
        }
        bindings.insert(binding_property_name.clone(), member.clone());

        if (initializer_output.is_some() || model_mapping.is_some())
            && outputs_from_meta.contains_key(&member.name)
        {
            return Err(FatalDiagnosticError::new(
                ErrorCode::InitializerApiDecoratorMetadataCollision,
                member.node.unwrap_or(clazz.node),
                format!(
                    "Output \"{}\" is unexpectedly declared in @{} as well.",
                    member.name, class_decorator.name
                ),
            ));
        }

        outputs.insert(member.name.clone(), binding_property_name);
    }

    Ok(outputs)
}

fn try_parse_decorator_output<H: ReflectionHost + ?Sized>(
    member: &ClassMember,
    evaluator: &PartialEvaluator<'_, H>,
    is_core: bool,
) -> Result<Option<(Decorator, InputOrOutput)>, FatalDiagnosticError> {
    let Some(decorator) = try_get_decorator_on_member(member, "Output", is_core) else {
        return Ok(None);
    };

    if let Some(args) = &decorator.args
        && args.len() > 1
    {
        return Err(FatalDiagnosticError::new(
            ErrorCode::DecoratorArityWrong,
            decorator.node,
            format!(
                "@Output can have at most one argument, got {} argument(s)",
                args.len()
            ),
        ));
    }

    let mut alias: Option<String> = None;
    if let Some(args) = &decorator.args
        && args.len() == 1
    {
        let resolved_alias = evaluator.evaluate(args[0]);
        let Some(s) = resolved_alias.as_string() else {
            return Err(create_value_has_wrong_type_error(
                decorator.node,
                &resolved_alias,
                "@Output decorator argument must resolve to a string",
            ));
        };
        alias = Some(s.to_owned());
    }

    let class_property_name = member.name.clone();
    let binding_property_name = alias.unwrap_or_else(|| class_property_name.clone());

    Ok(Some((
        decorator.clone(),
        InputOrOutput {
            is_signal: false,
            class_property_name,
            binding_property_name,
        },
    )))
}

struct ParsedClassQueries {
    view_queries: Vec<R3QueryMetadata>,
    content_queries: Vec<R3QueryMetadata>,
}

fn parse_queries_of_class_fields<H: ReflectionHost + ?Sized>(
    members: &[ClassMember],
    reflector: &dyn ReflectionHost,
    import_tracker: &ImportedSymbolsTracker,
    evaluator: &PartialEvaluator<'_, H>,
    is_core: bool,
) -> Result<ParsedClassQueries, FatalDiagnosticError> {
    let mut view_queries = Vec::new();
    let mut content_queries = Vec::new();

    let mut decorator_view_child = Vec::new();
    let mut decorator_view_children = Vec::new();
    let mut decorator_content_child = Vec::new();
    let mut decorator_content_children = Vec::new();

    for member in members {
        let decorator_query =
            try_get_query_from_field_decorator(member, reflector, evaluator, is_core)?;
        let signal_query =
            try_parse_signal_query_from_initializer(member, reflector, import_tracker)?;

        if let (Some((dec_name, dec, _)), Some(_)) = (&decorator_query, &signal_query) {
            return Err(FatalDiagnosticError::new(
                ErrorCode::InitializerApiWithDisallowedDecorator,
                dec.node,
                format!("Using @{dec_name} with a signal-based query is not allowed."),
            ));
        }

        let query_node = decorator_query
            .as_ref()
            .map(|(_, d, _)| d.node)
            .or_else(|| signal_query.as_ref().map(|s| s.call));

        if let Some(qnode) = query_node
            && member.is_static
        {
            return Err(FatalDiagnosticError::new(
                ErrorCode::IncorrectlyDeclaredOnStaticMember,
                qnode,
                "Query is incorrectly declared on a static class member.",
            ));
        }

        if let Some((dec_name, _, meta)) = decorator_query {
            match dec_name.as_str() {
                "ViewChild" => decorator_view_child.push(meta),
                "ViewChildren" => decorator_view_children.push(meta),
                "ContentChild" => decorator_content_child.push(meta),
                "ContentChildren" => decorator_content_children.push(meta),
                _ => {}
            }
        } else if let Some(sig) = signal_query {
            if sig.name.is_view_query() {
                view_queries.push(sig.metadata);
            } else {
                content_queries.push(sig.metadata);
            }
        }
    }

    view_queries.extend(decorator_view_child);
    view_queries.extend(decorator_view_children);
    content_queries.extend(decorator_content_child);
    content_queries.extend(decorator_content_children);

    Ok(ParsedClassQueries {
        view_queries,
        content_queries,
    })
}

fn try_get_query_from_field_decorator<H: ReflectionHost + ?Sized>(
    member: &ClassMember,
    reflector: &dyn ReflectionHost,
    evaluator: &PartialEvaluator<'_, H>,
    is_core: bool,
) -> Result<Option<(String, Decorator, R3QueryMetadata)>, FatalDiagnosticError> {
    let Some(decorators) = &member.decorators else {
        return Ok(None);
    };
    let query_decorators = get_angular_decorators(decorators, QUERY_DECORATOR_NAMES, is_core);
    if query_decorators.is_empty() {
        return Ok(None);
    }
    if query_decorators.len() != 1 {
        return Err(FatalDiagnosticError::new(
            ErrorCode::DecoratorCollision,
            member.node.unwrap_or(query_decorators[0].node),
            "Cannot combine multiple query decorators.",
        ));
    }

    let decorator = &query_decorators[0];
    let node = member.node.unwrap_or(decorator.node);

    if decorators.iter().any(|v| v.name == "Input") {
        return Err(FatalDiagnosticError::new(
            ErrorCode::DecoratorCollision,
            node,
            "Cannot combine @Input decorators with query decorators",
        ));
    }
    if !matches!(
        member.kind,
        ClassMemberKind::Getter | ClassMemberKind::Setter | ClassMemberKind::Property
    ) {
        return Err(FatalDiagnosticError::new(
            ErrorCode::DecoratorUnexpected,
            node,
            "Query decorator must go on a property-type member",
        ));
    }

    let name = decorator
        .import
        .as_ref()
        .map_or_else(|| decorator.name.clone(), |i| i.name.clone());
    let args = decorator.args.as_deref().unwrap_or(&[]);
    let meta = extract_decorator_query_metadata(
        node,
        &name,
        args,
        &member.name,
        reflector,
        evaluator,
        is_core,
    )?;

    Ok(Some((name, decorator.clone(), meta)))
}

struct QueriesFromDecorator {
    content: Vec<(P<Node>, R3QueryMetadata)>,
    view: Vec<(P<Node>, R3QueryMetadata)>,
}

fn extract_queries_from_decorator<H: ReflectionHost + ?Sized>(
    query_data: P<Node>,
    reflector: &dyn ReflectionHost,
    evaluator: &PartialEvaluator<'_, H>,
    is_core: bool,
) -> Result<QueriesFromDecorator, FatalDiagnosticError> {
    if !is_object_literal_expression(query_data) {
        return Err(FatalDiagnosticError::new(
            ErrorCode::ValueHasWrongType,
            query_data,
            "Decorator queries metadata must be an object literal",
        ));
    }

    let mut content = Vec::new();
    let mut view = Vec::new();

    for (property_name, raw_query_expr) in reflect_object_literal(query_data) {
        let query_expr = unwrap_expression(raw_query_expr);
        if !is_new_expression(query_expr) {
            return Err(FatalDiagnosticError::new(
                ErrorCode::ValueHasWrongType,
                query_data,
                "Decorator query metadata must be an instance of a query type",
            ));
        }
        let new_expr = query_expr.as_new_expression();
        let callee = new_expr.expression();
        let query_type = if is_property_access_expression(callee) {
            callee.as_property_access_expression().name()
        } else {
            callee
        };
        if !is_identifier(query_type) {
            return Err(FatalDiagnosticError::new(
                ErrorCode::ValueHasWrongType,
                query_data,
                "Decorator query metadata must be an instance of a query type",
            ));
        }

        let type_name = if is_core && reflector.get_import_of_identifier(query_type).is_none() {
            query_type.text().to_owned()
        } else {
            let Some(imp) = reflector.get_import_of_identifier(query_type) else {
                return Err(FatalDiagnosticError::new(
                    ErrorCode::ValueHasWrongType,
                    query_data,
                    "Decorator query metadata must be an instance of a query type",
                ));
            };
            if !is_core && imp.from != CORE_MODULE {
                return Err(FatalDiagnosticError::new(
                    ErrorCode::ValueHasWrongType,
                    query_data,
                    "Decorator query metadata must be an instance of a query type",
                ));
            }
            imp.name
        };

        if !QUERY_DECORATOR_NAMES.contains(&type_name.as_str()) {
            return Err(FatalDiagnosticError::new(
                ErrorCode::ValueHasWrongType,
                query_data,
                "Decorator query metadata must be an instance of a query type",
            ));
        }

        let args: &[P<Node>] = new_expr.arguments().map_or(&[], |list| list.nodes());
        let query = extract_decorator_query_metadata(
            query_expr,
            &type_name,
            args,
            &property_name,
            reflector,
            evaluator,
            is_core,
        )?;

        if type_name.starts_with("Content") {
            content.push((query_expr, query));
        } else {
            view.push((query_expr, query));
        }
    }

    Ok(QueriesFromDecorator { content, view })
}

fn extract_host_bindings<H: ReflectionHost + ?Sized>(
    members: &[ClassMember],
    evaluator: &PartialEvaluator<'_, H>,
    core_module: Option<&str>,
    compilation_mode: CompilationMode,
    host_binding_nodes: &mut HostBindingNodes,
    metadata: &IndexMap<String, P<Node>>,
) -> Result<ParsedHostBindings, FatalDiagnosticError> {
    let mut bindings = if let Some(&host_expr) = metadata.get("host") {
        let parsed = evaluate_host_expression_bindings(host_expr, evaluator)?;
        if is_object_literal_expression(host_expr) {
            host_binding_nodes.raw_nodes.push(host_expr);
            for &prop in host_expr.as_object_literal_expression().properties().nodes() {
                if is_property_assignment(prop) {
                    let pa = prop.as_property_assignment();
                    host_binding_nodes
                        .host_object_literal_bindings
                        .push(HostObjectLiteralBinding {
                            key: source_node_from_ts(pa.name()),
                            value: source_node_from_ts(pa.initializer()),
                            source_span: create_source_span(prop),
                        });
                }
            }
        }
        parsed
    } else {
        R3HostMetadata::default()
    };

    for item in filter_to_members_with_decorator(members, "HostBinding", core_module) {
        let member = &item.member;
        for decorator in &item.decorators {
            let mut host_property_name = member.name.clone();
            if let Some(args) = decorator.args.as_ref().filter(|a| !a.is_empty()) {
                if args.len() != 1 {
                    return Err(FatalDiagnosticError::new(
                        ErrorCode::DecoratorArityWrong,
                        decorator.node,
                        format!(
                            "@HostBinding can have at most one argument, got {} argument(s)",
                            args.len()
                        ),
                    ));
                }

                let resolved = evaluator.evaluate(args[0]);
                assert_local_compilation_unresolved_const(
                    compilation_mode,
                    &resolved,
                    None,
                    "Unresolved identifier found for @HostBinding's argument! Did you import this identifier from a file outside of the compilation unit? This is not allowed when Angular compiler runs in local mode. Possible solutions: 1) Move the declaration into a file within the compilation unit, 2) Inline the argument",
                )?;
                let Some(s) = resolved.as_string() else {
                    return Err(create_value_has_wrong_type_error(
                        decorator.node,
                        &resolved,
                        "@HostBinding's argument must be a string",
                    ));
                };
                s.clone_into(&mut host_property_name);
            }

            if is_decorator(decorator.node) {
                if let Some(expr) = decorator.node.expression() {
                    host_binding_nodes.raw_nodes.push(expr);
                }
                if let Some(parent) = decorator.node.parent()
                    && is_property_declaration(parent)
                    && let Some(name_node) = parent.name()
                    && let SourceNode::Static(static_member_name) = source_node_from_ts(name_node)
                {
                    let args_nodes = decorator
                        .args
                        .as_deref()
                        .unwrap_or(&[])
                        .iter()
                        .copied()
                        .map(source_node_from_ts)
                        .collect();
                    host_binding_nodes
                        .host_binding_decorators
                        .push(HostBindingDecorator {
                            member_name: static_member_name,
                            member_span: create_source_span(parent),
                            arguments: args_nodes,
                            decorator_span: create_source_span(decorator.node),
                        });
                }
            }

            let host_property_value = get_safe_property_access_string("this", &member.name);
            let mut single_props = IndexMap::new();
            single_props.insert(host_property_name.clone(), host_property_value.clone());
            let check_meta = R3HostMetadata {
                attributes: IndexMap::new(),
                listeners: IndexMap::new(),
                properties: single_props,
                special_attributes: R3HostSpecialAttributes::default(),
            };
            let errors = verify_host_bindings(&check_meta, &create_source_span(decorator.node));
            if !errors.is_empty() {
                let msg = errors
                    .iter()
                    .map(|e| e.msg.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                return Err(FatalDiagnosticError::new(
                    ErrorCode::HostBindingParseError,
                    decorator.node,
                    msg,
                ));
            }
            bindings
                .properties
                .insert(host_property_name, host_property_value);
        }
    }

    for item in filter_to_members_with_decorator(members, "HostListener", core_module) {
        let member = &item.member;
        for decorator in &item.decorators {
            let mut event_name = member.name.clone();
            let mut listener_args: Vec<String> = Vec::new();

            if let Some(args) = decorator.args.as_ref().filter(|a| !a.is_empty()) {
                if args.len() > 2 {
                    return Err(FatalDiagnosticError::new(
                        ErrorCode::DecoratorArityWrong,
                        args[2],
                        "@HostListener can have at most two arguments",
                    ));
                }

                let resolved = evaluator.evaluate(args[0]);
                assert_local_compilation_unresolved_const(
                    compilation_mode,
                    &resolved,
                    None,
                    "Unresolved identifier found for @HostListener's event name argument! Did you import this identifier from a file outside of the compilation unit? This is not allowed when Angular compiler runs in local mode. Possible solutions: 1) Move the declaration into a file within the compilation unit, 2) Inline the argument",
                )?;
                let Some(s) = resolved.as_string() else {
                    return Err(create_value_has_wrong_type_error(
                        args[0],
                        &resolved,
                        "@HostListener's event name argument must be a string",
                    ));
                };
                s.clone_into(&mut event_name);

                if args.len() == 2 {
                    let resolved_args = evaluator.evaluate(args[1]);
                    if !matches!(resolved_args, ResolvedValue::Array(_)) {
                        return Err(create_value_has_wrong_type_error(
                            args[1],
                            &resolved_args,
                            "@HostListener's second argument must be a string array",
                        ));
                    }
                    listener_args =
                        parse_string_array_or_die(&resolved_args, "@HostListener.args", args[1])?;
                }
            }

            if is_decorator(decorator.node) {
                if let Some(expr) = decorator.node.expression() {
                    host_binding_nodes.raw_nodes.push(expr);
                }
                if let Some(parent) = decorator.node.parent()
                    && is_method_declaration(parent)
                    && let Some(name_node) = parent.name()
                    && let SourceNode::Static(static_member_name) = source_node_from_ts(name_node)
                {
                    let (ev_node, arg_nodes) =
                        if let Some(args) = decorator.args.as_ref().filter(|a| !a.is_empty()) {
                            let ev = Some(source_node_from_ts(args[0]));
                            let list = if args.len() > 1 && is_array_literal_expression(args[1]) {
                                args[1]
                                    .as_array_literal_expression()
                                    .elements()
                                    .nodes()
                                    .iter()
                                    .copied()
                                    .map(source_node_from_ts)
                                    .collect()
                            } else {
                                Vec::new()
                            };
                            (ev, list)
                        } else {
                            (None, Vec::new())
                        };

                    host_binding_nodes
                        .host_listener_decorators
                        .push(HostListenerDecorator {
                            event_name: ev_node,
                            member_name: static_member_name,
                            member_span: create_source_span(parent),
                            arguments: arg_nodes,
                            decorator_span: create_source_span(decorator.node),
                        });
                }
            }

            bindings.listeners.insert(
                event_name,
                format!("{}({})", member.name, listener_args.join(",")),
            );
        }
    }

    Ok(bindings)
}

fn evaluate_host_expression_bindings<H: ReflectionHost + ?Sized>(
    host_expr: P<Node>,
    evaluator: &PartialEvaluator<'_, H>,
) -> Result<ParsedHostBindings, FatalDiagnosticError> {
    let host_meta_val = evaluator.evaluate(host_expr);
    let ResolvedValue::Map(host_meta_map) = &host_meta_val else {
        return Err(create_value_has_wrong_type_error(
            host_expr,
            &host_meta_val,
            "Decorator host metadata must be an object",
        ));
    };

    let mut host_entries: Vec<(String, HostBindingValue)> = Vec::with_capacity(host_meta_map.len());
    for (key, raw_val) in host_meta_map {
        let val = match raw_val {
            ResolvedValue::Enum(ev) => ev.resolved.as_ref(),
            other => other,
        };
        match val {
            ResolvedValue::String(s) => {
                host_entries.push((key.clone(), HostBindingValue::Str(s.clone())));
            }
            ResolvedValue::Dynamic(dyn_val) => {
                host_entries.push((
                    key.clone(),
                    HostBindingValue::Expr(Expression::WrappedNode(WrappedNodeExpr::new(
                        dyn_val.node,
                    ))),
                ));
            }
            _ => {
                return Err(create_value_has_wrong_type_error(
                    host_expr,
                    val,
                    "Decorator host metadata must be a string -> string object, but found unparseable value",
                ));
            }
        }
    }

    let bindings = parse_host_bindings(host_entries).map_err(|msg| {
        FatalDiagnosticError::new(ErrorCode::HostBindingParseError, host_expr, msg)
    })?;

    let errors = verify_host_bindings(&bindings, &create_source_span(host_expr));
    if !errors.is_empty() {
        let err_node = get_host_binding_error_node(&errors[0], host_expr);
        let msg = errors
            .iter()
            .map(|e| e.msg.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        return Err(FatalDiagnosticError::new(
            ErrorCode::HostBindingParseError,
            err_node,
            msg,
        ));
    }

    Ok(bindings)
}

fn get_host_binding_error_node(error: &ParseError, host_expr: P<Node>) -> P<Node> {
    if is_object_literal_expression(host_expr) {
        for &prop in host_expr.as_object_literal_expression().properties().nodes() {
            if is_property_assignment(prop) {
                let init = prop.as_property_assignment().initializer();
                if is_string_literal_like(init)
                    && error.msg.contains(&format!("[{}]", init.text()))
                {
                    return init;
                }
            }
        }
    }
    host_expr
}

fn source_node_from_ts(node: P<Node>) -> SourceNode {
    let mut source_span = create_source_span(node);
    if is_string_literal_like(node) || is_identifier(node) {
        let raw_source = if let Some(sf) = get_source_file(node)
            && let Some(start) = node_start(node, Some(sf))
            && let Some(end) = node.end().source_offset()
            && (start as usize) <= (end as usize)
            && (end as usize) <= sf.text().len()
        {
            sf.text()[start as usize..end as usize].to_owned()
        } else {
            node.text().to_owned()
        };

        let kind = if is_identifier(node) {
            StaticSourceNodeKind::Identifier
        } else {
            source_span.full_start = source_span.full_start.move_by(1);
            source_span.start = source_span.start.move_by(1);
            source_span.end = source_span.end.move_by(-1);
            StaticSourceNodeKind::String
        };

        return SourceNode::Static(StaticSourceNode {
            kind,
            source: raw_source,
            text: node.text().to_owned(),
            source_span,
        });
    }

    SourceNode::Unspecified { source_span }
}

fn extract_control_directive_definition(
    members: &[ClassMember],
) -> Option<R3ControlCreateMetadata> {
    let member = members
        .iter()
        .find(|m| !m.is_static && m.kind == ClassMemberKind::Method && m.name == "ɵngControlCreate")?;
    let node = member.node.filter(|&n| is_method_declaration(n))?;

    let params = node.parameters();
    let Some(&first_param) = params.first() else {
        return Some(R3ControlCreateMetadata {
            pass_through_input: None,
        });
    };
    let Some(param_type) = first_param.type_node().filter(|&t| is_type_reference_node(t)) else {
        return Some(R3ControlCreateMetadata {
            pass_through_input: None,
        });
    };

    let type_args = param_type.as_type_reference_node().type_arguments();
    let pass_through_input = type_args
        .and_then(|list| {
            let nodes = list.nodes();
            (nodes.len() == 1).then(|| nodes[0])
        })
        .filter(|&arg| is_literal_type_node(arg))
        .map(|arg| arg.as_literal_type_node().literal())
        .filter(|&lit| is_string_literal(lit))
        .map(|lit| lit.text().to_owned());

    Some(R3ControlCreateMetadata { pass_through_input })
}

fn extract_host_directives<H: ReflectionHost + ?Sized>(
    raw_host_directives: P<Node>,
    evaluator: &PartialEvaluator<'_, H>,
    reflector: &dyn ReflectionHost,
    compilation_mode: CompilationMode,
    forward_ref_resolver: &dyn ForeignFunctionResolver,
    emit_declaration_only: bool,
) -> Result<Vec<HostDirectiveMeta>, FatalDiagnosticError> {
    let resolved = evaluator.evaluate_with_resolver(raw_host_directives, Some(forward_ref_resolver));
    let ResolvedValue::Array(items) = &resolved else {
        return Err(create_value_has_wrong_type_error(
            raw_host_directives,
            &resolved,
            "hostDirectives must be an array",
        ));
    };

    let mut out = Vec::with_capacity(items.len());
    for value in items {
        let host_reference: &ResolvedValue = match value {
            ResolvedValue::Map(map) => map.get("directive").unwrap_or(&ResolvedValue::Undefined),
            other => other,
        };

        if compilation_mode != CompilationMode::Local {
            let ResolvedValue::Reference(r) = host_reference else {
                return Err(create_value_has_wrong_type_error(
                    raw_host_directives,
                    host_reference,
                    "Host directive must be a reference",
                ));
            };
            if !is_named_class_declaration(r.node) {
                return Err(create_value_has_wrong_type_error(
                    raw_host_directives,
                    host_reference,
                    "Host directive reference must be a class",
                ));
            }
        }

        let (directive_target, is_forward_reference, class_name_for_err) = match host_reference {
            ResolvedValue::Dynamic(dyn_val) if compilation_mode == CompilationMode::Local => {
                if !is_identifier(dyn_val.node) && !is_property_access_expression(dyn_val.node) {
                    let mode_name = if emit_declaration_only {
                        "experimental declaration-only emission"
                    } else {
                        "local compilation"
                    };
                    return Err(FatalDiagnosticError::new(
                        ErrorCode::LocalCompilationUnsupportedExpression,
                        dyn_val.node,
                        format!(
                            "In {mode_name} mode, host directive cannot be an expression. Use an identifier instead"
                        ),
                    ));
                }
                if emit_declaration_only && is_property_access_expression(dyn_val.node) {
                    let pa = dyn_val.node.as_property_access_expression();
                    let ns_from = if is_identifier(pa.expression()) && is_identifier(pa.name()) {
                        let ns_ident = pa.expression().text();
                        get_source_file(pa.expression()).and_then(|sf| {
                            sf.statements().nodes().iter().find_map(|&stmt| {
                                if !tsrs_ast::is_import_declaration(stmt) {
                                    return None;
                                }
                                let imp_decl = stmt.as_import_declaration();
                                let clause = imp_decl.import_clause()?;
                                let bindings = clause.as_import_clause().named_bindings()?;
                                if tsrs_ast::is_namespace_import(bindings)
                                    && bindings.as_namespace_import().name().text() == ns_ident
                                {
                                    let spec = imp_decl.module_specifier();
                                    if tsrs_ast::is_string_literal(spec) {
                                        return Some(spec.text().to_owned());
                                    }
                                }
                                None
                            })
                        })
                    } else {
                        None
                    };
                    if let Some(from) = ns_from {
                        (
                            HostDirectiveTarget::ExternalReference(ExternalReference::new(
                                Some(from),
                                Some(pa.name().text().to_owned()),
                            )),
                            false,
                            None,
                        )
                    } else {
                        let _ = reflector;
                        (
                            HostDirectiveTarget::Expression(Expression::WrappedNode(
                                WrappedNodeExpr::new(dyn_val.node),
                            )),
                            false,
                            None,
                        )
                    }
                } else {
                    (
                        HostDirectiveTarget::Expression(Expression::WrappedNode(
                            WrappedNodeExpr::new(dyn_val.node),
                        )),
                        false,
                        None,
                    )
                }
            }
            ResolvedValue::Reference(r) => {
                let Some(cls) = ClassDeclaration::try_from_node(r.node) else {
                    return Err(create_value_has_wrong_type_error(
                        raw_host_directives,
                        host_reference,
                        "Host directive reference must be a class",
                    ));
                };
                let cls_name = cls.name.clone();
                let mut typed_ref = if r.is_ambient {
                    Reference::ambient(cls)
                } else {
                    Reference::with_owning_module(cls, r.best_guess_owning_module.clone())
                };
                typed_ref.synthetic = r.synthetic;
                typed_ref.alias.clone_from(&r.alias);
                for &id in r.identifiers() {
                    if !typed_ref.identifiers().contains(&id) {
                        typed_ref.add_identifier(id);
                    }
                }
                for &expr in r.expressions() {
                    if !typed_ref.expressions().contains(&expr) {
                        typed_ref.add_expression(expr);
                    }
                }
                (
                    HostDirectiveTarget::Reference(typed_ref),
                    r.synthetic,
                    Some(cls_name),
                )
            }
            _ => {
                return Err(create_value_has_wrong_type_error(
                    raw_host_directives,
                    host_reference,
                    "Host directive must be a reference",
                ));
            }
        };

        let make_err_label = |field: &str| match &class_name_for_err {
            Some(cls_name) => format!("@Directive.hostDirectives.{cls_name}.{field}"),
            None => "@Directive.hostDirectives".to_owned(),
        };

        let inputs = parse_host_directives_mapping(
            "inputs",
            value,
            &make_err_label("input"),
            raw_host_directives,
        )?;
        let outputs = parse_host_directives_mapping(
            "outputs",
            value,
            &make_err_label("output"),
            raw_host_directives,
        )?;

        out.push(HostDirectiveMeta {
            directive: directive_target,
            is_forward_reference,
            inputs,
            outputs,
        });
    }

    Ok(out)
}

fn parse_host_directives_mapping(
    field: &str,
    resolved_value: &ResolvedValue,
    name_for_errors: &str,
    source_expression: P<Node>,
) -> Result<Option<IndexMap<String, String>>, FatalDiagnosticError> {
    if let ResolvedValue::Map(map) = resolved_value
        && let Some(raw_list) = map.get(field)
    {
        let arr = parse_string_array_or_die(raw_list, name_for_errors, source_expression)?;
        return Ok(Some(parse_mapping_string_array(&arr)));
    }
    Ok(None)
}

fn to_host_directive_metadata(
    host_directive: &HostDirectiveMeta,
    context: Option<P<SourceFile>>,
    ref_emitter: &ReferenceEmitter<'_>,
) -> Result<R3HostDirectiveMetadata, FatalDiagnosticError> {
    let directive = match &host_directive.directive {
        HostDirectiveTarget::Reference(r) => {
            if let Some(ctx_sf) = context {
                to_r3_reference(r.node.node, &r.to_erased(), ctx_sf, ref_emitter)?
            } else {
                wrap_type_reference(&r.node)
            }
        }
        HostDirectiveTarget::ExternalReference(ext) => {
            let expr = import_expr(ext.clone());
            R3Reference {
                value: expr.clone(),
                r#type: expr,
            }
        }
        HostDirectiveTarget::Expression(expr) => R3Reference {
            value: expr.clone(),
            r#type: expr.clone(),
        },
    };

    Ok(R3HostDirectiveMetadata {
        directive,
        is_forward_reference: host_directive.is_forward_reference,
        inputs: host_directive.inputs.clone(),
        outputs: host_directive.outputs.clone(),
    })
}

fn to_r3_input_metadata(mapping: &InputMapping) -> R3InputMetadata {
    R3InputMetadata {
        class_property_name: mapping.class_property_name.clone(),
        binding_property_name: mapping.binding_property_name.clone(),
        required: mapping.required,
        is_signal: mapping.is_signal,
        transform_function: mapping
            .transform
            .as_ref()
            .map(|t| Expression::WrappedNode(WrappedNodeExpr::new(t.node))),
    }
}

fn expression_to_entity_name(expr: P<Node>, factory: &NodeFactory) -> Option<P<Node>> {
    if is_identifier(expr) {
        return Some(expr);
    }
    if is_property_access_expression(expr) {
        let pa = expr.as_property_access_expression();
        if is_identifier(pa.name()) {
            let left = expression_to_entity_name(pa.expression(), factory)?;
            return Some(factory.new_qualified_name(left, pa.name()));
        }
    }
    None
}
