//! Constructor dependency injection reflection and validation (`ConstructorDeps`,
//! `get_constructor_dependencies`, `unwrap_constructor_dependencies`,
//! `validate_constructor_dependencies`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/common/src/di.ts`.

use ngrs_compiler::output::output_ast::{Expression, WrappedNodeExpr, literal};
use ngrs_compiler::render3::R3FactoryDeps;
pub use ngrs_compiler::render3::r3_factory::R3DependencyMetadata;
use tsrs_ast::{Kind, NodeFactory, is_no_substitution_template_literal, is_string_literal};

use crate::diagnostics::{
    ErrorCode, FatalDiagnosticError, NgDiagnosticCategory, NgDiagnosticMessageChain,
    make_related_information,
};
use crate::reflection::{
    ClassDeclaration, CtorParameter, ReflectionHost, TypeValueReference, UnavailableValue,
};

use super::util::{is_angular_core, value_reference_to_expression};

/// Detailed reason why a single constructor parameter lacked a valid runtime injection token.
///
/// Mirrors `ConstructorDepError` in `@angular/compiler-cli/src/ngtsc/annotations/common/src/di.ts`.
#[derive(Debug, Clone, PartialEq)]
pub struct ConstructorDepError {
    pub index: usize,
    pub param: CtorParameter,
    pub reason: UnavailableValue,
}

/// Reflected constructor dependencies of a class.
///
/// Mirrors `ConstructorDeps | null` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/di.ts`.
#[derive(Debug, Clone, PartialEq)]
pub enum ConstructorDeps {
    /// Constructor exists with valid DI dependencies.
    Valid(Vec<R3DependencyMetadata>),
    /// Constructor exists, but one or more parameters could not be resolved to an injection token.
    Invalid(Vec<ConstructorDepError>),
    /// Class has no constructor and inherits from a base class (`null` in Angular).
    None,
}

impl ConstructorDeps {
    /// Returns `true` if `self` is [`Self::Valid`].
    #[inline]
    pub const fn is_valid(&self) -> bool {
        matches!(self, Self::Valid(_))
    }

    /// Returns `true` if `self` is [`Self::Invalid`].
    #[inline]
    pub const fn is_invalid(&self) -> bool {
        matches!(self, Self::Invalid(_))
    }

    /// Returns `true` if `self` is [`Self::None`].
    #[inline]
    pub const fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }

    /// Returns the resolved [`R3DependencyMetadata`] slice if valid.
    #[inline]
    pub fn deps(&self) -> Option<&[R3DependencyMetadata]> {
        match self {
            Self::Valid(deps) => Some(deps),
            Self::Invalid(_) | Self::None => None,
        }
    }

    /// Returns the parameter resolution errors if invalid.
    #[inline]
    pub fn errors(&self) -> Option<&[ConstructorDepError]> {
        match self {
            Self::Invalid(errors) => Some(errors),
            Self::Valid(_) | Self::None => None,
        }
    }

    /// Converts `self` into [`R3FactoryDeps`] (mapping `Invalid(_)` to `R3FactoryDeps::Invalid`).
    pub fn into_factory_deps(self) -> R3FactoryDeps {
        match self {
            Self::Valid(deps) => R3FactoryDeps::Valid(deps),
            Self::Invalid(_) => R3FactoryDeps::Invalid,
            Self::None => R3FactoryDeps::None,
        }
    }
}

impl From<ConstructorDeps> for R3FactoryDeps {
    fn from(deps: ConstructorDeps) -> Self {
        deps.into_factory_deps()
    }
}

