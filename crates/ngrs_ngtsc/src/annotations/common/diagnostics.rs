//! Shared annotation diagnostics (`make_duplicate_declaration_error`,
//! `create_value_has_wrong_type_error`, `get_provider_diagnostics`, `get_directive_diagnostics`,
//! `validate_host_directives`, `get_undecorated_class_with_angular_features_diagnostic`,
//! `check_inheritance_of_injectable`, `find_inherited_ctor`, and
//! `assert_local_compilation_unresolved_const`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/common/src/diagnostics.ts`.

use indexmap::{IndexMap, IndexSet};
use ngrs_compiler::property_mapping::{ClassPropertyMapping, PropertyMappingEntry};
use ngrs_compiler::render3::R3FactoryDeps;
use tsrs_ast::Node;
use tsrs_core::P;

use crate::diagnostics::{
    ErrorCode, FatalDiagnosticError, NgDiagnostic, NgDiagnosticCategory, NgDiagnosticMessageChain,
    make_diagnostic, make_related_information,
};
use crate::imports::Reference;
use crate::metadata::{
    BaseClass, DirectiveMeta, HostDirectiveMeta, MetadataReader,
    flatten_inherited_directive_metadata, is_host_directive_meta_for_global_mode, read_base_class,
};
use crate::partial_evaluator::{
    ResolvedValue, describe_resolved_type, trace_dynamic_value,
};
use crate::reflection::{ClassDeclaration, ReflectionHost};
use crate::scope::{DeclarationData, LocalModuleScopeRegistry};
use crate::transform::CompilationMode;
use crate::util::typescript::{identifier_of_node, is_from_dts_file};

use super::injectable_registry::InjectableRegistry;
use super::util::is_abstract_class_declaration;

/// Kind of Angular injectable/declarable class checked by [`check_inheritance_of_injectable`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InjectableKind {
    Directive,
    Component,
    Pipe,
    Injectable,
}

impl InjectableKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Directive => "Directive",
            Self::Component => "Component",
            Self::Pipe => "Pipe",
            Self::Injectable => "Injectable",
        }
    }

    pub const fn as_lowercase_str(self) -> &'static str {
        match self {
            Self::Directive => "directive",
            Self::Component => "component",
            Self::Pipe => "pipe",
            Self::Injectable => "injectable",
        }
    }
}

/// Result of [`find_inherited_ctor`] describing the closest ancestor class with an explicit
/// constructor.
#[derive(Debug, Clone, PartialEq)]
pub struct ClassWithCtor {
    pub r#ref: Reference<ClassDeclaration>,
    pub is_ctor_valid: bool,
    pub is_decorated: bool,
}

