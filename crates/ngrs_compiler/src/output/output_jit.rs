//! Port of `@angular/compiler/src/output/output_jit.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/output/output_jit.ts`

use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};

use indexmap::IndexMap;

use crate::output::abstract_emitter::{AbstractEmitter, AbstractEmitterState, EmitterVisitorContext};
use crate::output::abstract_js_emitter::AbstractJsEmitterVisitor;
use crate::output::output_ast::{
    ArrayType, ArrowFunctionBody, ArrowFunctionExpr, BinaryOperatorExpr, BuiltinType, CommaExpr,
    ConditionalExpr, DeclareFunctionStmt, DeclareVarStmt, DynamicImportExpr, DynamicImportUrl,
    Expression, ExpressionStmt, ExpressionType, ExpressionVisitor, ExternalExpr, FunctionExpr,
    IfStmt, InstantiateExpr, InvokeFunctionExpr, LiteralArrayExpr, LiteralExpr, LiteralMapEntry,
    LiteralMapExpr, LiteralMapPropertyAssignment, LocalizedString, MapType, NotExpr,
    ParenthesizedExpr, ReadKeyExpr, ReadPropExpr, ReadVarExpr, RegularExpressionLiteralExpr,
    ReturnStatement, ReturnStmt, SpreadElementExpr, Statement, StatementVisitor, StmtModifier,
    TaggedTemplateLiteralExpr, TemplateLiteralElementExpr, TemplateLiteralExpr, TransplantedType,
    TypeVisitor, TypeofExpr, UnaryOperatorExpr, VoidExpr, WrappedNode, WrappedNodeExpr,
    WriteKeyExpr, WritePropExpr, WriteVarExpr, literal, variable,
};
pub use crate::render3::r3_jit::{ExternalReferenceResolver, R3JitError, R3JitReflector};
use crate::util::{ParseSourceSpan, sanitize_identifier, stringify};

static ANONYMOUS_TYPE_INDEX: AtomicUsize = AtomicUsize::new(0);

/// Returns `true` if `statement` is equivalent to `'use strict';`.
pub fn is_use_strict_statement(statement: &Statement) -> bool {
    statement.is_equivalent(&literal("use strict").to_stmt())
}

/// Trait implemented by external reference values passed into [`JitEmitterVisitor`].
pub trait JitExternalValue: Clone + PartialEq {
    fn from_wrapped_node(node: &WrappedNode) -> Option<Self>;
    fn raw_identifier_string(&self) -> Option<String>;
}

impl JitExternalValue for WrappedNode {
    fn from_wrapped_node(node: &WrappedNode) -> Option<Self> {
        Some(node.clone())
    }

    fn raw_identifier_string(&self) -> Option<String> {
        if let Some(s) = self.downcast_ref::<String>() {
            return (!s.is_empty()).then(|| s.clone());
        }
        if let Some(s) = self.downcast_ref::<&'static str>() {
            return (!s.is_empty()).then(|| (*s).to_string());
        }
        if let Some(n) = self.downcast_ref::<i64>() {
            return Some(n.to_string());
        }
        if let Some(n) = self.downcast_ref::<usize>() {
            return Some(n.to_string());
        }
        None
    }
}

impl JitExternalValue for String {
    fn from_wrapped_node(node: &WrappedNode) -> Option<Self> {
        node.downcast_ref::<String>()
            .cloned()
            .or_else(|| node.downcast_ref::<&'static str>().map(|s| (*s).to_string()))
    }

    fn raw_identifier_string(&self) -> Option<String> {
        (!self.is_empty()).then(|| self.clone())
    }
}

impl JitExternalValue for &'static str {
    fn from_wrapped_node(node: &WrappedNode) -> Option<Self> {
        node.downcast_ref::<&'static str>().copied()
    }

    fn raw_identifier_string(&self) -> Option<String> {
        (!self.is_empty()).then(|| (*self).to_string())
    }
}

impl JitExternalValue for i64 {
    fn from_wrapped_node(node: &WrappedNode) -> Option<Self> {
        node.downcast_ref::<i64>().copied()
    }

    fn raw_identifier_string(&self) -> Option<String> {
        (*self != 0).then(|| self.to_string())
    }
}

impl JitExternalValue for usize {
    fn from_wrapped_node(node: &WrappedNode) -> Option<Self> {
        node.downcast_ref::<usize>().copied()
    }

    fn raw_identifier_string(&self) -> Option<String> {
        (*self != 0).then(|| self.to_string())
    }
}

/// Port of `identifierName({reference: value})` from `@angular/compiler/src/parse_util.ts`.
pub fn identifier_name_for_jit<T: JitExternalValue>(value: &T) -> Option<String> {
    let raw = value.raw_identifier_string()?;
    let single_line = stringify(&raw);
    if single_line.contains('(') {
        let idx = ANONYMOUS_TYPE_INDEX.fetch_add(1, Ordering::Relaxed);
        Some(format!("anonymous_{idx}"))
    } else {
        Some(sanitize_identifier(&single_line))
    }
}

