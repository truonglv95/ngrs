//! Shared helpers for Render3 partial declaration emitters.
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/partial/util.ts`

use indexmap::IndexMap;

use crate::output::output_ast as o;
use crate::render3::r3_factory::{R3DependencyMetadata, R3FactoryDeps};
use crate::render3::view::util::DefinitionMap;

/// Maps `values` into an [`o::LiteralArrayExpr`], returning `None` if `values` is `None` or empty.
pub fn to_optional_literal_array<T, F>(
    values: Option<&[T]>,
    mut mapper: F,
) -> Option<o::LiteralArrayExpr>
where
    F: FnMut(&T) -> o::Expression,
{
    let values = values.filter(|v| !v.is_empty())?;
    let entries = values.iter().map(&mut mapper).collect();
    Some(o::LiteralArrayExpr::new(entries, None, None))
}

/// Maps an [`IndexMap`] into a quoted-key [`o::LiteralMapExpr`], returning `None` if `object` is
/// empty.
pub fn to_optional_literal_map<T, F>(
    object: &IndexMap<String, T>,
    mut mapper: F,
) -> Option<o::LiteralMapExpr>
where
    F: FnMut(&T) -> o::Expression,
{
    if object.is_empty() {
        return None;
    }
    let entries = object
        .iter()
        .map(|(key, value)| o::LiteralMapEntry::property(key.clone(), mapper(value), true))
        .collect();
    Some(o::LiteralMapExpr::new(entries, None, None))
}

/// Compiles [`R3FactoryDeps`] into `'invalid'`, `null`, or `[...]` for `ɵɵngDeclareFactory`.
pub fn compile_dependencies(deps: &R3FactoryDeps) -> o::Expression {
    match deps {
        R3FactoryDeps::Invalid => o::literal("invalid"),
        R3FactoryDeps::None => o::NULL_EXPR,
        R3FactoryDeps::Valid(list) => o::literal_arr(
            list.iter()
                .map(|dep| o::Expression::LiteralMap(compile_dependency(dep)))
                .collect(),
        ),
    }
}

/// Compiles a single [`R3DependencyMetadata`] into its partial declaration [`o::LiteralMapExpr`].
pub fn compile_dependency(dep: &R3DependencyMetadata) -> o::LiteralMapExpr {
    let mut dep_meta = DefinitionMap::new();
    dep_meta.set("token", dep.token.clone());
    if dep.attribute_name_type.is_some() {
        dep_meta.set("attribute", Some(o::literal(true)));
    }
    if dep.host {
        dep_meta.set("host", Some(o::literal(true)));
    }
    if dep.optional {
        dep_meta.set("optional", Some(o::literal(true)));
    }
    if dep.self_ {
        dep_meta.set("self", Some(o::literal(true)));
    }
    if dep.skip_self {
        dep_meta.set("skipSelf", Some(o::literal(true)));
    }
    dep_meta.to_literal_map()
}
