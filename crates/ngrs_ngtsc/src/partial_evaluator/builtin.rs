//! Built-in statically evaluable methods (`Array.prototype.slice`, `Array.prototype.concat`,
//! `String.prototype.concat`) and Angular `$localize` / `forwardRef` helpers.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/partial_evaluator/src/builtin.ts` plus Angular's
//! `forwardRef` and `$localize` static evaluation support.

use tsrs_ast::{Kind, Node};
use tsrs_core::P;

use super::dynamic::DynamicValue;
use super::interface::ForeignFunctionResolver;
use super::result::{
    KnownFn, KnownFnKind, ResolvedValue, ResolvedValueArray, js_primitive_to_string,
};
use crate::imports::Reference;
use crate::reflection::ReflectionHost;

/// Built-in implementation of `Array.prototype.slice` bound to `lhs`.
///
/// Mirrors `ArraySliceBuiltinFn` in `@angular/compiler-cli/src/ngtsc/partial_evaluator/src/builtin.ts`.
#[derive(Debug, Clone, PartialEq)]
pub struct ArraySliceBuiltinFn {
    lhs: ResolvedValueArray,
}

impl ArraySliceBuiltinFn {
    /// Creates a new [`ArraySliceBuiltinFn`] bound to `lhs`.
    pub fn new(lhs: ResolvedValueArray) -> Self {
        Self { lhs }
    }

    /// Returns the receiver array bound to this `slice` method.
    #[inline]
    pub fn lhs(&self) -> &[ResolvedValue] {
        &self.lhs
    }

    /// Statically evaluates `lhs.slice(...)`.
    pub fn evaluate(&self, node: P<Node>, args: &[ResolvedValue]) -> ResolvedValue {
        if args.is_empty() {
            return ResolvedValue::Array(self.lhs.clone());
        }
        if args.len() > 2 {
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(node)));
        }

        let len = self.lhs.len() as isize;
        let start = match &args[0] {
            ResolvedValue::Undefined => 0,
            ResolvedValue::Number(n) if n.is_finite() => normalize_slice_index(*n as isize, len),
            _ => return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(node))),
        };
        let end = if args.len() == 2 {
            match &args[1] {
                ResolvedValue::Undefined => len as usize,
                ResolvedValue::Number(n) if n.is_finite() => {
                    normalize_slice_index(*n as isize, len)
                }
                _ => return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(node))),
            }
        } else {
            len as usize
        };

        if start >= end {
            ResolvedValue::Array(Vec::new())
        } else {
            ResolvedValue::Array(self.lhs[start..end].to_vec())
        }
    }
}

fn normalize_slice_index(idx: isize, len: isize) -> usize {
    let resolved = if idx < 0 {
        (len + idx).max(0)
    } else {
        idx.min(len)
    };
    resolved as usize
}

impl KnownFn for ArraySliceBuiltinFn {
    fn evaluate(&self, node: P<Node>, args: &[ResolvedValue]) -> ResolvedValue {
        Self::evaluate(self, node, args)
    }
}

impl From<ArraySliceBuiltinFn> for KnownFnKind {
    fn from(value: ArraySliceBuiltinFn) -> Self {
        Self::ArraySlice(value)
    }
}

impl From<ArraySliceBuiltinFn> for ResolvedValue {
    fn from(value: ArraySliceBuiltinFn) -> Self {
        Self::KnownFn(KnownFnKind::ArraySlice(value))
    }
}

/// Built-in implementation of `Array.prototype.concat` bound to `lhs`.
///
/// Mirrors `ArrayConcatBuiltinFn` in `@angular/compiler-cli/src/ngtsc/partial_evaluator/src/builtin.ts`.
#[derive(Debug, Clone, PartialEq)]
pub struct ArrayConcatBuiltinFn {
    lhs: ResolvedValueArray,
}

impl ArrayConcatBuiltinFn {
    /// Creates a new [`ArrayConcatBuiltinFn`] bound to `lhs`.
    pub fn new(lhs: ResolvedValueArray) -> Self {
        Self { lhs }
    }

    /// Returns the receiver array bound to this `concat` method.
    #[inline]
    pub fn lhs(&self) -> &[ResolvedValue] {
        &self.lhs
    }