/// Error produced during [`JitEvaluator`] strict-mode evaluation.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum JitEvalError {
    #[error(transparent)]
    ExternalResolution(#[from] R3JitError),

    #[error("ReferenceError: {name} is not defined")]
    ReferenceError { name: String },
}

/// Compiled JIT function payload produced by [`JitEvaluator`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JitCompiledFunction<T = WrappedNode> {
    pub arg_names: Vec<String>,
    pub arg_values: Vec<T>,
    pub fn_body: String,
    pub exported_vars: Vec<String>,
}

/// Angular AST visitor that converts Output AST nodes into executable JavaScript code with
/// bound `jit_<name>_<id>` external reference parameters.
///
/// Mirrors `JitEmitterVisitor` in `@angular/compiler/src/output/output_jit.ts`.
#[derive(Debug, Clone)]
pub struct JitEmitterVisitor<R, T = WrappedNode> {
    ref_resolver: R,
    js_emitter: AbstractJsEmitterVisitor,
    eval_arg_names: Vec<String>,
    eval_arg_values: Vec<T>,
    eval_exported_vars: Vec<String>,
}

impl<R, T> JitEmitterVisitor<R, T>
where
    R: ExternalReferenceResolver<T>,
    T: JitExternalValue,
{
    pub const fn new(ref_resolver: R) -> Self {
        Self {
            ref_resolver,
            js_emitter: AbstractJsEmitterVisitor::new(),
            eval_arg_names: Vec::new(),
            eval_arg_values: Vec::new(),
            eval_exported_vars: Vec::new(),
        }
    }

    pub fn create_return_stmt(&mut self, ctx: &mut EmitterVisitorContext) {
        let entries = self
            .eval_exported_vars
            .iter()
            .map(|result_var| {
                LiteralMapEntry::Property(LiteralMapPropertyAssignment::new(
                    result_var.clone(),
                    variable(result_var.clone()),
                    false,
                ))
            })
            .collect();
        let stmt = Statement::Return(ReturnStatement::new(
            Expression::LiteralMap(LiteralMapExpr::new(entries, None, None)),
            None,
            Vec::new(),
        ));
        stmt.visit_statement(self, ctx);
    }

    pub fn get_args(&self) -> IndexMap<String, T> {
        let mut result = IndexMap::with_capacity(self.eval_arg_names.len());
        for (name, value) in self.eval_arg_names.iter().zip(self.eval_arg_values.iter()) {
            result.insert(name.clone(), value.clone());
        }
        result
    }

    pub fn exported_vars(&self) -> &[String] {
        &self.eval_exported_vars
    }

    fn emit_reference_to_external(
        &mut self,
        source_span: Option<&ParseSourceSpan>,
        value: T,
        ctx: &mut EmitterVisitorContext,
    ) {
        let id = if let Some(existing) = self.eval_arg_values.iter().position(|v| v == &value) {
            existing
        } else {
            let new_id = self.eval_arg_values.len();
            let name = identifier_name_for_jit(&value).unwrap_or_else(|| "val".to_string());
            self.eval_arg_values.push(value);
            self.eval_arg_names.push(format!("jit_{name}_{new_id}"));
            new_id
        };
        ctx.print(source_span, &self.eval_arg_names[id], false);
    }
}

impl<R, T> AbstractEmitter for JitEmitterVisitor<R, T>
where
    R: ExternalReferenceResolver<T>,
    T: JitExternalValue,
{
    fn state(&self) -> &AbstractEmitterState {
        self.js_emitter.state()
    }

    fn state_mut(&mut self) -> &mut AbstractEmitterState {
        self.js_emitter.state_mut()
    }
}

impl<R, T> StatementVisitor for JitEmitterVisitor<R, T>
where
    R: ExternalReferenceResolver<T>,
    T: JitExternalValue,
{
    type Context = EmitterVisitorContext;
    type Result = ();

    fn visit_declare_var_stmt(&mut self, stmt: &DeclareVarStmt, ctx: &mut EmitterVisitorContext) {
        if stmt.has_modifier(StmtModifier::Exported) {
            self.eval_exported_vars.push(stmt.name.clone());
        }
        ctx.print(
            stmt.source_span.as_ref(),
            &format!("var {}", stmt.name),
            false,
        );
        if let Some(val) = &stmt.value {
            ctx.print(stmt.source_span.as_ref(), " = ", false);
            val.visit_expression(self, ctx);
        }
        ctx.println(stmt.source_span.as_ref(), ";");
    }

    fn visit_declare_function_stmt(
        &mut self,
        stmt: &DeclareFunctionStmt,
        ctx: &mut EmitterVisitorContext,
    ) {
        if stmt.has_modifier(StmtModifier::Exported) {
            self.eval_exported_vars.push(stmt.name.clone());
        }
        self.emit_declare_function_stmt(stmt, ctx);
    }

    fn visit_expression_stmt(&mut self, stmt: &ExpressionStmt, ctx: &mut EmitterVisitorContext) {
        self.emit_expression_stmt(stmt, ctx);
    }

    fn visit_return_stmt(&mut self, stmt: &ReturnStmt, ctx: &mut EmitterVisitorContext) {
        self.emit_return_stmt(stmt, ctx);
    }

    fn visit_if_stmt(&mut self, stmt: &IfStmt, ctx: &mut EmitterVisitorContext) {
        self.emit_if_stmt(stmt, ctx);
    }
}

