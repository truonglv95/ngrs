//! Reflection utility predicates and formatting helpers.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/reflection/src/util.ts`.

use tsrs_ast::Node;
use tsrs_core::P;

use crate::reflection::host::ClassMemberAccessLevel;

/// Returns `true` if `node` is a `ClassDeclaration` with an `Identifier` name.
#[inline]
pub fn is_named_class_declaration(node: P<Node>) -> bool {
    tsrs_ast::is_class_declaration(node) && node.name().is_some_and(tsrs_ast::is_identifier)
}

/// Returns `true` if `node` is a `FunctionDeclaration` with an `Identifier` name.
#[inline]
pub fn is_named_function_declaration(node: P<Node>) -> bool {
    tsrs_ast::is_function_declaration(node) && node.name().is_some_and(tsrs_ast::is_identifier)
}

/// Returns `true` if `node` is a `VariableDeclaration` with an `Identifier` name.
#[inline]
pub fn is_named_variable_declaration(node: P<Node>) -> bool {
    tsrs_ast::is_variable_declaration(node) && node.name().is_some_and(tsrs_ast::is_identifier)
}

/// Converts a [`ClassMemberAccessLevel`] into a human-readable string for diagnostics.
#[inline]
pub fn class_member_access_level_to_string(level: ClassMemberAccessLevel) -> &'static str {
    match level {
        ClassMemberAccessLevel::EcmaScriptPrivate => "ES private",
        ClassMemberAccessLevel::Private => "private",
        ClassMemberAccessLevel::Protected => "protected",
        ClassMemberAccessLevel::PublicReadonly => "public readonly",
        ClassMemberAccessLevel::PublicWritable => "public",
    }
}
