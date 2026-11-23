//! Port of `@angular/compiler/src/output/map_util.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/output/map_util.ts`

use crate::output::output_ast::{Expression, LiteralMapEntry, LiteralMapExpr};

/// Single key-value entry used to construct a [`LiteralMapExpr`].
#[derive(Debug, Clone, PartialEq)]
pub struct MapEntry {
    pub key: String,
    pub quoted: bool,
    pub value: Expression,
}

/// Sequence of [`MapEntry`] items.
pub type MapLiteral = Vec<MapEntry>;

/// Creates a [`MapEntry`].
pub fn map_entry(key: impl Into<String>, value: Expression, quoted: bool) -> MapEntry {
    MapEntry {
        key: key.into(),
        quoted,
        value,
    }
}

/// Converts an ordered sequence of `(key, value)` pairs into a [`LiteralMapExpr`] expression.
pub fn map_literal<K, I>(obj: I, quoted: bool) -> Expression
where
    K: Into<String>,
    I: IntoIterator<Item = (K, Expression)>,
{
    let entries = obj
        .into_iter()
        .map(|(key, value)| LiteralMapEntry::property(key, value, quoted))
        .collect();
    Expression::LiteralMap(LiteralMapExpr::new(entries, None, None))
}

/// Converts [`MapEntry`] items directly into a [`LiteralMapExpr`] expression.
pub fn map_literal_from_entries(entries: impl IntoIterator<Item = MapEntry>) -> Expression {
    let ast_entries = entries
        .into_iter()
        .map(|entry| LiteralMapEntry::property(entry.key, entry.value, entry.quoted))
        .collect();
    Expression::LiteralMap(LiteralMapExpr::new(ast_entries, None, None))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::output_ast::{literal, literal_map};

    #[test]
    fn builds_map_literal_from_pairs_and_entries() {
        let m1 = map_literal([("a", literal(1)), ("b", literal("two"))], false);
        let m2 = literal_map(vec![
            ("a".to_string(), literal(1), false),
            ("b".to_string(), literal("two"), false),
        ]);
        assert!(m1.is_equivalent(&m2));

        let m3 = map_literal_from_entries([
            map_entry("a", literal(1), true),
            map_entry("b", literal("two"), false),
        ]);
        assert!(m3.is_equivalent(&m2));
    }
}