impl<R, T> ExpressionVisitor for JitEmitterVisitor<R, T>
where
    R: ExternalReferenceResolver<T>,
    T: JitExternalValue,
{
    type Context = EmitterVisitorContext;
    type Result = ();

    fn visit_read_var_expr(&mut self, ast: &ReadVarExpr, ctx: &mut EmitterVisitorContext) {
        self.emit_read_var_expr(ast, ctx);
    }

    fn visit_write_var_expr(&mut self, ast: &WriteVarExpr, ctx: &mut EmitterVisitorContext) {
        self.emit_write_var_expr(ast, ctx);
    }

    fn visit_write_key_expr(&mut self, ast: &WriteKeyExpr, ctx: &mut EmitterVisitorContext) {
        self.emit_write_key_expr(ast, ctx);
    }

    fn visit_write_prop_expr(&mut self, ast: &WritePropExpr, ctx: &mut EmitterVisitorContext) {
        self.emit_write_prop_expr(ast, ctx);
    }

    fn visit_invoke_function_expr(
        &mut self,
        ast: &InvokeFunctionExpr,
        ctx: &mut EmitterVisitorContext,
    ) {
        self.emit_invoke_function_expr(ast, ctx);
    }

    fn visit_tagged_template_literal_expr(
        &mut self,
        ast: &TaggedTemplateLiteralExpr,
        ctx: &mut EmitterVisitorContext,
    ) {
        let elements = &ast.template.elements;
        ast.tag.visit_expression(self, ctx);
        ctx.print(
            ast.source_span.as_ref(),
            &format!(
                "({}(",
                crate::output::abstract_js_emitter::MAKE_TEMPLATE_OBJECT_POLYFILL
            ),
            false,
        );
        let cooked: Vec<String> = elements
            .iter()
            .map(|part| crate::output::escape_identifier(&part.text, true, false))
            .collect();
        let raw: Vec<String> = elements
            .iter()
            .map(|part| crate::output::escape_identifier(&part.raw_text, true, false))
            .collect();
        ctx.print(
            ast.source_span.as_ref(),
            &format!("[{}], ", cooked.join(", ")),
            false,
        );
        ctx.print(
            ast.source_span.as_ref(),
            &format!("[{}])", raw.join(", ")),
            false,
        );
        for expression in &ast.template.expressions {
            ctx.print(ast.source_span.as_ref(), ", ", false);
            expression.visit_expression(self, ctx);
        }
        ctx.print(ast.source_span.as_ref(), ")", false);
    }

    fn visit_template_literal_expr(
        &mut self,
        expr: &TemplateLiteralExpr,
        ctx: &mut EmitterVisitorContext,
    ) {
        ctx.print(expr.source_span.as_ref(), "`", false);
        for (i, el) in expr.elements.iter().enumerate() {
            self.visit_template_literal_element_expr(el, ctx);
            if let Some(sub_expr) = expr.expressions.get(i) {
                ctx.print(sub_expr.source_span(), "${", false);
                sub_expr.visit_expression(self, ctx);
                ctx.print(sub_expr.source_span(), "}", false);
            }
        }
        ctx.print(expr.source_span.as_ref(), "`", false);
    }

    fn visit_template_literal_element_expr(
        &mut self,
        expr: &TemplateLiteralElementExpr,
        ctx: &mut EmitterVisitorContext,
    ) {
        ctx.print(expr.source_span.as_ref(), &expr.raw_text, false);
    }

    fn visit_instantiate_expr(&mut self, ast: &InstantiateExpr, ctx: &mut EmitterVisitorContext) {
        self.emit_instantiate_expr(ast, ctx);
    }

    fn visit_literal_expr(&mut self, ast: &LiteralExpr, ctx: &mut EmitterVisitorContext) {
        self.emit_literal_expr(ast, ctx);
    }

    fn visit_localized_string(&mut self, ast: &LocalizedString, ctx: &mut EmitterVisitorContext) {
        ctx.print(
            ast.source_span.as_ref(),
            &format!(
                "$localize({}(",
                crate::output::abstract_js_emitter::MAKE_TEMPLATE_OBJECT_POLYFILL
            ),
            false,
        );
        let mut parts = Vec::with_capacity(ast.message_parts.len());
        parts.push(ast.serialize_i18n_head());
        for i in 1..ast.message_parts.len() {
            parts.push(ast.serialize_i18n_template_part(i));
        }
        let cooked: Vec<String> = parts
            .iter()
            .map(|p| crate::output::escape_identifier(&p.cooked, true, false))
            .collect();
        let raw: Vec<String> = parts
            .iter()
            .map(|p| crate::output::escape_identifier(&p.raw, true, false))
            .collect();
        ctx.print(
            ast.source_span.as_ref(),
            &format!("[{}], ", cooked.join(", ")),
            false,
        );
        ctx.print(
            ast.source_span.as_ref(),
            &format!("[{}])", raw.join(", ")),
            false,
        );
        for expression in &ast.expressions {
            ctx.print(ast.source_span.as_ref(), ", ", false);
            expression.visit_expression(self, ctx);
        }
        ctx.print(ast.source_span.as_ref(), ")", false);
    }

    fn visit_external_expr(&mut self, ast: &ExternalExpr, ctx: &mut EmitterVisitorContext) {
        let resolved = self
            .ref_resolver
            .resolve_external_reference(&ast.value)
            .unwrap_or_else(|err| panic!("{err}"));
        self.emit_reference_to_external(ast.source_span.as_ref(), resolved, ctx);
    }

    fn visit_conditional_expr(&mut self, ast: &ConditionalExpr, ctx: &mut EmitterVisitorContext) {
        self.emit_conditional_expr(ast, ctx);
    }

    fn visit_dynamic_import_expr(
        &mut self,
        ast: &DynamicImportExpr,
        ctx: &mut EmitterVisitorContext,
    ) {
        self.emit_dynamic_import_expr(ast, ctx);
    }

    fn visit_not_expr(&mut self, ast: &NotExpr, ctx: &mut EmitterVisitorContext) {
        self.emit_not_expr(ast, ctx);
    }

    fn visit_function_expr(&mut self, ast: &FunctionExpr, ctx: &mut EmitterVisitorContext) {
        self.emit_function_expr(ast, ctx);
    }

    fn visit_unary_operator_expr(
        &mut self,
        ast: &UnaryOperatorExpr,
        ctx: &mut EmitterVisitorContext,
    ) {
        self.emit_unary_operator_expr(ast, ctx);
    }

    fn visit_binary_operator_expr(
        &mut self,
        ast: &BinaryOperatorExpr,
        ctx: &mut EmitterVisitorContext,
    ) {
        self.emit_binary_operator_expr(ast, ctx);
    }

    fn visit_read_prop_expr(&mut self, ast: &ReadPropExpr, ctx: &mut EmitterVisitorContext) {
        self.emit_read_prop_expr(ast, ctx);
    }

    fn visit_read_key_expr(&mut self, ast: &ReadKeyExpr, ctx: &mut EmitterVisitorContext) {
        self.emit_read_key_expr(ast, ctx);
    }

    fn visit_literal_array_expr(
        &mut self,
        ast: &LiteralArrayExpr,
        ctx: &mut EmitterVisitorContext,
    ) {
        self.emit_literal_array_expr(ast, ctx);
    }

    fn visit_literal_map_expr(&mut self, ast: &LiteralMapExpr, ctx: &mut EmitterVisitorContext) {
        self.emit_literal_map_expr(ast, ctx);
    }

    fn visit_comma_expr(&mut self, ast: &CommaExpr, ctx: &mut EmitterVisitorContext) {
        self.emit_comma_expr(ast, ctx);
    }

    fn visit_wrapped_node_expr(&mut self, ast: &WrappedNodeExpr, ctx: &mut EmitterVisitorContext) {
        let value = T::from_wrapped_node(&ast.node)
            .expect("WrappedNodeExpr payload could not be converted to JitExternalValue");
        self.emit_reference_to_external(ast.source_span.as_ref(), value, ctx);
    }

    fn visit_typeof_expr(&mut self, ast: &TypeofExpr, ctx: &mut EmitterVisitorContext) {
        self.emit_typeof_expr(ast, ctx);
    }

    fn visit_void_expr(&mut self, ast: &VoidExpr, ctx: &mut EmitterVisitorContext) {
        self.emit_void_expr(ast, ctx);
    }

    fn visit_arrow_function_expr(
        &mut self,
        ast: &ArrowFunctionExpr,
        ctx: &mut EmitterVisitorContext,
    ) {
        self.emit_arrow_function_expr(ast, ctx);
    }

    fn visit_parenthesized_expr(
        &mut self,
        ast: &ParenthesizedExpr,
        ctx: &mut EmitterVisitorContext,
    ) {
        self.emit_parenthesized_expr(ast, ctx);
    }

    fn visit_regular_expression_literal(
        &mut self,
        ast: &RegularExpressionLiteralExpr,
        ctx: &mut EmitterVisitorContext,
    ) {
        self.emit_regular_expression_literal(ast, ctx);
    }

    fn visit_spread_element_expr(
        &mut self,
        ast: &SpreadElementExpr,
        ctx: &mut EmitterVisitorContext,
    ) {
        self.emit_spread_element_expr(ast, ctx);
    }
}

