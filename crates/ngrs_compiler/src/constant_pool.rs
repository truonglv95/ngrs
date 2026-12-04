//! Port of `@angular/compiler/src/constant_pool.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/constant_pool.ts`

use indexmap::IndexMap;
use rustc_hash::FxHashMap;

use crate::output::output_ast::{
    DYNAMIC_TYPE, DeclareVarStmt, Expression, FixupExpr, FunctionExpr, INFERRED_TYPE,
    LiteralMapEntry, LiteralValue, ReadVarExpr, ReturnStmt, Statement, StmtModifier, variable,
};
use crate::util::ParseSourceSpan;

pub const CONSTANT_PREFIX: &str = "_c";

/// Minimum UTF-16 length at which string literals are eligible for pooling in [`ConstantPool`].
pub const POOL_INCLUSION_LENGTH_THRESHOLD_FOR_STRINGS: usize = 50;

/// Type alias matching Angular TypeScript's `FixupExpression` name.
pub type FixupExpression = FixupExpr;

/// Produces a deterministic structural key for an [`Expression`] to deduplicate constants.
pub trait ExpressionKeyFn {
    fn key_of(&self, expr: &Expression) -> String;
}

/// Strategy for generating shared constant declarations (e.g. Ivy pure function or definition
/// constants).
pub trait SharedConstantDefinition: ExpressionKeyFn {
    fn to_shared_constant_declaration(&self, decl_name: &str, key_expr: &Expression) -> Statement;
}

/// Default structural key generator used by [`ConstantPool::get_const_literal`].
#[derive(Debug, Clone, Copy, Default)]
pub struct GenericKeyFn;

impl GenericKeyFn {
    pub const INSTANCE: Self = Self;
}

impl ExpressionKeyFn for GenericKeyFn {
    fn key_of(&self, expr: &Expression) -> String {
        match expr {
            Expression::Fixup(fixup) => self.key_of(&fixup.original()),
            Expression::Literal(lit) => match &lit.value {
                LiteralValue::String(s) => {
                    let utf16_len = s.encode_utf16().count();
                    format!("\"{utf16_len}:{s}\"")
                }
                other => other.to_string(),
            },
            Expression::RegularExpressionLiteral(re) => {
                format!("/{}/{}", re.body, re.flags.as_deref().unwrap_or(""))
            }
            Expression::LiteralArray(arr) => {
                let entries: Vec<String> = arr.entries.iter().map(|e| self.key_of(e)).collect();
                format!("[{}]", entries.join(","))
            }
            Expression::LiteralMap(map) => {
                let entries: Vec<String> = map
                    .entries
                    .iter()
                    .map(|entry| match entry {
                        LiteralMapEntry::Spread(spread) => {
                            format!("...{}", self.key_of(&spread.expression))
                        }
                        LiteralMapEntry::Property(prop) => {
                            let key = if prop.quoted {
                                let utf16_len = prop.key.encode_utf16().count();
                                format!("\"{utf16_len}:{}\"", prop.key)
                            } else {
                                prop.key.clone()
                            };
                            format!("{key}:{}", self.key_of(&prop.value))
                        }
                    })
                    .collect();
                format!("{{{}}}", entries.join(","))
            }
            Expression::External(ext) => {
                let module_name = ext.value.module_name.as_deref().unwrap_or("null");
                let name = ext.value.name.as_deref().unwrap_or("null");
                format!("import(\"{module_name}\", {name})")
            }
            Expression::ReadVar(var) => format!("read({})", var.name),
            Expression::Typeof(t) => format!("typeof({})", self.key_of(&t.expr)),
            Expression::Void(v) => format!("void({})", self.key_of(&v.expr)),
            Expression::SpreadElement(s) => format!("...{}", self.key_of(&s.expression)),
            Expression::InvokeFunction(call) => {
                let args: Vec<String> = call.args.iter().map(|a| self.key_of(a)).collect();
                let pure_tag = if call.pure { ":pure" } else { "" };
                let opt_tag = if call.is_optional { "?" } else { "" };
                format!(
                    "call({}{pure_tag}{opt_tag},[{}])",
                    self.key_of(&call.fn_expr),
                    args.join(",")
                )
            }
            Expression::Instantiate(inst) => {
                let args: Vec<String> = inst.args.iter().map(|a| self.key_of(a)).collect();
                format!(
                    "new({},[{}])",
                    self.key_of(&inst.class_expr),
                    args.join(",")
                )
            }
            Expression::ReadProp(prop) => {
                let opt = if prop.is_optional { "?." } else { "." };
                format!("prop({}{opt}{})", self.key_of(&prop.receiver), prop.name)
            }
            Expression::ReadKey(key) => {
                let opt = if key.is_optional { "?." } else { "" };
                format!(
                    "key({}{opt}[{}])",
                    self.key_of(&key.receiver),
                    self.key_of(&key.index)
                )
            }
            Expression::UnaryOperator(u) => format!(
                "unary({},{},{})",
                u.operator.as_str(),
                u.is_prefix,
                self.key_of(&u.expr)
            ),
            Expression::BinaryOperator(b) => format!(
                "binary({},{},{})",
                b.operator.as_str(),
                self.key_of(&b.lhs),
                self.key_of(&b.rhs)
            ),
            Expression::Not(n) => format!("not({})", self.key_of(&n.condition)),
            Expression::Conditional(c) => {
                let fc = c
                    .false_case
                    .as_deref()
                    .map_or_else(|| "null".to_string(), |e| self.key_of(e));
                format!(
                    "cond({},{},{fc})",
                    self.key_of(&c.condition),
                    self.key_of(&c.true_case)
                )
            }
            Expression::Parenthesized(p) => format!("paren({})", self.key_of(&p.expr)),
            other => panic!(
                "GenericKeyFn does not handle expressions of type {:?}",
                std::mem::discriminant(other)
            ),
        }
    }
}

