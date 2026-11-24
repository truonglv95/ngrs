//! Semantic representation of generic type parameters on Angular classes.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/incremental/semantic_graph/src/type_parameters.ts`.

use tsrs_ast::{Node, is_class_declaration};
use tsrs_core::P;

use super::util::is_array_equal;

/// Describes a single generic type parameter of a [`super::api::SemanticSymbol`].
///
/// Tracks whether the type parameter has a generic constraint (`extends ...`). When a constraint
/// is present, incremental compilation conservatively treats the type parameters as affected on
/// every rebuild because proving constraint equivalence requires full type-level diffing.
///
/// Mirrors `SemanticTypeParameter` in
/// `@angular/compiler-cli/src/ngtsc/incremental/semantic_graph/src/type_parameters.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SemanticTypeParameter {
    /// Whether an `extends` type constraint is present on this type parameter.
    pub has_generic_type_bound: bool,
}

impl SemanticTypeParameter {
    /// Creates a new [`SemanticTypeParameter`].
    pub const fn new(has_generic_type_bound: bool) -> Self {
        Self {
            has_generic_type_bound,
        }
    }
}

/// Extracts [`SemanticTypeParameter`]s from a `ClassDeclaration` AST node, returning `None` if
/// `node` is not a `ClassDeclaration` or declares no type parameters.
///
/// Mirrors `extractSemanticTypeParameters` in
/// `@angular/compiler-cli/src/ngtsc/incremental/semantic_graph/src/type_parameters.ts`.
pub fn extract_semantic_type_parameters(node: P<Node>) -> Option<Vec<SemanticTypeParameter>> {
    if !is_class_declaration(node) {
        return None;
    }
    let type_params = node.type_parameters();
    if type_params.is_empty() {
        return None;
    }
    Some(
        type_params
            .iter()
            .map(|&tp| SemanticTypeParameter {
                has_generic_type_bound: tp.as_type_parameter_declaration().constraint.is_some(),
            })
            .collect(),
    )
}

/// Compares two optional [`SemanticTypeParameter`] lists for incremental TCB equivalence.
///
/// Returns `false` if lengths or bounds differ, OR if `current` contains any generic type bound
/// (`has_generic_type_bound == true`), matching Angular's conservative invalidation rule.
///
/// Mirrors `areTypeParametersEqual` in
/// `@angular/compiler-cli/src/ngtsc/incremental/semantic_graph/src/type_parameters.ts`.
pub fn are_type_parameters_equal(
    current: Option<&[SemanticTypeParameter]>,
    previous: Option<&[SemanticTypeParameter]>,
) -> bool {
    if !is_array_equal(current, previous, |a, b| {
        a.has_generic_type_bound == b.has_generic_type_bound
    }) {
        return false;
    }

    if let Some(curr) = current
        && curr.iter().any(|tp| tp.has_generic_type_bound)
    {
        return false;
    }

    true
}
