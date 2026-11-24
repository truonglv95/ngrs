//! Static metadata evaluation helpers (`resolve_enum_value`,
//! `resolve_encapsulation_enum_value_locally`, `is_string_array`, `is_class_reference_array`,
//! `is_array`, and `resolve_literal`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/common/src/evaluation.ts`.

use std::collections::HashMap;
use std::hash::BuildHasher;

use indexmap::IndexMap;
use ngrs_compiler::core::ViewEncapsulation;
use tsrs_ast::{Node, is_object_literal_expression};
use tsrs_core::P;

use crate::diagnostics::{ErrorCode, FatalDiagnosticError};
use crate::imports::Reference;
use crate::partial_evaluator::{PartialEvaluator, ResolvedValue};
use crate::reflection::{ClassDeclaration, Decorator, ReflectionHost};
use crate::util::typescript::{get_source_file, node_start_and_width};

use super::diagnostics::create_value_has_wrong_type_error;
use super::util::{is_angular_core_reference_with_potential_aliasing, unwrap_expression};

/// Evaluates `metadata[field]` if present and verifies that it resolves to a numeric member of
/// `@angular/core`'s `enum_symbol_name` enum (e.g. `ViewEncapsulation` or
/// `ChangeDetectionStrategy`).
///
/// Mirrors `resolveEnumValue` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/evaluation.ts`.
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
        && is_angular_core_reference_with_potential_aliasing(
            &enum_val.enum_ref,
            enum_symbol_name,
            is_core,
        )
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

/// Best-effort syntactic resolution of a `ViewEncapsulation.*` expression for local compilation
/// mode without cross-file symbol resolution.
///
/// Mirrors `resolveEncapsulationEnumValueLocally` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/evaluation.ts`.
pub fn resolve_encapsulation_enum_value_locally(expr: Option<P<Node>>) -> Option<i32> {
    const VARIANTS: &[(&str, ViewEncapsulation)] = &[
        ("Emulated", ViewEncapsulation::Emulated),
        ("None", ViewEncapsulation::None),
        ("ShadowDom", ViewEncapsulation::ShadowDom),
        (
            "ExperimentalIsolatedShadowDom",
            ViewEncapsulation::ExperimentalIsolatedShadowDom,
        ),
    ];

    let expr = expr?;
    let sf = get_source_file(expr)?;
    let (start, width) = node_start_and_width(expr, Some(sf))?;
    let slice = sf
        .text()
        .get(start as usize..(start + width) as usize)?
        .trim();

    for &(key, variant) in VARIANTS {
        let suffix = format!("ViewEncapsulation.{key}");
        if slice == suffix || slice.ends_with(&format!(".{suffix}")) {
            return Some(variant as i32);
        }
    }

    None
}

/// Returns `true` if `resolved_value` is a `ResolvedValue::Array` whose elements are all strings.
#[inline]
pub fn is_resolved_string_array(resolved_value: &ResolvedValue) -> bool {
    matches!(resolved_value, ResolvedValue::Array(arr) if arr.iter().all(|e| e.as_string().is_some()))
}

/// Extracts `Vec<String>` if `resolved_value` is an array of strings, or `None` otherwise.
///
/// Mirrors `isStringArray` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/evaluation.ts`.
pub fn is_string_array(resolved_value: &ResolvedValue) -> Option<Vec<String>> {
    let ResolvedValue::Array(arr) = resolved_value else {
        return None;
    };
    let mut out = Vec::with_capacity(arr.len());
    for elem in arr {
        out.push(elem.as_string()?.to_owned());
    }
    Some(out)
}

/// Returns `true` if `resolved_value` is an array of `Reference`s to `ClassDeclaration`s.
pub fn is_resolved_class_reference_array(resolved_value: &ResolvedValue) -> bool {
    matches!(
        resolved_value,
        ResolvedValue::Array(arr)
            if arr.iter().all(|elem| matches!(
                elem,
                ResolvedValue::Reference(r) if tsrs_ast::is_class_declaration(r.node)
            ))
    )
}

/// Extracts `Vec<Reference<ClassDeclaration>>` if `resolved_value` is an array of class references.
///
/// Mirrors `isClassReferenceArray` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/evaluation.ts`.
pub fn is_class_reference_array(
    resolved_value: &ResolvedValue,
) -> Option<Vec<Reference<ClassDeclaration>>> {
    let ResolvedValue::Array(arr) = resolved_value else {
        return None;
    };
    let mut out = Vec::with_capacity(arr.len());
    for elem in arr {
        let ResolvedValue::Reference(r) = elem else {
            return None;
        };
        if !tsrs_ast::is_class_declaration(r.node) {
            return None;
        }
        let cls = ClassDeclaration::try_from_node(r.node)?;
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
        out.push(typed_ref);
    }
    Some(out)
}

/// Returns `true` if `value` is [`ResolvedValue::Array`].
#[inline]
pub const fn is_array(value: &ResolvedValue) -> bool {
    matches!(value, ResolvedValue::Array(_))
}

/// Validates that `decorator` was invoked with a single `ObjectLiteralExpression` argument,
/// caching the unwrapped literal node in `literal_cache` (keyed by `decorator.node`).
///
/// Mirrors `resolveLiteral` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/evaluation.ts`.
pub fn resolve_literal<S: BuildHasher>(
    decorator: &Decorator,
    literal_cache: &mut HashMap<P<Node>, P<Node>, S>,
) -> Result<P<Node>, FatalDiagnosticError> {
    if let Some(&cached) = literal_cache.get(&decorator.node) {
        return Ok(cached);
    }
    let meta = resolve_literal_uncached(decorator)?;
    literal_cache.insert(decorator.node, meta);
    Ok(meta)
}

/// Uncached variant of [`resolve_literal`].
pub fn resolve_literal_uncached(decorator: &Decorator) -> Result<P<Node>, FatalDiagnosticError> {
    let Some(args) = decorator.args.as_ref().filter(|a| a.len() == 1) else {
        return Err(FatalDiagnosticError::new(
            ErrorCode::DecoratorArityWrong,
            decorator.node,
            format!("Incorrect number of arguments to @{} decorator", decorator.name),
        ));
    };

    let meta = unwrap_expression(args[0]);
    if !is_object_literal_expression(meta) {
        return Err(FatalDiagnosticError::new(
            ErrorCode::DecoratorArgNotLiteral,
            meta,
            "Decorator argument must be literal.",
        ));
    }

    Ok(meta)
}