fn is_long_string_literal(expr: &Expression) -> bool {
    matches!(
        expr,
        Expression::Literal(lit)
            if matches!(
                &lit.value,
                LiteralValue::String(s)
                    if s.encode_utf16().count() >= POOL_INCLUSION_LENGTH_THRESHOLD_FOR_STRINGS
            )
    )
}

/// Constant pool that deduplicates constant arrays, maps, long string literals, shared definitions,
/// and helper functions across an output module.
#[derive(Debug, Default)]
pub struct ConstantPool {
    pub statements: Vec<Statement>,
    literals: IndexMap<String, FixupExpr>,
    shared_constants: IndexMap<String, Expression>,
    shared_fn_buckets: FxHashMap<(bool, usize, u64), Vec<usize>>,
    claimed_names: FxHashMap<String, usize>,
    is_closure_compiler_enabled: bool,
}

impl ConstantPool {
    pub fn new(is_closure_compiler_enabled: bool) -> Self {
        Self {
            statements: Vec::new(),
            literals: IndexMap::new(),
            shared_constants: IndexMap::new(),
            shared_fn_buckets: FxHashMap::default(),
            claimed_names: FxHashMap::default(),
            is_closure_compiler_enabled,
        }
    }

    /// Pools a constant literal or pure expression.
    ///
    /// - Simple primitives (other than strings with length >= 50) and existing [`FixupExpr`]s are
    ///   returned unchanged.
    /// - On the first occurrence (unless `force_shared` is `true`), returns a [`FixupExpr`] that
    ///   emits inline.
    /// - On the second occurrence (or immediately if `force_shared` is `true`), declares a
    ///   module-level constant `_cN` in `self.statements` and promotes all existing and future
    ///   [`FixupExpr`] handles for that key to `_cN`.
    pub fn get_const_literal(&mut self, literal: Expression, force_shared: bool) -> Expression {
        if (matches!(&literal, Expression::Literal(_)) && !is_long_string_literal(&literal))
            || matches!(&literal, Expression::Fixup(_))
        {
            return literal;
        }

        let key = GenericKeyFn::INSTANCE.key_of(&literal);
        let (fixup, new_value) = if let Some(existing) = self.literals.get(&key) {
            (existing.clone(), false)
        } else {
            let created = FixupExpr::new(literal.clone());
            self.literals.insert(key, created.clone());
            (created, true)
        };

        if (!new_value && !fixup.is_shared()) || (new_value && force_shared) {
            let name = self.fresh_name();
            let (value, usage) =
                if self.is_closure_compiler_enabled && is_long_string_literal(&literal) {
                    let fn_val = Expression::Function(FunctionExpr::new(
                        Vec::new(),
                        vec![Statement::Return(ReturnStmt::new(
                            literal,
                            None,
                            Vec::new(),
                        ))],
                        Some(DYNAMIC_TYPE),
                        None,
                        None,
                        Vec::new(),
                    ));
                    let call_usage = variable(&name).call_fn(Vec::new());
                    (fn_val, call_usage)
                } else {
                    (literal, variable(&name))
                };

            let decl = self.get_variable_declaration(&name, value, None);
            self.statements.push(Statement::DeclareVar(decl));
            fixup.fixup(usage);
        }

        Expression::Fixup(fixup)
    }

