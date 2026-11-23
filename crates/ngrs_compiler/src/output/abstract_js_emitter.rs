//! Port of `@angular/compiler/src/output/abstract_js_emitter.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/output/abstract_js_emitter.ts`

use crate::output::abstract_emitter::{
    AbstractEmitter, AbstractEmitterState, EmitterVisitorContext, escape_identifier,
};
use crate::output::output_ast::{
    ArrayType, ArrowFunctionExpr, BinaryOperatorExpr, BuiltinType, CommaExpr, ConditionalExpr,
    DeclareFunctionStmt, DeclareVarStmt, DynamicImportExpr, ExpressionStmt, ExpressionType,
    ExpressionVisitor, ExternalExpr, FunctionExpr, IfStmt, InstantiateExpr, InvokeFunctionExpr,
    LiteralArrayExpr, LiteralExpr, LiteralMapExpr, LocalizedString, MapType, NotExpr,
    ParenthesizedExpr, ReadKeyExpr, ReadPropExpr, ReadVarExpr, RegularExpressionLiteralExpr,
    ReturnStmt, SpreadElementExpr, StatementVisitor, TaggedTemplateLiteralExpr,
    TemplateLiteralElementExpr, TemplateLiteralExpr, TransplantedType, TypeVisitor, TypeofExpr,
    UnaryOperatorExpr, VoidExpr, WrappedNodeExpr, WriteKeyExpr, WritePropExpr, WriteVarExpr,
};

/// Inline JavaScript polyfill for `__makeTemplateObject(cooked, raw)` used when downlevelling
/// tagged template literals and `$localize` expressions.
pub const MAKE_TEMPLATE_OBJECT_POLYFILL: &str = "(this&&this.__makeTemplateObject||function(e,t){return Object.defineProperty?Object.defineProperty(e,\"raw\",{value:t}):e.raw=t,e})";

/// JavaScript emitter matching Angular's `AbstractJsEmitterVisitor` (emits `var` declarations and
/// downlevelled `__makeTemplateObject` calls for tagged template literals and `$localize`).
#[derive(Debug, Clone)]
pub struct AbstractJsEmitterVisitor {
    state: AbstractEmitterState,
}

impl Default for AbstractJsEmitterVisitor {
    fn default() -> Self {
        Self::new()
    }
}

impl AbstractJsEmitterVisitor {
    pub const fn new() -> Self {
        Self {
            state: AbstractEmitterState::new(false, false),
        }
    }

    pub const fn with_comments(print_comments: bool) -> Self {
        Self {
            state: AbstractEmitterState::new(print_comments, false),
        }
    }
}

impl AbstractEmitter for AbstractJsEmitterVisitor {
    fn state(&self) -> &AbstractEmitterState {
        &self.state
    }

    fn state_mut(&mut self) -> &mut AbstractEmitterState {
        &mut self.state
    }
}

impl StatementVisitor for AbstractJsEmitterVisitor {
    type Context = EmitterVisitorContext;
    type Result = ();

    fn visit_declare_var_stmt(&mut self, stmt: &DeclareVarStmt, ctx: &mut EmitterVisitorContext) {
        self.print_leading_comments(&stmt.leading_comments, stmt.source_span.as_ref(), ctx);
        ctx.print(stmt.source_span.as_ref(), &format!("var {}", stmt.name), false);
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

impl ExpressionVisitor for AbstractJsEmitterVisitor {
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
            &format!("({MAKE_TEMPLATE_OBJECT_POLYFILL}("),
            false,
        );
        let cooked: Vec<String> = elements
            .iter()
            .map(|part| escape_identifier(&part.text, true, false))
            .collect();
        let raw: Vec<String> = elements
            .iter()
            .map(|part| escape_identifier(&part.raw_text, true, false))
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
            &format!("$localize({MAKE_TEMPLATE_OBJECT_POLYFILL}("),
            false,
        );
        let mut parts = Vec::with_capacity(ast.message_parts.len());
        parts.push(ast.serialize_i18n_head());
        for i in 1..ast.message_parts.len() {
            parts.push(ast.serialize_i18n_template_part(i));
        }
        let cooked: Vec<String> = parts
            .iter()
            .map(|p| escape_identifier(&p.cooked, true, false))
            .collect();
        let raw: Vec<String> = parts
            .iter()
            .map(|p| escape_identifier(&p.raw, true, false))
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
        if let Some(name) = &ast.value.name {
            ctx.print(ast.source_span.as_ref(), name, false);
        }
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

    fn visit_wrapped_node_expr(
        &mut self,
        _ast: &WrappedNodeExpr,
        _ctx: &mut EmitterVisitorContext,
    ) {
        panic!("Cannot emit a WrappedNodeExpr in Javascript.");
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

impl TypeVisitor for AbstractJsEmitterVisitor {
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