    /// Statically evaluates `lhs.concat(...args)`.
    pub fn evaluate(&self, node: P<Node>, args: &[ResolvedValue]) -> ResolvedValue {
        let mut result = self.lhs.clone();
        for arg in args {
            match arg {
                ResolvedValue::Dynamic(dyn_val) => {
                    result.push(ResolvedValue::Dynamic(Box::new(
                        DynamicValue::from_dynamic_input(node, (**dyn_val).clone()),
                    )));
                }
                ResolvedValue::Array(arr) => {
                    result.extend(arr.iter().cloned());
                }
                other => {
                    result.push(other.clone());
                }
            }
        }
        ResolvedValue::Array(result)
    }
}

impl KnownFn for ArrayConcatBuiltinFn {
    fn evaluate(&self, node: P<Node>, args: &[ResolvedValue]) -> ResolvedValue {
        Self::evaluate(self, node, args)
    }
}

impl From<ArrayConcatBuiltinFn> for KnownFnKind {
    fn from(value: ArrayConcatBuiltinFn) -> Self {
        Self::ArrayConcat(value)
    }
}

impl From<ArrayConcatBuiltinFn> for ResolvedValue {
    fn from(value: ArrayConcatBuiltinFn) -> Self {
        Self::KnownFn(KnownFnKind::ArrayConcat(value))
    }
}

/// Built-in implementation of `String.prototype.concat` bound to `lhs`.
///
/// Mirrors `StringConcatBuiltinFn` in `@angular/compiler-cli/src/ngtsc/partial_evaluator/src/builtin.ts`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StringConcatBuiltinFn {
    lhs: String,
}

impl StringConcatBuiltinFn {
    /// Creates a new [`StringConcatBuiltinFn`] bound to `lhs`.
    pub fn new(lhs: impl Into<String>) -> Self {
        Self { lhs: lhs.into() }
    }

    /// Returns the receiver string bound to this `concat` method.
    #[inline]
    pub fn lhs(&self) -> &str {
        &self.lhs
    }

    /// Statically evaluates `lhs.concat(...args)`.
    pub fn evaluate(&self, node: P<Node>, args: &[ResolvedValue]) -> ResolvedValue {
        let mut result = self.lhs.clone();
        for arg in args {
            if let Some(piece) = js_primitive_to_string(arg) {
                result.push_str(&piece);
            } else {
                return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(node)));
            }
        }
        ResolvedValue::String(result)
    }
}

impl KnownFn for StringConcatBuiltinFn {
    fn evaluate(&self, node: P<Node>, args: &[ResolvedValue]) -> ResolvedValue {
        Self::evaluate(self, node, args)
    }
}

impl From<StringConcatBuiltinFn> for KnownFnKind {
    fn from(value: StringConcatBuiltinFn) -> Self {
        Self::StringConcat(value)
    }
}

impl From<StringConcatBuiltinFn> for ResolvedValue {
    fn from(value: StringConcatBuiltinFn) -> Self {
        Self::KnownFn(KnownFnKind::StringConcat(value))
    }
}

/// Built-in evaluator for downleveled `$localize(messageParts, ...substitutions)` calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LocalizeBuiltinFn;

impl LocalizeBuiltinFn {
    pub const fn new() -> Self {
        Self
    }

    /// Evaluates `$localize(parts, ...expressions)` when `parts` is a static string array and
    /// all substitutions are primitive values.
    pub fn evaluate(&self, node: P<Node>, args: &[ResolvedValue]) -> ResolvedValue {
        let Some((ResolvedValue::Array(parts), substitutions)) = args.split_first() else {
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(node)));
        };
        if parts.is_empty() || parts.len() != substitutions.len() + 1 {
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(node)));
        }

        let Some(head_raw) = parts[0].as_string() else {
            return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(node)));
        };
        let mut out = strip_localize_head_block(head_raw);

        for (sub, tail_part) in substitutions.iter().zip(&parts[1..]) {
            if let ResolvedValue::Dynamic(d) = sub {
                return ResolvedValue::Dynamic(Box::new(DynamicValue::from_dynamic_input(
                    node,
                    (**d).clone(),
                )));
            }
            let Some(sub_str) = js_primitive_to_string(sub) else {
                return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(node)));
            };
            let Some(tail_str) = tail_part.as_string() else {
                return ResolvedValue::Dynamic(Box::new(DynamicValue::from_unknown(node)));
            };
            out.push_str(&sub_str);
            out.push_str(&strip_localize_part_block(tail_str));
        }

        ResolvedValue::String(out)
    }
}