    /// Deduplicates a shared constant produced by `def`.
    pub fn get_shared_constant<D: SharedConstantDefinition + ?Sized>(
        &mut self,
        def: &D,
        expr: &Expression,
    ) -> Expression {
        let key = def.key_of(expr);
        if let Some(existing) = self.shared_constants.get(&key) {
            return existing.clone();
        }
        let id = self.fresh_name();
        let var = variable(&id);
        self.shared_constants.insert(key, var.clone());
        self.statements
            .push(def.to_shared_constant_declaration(&id, expr));
        var
    }

    /// Returns a reference to a shared helper function (`FunctionExpr` or `ArrowFunctionExpr`),
    /// reusing any equivalent declaration already in `self.statements`.
    pub fn get_shared_function_reference(
        &mut self,
        fn_expr: Expression,
        prefix: &str,
        use_unique_name: bool,
    ) -> ReadVarExpr {
        use std::hash::{Hash as _, Hasher as _};
        let is_arrow = matches!(&fn_expr, Expression::ArrowFunction(_));
        let (param_count, sig_hash) = match &fn_expr {
            Expression::ArrowFunction(a) => {
                let mut h = rustc_hash::FxHasher::default();
                for p in &a.params {
                    p.name.hash(&mut h);
                }
                match &a.body {
                    crate::output::output_ast::ArrowFunctionBody::Expr(e) => {
                        0u8.hash(&mut h);
                        std::mem::discriminant(e.as_ref()).hash(&mut h);
                    }
                    crate::output::output_ast::ArrowFunctionBody::Statements(stmts) => {
                        1u8.hash(&mut h);
                        stmts.len().hash(&mut h);
                        for s in stmts.iter().take(4) {
                            std::mem::discriminant(s).hash(&mut h);
                        }
                    }
                }
                (a.params.len(), h.finish())
            }
            Expression::Function(f) => {
                let mut h = rustc_hash::FxHasher::default();
                for p in &f.params {
                    p.name.hash(&mut h);
                }
                f.statements.len().hash(&mut h);
                for s in f.statements.iter().take(4) {
                    std::mem::discriminant(s).hash(&mut h);
                }
                (f.params.len(), h.finish())
            }
            _ => (0, 0),
        };
        let bucket_key = (is_arrow, param_count, sig_hash);

        if let Some(indices) = self.shared_fn_buckets.get(&bucket_key) {
            for &idx in indices {
                let Some(current) = self.statements.get(idx) else {
                    continue;
                };
                if is_arrow
                    && let Statement::DeclareVar(decl) = current
                    && decl
                        .value
                        .as_ref()
                        .is_some_and(|v| v.is_equivalent(&fn_expr))
                {
                    return ReadVarExpr::new(&decl.name);
                }

                if !is_arrow
                    && let Statement::DeclareFunction(decl) = current
                    && let Expression::Function(f) = &fn_expr
                    && f.is_equivalent_to_stmt(decl)
                {
                    return ReadVarExpr::new(&decl.name);
                }
            }
        }

        let name = if use_unique_name {
            self.unique_name(prefix, true)
        } else {
            prefix.to_string()
        };

        let stmt = if let Expression::Function(f) = &fn_expr {
            Statement::DeclareFunction(f.to_decl_stmt(&name, StmtModifier::Final))
        } else {
            let span = fn_expr.source_span().cloned();
            Statement::DeclareVar(self.get_variable_declaration(&name, fn_expr, span))
        };
        let stmt_idx = self.statements.len();
        self.statements.push(stmt);
        self.shared_fn_buckets
            .entry(bucket_key)
            .or_default()
            .push(stmt_idx);
        ReadVarExpr::new(name)
    }

    /// Produces a unique variable/function name within this [`ConstantPool`].
    pub fn unique_name(&mut self, name: &str, always_include_suffix: bool) -> String {
        let count = self.claimed_names.get(name).copied().unwrap_or(0);
        let result = if count == 0 && !always_include_suffix {
            name.to_string()
        } else {
            format!("{name}{count}")
        };
        self.claimed_names.insert(name.to_string(), count + 1);
        result
    }

