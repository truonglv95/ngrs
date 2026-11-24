//! Equality comparison utilities for semantic symbols, references, arrays, and sets.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/incremental/semantic_graph/src/util.ts`.

use super::api::{SemanticReference, SemanticSymbol};

/// Determines whether `a` and `b` represent the same declaration across rebuilds.
///
/// Mirrors `isSymbolEqual` in
/// `@angular/compiler-cli/src/ngtsc/incremental/semantic_graph/src/util.ts`.
pub fn is_symbol_equal(a: &dyn SemanticSymbol, b: &dyn SemanticSymbol) -> bool {
    if a.decl() == b.decl() {
        return true;
    }

    let (Some(id_a), Some(id_b)) = (a.identifier(), b.identifier()) else {
        return false;
    };

    a.path() == b.path() && id_a == id_b
}

/// Determines whether `a` and `b` reference the same symbol and use the same import path.
///
/// Mirrors `isReferenceEqual` in
/// `@angular/compiler-cli/src/ngtsc/incremental/semantic_graph/src/util.ts`.
pub fn is_reference_equal(a: &SemanticReference, b: &SemanticReference) -> bool {
    if !is_symbol_equal(a.symbol.as_symbol(), b.symbol.as_symbol()) {
        return false;
    }
    a.import_path == b.import_path
}

/// Compares two optional slices element-by-element using `equality_tester` (order-sensitive).
///
/// Mirrors `isArrayEqual` in
/// `@angular/compiler-cli/src/ngtsc/incremental/semantic_graph/src/util.ts`.
pub fn is_array_equal<T, F>(a: Option<&[T]>, b: Option<&[T]>, mut equality_tester: F) -> bool
where
    F: FnMut(&T, &T) -> bool,
{
    match (a, b) {
        (None, None) => true,
        (Some(_), None) | (None, Some(_)) => false,
        (Some(slice_a), Some(slice_b)) => {
            if slice_a.len() != slice_b.len() {
                return false;
            }
            slice_a
                .iter()
                .zip(slice_b.iter())
                .all(|(x, y)| equality_tester(x, y))
        }
    }
}

/// Compares two collections as unordered sets using `equality_tester` (both inputs are assumed
/// to contain unique elements with respect to `equality_tester`).
///
/// Mirrors `isSetEqual` in
/// `@angular/compiler-cli/src/ngtsc/incremental/semantic_graph/src/util.ts`.
pub fn is_set_equal<'a, T: 'a, IA, IB, F>(
    a: Option<IA>,
    b: Option<IB>,
    mut equality_tester: F,
) -> bool
where
    IA: IntoIterator<Item = &'a T>,
    IB: IntoIterator<Item = &'a T>,
    F: FnMut(&T, &T) -> bool,
{
    match (a, b) {
        (None, None) => true,
        (Some(_), None) | (None, Some(_)) => false,
        (Some(iter_a), Some(iter_b)) => {
            let vec_a: Vec<&'a T> = iter_a.into_iter().collect();
            let vec_b: Vec<&'a T> = iter_b.into_iter().collect();
            if vec_a.len() != vec_b.len() {
                return false;
            }
            for item_a in &vec_a {
                if !vec_b.iter().any(|item_b| equality_tester(item_a, item_b)) {
                    return false;
                }
            }
            true
        }
    }
}