/// Extracts DI constructor dependencies for `clazz` using `reflector`, inspecting parameter
/// `TypeValueReference`s and Angular parameter decorators (`@Inject`, `@Optional`, `@Self`,
/// `@SkipSelf`, `@Host`, `@Attribute`, including `forwardRef` token expressions).
///
/// Mirrors `getConstructorDependencies` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/di.ts`.
pub fn get_constructor_dependencies(
    clazz: &ClassDeclaration,
    reflector: &dyn ReflectionHost,
    is_core: bool,
) -> Result<ConstructorDeps, FatalDiagnosticError> {
    let ctor_params = if let Some(params) = reflector.get_constructor_parameters(clazz) {
        params
    } else {
        if reflector.has_base_class(clazz) {
            return Ok(ConstructorDeps::None);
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
            for dec in decorators.iter().filter(|d| is_core || is_angular_core(d)) {
                let name = if is_core {
                    dec.name.as_str()
                } else {
                    dec.import
                        .as_ref()
                        .map_or(dec.name.as_str(), |imp| imp.name.as_str())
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
                        if is_string_literal(attr_name)
                            || is_no_substitution_template_literal(attr_name)
                        {
                            attribute_name_type = Some(literal(attr_name.text()));
                        } else {
                            let unknown_kw = factory.new_keyword_type_node(Kind::UnknownKeyword);
                            attribute_name_type =
                                Some(Expression::WrappedNode(WrappedNodeExpr::new(unknown_kw)));
                        }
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

        if let Some(resolved_token) = token {
            deps.push(R3DependencyMetadata {
                token: Some(resolved_token),
                attribute_name_type,
                optional,
                self_,
                skip_self,
                host,
            });
        } else {
            let TypeValueReference::Unresolved { reason } = param.type_value_reference.clone()
            else {
                panic!(
                    "Illegal state: expected value reference to be unavailable if no token is present"
                );
            };
            errors.push(ConstructorDepError { index: idx, param, reason });
        }
    }

    if errors.is_empty() {
        Ok(ConstructorDeps::Valid(deps))
    } else {
        Ok(ConstructorDeps::Invalid(errors))
    }
}

/// Converts [`ConstructorDeps`] into [`R3FactoryDeps`], mapping invalid constructor dependencies
/// to [`R3FactoryDeps::Invalid`] without raising an error (used when `strictInjectionParameters`
/// is disabled or for `abstract` classes).
///
/// Mirrors `unwrapConstructorDependencies` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/di.ts`.
#[inline]
pub fn unwrap_constructor_dependencies(deps: ConstructorDeps) -> R3FactoryDeps {
    deps.into_factory_deps()
}

/// Validates that `deps` contains no unresolved constructor parameters, converting it into
/// [`R3FactoryDeps`] (`Valid` or `None`) or raising [`ErrorCode::ParamMissingToken`] on the first
/// invalid parameter.
///
/// Mirrors `validateConstructorDependencies` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/di.ts`.
pub fn validate_constructor_dependencies(
    clazz: &ClassDeclaration,
    deps: ConstructorDeps,
) -> Result<R3FactoryDeps, FatalDiagnosticError> {
    match deps {
        ConstructorDeps::Valid(valid) => Ok(R3FactoryDeps::Valid(valid)),
        ConstructorDeps::None => Ok(R3FactoryDeps::None),
        ConstructorDeps::Invalid(errors) => {
            let first = errors
                .first()
                .expect("ConstructorDeps::Invalid always has at least one error");
            Err(create_unsuitable_injection_token_error(clazz, first))
        }
    }
}

/// Convenience helper calling [`get_constructor_dependencies`] followed by
/// [`validate_constructor_dependencies`].
///
/// Mirrors `getValidConstructorDependencies` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/di.ts`.
pub fn get_valid_constructor_dependencies(
    clazz: &ClassDeclaration,
    reflector: &dyn ReflectionHost,
    is_core: bool,
) -> Result<R3FactoryDeps, FatalDiagnosticError> {
    let deps = get_constructor_dependencies(clazz, reflector, is_core)?;
    validate_constructor_dependencies(clazz, deps)
}

/// Builds the [`ErrorCode::ParamMissingToken`] [`FatalDiagnosticError`] for an unresolved
/// constructor parameter.
///
/// Mirrors `createUnsuitableInjectionTokenError` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/di.ts`.
pub fn create_unsuitable_injection_token_error(
    clazz: &ClassDeclaration,
    error: &ConstructorDepError,
) -> FatalDiagnosticError {
    let mut hints = Vec::new();
    let chain_message = match &error.reason {
        UnavailableValue::UnsupportedTypeNode { type_node } => {
            hints.push(make_related_information(
                *type_node,
                "This type is not supported as injection token.",
            ));
            "Consider using the @Inject decorator to specify an injection token."
        }
        UnavailableValue::NoValueDeclaration { type_node, decl }
        | UnavailableValue::ValueNotExported { type_node, decl } => {
            hints.push(make_related_information(
                *type_node,
                "This type does not have a value, so it cannot be used as injection token.",
            ));
            if let Some(decl_node) = decl {
                hints.push(make_related_information(
                    *decl_node,
                    "The type is declared here.",
                ));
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
        UnavailableValue::MissingType => {
            "Consider adding a type to the parameter or use the @Inject decorator to specify an injection token."
        }
    };

    let param_display = error
        .param
        .name
        .clone()
        .unwrap_or_else(|| error.index.to_string());
    let chain = NgDiagnosticMessageChain::new(
        format!(
            "No suitable injection token for parameter '{param_display}' of class '{}'.",
            clazz.name
        ),
        NgDiagnosticCategory::Error,
        0,
        vec![NgDiagnosticMessageChain::new(
            chain_message,
            NgDiagnosticCategory::Message,
            0,
            Vec::new(),
        )],
    );

    FatalDiagnosticError::with_related_information(
        ErrorCode::ParamMissingToken,
        error.param.name_node,
        chain,
        hints,
    )
}