impl KnownFn for LocalizeBuiltinFn {
    fn evaluate(&self, node: P<Node>, args: &[ResolvedValue]) -> ResolvedValue {
        Self::evaluate(self, node, args)
    }
}

/// Strips an optional leading `:meaning|description@@id:` metadata block from the head chunk of
/// a `$localize` template literal.
pub fn strip_localize_head_block(head: &str) -> String {
    strip_leading_colon_block(head)
}

/// Strips an optional leading `:PLACEHOLDER_NAME:` metadata block from a middle/tail chunk of
/// a `$localize` template literal.
pub fn strip_localize_part_block(part: &str) -> String {
    strip_leading_colon_block(part)
}

fn strip_leading_colon_block(text: &str) -> String {
    if let Some(escaped) = text.strip_prefix("\\:") {
        return format!(":{escaped}");
    }
    let Some(rest) = text.strip_prefix(':') else {
        return text.to_owned();
    };
    let bytes = rest.as_bytes();
    let mut idx = 0;
    while idx < bytes.len() {
        if bytes[idx] == b'\\' {
            idx += 2;
            continue;
        }
        if bytes[idx] == b':' {
            return rest[idx + 1..].to_owned();
        }
        idx += 1;
    }
    text.to_owned()
}

/// Unwraps outer parentheses, `as`, `satisfies`, type-assertion, and non-null expressions from `node`.
pub fn unwrap_expression(mut node: P<Node>) -> P<Node> {
    loop {
        match node.kind() {
            Kind::ParenthesizedExpression => {
                node = node.as_parenthesized_expression().expression();
            }
            Kind::AsExpression => {
                node = node.as_as_expression().expression();
            }
            Kind::SatisfiesExpression => {
                node = node.as_satisfies_expression().expression();
            }
            Kind::NonNullExpression => {
                node = node.as_non_null_expression().expression();
            }
            Kind::TypeAssertionExpression => {
                node = node.as_type_assertion().expression();
            }
            _ => return node,
        }
    }
}

/// Extracts the returned expression from a `forwardRef` callback (`() => Expr`,
/// `() => { return Expr; }`, or `function () { return Expr; }`).
pub fn expand_forward_ref(arg: P<Node>) -> Option<P<Node>> {
    let arg = unwrap_expression(arg);
    if !tsrs_ast::is_arrow_function(arg) && !tsrs_ast::is_function_expression(arg) {
        return None;
    }
    let body = arg.body()?;
    if tsrs_ast::is_block(body) {
        let stmts = body.as_block().statements().nodes();
        if stmts.len() != 1 || !tsrs_ast::is_return_statement(stmts[0]) {
            return None;
        }
        stmts[0].as_return_statement().expression()
    } else {
        Some(body)
    }
}

/// If `node` is an `@angular/core` `forwardRef(() => T)` call expression, returns the unwrapped
/// target expression `T`.
///
/// Mirrors `tryUnwrapForwardRef` in `@angular/compiler-cli/src/ngtsc/annotations/common/src/util.ts`.
pub fn try_unwrap_forward_ref(node: P<Node>, reflector: &dyn ReflectionHost) -> Option<P<Node>> {
    let node = unwrap_expression(node);
    if !tsrs_ast::is_call_expression(node) {
        return None;
    }
    let call = node.as_call_expression();
    let args = call.arguments().nodes();
    if args.len() != 1 {
        return None;
    }
    let callee = unwrap_expression(call.expression());
    let fn_id = if tsrs_ast::is_property_access_expression(callee) {
        callee.as_property_access_expression().name()
    } else {
        callee
    };
    if !tsrs_ast::is_identifier(fn_id) {
        return None;
    }
    let expr = expand_forward_ref(args[0])?;
    let imp = reflector.get_import_of_identifier(fn_id)?;
    (imp.from == "@angular/core" && imp.name == "forwardRef").then_some(expr)
}