impl<R, T> TypeVisitor for JitEmitterVisitor<R, T>
where
    R: ExternalReferenceResolver<T>,
    T: JitExternalValue,
{
    type Context = EmitterVisitorContext;
    type Result = ();

    fn visit_builtin_type(&mut self, r#type: &BuiltinType, ctx: &mut EmitterVisitorContext) {
        self.emit_builtin_type(r#type, ctx);
    }

    fn visit_expression_type(&mut self, r#type: &ExpressionType, ctx: &mut EmitterVisitorContext) {
        self.emit_expression_type(r#type, ctx);
    }

    fn visit_array_type(&mut self, r#type: &ArrayType, ctx: &mut EmitterVisitorContext) {
        self.emit_array_type(r#type, ctx);
    }

    fn visit_map_type(&mut self, r#type: &MapType, ctx: &mut EmitterVisitorContext) {
        self.emit_map_type(r#type, ctx);
    }

    fn visit_transplanted_type(
        &mut self,
        r#type: &TransplantedType,
        ctx: &mut EmitterVisitorContext,
    ) {
        self.emit_transplanted_type(r#type, ctx);
    }
}

/// Helper class managing the compilation and strict-mode evaluation of JIT-generated Output AST
/// statements.
///
/// Mirrors `JitEvaluator` in `@angular/compiler/src/output/output_jit.ts`.
#[derive(Debug, Clone, Default)]
pub struct JitEvaluator {
    header_lines: usize,
}

impl JitEvaluator {
    /// Creates a new [`JitEvaluator`]. Standard `new Function(...)` headers span 2 lines before
    /// the function body.
    pub const fn new() -> Self {
        Self { header_lines: 2 }
    }

    /// Compiles `statements` into `(EmitterVisitorContext, JitCompiledFunction<T>)` following
    /// Angular's `JitEvaluator.evaluateStatements` & `evaluateCode` pipeline.
    pub fn compile_statements<R, T>(
        &self,
        source_url: &str,
        statements: &[Statement],
        ref_resolver: R,
        create_source_maps: bool,
    ) -> Result<(EmitterVisitorContext, JitCompiledFunction<T>), JitEvalError>
    where
        R: ExternalReferenceResolver<T>,
        T: JitExternalValue,
    {
        validate_external_references(statements, &ref_resolver)?;

        let mut converter = JitEmitterVisitor::new(ref_resolver);
        let mut ctx = EmitterVisitorContext::create_root();

        let owned_stmts;
        let effective_stmts: &[Statement] =
            if !statements.is_empty() && !is_use_strict_statement(&statements[0]) {
                let mut v = Vec::with_capacity(statements.len() + 1);
                v.push(literal("use strict").to_stmt());
                v.extend_from_slice(statements);
                owned_stmts = v;
                &owned_stmts
            } else {
                statements
            };

        converter.visit_all_statements(effective_stmts, &mut ctx);
        converter.create_return_stmt(&mut ctx);

        let exported_vars = converter.exported_vars().to_vec();
        let vars = converter.get_args();
        let compiled = self.compile_code(source_url, &ctx, vars, exported_vars, create_source_maps);
        Ok((ctx, compiled))
    }

    /// Formats the executable function body and parameter bindings matching
    /// `JitEvaluator.evaluateCode`.
    pub fn compile_code<T>(
        &self,
        source_url: &str,
        ctx: &EmitterVisitorContext,
        vars: IndexMap<String, T>,
        exported_vars: Vec<String>,
        create_source_map: bool,
    ) -> JitCompiledFunction<T> {
        let mut fn_body = format!("\"use strict\";{}\n//# sourceURL={source_url}", ctx.to_source());
        let mut fn_arg_names = Vec::with_capacity(vars.len());
        let mut fn_arg_values = Vec::with_capacity(vars.len());
        for (arg_name, arg_val) in vars {
            fn_arg_names.push(arg_name);
            fn_arg_values.push(arg_val);
        }
        if create_source_map {
            let comment = ctx
                .to_source_map_generator(source_url, self.header_lines)
                .to_js_comment();
            fn_body.push('\n');
            fn_body.push_str(&comment);
        }
        JitCompiledFunction {
            arg_names: fn_arg_names,
            arg_values: fn_arg_values,
            fn_body,
            exported_vars,
        }
    }

    /// Compiles and evaluates `statements` in strict mode, returning the compiled function artifact
    /// or an error if an undeclared variable is referenced/assigned or an external reference cannot
    /// be resolved.
    pub fn evaluate_statements<R, T>(
        &self,
        source_url: &str,
        statements: &[Statement],
        ref_resolver: R,
        create_source_maps: bool,
    ) -> Result<JitCompiledFunction<T>, JitEvalError>
    where
        R: ExternalReferenceResolver<T>,
        T: JitExternalValue,
    {
        let (_ctx, compiled) =
            self.compile_statements(source_url, statements, ref_resolver, create_source_maps)?;
        check_strict_mode_statements(statements, &compiled.arg_names)?;
        Ok(compiled)
    }
}

fn validate_external_references<R, T>(
    statements: &[Statement],
    resolver: &R,
) -> Result<(), JitEvalError>
where
    R: ExternalReferenceResolver<T>,
{
    for stmt in statements {
        validate_stmt_externals(stmt, resolver)?;
    }
    Ok(())
}

fn validate_stmt_externals<R, T>(stmt: &Statement, resolver: &R) -> Result<(), JitEvalError>
where
    R: ExternalReferenceResolver<T>,
{
    match stmt {
        Statement::DeclareVar(s) => {
            if let Some(v) = &s.value {
                validate_expr_externals(v, resolver)?;
            }
        }
        Statement::DeclareFunction(s) => validate_external_references(&s.statements, resolver)?,
        Statement::Expression(s) => validate_expr_externals(&s.expr, resolver)?,
        Statement::Return(s) => validate_expr_externals(&s.value, resolver)?,
        Statement::If(s) => {
            validate_expr_externals(&s.condition, resolver)?;
            validate_external_references(&s.true_case, resolver)?;
            validate_external_references(&s.false_case, resolver)?;
        }
    }
    Ok(())
}

fn validate_expr_externals<R, T>(expr: &Expression, resolver: &R) -> Result<(), JitEvalError>
where
    R: ExternalReferenceResolver<T>,
{
    match expr {
        Expression::External(ext) => {
            resolver.resolve_external_reference(&ext.value)?;
        }
        Expression::WriteVar(e) => validate_expr_externals(&e.value, resolver)?,
        Expression::WriteKey(e) => {
            validate_expr_externals(&e.receiver, resolver)?;
            validate_expr_externals(&e.index, resolver)?;
            validate_expr_externals(&e.value, resolver)?;
        }
        Expression::WriteProp(e) => {
            validate_expr_externals(&e.receiver, resolver)?;
            validate_expr_externals(&e.value, resolver)?;
        }
        Expression::InvokeFunction(e) => {
            validate_expr_externals(&e.fn_expr, resolver)?;
            for arg in &e.args {
                validate_expr_externals(arg, resolver)?;
            }
        }
        Expression::TaggedTemplateLiteral(e) => {
            validate_expr_externals(&e.tag, resolver)?;
            for sub in &e.template.expressions {
                validate_expr_externals(sub, resolver)?;
            }
        }
        Expression::TemplateLiteral(e) => {
            for sub in &e.expressions {
                validate_expr_externals(sub, resolver)?;
            }
        }
        Expression::Instantiate(e) => {
            validate_expr_externals(&e.class_expr, resolver)?;
            for arg in &e.args {
                validate_expr_externals(arg, resolver)?;
            }
        }
        Expression::Localized(e) => {
            for sub in &e.expressions {
                validate_expr_externals(sub, resolver)?;
            }
        }
        Expression::Conditional(e) => {
            validate_expr_externals(&e.condition, resolver)?;
            validate_expr_externals(&e.true_case, resolver)?;
            if let Some(fc) = &e.false_case {
                validate_expr_externals(fc, resolver)?;
            }
        }
        Expression::DynamicImport(e) => {
            if let DynamicImportUrl::Expr(url_expr) = &e.url {
                validate_expr_externals(url_expr, resolver)?;
            }
        }
        Expression::Not(e) => validate_expr_externals(&e.condition, resolver)?,
        Expression::Function(e) => validate_external_references(&e.statements, resolver)?,
        Expression::ArrowFunction(e) => match &e.body {
            ArrowFunctionBody::Expr(b) => validate_expr_externals(b, resolver)?,
            ArrowFunctionBody::Statements(stmts) => validate_external_references(stmts, resolver)?,
        },
        Expression::UnaryOperator(e) => validate_expr_externals(&e.expr, resolver)?,
        Expression::Parenthesized(e) => validate_expr_externals(&e.expr, resolver)?,
        Expression::BinaryOperator(e) => {
            validate_expr_externals(&e.lhs, resolver)?;
            validate_expr_externals(&e.rhs, resolver)?;
        }
        Expression::ReadProp(e) => validate_expr_externals(&e.receiver, resolver)?,
        Expression::ReadKey(e) => {
            validate_expr_externals(&e.receiver, resolver)?;
            validate_expr_externals(&e.index, resolver)?;
        }
        Expression::LiteralArray(e) => {
            for entry in &e.entries {
                validate_expr_externals(entry, resolver)?;
            }
        }
        Expression::LiteralMap(e) => {
            for entry in &e.entries {
                match entry {
                    LiteralMapEntry::Property(p) => validate_expr_externals(&p.value, resolver)?,
                    LiteralMapEntry::Spread(s) => validate_expr_externals(&s.expression, resolver)?,
                }
            }
        }
        Expression::Comma(e) => {
            for part in &e.parts {
                validate_expr_externals(part, resolver)?;
            }
        }
        Expression::Typeof(e) => validate_expr_externals(&e.expr, resolver)?,
        Expression::Void(e) => validate_expr_externals(&e.expr, resolver)?,
        Expression::SpreadElement(e) => validate_expr_externals(&e.expression, resolver)?,
        Expression::Fixup(f) => f.with_resolved(|res| validate_expr_externals(res, resolver))?,
        Expression::ReadVar(_)
        | Expression::TemplateLiteralElement(_)
        | Expression::Literal(_)
        | Expression::WrappedNode(_)
        | Expression::RegularExpressionLiteral(_) => {}
    }
    Ok(())
}

fn is_builtin_js_global(name: &str) -> bool {
    matches!(
        name,
        "this"
            | "undefined"
            | "NaN"
            | "Infinity"
            | "Object"
            | "Array"
            | "String"
            | "Number"
            | "Boolean"
            | "Function"
            | "Symbol"
            | "Math"
            | "JSON"
            | "Promise"
            | "RegExp"
            | "Error"
            | "TypeError"
            | "ReferenceError"
            | "Map"
            | "Set"
            | "WeakMap"
            | "WeakSet"
            | "globalThis"
            | "$localize"
            | "arguments"
    )
}

fn check_strict_mode_statements(
    statements: &[Statement],
    arg_names: &[String],
) -> Result<(), JitEvalError> {
    let mut scope: HashSet<String> = arg_names.iter().cloned().collect();
    collect_hoisted_declarations(statements, &mut scope);
    for stmt in statements {
        check_strict_stmt(stmt, &mut scope)?;
    }
    Ok(())
}

fn collect_hoisted_declarations(statements: &[Statement], scope: &mut HashSet<String>) {
    for stmt in statements {
        match stmt {
            Statement::DeclareVar(s) => {
                scope.insert(s.name.clone());
            }
            Statement::DeclareFunction(s) => {
                scope.insert(s.name.clone());
            }
            Statement::If(s) => {
                collect_hoisted_declarations(&s.true_case, scope);
                collect_hoisted_declarations(&s.false_case, scope);
            }
            Statement::Expression(_) | Statement::Return(_) => {}
        }
    }
}

fn check_strict_stmt(stmt: &Statement, scope: &mut HashSet<String>) -> Result<(), JitEvalError> {
    match stmt {
        Statement::DeclareVar(s) => {
            scope.insert(s.name.clone());
            if let Some(val) = &s.value {
                check_strict_expr(val, scope, false)?;
            }
        }
        Statement::DeclareFunction(_) => {
            // Function declarations are only evaluated when invoked.
        }
        Statement::Expression(s) => check_strict_expr(&s.expr, scope, false)?,
        Statement::Return(s) => check_strict_expr(&s.value, scope, false)?,
        Statement::If(s) => {
            check_strict_expr(&s.condition, scope, false)?;
            for ts in &s.true_case {
                check_strict_stmt(ts, scope)?;
            }
            for fs in &s.false_case {
                check_strict_stmt(fs, scope)?;
            }
        }
    }
    Ok(())
}

fn check_strict_expr(
    expr: &Expression,
    scope: &HashSet<String>,
    allow_typeof_undeclared: bool,
) -> Result<(), JitEvalError> {
    match expr {
        Expression::ReadVar(v) => {
            if !allow_typeof_undeclared && !scope.contains(&v.name) && !is_builtin_js_global(&v.name)
            {
                return Err(JitEvalError::ReferenceError {
                    name: v.name.clone(),
                });
            }
        }
        Expression::WriteVar(w) => {
            check_strict_expr(&w.value, scope, false)?;
            if !scope.contains(&w.name) && !is_builtin_js_global(&w.name) {
                return Err(JitEvalError::ReferenceError {
                    name: w.name.clone(),
                });
            }
        }
        Expression::WriteKey(w) => {
            check_strict_expr(&w.receiver, scope, false)?;
            check_strict_expr(&w.index, scope, false)?;
            check_strict_expr(&w.value, scope, false)?;
        }
        Expression::WriteProp(w) => {
            check_strict_expr(&w.receiver, scope, false)?;
            check_strict_expr(&w.value, scope, false)?;
        }
        Expression::InvokeFunction(call) => {
            check_strict_expr(&call.fn_expr, scope, false)?;
            for arg in &call.args {
                check_strict_expr(arg, scope, false)?;
            }
            // If immediately invoking a function/arrow expression, check its body in a child scope.
            match &*call.fn_expr {
                Expression::Function(f) => {
                    let mut child_scope = scope.clone();
                    if let Some(name) = &f.name {
                        child_scope.insert(name.clone());
                    }
                    for p in &f.params {
                        child_scope.insert(p.name.clone());
                    }
                    collect_hoisted_declarations(&f.statements, &mut child_scope);
                    for s in &f.statements {
                        check_strict_stmt(s, &mut child_scope)?;
                    }
                }
                Expression::ArrowFunction(af) => {
                    let mut child_scope = scope.clone();
                    for p in &af.params {
                        child_scope.insert(p.name.clone());
                    }
                    match &af.body {
                        ArrowFunctionBody::Expr(b) => check_strict_expr(b, &child_scope, false)?,
                        ArrowFunctionBody::Statements(stmts) => {
                            collect_hoisted_declarations(stmts, &mut child_scope);
                            for s in stmts {
                                check_strict_stmt(s, &mut child_scope)?;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        Expression::TaggedTemplateLiteral(e) => {
            check_strict_expr(&e.tag, scope, false)?;
            for sub in &e.template.expressions {
                check_strict_expr(sub, scope, false)?;
            }
        }
        Expression::TemplateLiteral(e) => {
            for sub in &e.expressions {
                check_strict_expr(sub, scope, false)?;
            }
        }
        Expression::Instantiate(e) => {
            check_strict_expr(&e.class_expr, scope, false)?;
            for arg in &e.args {
                check_strict_expr(arg, scope, false)?;
            }
        }
        Expression::Localized(e) => {
            for sub in &e.expressions {
                check_strict_expr(sub, scope, false)?;
            }
        }
        Expression::Conditional(e) => {
            check_strict_expr(&e.condition, scope, false)?;
            check_strict_expr(&e.true_case, scope, false)?;
            if let Some(fc) = &e.false_case {
                check_strict_expr(fc, scope, false)?;
            }
        }
        Expression::DynamicImport(e) => {
            if let DynamicImportUrl::Expr(url_expr) = &e.url {
                check_strict_expr(url_expr, scope, false)?;
            }
        }
        Expression::Not(e) => check_strict_expr(&e.condition, scope, false)?,
        Expression::UnaryOperator(e) => check_strict_expr(&e.expr, scope, false)?,
        Expression::Parenthesized(e) => check_strict_expr(&e.expr, scope, allow_typeof_undeclared)?,
        Expression::BinaryOperator(e) => {
            // Note: in strict mode, both `foo == 'bar'` (reading undeclared `foo`) AND `foo = 'bar'`
            // (assigning to undeclared `foo`) throw ReferenceError.
            check_strict_expr(&e.lhs, scope, false)?;
            check_strict_expr(&e.rhs, scope, false)?;
        }
        Expression::ReadProp(e) => check_strict_expr(&e.receiver, scope, false)?,
        Expression::ReadKey(e) => {
            check_strict_expr(&e.receiver, scope, false)?;
            check_strict_expr(&e.index, scope, false)?;
        }
        Expression::LiteralArray(e) => {
            for entry in &e.entries {
                check_strict_expr(entry, scope, false)?;
            }
        }
        Expression::LiteralMap(e) => {
            for entry in &e.entries {
                match entry {
                    LiteralMapEntry::Property(p) => check_strict_expr(&p.value, scope, false)?,
                    LiteralMapEntry::Spread(s) => check_strict_expr(&s.expression, scope, false)?,
                }
            }
        }
        Expression::Comma(e) => {
            for part in &e.parts {
                check_strict_expr(part, scope, false)?;
            }
        }
        Expression::Typeof(e) => check_strict_expr(&e.expr, scope, true)?,
        Expression::Void(e) => check_strict_expr(&e.expr, scope, false)?,
        Expression::SpreadElement(e) => check_strict_expr(&e.expression, scope, false)?,
        Expression::Fixup(f) => f.with_resolved(|res| check_strict_expr(res, scope, false))?,
        Expression::Function(_)
        | Expression::ArrowFunction(_)
        | Expression::TemplateLiteralElement(_)
        | Expression::Literal(_)
        | Expression::External(_)
        | Expression::WrappedNode(_)
        | Expression::RegularExpressionLiteral(_) => {}
    }
    Ok(())
}
