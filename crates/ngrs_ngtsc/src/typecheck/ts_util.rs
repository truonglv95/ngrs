//! TypeScript AST and `tsrs_checker` symbol helpers used across TCB symbol resolution.
//!
//! Port of:
//! - `@angular/compiler-cli/src/ngtsc/typecheck/src/ts_util.ts`
//! - `@angular/compiler-cli/src/ngtsc/typecheck/src/symbol_util.ts`

use rustc_hash::FxHashSet;
use tsrs_ast::{
    Node, Symbol as TsSymbol, SymbolFlags, get_source_file_of_node, is_class_declaration,
    is_element_access_expression, is_identifier, is_interface_declaration,
    is_property_access_expression, is_type_alias_declaration, is_type_node,
    is_variable_declaration,
};
use tsrs_checker::{Checker, TypeFlags};
use tsrs_core::P;

use super::api::{Symbol, SymbolKind, TcbLocation, TemplateTypeChecker};
use super::comments::{ExpressionIdentifier, has_expression_identifier};

/// Returns `true` if `node` is a `PropertyAccessExpression` (`a.b`) or `ElementAccessExpression` (`a[b]`).
#[inline]
pub fn is_access_expression(node: P<Node>) -> bool {
    is_property_access_expression(node) || is_element_access_expression(node)
}

/// Returns `true` if `node` represents a directive declaration in a TCB:
/// - `var _t1: TestDir /*T:DIR:0*/ = null! as TestDir;`
/// - `var _t1 /*T:DIR:0*/ = _ctor1({});`
pub fn is_directive_declaration(node: P<Node>) -> bool {
    let Some(sf) = get_source_file_of_node(node) else {
        return false;
    };
    let Some(parent) = node.parent() else {
        return false;
    };
    (is_type_node(node) || is_identifier(node))
        && is_variable_declaration(parent)
        && (has_expression_identifier(sf, node, ExpressionIdentifier::Directive)
            || has_expression_identifier(sf, node, ExpressionIdentifier::HostDirective))
}

/// Returns `true` if `last_symbol` is an import/re-export alias of `first_symbol`.
pub fn is_symbol_alias_of(
    first_symbol: P<TsSymbol>,
    last_symbol: P<TsSymbol>,
    checker: &mut Checker,
) -> bool {
    let mut current_symbol = Some(last_symbol);
    let mut seen = FxHashSet::default();

    while let Some(curr) = current_symbol {
        if curr == first_symbol {
            break;
        }
        if !curr.flags().intersects(SymbolFlags::Alias) {
            break;
        }
        if !seen.insert(curr) {
            break;
        }
        current_symbol = checker.get_immediate_aliased_symbol_exported(curr);
        if current_symbol == Some(first_symbol) {
            return true;
        }
    }

    false
}

/// Returns `true` if `node` is a `ClassDeclaration` or the name `Identifier` of a `ClassDeclaration`.
#[inline]
pub fn is_class_declaration_or_name(node: P<Node>) -> bool {
    is_class_declaration(node)
        || (is_identifier(node) && node.parent().is_some_and(is_class_declaration))
}

const SIGNAL_TYPE_NAMES: &[&str] = &[
    "WritableSignal",
    "Signal",
    "InputSignal",
    "InputSignalWithTransform",
    "ModelSignal",
];

/// Returns `true` if `symbol` resolves to an Angular Signal type (`Signal`, `WritableSignal`,
/// `InputSignal`, `InputSignalWithTransform`, or `ModelSignal`) from `@angular/core`.
///
/// Mirrors `isSignalReference` in `@angular/compiler-cli/src/ngtsc/typecheck/src/symbol_util.ts`.
pub fn is_signal_reference(symbol: &Symbol, type_checker: &mut dyn TemplateTypeChecker) -> bool {
    if !matches!(
        symbol.kind(),
        SymbolKind::Expression | SymbolKind::Variable | SymbolKind::LetDeclaration
    ) {
        return false;
    }

    let location: Option<&TcbLocation> = match symbol {
        Symbol::Expression(s) => Some(&s.tcb_location),
        Symbol::Variable(s) => Some(&s.local_var_location),
        Symbol::LetDeclaration(s) => Some(&s.local_var_location),
        _ => None,
    };
    let Some(location) = location else {
        return false;
    };

    let Some(ts_type) = type_checker.get_type_at_tcb_location(location) else {
        return false;
    };

    if ts_type.symbol().is_some_and(is_signal_ts_symbol) {
        return true;
    }
    if ts_type
        .alias()
        .and_then(|a| a.symbol())
        .is_some_and(is_signal_ts_symbol)
    {
        return true;
    }

    let non_signal_primitive_flags = TypeFlags::Intrinsic
        | TypeFlags::PossiblyFalsy
        | TypeFlags::Enum
        | TypeFlags::UniqueESSymbol
        | TypeFlags::StringLike;
    if !ts_type.flags().intersects(TypeFlags::Union | TypeFlags::Intersection)
        && ts_type.flags().intersects(non_signal_primitive_flags)
    {
        return false;
    }

    // Also recognize callable Signal types carrying a `[SIGNAL]` / `ɵSIGNAL` /
    // `ɵINPUT_SIGNAL_BRAND_WRITE_TYPE` brand property (e.g. intersection types or custom stubs).
    let program = type_checker.get_type_check_program();
    let ctx = tsrs_compiler::Context::default();
    let mut checker = if let Some(prog_sf) = program
        .get_source_file(location.tcb_path.as_str())
        .and_then(|sf| program.get_source_file_by_path(sf.path()))
    {
        program.get_type_checker_for_file(&ctx, prog_sf)
    } else {
        program.get_type_checker(&ctx)
    };
    let call_sigs = checker.get_signatures_of_type_exported(ts_type, tsrs_checker::SignatureKind::Call);
    if !call_sigs.is_empty() {
        let props = checker.get_properties_of_type(ts_type);
        if props.iter().copied().any(|prop| {
            let name = prop.name();
            name == "SIGNAL"
                || name == "ɵSIGNAL"
                || name == "ɵINPUT_SIGNAL_BRAND_WRITE_TYPE"
                || name.contains("__@SIGNAL")
                || name.contains("ɵINPUT_SIGNAL_BRAND")
        }) {
            return true;
        }
    }

    false
}

fn is_signal_ts_symbol(symbol: P<TsSymbol>) -> bool {
    symbol.declarations().iter().copied().any(|decl| {
        if !is_interface_declaration(decl) && !is_type_alias_declaration(decl) {
            return false;
        }
        let Some(name_node) = decl.name() else {
            return false;
        };
        if !SIGNAL_TYPE_NAMES.contains(&name_node.text()) {
            return false;
        }
        let Some(sf) = get_source_file_of_node(decl) else {
            return false;
        };
        let file_name = sf.file_name();
        file_name.contains("@angular/core")
            || file_name.contains("angular2/rc/packages/core")
            || file_name.contains("bin/packages/core")
            || file_name.contains("packages/core")
    })
}