    fn fresh_name(&mut self) -> String {
        self.unique_name(CONSTANT_PREFIX, true)
    }

    fn get_variable_declaration(
        &self,
        name: &str,
        value: Expression,
        span: Option<ParseSourceSpan>,
    ) -> DeclareVarStmt {
        DeclareVarStmt::new(
            name,
            Some(value),
            Some(INFERRED_TYPE),
            if self.is_closure_compiler_enabled {
                StmtModifier::None
            } else {
                StmtModifier::Final
            },
            span,
            Vec::new(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::js_emitter::JsEmitter;
    use crate::output::output_ast::{
        FnParam, arrow_fn, fn_expr, literal, literal_arr, literal_map,
    };

    #[test]
    fn single_use_constant_stays_inline_and_second_use_promotes_both_to_c0() {
        let mut pool = ConstantPool::default();
        let emitter = JsEmitter::new();

        let arr1 = literal_arr(vec![literal(1), literal("two")]);
        let ref1 = pool.get_const_literal(arr1, false);

        // Used only once: no pooled statement yet, emits inline!
        assert!(pool.statements.is_empty());
        assert_eq!(emitter.emit_expression(&ref1), "[1, 'two']");

        // Used a second time with an equivalent array: promotes BOTH ref1 and ref2 to `_c0`!
        let arr2 = literal_arr(vec![literal(1), literal("two")]);
        let ref2 = pool.get_const_literal(arr2, false);

        assert_eq!(pool.statements.len(), 1);
        assert_eq!(emitter.emit_expression(&ref1), "_c0");
        assert_eq!(emitter.emit_expression(&ref2), "_c0");
        assert!(ref1.is_equivalent(&variable("_c0")));
        assert_eq!(
            emitter.emit_statements(&pool.statements),
            "const _c0 = [1, 'two'];"
        );

        // Third use reuses `_c0` without adding another statement
        let ref3 = pool.get_const_literal(literal_arr(vec![literal(1), literal("two")]), false);
        assert_eq!(pool.statements.len(), 1);
        assert_eq!(emitter.emit_expression(&ref3), "_c0");
    }

    #[test]
    fn deduplicates_literal_maps_and_respects_quoted_keys() {
        let mut pool = ConstantPool::default();
        let emitter = JsEmitter::new();

        let m1 = literal_map(vec![
            ("a".to_string(), literal(1), false),
            ("b".to_string(), literal(2), true),
        ]);
        let m2 = literal_map(vec![
            ("a".to_string(), literal(1), false),
            ("b".to_string(), literal(2), true),
        ]);
        // Unquoted `b` has a distinct key representation in GenericKeyFn
        let m_unquoted = literal_map(vec![
            ("a".to_string(), literal(1), false),
            ("b".to_string(), literal(2), false),
        ]);

        let r1 = pool.get_const_literal(m1, false);
        let r2 = pool.get_const_literal(m2, false);
        let r_unquoted = pool.get_const_literal(m_unquoted, false);

        assert_eq!(pool.statements.len(), 1);
        assert_eq!(emitter.emit_expression(&r1), "_c0");
        assert_eq!(emitter.emit_expression(&r2), "_c0");
        assert_eq!(emitter.emit_expression(&r_unquoted), "{a: 1, b: 2}");
        assert_eq!(
            emitter.emit_statements(&pool.statements),
            "const _c0 = {a: 1, 'b': 2};"
        );
    }

    #[test]
    fn pools_long_strings_only_above_threshold_and_supports_closure_mode() {
        let mut pool = ConstantPool::default();
        let emitter = JsEmitter::new();

        let short_str = "a".repeat(49);
        let s1 = pool.get_const_literal(literal(short_str.clone()), true);
        assert!(pool.statements.is_empty());
        assert_eq!(emitter.emit_expression(&s1), format!("'{short_str}'"));

        let long_str = "x".repeat(50);
        let l1 = pool.get_const_literal(literal(long_str.clone()), false);
        assert!(pool.statements.is_empty());
        let l2 = pool.get_const_literal(literal(long_str.clone()), false);
        assert_eq!(pool.statements.len(), 1);
        assert_eq!(emitter.emit_expression(&l1), "_c0");
        assert_eq!(emitter.emit_expression(&l2), "_c0");
        assert_eq!(
            emitter.emit_statements(&pool.statements),
            format!("const _c0 = '{long_str}';")
        );

        // Closure compiler mode wraps pooled long strings in a function and emits `_c0()` calls
        let mut closure_pool = ConstantPool::new(true);
        let cl1 = closure_pool.get_const_literal(literal(long_str.clone()), true);
        assert_eq!(emitter.emit_expression(&cl1), "_c0()");
        assert_eq!(
            emitter.emit_statements(&closure_pool.statements),
            format!("let _c0 = function() {{\n  return '{long_str}';\n}};")
        );
    }

    #[test]
    fn handles_nested_fixup_constants_pure_expressions_and_force_shared() {
        let mut pool = ConstantPool::default();
        let emitter = JsEmitter::new();

        let inner = pool.get_const_literal(literal_arr(vec![literal(10), literal(20)]), false);
        let outer1 = pool.get_const_literal(literal_arr(vec![inner.clone(), literal(30)]), false);
        let outer2 = pool.get_const_literal(
            literal_arr(vec![
                literal_arr(vec![literal(10), literal(20)]),
                literal(30),
            ]),
            false,
        );

        assert_eq!(emitter.emit_expression(&outer1), "_c0");
        assert_eq!(emitter.emit_expression(&outer2), "_c0");

        // Pure function call expression with force_shared = true
        let pure_call = variable("pureHelper").call_fn_with_options(
            vec![literal(1), literal(2)],
            None,
            true,
            Vec::new(),
        );
        let p_ref = pool.get_const_literal(pure_call, true);
        assert_eq!(emitter.emit_expression(&p_ref), "_c1");
        assert_eq!(
            emitter.emit_statements(&pool.statements),
            "const _c0 = [[10, 20], 30];\nconst _c1 = pureHelper(1,2);"
        );
    }

    #[test]
    fn shared_constants_functions_and_unique_names() {
        struct TestSharedDef;
        impl ExpressionKeyFn for TestSharedDef {
            fn key_of(&self, expr: &Expression) -> String {
                GenericKeyFn::INSTANCE.key_of(expr)
            }
        }
        impl SharedConstantDefinition for TestSharedDef {
            fn to_shared_constant_declaration(
                &self,
                decl_name: &str,
                key_expr: &Expression,
            ) -> Statement {
                Statement::DeclareVar(DeclareVarStmt::new(
                    decl_name,
                    Some(variable("makeDef").call_fn(vec![key_expr.clone()])),
                    None,
                    StmtModifier::Final,
                    None,
                    Vec::new(),
                ))
            }
        }

        let mut pool = ConstantPool::default();
        let emitter = JsEmitter::new();

        let c1 = pool.get_shared_constant(&TestSharedDef, &literal("item"));
        let c2 = pool.get_shared_constant(&TestSharedDef, &literal("item"));
        assert!(c1.is_equivalent(&c2));
        assert_eq!(emitter.emit_expression(&c1), "_c0");

        // Shared function declarations and arrow functions deduplicate by structural equivalence
        let f1 = fn_expr(
            vec![FnParam::new("ctx", None)],
            vec![Statement::Return(ReturnStmt::new(
                variable("ctx").prop("id"),
                None,
                Vec::new(),
            ))],
        );
        let f2 = fn_expr(
            vec![FnParam::new("ctx", None)],
            vec![Statement::Return(ReturnStmt::new(
                variable("ctx").prop("id"),
                None,
                Vec::new(),
            ))],
        );
        let f_ref1 = pool.get_shared_function_reference(f1, "_fn", true);
        let f_ref2 = pool.get_shared_function_reference(f2, "_fn", true);
        assert_eq!(f_ref1.name, "_fn0");
        assert_eq!(f_ref2.name, "_fn0");

        let arrow1 = arrow_fn(vec![FnParam::new("v", None)], variable("v"));
        let arrow2 = arrow_fn(vec![FnParam::new("v", None)], variable("v"));
        let a_ref1 = pool.get_shared_function_reference(arrow1, "_arrow", true);
        let a_ref2 = pool.get_shared_function_reference(arrow2, "_arrow", true);
        assert_eq!(a_ref1.name, "_arrow0");
        assert_eq!(a_ref2.name, "_arrow0");

        // unique_name with and without suffix on initial claim
        assert_eq!(pool.unique_name("listener", false), "listener");
        assert_eq!(pool.unique_name("listener", false), "listener1");
        assert_eq!(pool.unique_name("slot", true), "slot0");
        assert_eq!(pool.unique_name("slot", true), "slot1");
    }
}