/// Checks whether `fn_ref` points to Angular's `forwardRef` declaration (imported from
/// `@angular/core`, inside `is_core`, or an ambient `forwardRef` declaration).
pub(crate) fn is_angular_forward_ref_reference(fn_ref: &Reference, is_core: bool) -> bool {
    let name = fn_ref.debug_name();
    let matches_name = matches!(name, Some("forwardRef" | "ɵforwardRef"));
    if !matches_name {
        return false;
    }
    if is_core {
        return true;
    }
    match fn_ref.owned_by_module_guess() {
        Some("@angular/core") => true,
        None => fn_ref.is_ambient || crate::util::typescript::is_from_dts_file(fn_ref.node),
        Some(_) => false,
    }
}

/// [`ForeignFunctionResolver`] that unwraps Angular `forwardRef(() => T)` calls.
///
/// Mirrors `createForwardRefResolver` in `@angular/compiler-cli/src/ngtsc/annotations/common/src/util.ts`.
#[derive(Debug, Clone, Copy)]
pub struct ForwardRefResolver {
    is_core: bool,
}

impl ForwardRefResolver {
    /// Creates a new [`ForwardRefResolver`].
    pub const fn new(is_core: bool) -> Self {
        Self { is_core }
    }
}

impl ForeignFunctionResolver for ForwardRefResolver {
    fn resolve(
        &self,
        fn_ref: &Reference,
        call_expr: P<Node>,
        resolve_expr: &mut dyn FnMut(P<Node>) -> ResolvedValue,
        unresolvable: DynamicValue,
    ) -> ResolvedValue {
        if !tsrs_ast::is_call_expression(call_expr) {
            return ResolvedValue::Dynamic(Box::new(unresolvable));
        }
        let args = call_expr.as_call_expression().arguments().nodes();
        if !is_angular_forward_ref_reference(fn_ref, self.is_core) || args.len() != 1 {
            return ResolvedValue::Dynamic(Box::new(unresolvable));
        }
        match expand_forward_ref(args[0]) {
            Some(expanded) => resolve_expr(expanded),
            None => ResolvedValue::Dynamic(Box::new(unresolvable)),
        }
    }
}

/// Convenience helper returning a [`ForwardRefResolver`], matching Angular's `createForwardRefResolver`.
#[inline]
pub const fn create_forward_ref_resolver(is_core: bool) -> ForwardRefResolver {
    ForwardRefResolver::new(is_core)
}

/// Chains multiple [`ForeignFunctionResolver`]s in order, returning the first resolution that does
/// not fall back to `unresolvable`.
pub struct CombinedForeignFunctionResolver<'a> {
    resolvers: Vec<&'a dyn ForeignFunctionResolver>,
}

impl<'a> CombinedForeignFunctionResolver<'a> {
    pub fn new(resolvers: Vec<&'a dyn ForeignFunctionResolver>) -> Self {
        Self { resolvers }
    }
}

impl ForeignFunctionResolver for CombinedForeignFunctionResolver<'_> {
    fn resolve(
        &self,
        fn_ref: &Reference,
        call_expr: P<Node>,
        resolve_expr: &mut dyn FnMut(P<Node>) -> ResolvedValue,
        unresolvable: DynamicValue,
    ) -> ResolvedValue {
        for resolver in &self.resolvers {
            let resolved = resolver.resolve(fn_ref, call_expr, resolve_expr, unresolvable.clone());
            let is_unresolvable =
                matches!(&resolved, ResolvedValue::Dynamic(d) if **d == unresolvable);
            if !is_unresolvable {
                return resolved;
            }
        }
        ResolvedValue::Dynamic(Box::new(unresolvable))
    }
}

/// Combines multiple [`ForeignFunctionResolver`] references into one [`CombinedForeignFunctionResolver`].
#[inline]
pub fn combine_resolvers(
    resolvers: Vec<&dyn ForeignFunctionResolver>,
) -> CombinedForeignFunctionResolver<'_> {
    CombinedForeignFunctionResolver::new(resolvers)
}