/// Produces an [`ErrorCode::NgModuleDeclarationNotUnique`] diagnostic indicating that `node` is
/// listed in the `declarations` array of two or more `NgModule`s.
///
/// Mirrors `makeDuplicateDeclarationError` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/diagnostics.ts`.
pub fn make_duplicate_declaration_error(
    node: &ClassDeclaration,
    data: &[DeclarationData],
    kind: &str,
) -> NgDiagnostic {
    let mut context = Vec::new();
    for decl in data {
        let Some(raw_declarations) = decl.raw_declarations else {
            continue;
        };
        let context_node = decl
            .r#ref
            .get_origin_for_diagnostics(raw_declarations, Some(decl.ng_module.name_node));
        context.push(make_related_information(
            context_node,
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

/// Creates a [`FatalDiagnosticError`] (`ErrorCode::ValueHasWrongType`) for an AST expression that
/// evaluated to an unexpected [`ResolvedValue`], attaching causal dynamic traces or declaration
/// pointers when available.
///
/// Mirrors `createValueHasWrongTypeError` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/diagnostics.ts`.
pub fn create_value_has_wrong_type_error(
    node: P<Node>,
    value: &ResolvedValue,
    message_text: impl Into<String>,
) -> FatalDiagnosticError {
    let (chained_message, related_information) = match value {
        ResolvedValue::Dynamic(dyn_val) => (
            "Value could not be determined statically.".to_owned(),
            trace_dynamic_value(node, dyn_val),
        ),
        ResolvedValue::Reference(ref_val) => {
            let target = match ref_val.debug_name() {
                Some(name) => format!("'{name}'"),
                None => "an anonymous declaration".to_owned(),
            };
            let ref_node = identifier_of_node(ref_val.node).unwrap_or(ref_val.node);
            (
                format!("Value is a reference to {target}."),
                vec![make_related_information(ref_node, "Reference is declared here.")],
            )
        }
        other => (
            format!("Value is of type '{}'.", describe_resolved_type(other)),
            Vec::new(),
        ),
    };

    let chain = NgDiagnosticMessageChain::new(
        message_text,
        NgDiagnosticCategory::Error,
        0,
        vec![NgDiagnosticMessageChain::new(
            chained_message,
            NgDiagnosticCategory::Message,
            0,
            Vec::new(),
        )],
    );

    FatalDiagnosticError::with_related_information(
        ErrorCode::ValueHasWrongType,
        node,
        chain,
        related_information,
    )
}

/// Checks `provider_classes` against `registry` and produces [`ErrorCode::UndecoratedProvider`]
/// diagnostics for any provider class with constructor parameters that lacks an Angular decorator.
///
/// Mirrors `getProviderDiagnostics` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/diagnostics.ts`.
pub fn get_provider_diagnostics<'a, R: InjectableRegistry + ?Sized>(
    provider_classes: impl IntoIterator<Item = &'a Reference<ClassDeclaration>>,
    providers_declaration: P<Node>,
    registry: &R,
) -> Vec<NgDiagnostic> {
    let mut diagnostics = Vec::new();

    for provider in provider_classes {
        if registry.get_injectable_meta(&provider.node).is_some() {
            continue;
        }

        let context_node = provider.get_origin_for_diagnostics(providers_declaration, None);
        let class_name = &provider.node.name;
        diagnostics.push(make_diagnostic(
            ErrorCode::UndecoratedProvider,
            context_node,
            format!(
                "The class '{class_name}' cannot be created via dependency injection, as it does not have an Angular decorator. This will result in an error at runtime.\n\nEither add the @Injectable() decorator to '{class_name}', or configure a different provider (such as a provider with 'useFactory').\n"
            ),
            Some(vec![make_related_information(
                provider.node.node,
                format!("'{class_name}' is declared here."),
            )]),
        ));
    }

    diagnostics
}

/// Collects duplicate-`NgModule` declaration diagnostics and injectable constructor inheritance
/// diagnostics for a `@Directive` or `@Component`.
///
/// Mirrors `getDirectiveDiagnostics` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/diagnostics.ts`.
pub fn get_directive_diagnostics<R: InjectableRegistry + ?Sized>(
    node: &ClassDeclaration,
    injectable_registry: &R,
    reflector: &dyn ReflectionHost,
    scope_registry: &LocalModuleScopeRegistry<'_>,
    strict_injection_parameters: bool,
    kind: InjectableKind,
) -> Vec<NgDiagnostic> {
    let mut diagnostics = Vec::new();

    if let Some(duplicate_declarations) = scope_registry.get_duplicate_declarations(node) {
        diagnostics.push(make_duplicate_declaration_error(
            node,
            &duplicate_declarations,
            kind.as_str(),
        ));
    }

    if let Some(inh_diag) = check_inheritance_of_injectable(
        node,
        injectable_registry,
        reflector,
        strict_injection_parameters,
        kind,
    ) {
        diagnostics.push(inh_diag);
    }

    diagnostics
}

/// Validates `host_directives` attached to a directive or component (verifying each target is a
/// standalone non-component directive, all mapped inputs/outputs exist without alias collisions,
/// and all required inputs on the host directive are exposed).
///
/// Mirrors `validateHostDirectives` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/diagnostics.ts`.
pub fn validate_host_directives(
    origin: P<Node>,
    host_directives: &[HostDirectiveMeta],
    meta_reader: &dyn MetadataReader,
) -> Vec<NgDiagnostic> {
    let mut diagnostics = Vec::new();

    for current in host_directives {
        assert!(
            is_host_directive_meta_for_global_mode(current),
            "Impossible state: diagnostics code path for local compilation"
        );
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

        let required_inputs: IndexSet<String> = host_meta
            .inputs
            .iter()
            .filter(|input| input.required)
            .map(|input| input.class_property_name.clone())
            .collect();

        validate_host_directive_mappings(
            "input",
            dir_ref,
            current.inputs.as_ref(),
            &host_meta,
            &host_meta.inputs,
            origin,
            &mut diagnostics,
            (!required_inputs.is_empty()).then_some(&required_inputs),
        );
        validate_host_directive_mappings(
            "output",
            dir_ref,
            current.outputs.as_ref(),
            &host_meta,
            &host_meta.outputs,
            origin,
            &mut diagnostics,
            None,
        );
    }

    diagnostics
}

fn validate_host_directive_mappings<T: PropertyMappingEntry>(
    binding_type: &str,
    dir_ref: &Reference<ClassDeclaration>,
    host_directive_mappings: Option<&IndexMap<String, String>>,
    meta: &DirectiveMeta,
    existing_bindings: &ClassPropertyMapping<T>,
    origin: P<Node>,
    diagnostics: &mut Vec<NgDiagnostic>,
    required_bindings: Option<&IndexSet<String>>,
) {
    let class_name = &meta.name;
    let mut exposed_required_bindings = IndexSet::new();

    if let Some(mappings) = host_directive_mappings {
        for (public_name, remapped_public_name) in mappings {
            if let Some(bindings) = existing_bindings.get_by_binding_property_name(public_name) {
                if let Some(required) = required_bindings {
                    for field in bindings {
                        if required.contains(field.class_property_name()) {
                            exposed_required_bindings
                                .insert(field.class_property_name().to_owned());
                        }
                    }
                }
            } else {
                diagnostics.push(make_diagnostic(
                    ErrorCode::HostDirectiveUndefinedBinding,
                    dir_ref.get_origin_for_diagnostics(origin, None),
                    format!(
                        "Directive {class_name} does not have an {binding_type} with a public name of {public_name}."
                    ),
                    None,
                ));
            }

            if let Some(bindings_for_alias) =
                existing_bindings.get_by_binding_property_name(remapped_public_name)
            {
                for binding in bindings_for_alias {
                    if binding.binding_property_name() != public_name {
                        diagnostics.push(make_diagnostic(
                            ErrorCode::HostDirectiveConflictingAlias,
                            dir_ref.get_origin_for_diagnostics(origin, None),
                            format!(
                                "Cannot alias {binding_type} {public_name} of host directive {class_name} to {remapped_public_name}, because it already has a different {binding_type} with the same public name."
                            ),
                            None,
                        ));
                    }
                }
            }
        }
    }

    if let Some(required) = required_bindings
        && required.len() != exposed_required_bindings.len()
    {
        let mut missing_bindings = Vec::new();
        for prop_name in required {
            if !exposed_required_bindings.contains(prop_name)
                && let Some(entry) = existing_bindings.get_by_class_property_name(prop_name)
            {
                missing_bindings.push(format!("'{}'", entry.binding_property_name()));
            }
        }
        let plural = if missing_bindings.len() == 1 { "" } else { "s" };
        diagnostics.push(make_diagnostic(
            ErrorCode::HostDirectiveMissingRequiredBinding,
            dir_ref.get_origin_for_diagnostics(origin, None),
            format!(
                "Required {binding_type}{plural} {} from host directive {class_name} must be exposed.",
                missing_bindings.join(", ")
            ),
            None,
        ));
    }
}

/// Produces [`ErrorCode::UndecoratedClassUsingAngularFeatures`] when an undecorated class uses
/// Angular decorators (`@Input`, `@Output`, `@HostBinding`, `@ViewChild`, lifecycle hooks, etc.).
///
/// Mirrors `getUndecoratedClassWithAngularFeaturesDiagnostic` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/diagnostics.ts`.
pub fn get_undecorated_class_with_angular_features_diagnostic(
    node: &ClassDeclaration,
) -> NgDiagnostic {
    make_diagnostic(
        ErrorCode::UndecoratedClassUsingAngularFeatures,
        node.name_node,
        "Class is using Angular features but is not decorated. Please add an explicit Angular decorator.",
        None,
    )
}

/// Verifies that an injectable/directive/component/pipe `node` without an explicit constructor does
/// not inherit an invalid or undecorated parameterized constructor from a base class.
///
/// Mirrors `checkInheritanceOfInjectable` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/diagnostics.ts`.
pub fn check_inheritance_of_injectable<R: InjectableRegistry + ?Sized>(
    node: &ClassDeclaration,
    injectable_registry: &R,
    reflector: &dyn ReflectionHost,
    strict_injection_parameters: bool,
    kind: InjectableKind,
) -> Option<NgDiagnostic> {
    let class_with_ctor = find_inherited_ctor(node, injectable_registry, reflector)?;
    if class_with_ctor.is_ctor_valid {
        return None;
    }

    if !class_with_ctor.is_decorated {
        return Some(get_inherited_undecorated_ctor_diagnostic(
            node,
            &class_with_ctor.r#ref,
            kind,
        ));
    }

    if is_from_dts_file(class_with_ctor.r#ref.node.node) {
        return None;
    }

    if !strict_injection_parameters || is_abstract_class_declaration(node) {
        return None;
    }

    Some(get_inherited_invalid_ctor_diagnostic(
        node,
        &class_with_ctor.r#ref,
        kind,
    ))
}

/// Walks the `extends` chain of `node` (when `node` has no constructor of its own) to find the
/// closest ancestor class declaring an explicit constructor.
///
/// Mirrors `findInheritedCtor` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/diagnostics.ts`.
pub fn find_inherited_ctor<R: InjectableRegistry + ?Sized>(
    node: &ClassDeclaration,
    injectable_registry: &R,
    reflector: &dyn ReflectionHost,
) -> Option<ClassWithCtor> {
    if !reflector.is_class(node.node) || reflector.get_constructor_parameters(node).is_some() {
        return None;
    }

    let mut base_class = read_base_class(node, reflector);
    while let Some(current) = base_class {
        let BaseClass::Reference(base_ref) = current else {
            return None;
        };

        if let Some(injectable_meta) = injectable_registry.get_injectable_meta(&base_ref.node) {
            if !matches!(injectable_meta.ctor_deps, R3FactoryDeps::None) {
                return Some(ClassWithCtor {
                    is_ctor_valid: !matches!(injectable_meta.ctor_deps, R3FactoryDeps::Invalid),
                    r#ref: base_ref,
                    is_decorated: true,
                });
            }
        } else if let Some(base_ctor_params) =
            reflector.get_constructor_parameters(&base_ref.node)
        {
            return Some(ClassWithCtor {
                is_ctor_valid: base_ctor_params.is_empty(),
                r#ref: base_ref,
                is_decorated: false,
            });
        }

        base_class = read_base_class(&base_ref.node, reflector);
    }

    None
}

fn get_inherited_invalid_ctor_diagnostic(
    node: &ClassDeclaration,
    base_class: &Reference<ClassDeclaration>,
    kind: InjectableKind,
) -> NgDiagnostic {
    let base_class_name = base_class
        .debug_name()
        .unwrap_or(base_class.node.name.as_str());
    make_diagnostic(
        ErrorCode::InjectableInheritsInvalidConstructor,
        node.name_node,
        format!(
            "The {} {} inherits its constructor from {base_class_name}, but the latter has a constructor parameter that is not compatible with dependency injection. Either add an explicit constructor to {} or change {base_class_name}'s constructor to use parameters that are valid for DI.",
            kind.as_lowercase_str(),
            node.name,
            node.name
        ),
        None,
    )
}

fn get_inherited_undecorated_ctor_diagnostic(
    node: &ClassDeclaration,
    base_class: &Reference<ClassDeclaration>,
    kind: InjectableKind,
) -> NgDiagnostic {
    let base_class_name = base_class
        .debug_name()
        .unwrap_or(base_class.node.name.as_str());
    let base_needs_decorator = match kind {
        InjectableKind::Component | InjectableKind::Directive => "Directive",
        InjectableKind::Pipe | InjectableKind::Injectable => "Injectable",
    };
    make_diagnostic(
        ErrorCode::DirectiveInheritsUndecoratedCtor,
        node.name_node,
        format!(
            "The {} {} inherits its constructor from {base_class_name}, but the latter does not have an Angular decorator of its own. Dependency injection will not be able to resolve the parameters of {base_class_name}'s constructor. Either add a @{base_needs_decorator} decorator to {base_class_name}, or add an explicit constructor to {}.",
            kind.as_lowercase_str(),
            node.name,
            node.name
        ),
        None,
    )
}

/// Raises [`ErrorCode::LocalCompilationUnresolvedConst`] if `compilation_mode == CompilationMode::Local`
/// and `value` is a [`crate::partial_evaluator::DynamicValue`] originating from an unknown
/// cross-file identifier.
///
/// Mirrors `assertLocalCompilationUnresolvedConst` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/diagnostics.ts`.
pub fn assert_local_compilation_unresolved_const(
    compilation_mode: CompilationMode,
    value: &ResolvedValue,
    node_to_highlight: Option<P<Node>>,
    error_message: impl Into<String>,
) -> Result<(), FatalDiagnosticError> {
    if compilation_mode == CompilationMode::Local
        && let ResolvedValue::Dynamic(dyn_val) = value
        && dyn_val.is_from_unknown_identifier()
    {
        return Err(FatalDiagnosticError::new(
            ErrorCode::LocalCompilationUnresolvedConst,
            node_to_highlight.unwrap_or(dyn_val.node),
            error_message.into(),
        ));
    }
    Ok(())
}
