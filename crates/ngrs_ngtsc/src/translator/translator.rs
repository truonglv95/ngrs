//! Output AST -> target AST expression, statement, and type translator (`ExpressionTranslatorVisitor`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/translator/src/translator.ts`.

use ngrs_compiler::output::output_ast::{
    ArrayType, ArrowFunctionBody, ArrowFunctionExpr, BinaryOperatorExpr, BuiltinType,
    BuiltinTypeName, CommaExpr, ConditionalExpr, DeclareFunctionStmt, DeclareVarStmt,
    DynamicImportExpr, DynamicImportUrl, Expression, ExpressionStmt, ExpressionType,
    ExpressionVisitor, ExternalExpr, FnParam, FunctionExpr, IfStmt, InstantiateExpr,
    InvokeFunctionExpr, LeadingComment, LiteralArrayExpr, LiteralExpr, LiteralMapEntry,
    LiteralMapExpr, LiteralValue, LocalizedString, MapType, NotExpr, ParenthesizedExpr,
    ReadKeyExpr, ReadPropExpr, ReadVarExpr, RegularExpressionLiteralExpr, ReturnStmt,
    SpreadElementExpr, Statement, StatementVisitor, StmtModifier, TaggedTemplateLiteralExpr,
    TemplateLiteralElementExpr, TemplateLiteralExpr, TransplantedType, TypeofExpr, TypeVisitor,
    UnaryOperatorExpr, VoidExpr, WrappedNodeExpr, WriteKeyExpr, WritePropExpr, WriteVarExpr,
};
use ngrs_compiler::util::ParseSourceSpan;
use tsrs_ast::{Node, SourceFile, get_source_file_of_node, is_identifier};
use tsrs_core::P;
use tsrs_printer::EmitContext;

use super::ast_factory::{
    ArrowFunctionBodyNode, AstBinaryOperator, AstFactory, AstUnaryOperator, BuiltInType,
    DynamicImportTarget, ObjectLiteralAssignment, ObjectLiteralProperty, ObjectLiteralSpread,
    Parameter, SourceMapRange, TemplateElement, TemplateLiteral, VariableDeclarationType,
};
use super::context::Context;
use super::import_generator::{ImportGenerator, ImportRequest};
use super::typescript_ast_factory::unwrap_node_from_wrapped;

/// Callback invoked whenever a [`WrappedNodeExpr`] is encountered during translation.
pub type RecordWrappedNodeFn<'a> = Box<dyn FnMut(&WrappedNodeExpr) + 'a>;

/// Options controlling [`ExpressionTranslatorVisitor`], [`super::translate_expression`], and
/// [`super::translate_statement`].
///
/// Mirrors `TranslatorOptions` in `@angular/compiler-cli/src/ngtsc/translator/src/translator.ts`.
#[derive(Default)]
pub struct TranslatorOptions<'a> {
    /// Downlevel tagged template literals to ES5 `__makeTemplateObject` calls from `tslib`.
    pub downlevel_tagged_templates: bool,
    /// Emit `var` instead of `let`/`const` for variable declarations.
    pub downlevel_variable_declarations: bool,
    /// Optional callback invoked when visiting a [`WrappedNodeExpr`].
    pub record_wrapped_node: Option<RecordWrappedNodeFn<'a>>,
    /// Emit `/** @pureOrBreakMyCode */` instead of `/*@__PURE__*/` on pure calls.
    pub annotate_for_closure_compiler: bool,
    /// Optional explicit [`EmitContext`] used to attach synthetic comments and source-map ranges.
    pub emit_context: Option<P<EmitContext>>,
}

impl<'a> TranslatorOptions<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn with_emit_context(mut self, emit_context: P<EmitContext>) -> Self {
        self.emit_context = Some(emit_context);
        self
    }

    #[must_use]
    pub fn with_closure_annotations(mut self, annotate: bool) -> Self {
        self.annotate_for_closure_compiler = annotate;
        self
    }

    #[must_use]
    pub fn with_downlevel_tagged_templates(mut self, downlevel: bool) -> Self {
        self.downlevel_tagged_templates = downlevel;
        self
    }

    #[must_use]
    pub fn with_downlevel_variable_declarations(mut self, downlevel: bool) -> Self {
        self.downlevel_variable_declarations = downlevel;
        self
    }

    #[must_use]
    pub fn with_record_wrapped_node(
        mut self,
        callback: impl FnMut(&WrappedNodeExpr) + 'a,
    ) -> Self {
        self.record_wrapped_node = Some(Box::new(callback));
        self
    }
}

/// Returns `true` if `ast` participates in an optional-chaining (`?.`) access or call chain.
pub fn is_safe_access(ast: &Expression) -> bool {
    match ast {
        Expression::ReadProp(e) => e.is_optional || is_safe_access(&e.receiver),
        Expression::ReadKey(e) => e.is_optional || is_safe_access(&e.receiver),
        Expression::InvokeFunction(e) => e.is_optional || is_safe_access(&e.fn_expr),
        _ => false,
    }
}

fn is_safe_invoke(ast: &InvokeFunctionExpr) -> bool {
    ast.is_optional || is_safe_access(&ast.fn_expr)
}

fn is_safe_prop(ast: &ReadPropExpr) -> bool {
    ast.is_optional || is_safe_access(&ast.receiver)
}

fn is_safe_key(ast: &ReadKeyExpr) -> bool {
    ast.is_optional || is_safe_access(&ast.receiver)
}

/// Visitor translating Angular Output AST [`Expression`], [`Statement`], and [`ngrs_compiler::output::output_ast::Type`]
/// nodes into target AST nodes via an [`AstFactory`] and [`ImportGenerator`].
///
/// Mirrors `ExpressionTranslatorVisitor` in
/// `@angular/compiler-cli/src/ngtsc/translator/src/translator.ts`.
pub struct ExpressionTranslatorVisitor<'a, F, I> {
    factory: F,
    imports: I,
    context_file: P<SourceFile>,
    downlevel_tagged_templates: bool,
    downlevel_variable_declarations: bool,
    record_wrapped_node: Option<RecordWrappedNodeFn<'a>>,
}

impl<'a, F, I> ExpressionTranslatorVisitor<'a, F, I> {
    pub fn new(
        factory: F,
        imports: I,
        context_file: P<SourceFile>,
        options: TranslatorOptions<'a>,
    ) -> Self {
        Self {
            factory,
            imports,
            context_file,
            downlevel_tagged_templates: options.downlevel_tagged_templates,
            downlevel_variable_declarations: options.downlevel_variable_declarations,
            record_wrapped_node: options.record_wrapped_node,
        }
    }

    #[inline]
    pub fn factory(&self) -> &F {
        &self.factory
    }

    #[inline]
    pub fn factory_mut(&mut self) -> &mut F {
        &mut self.factory
    }

    #[inline]
    pub fn into_factory(self) -> F {
        self.factory
    }
}

impl<F, I> ExpressionTranslatorVisitor<'_, F, I>
where
    F: AstFactory<Expression = P<Node>, Type = P<Node>>,
    I: ImportGenerator,
{
    fn visit_statements(
        &mut self,
        statements: &[Statement],
        context: &mut Context,
    ) -> Vec<F::Statement> {
        statements
            .iter()
            .map(|stmt| stmt.visit_statement(self, context))
            .collect()
    }

    fn set_expr_source_map_range(
        &mut self,
        ast: F::Expression,
        span: Option<&ParseSourceSpan>,
    ) -> F::Expression {
        let range = SourceMapRange::from_parse_source_span(span);
        self.factory.set_source_map_range(ast, range)
    }

    fn attach_expr_comments(
        &mut self,
        node: F::Expression,
        leading_comments: &[LeadingComment],
    ) -> F::Expression {
        if !leading_comments.is_empty() {
            self.factory.attach_comments(&node, leading_comments);
        }
        node
    }

    fn attach_stmt_comments(
        &mut self,
        node: F::Statement,
        leading_comments: &[LeadingComment],
    ) -> F::Statement {
        if !leading_comments.is_empty() {
            self.factory
                .attach_statement_comments(&node, leading_comments);
        }
        node
    }

    fn translate_params(
        &mut self,
        params: &[FnParam],
        context: &mut Context,
    ) -> Vec<Parameter<F::Type>> {
        params
            .iter()
            .map(|param| {
                let ty = param
                    .r#type
                    .as_ref()
                    .and_then(|t| t.visit_type(self, context));
                Parameter::new(param.name.clone(), ty)
            })
            .collect()
    }

    fn get_template_literal_from_ast(
        &mut self,
        ast: &TemplateLiteralExpr,
        context: &mut Context,
    ) -> TemplateLiteral<F::Expression> {
        let mut expr_ctx = context.with_expression_mode();
        let elements = ast
            .elements
            .iter()
            .map(|e| {
                let span = e.source_span.as_ref().or(ast.source_span.as_ref());
                TemplateElement::new(
                    e.text.clone(),
                    e.raw_text.clone(),
                    SourceMapRange::from_parse_source_span(span),
                )
            })
            .collect();
        let expressions = ast
            .expressions
            .iter()
            .map(|e| e.visit_expression(self, &mut expr_ctx))
            .collect();
        TemplateLiteral {
            elements,
            expressions,
        }
    }

    fn create_tagged_template_expression(
        &mut self,
        tag: F::Expression,
        template: TemplateLiteral<F::Expression>,
    ) -> F::Expression {
        if self.downlevel_tagged_templates {
            self.create_es5_tagged_template_function_call(tag, template)
        } else {
            self.factory.create_tagged_template(tag, template)
        }
    }

    /// Translates a tagged template literal into an ES5-compatible call using `__makeTemplateObject`
    /// imported from `tslib`:
    /// `tag(__makeTemplateObject([cooked...], [raw...]), ...expressions)`.
    fn create_es5_tagged_template_function_call(
        &mut self,
        tag_handler: F::Expression,
        template: TemplateLiteral<F::Expression>,
    ) -> F::Expression {
        let make_template_object_helper = self.imports.add_import(ImportRequest::named(
            self.context_file,
            "tslib",
            "__makeTemplateObject",
        ));

        let mut cooked = Vec::with_capacity(template.elements.len());
        let mut raw = Vec::with_capacity(template.elements.len());
        for element in template.elements {
            let cooked_lit = self
                .factory
                .create_literal(&LiteralValue::String(element.cooked));
            let cooked_mapped = self
                .factory
                .set_source_map_range(cooked_lit, element.range.clone());
            cooked.push(cooked_mapped);

            let raw_lit = self
                .factory
                .create_literal(&LiteralValue::String(element.raw));
            let raw_mapped = self.factory.set_source_map_range(raw_lit, element.range);
            raw.push(raw_mapped);
        }

        let cooked_arr = self.factory.create_array_literal(cooked);
        let raw_arr = self.factory.create_array_literal(raw);
        let helper_call = self.factory.create_call_expression(
            make_template_object_helper,
            vec![cooked_arr, raw_arr],
            false,
        );

        let mut call_args = Vec::with_capacity(1 + template.expressions.len());
        call_args.push(helper_call);
        call_args.extend(template.expressions);

        self.factory
            .create_call_expression(tag_handler, call_args, false)
    }

    fn unwrap_ts_node(&mut self, ast: &WrappedNodeExpr) -> P<Node> {
        let raw_node = unwrap_node_from_wrapped(&ast.node).unwrap_or_else(|| {
            panic!(
                "WrappedNodeExpr must wrap a tsrs_ast::P<Node>, got {:?}",
                ast.node
            )
        });

        // If `raw_node` is an Identifier originating from a *different* SourceFile than
        // `self.context_file`, synthesize a fresh Identifier so `tsrs_printer`'s cross-file
        // source-file assertion is never tripped when emitting `self.context_file`.
        if is_identifier(raw_node)
            && let Some(node_sf) = get_source_file_of_node(raw_node)
            && node_sf.file_name() != self.context_file.file_name()
        {
            return self.factory.create_identifier(raw_node.text());
        }
        raw_node
    }
}

impl<F, I> StatementVisitor for ExpressionTranslatorVisitor<'_, F, I>
where
    F: AstFactory<Expression = P<Node>, Type = P<Node>>,
    I: ImportGenerator,
{
    type Context = Context;
    type Result = F::Statement;

    fn visit_declare_var_stmt(
        &mut self,
        stmt: &DeclareVarStmt,
        context: &mut Self::Context,
    ) -> Self::Result {
        let var_type = if self.downlevel_variable_declarations {
            VariableDeclarationType::Var
        } else if stmt.has_modifier(StmtModifier::Final) {
            VariableDeclarationType::Const
        } else {
            VariableDeclarationType::Let
        };
        let mut expr_ctx = context.with_expression_mode();
        let initializer = stmt
            .value
            .as_ref()
            .map(|v| v.visit_expression(self, &mut expr_ctx));
        let ty = stmt
            .r#type
            .as_ref()
            .and_then(|t| t.visit_type(self, context));
        let decl =
            self.factory
                .create_variable_declaration(&stmt.name, initializer, var_type, ty);
        let mapped = self.factory.set_statement_source_map_range(
            decl,
            SourceMapRange::from_parse_source_span(stmt.source_span.as_ref()),
        );
        self.attach_stmt_comments(mapped, &stmt.leading_comments)
    }

    fn visit_declare_function_stmt(
        &mut self,
        stmt: &DeclareFunctionStmt,
        context: &mut Self::Context,
    ) -> Self::Result {
        let params = self.translate_params(&stmt.params, context);
        let mut stmt_ctx = context.with_statement_mode();
        let stmts = self.visit_statements(&stmt.statements, &mut stmt_ctx);
        let block = self.factory.create_block(stmts);
        let return_type = stmt
            .r#type
            .as_ref()
            .and_then(|t| t.visit_type(self, context));
        let fn_decl =
            self.factory
                .create_function_declaration(&stmt.name, params, block, return_type);
        self.attach_stmt_comments(fn_decl, &stmt.leading_comments)
    }

    fn visit_expression_stmt(
        &mut self,
        stmt: &ExpressionStmt,
        context: &mut Self::Context,
    ) -> Self::Result {
        let mut stmt_ctx = context.with_statement_mode();
        let expr = stmt.expr.visit_expression(self, &mut stmt_ctx);
        let expr_stmt = self.factory.create_expression_statement(expr);
        let mapped = self.factory.set_statement_source_map_range(
            expr_stmt,
            SourceMapRange::from_parse_source_span(stmt.source_span.as_ref()),
        );
        self.attach_stmt_comments(mapped, &stmt.leading_comments)
    }

    fn visit_return_stmt(
        &mut self,
        stmt: &ReturnStmt,
        context: &mut Self::Context,
    ) -> Self::Result {
        let mut expr_ctx = context.with_expression_mode();
        let value = stmt.value.visit_expression(self, &mut expr_ctx);
        let ret = self.factory.create_return_statement(Some(value));
        let mapped = self.factory.set_statement_source_map_range(
            ret,
            SourceMapRange::from_parse_source_span(stmt.source_span.as_ref()),
        );
        self.attach_stmt_comments(mapped, &stmt.leading_comments)
    }

    fn visit_if_stmt(&mut self, stmt: &IfStmt, context: &mut Self::Context) -> Self::Result {
        let mut expr_ctx = context.with_expression_mode();
        let condition = stmt.condition.visit_expression(self, &mut expr_ctx);
        let mut stmt_ctx = context.with_statement_mode();
        let true_stmts = self.visit_statements(&stmt.true_case, &mut stmt_ctx);
        let then_block = self.factory.create_block(true_stmts);
        let else_block = if !stmt.false_case.is_empty() {
            let false_stmts = self.visit_statements(&stmt.false_case, &mut stmt_ctx);
            Some(self.factory.create_block(false_stmts))
        } else {
            None
        };
        let if_stmt = self
            .factory
            .create_if_statement(condition, then_block, else_block);
        self.attach_stmt_comments(if_stmt, &stmt.leading_comments)
    }
}

impl<F, I> ExpressionVisitor for ExpressionTranslatorVisitor<'_, F, I>
where
    F: AstFactory<Expression = P<Node>, Type = P<Node>>,
    I: ImportGenerator,
{
    type Context = Context;
    type Result = F::Expression;

    fn visit_read_var_expr(
        &mut self,
        ast: &ReadVarExpr,
        _context: &mut Self::Context,
    ) -> Self::Result {
        let identifier = self.factory.create_identifier(&ast.name);
        let mapped = self.set_expr_source_map_range(identifier, ast.source_span.as_ref());
        self.attach_expr_comments(mapped, &ast.leading_comments)
    }

    fn visit_write_var_expr(
        &mut self,
        ast: &WriteVarExpr,
        context: &mut Self::Context,
    ) -> Self::Result {
        let mut expr_ctx = context.with_expression_mode();
        let target = self.factory.create_identifier(&ast.name);
        let value = ast.value.visit_expression(self, &mut expr_ctx);
        let assign = self
            .factory
            .create_assignment(target, AstBinaryOperator::Assign, value);
        let result = if context.is_statement {
            assign
        } else {
            self.factory.create_parenthesized_expression(assign)
        };
        let mapped = self.set_expr_source_map_range(result, ast.source_span.as_ref());
        self.attach_expr_comments(mapped, &ast.leading_comments)
    }

    fn visit_write_key_expr(
        &mut self,
        ast: &WriteKeyExpr,
        context: &mut Self::Context,
    ) -> Self::Result {
        let mut expr_ctx = context.with_expression_mode();
        let raw_receiver = ast.receiver.visit_expression(self, &mut expr_ctx);
        let receiver = if is_safe_access(&ast.receiver) {
            self.factory.create_parenthesized_expression(raw_receiver)
        } else {
            raw_receiver
        };
        let index = ast.index.visit_expression(self, &mut expr_ctx);
        let value = ast.value.visit_expression(self, &mut expr_ctx);
        let target = self.factory.create_element_access(receiver, index);
        let assign = self
            .factory
            .create_assignment(target, AstBinaryOperator::Assign, value);
        let result = if context.is_statement {
            assign
        } else {
            self.factory.create_parenthesized_expression(assign)
        };
        let mapped = self.set_expr_source_map_range(result, ast.source_span.as_ref());
        self.attach_expr_comments(mapped, &ast.leading_comments)
    }

    fn visit_write_prop_expr(
        &mut self,
        ast: &WritePropExpr,
        context: &mut Self::Context,
    ) -> Self::Result {
        let mut expr_ctx = context.with_expression_mode();
        let raw_receiver = ast.receiver.visit_expression(self, &mut expr_ctx);
        let receiver = if is_safe_access(&ast.receiver) {
            self.factory.create_parenthesized_expression(raw_receiver)
        } else {
            raw_receiver
        };
        let value = ast.value.visit_expression(self, &mut expr_ctx);
        let target = self.factory.create_property_access(receiver, &ast.name);
        let assign = self
            .factory
            .create_assignment(target, AstBinaryOperator::Assign, value);
        let result = if context.is_statement {
            assign
        } else {
            self.factory.create_parenthesized_expression(assign)
        };
        let mapped = self.set_expr_source_map_range(result, ast.source_span.as_ref());
        self.attach_expr_comments(mapped, &ast.leading_comments)
    }

    fn visit_invoke_function_expr(
        &mut self,
        ast: &InvokeFunctionExpr,
        context: &mut Self::Context,
    ) -> Self::Result {
        let mut expr_ctx = context.with_expression_mode();
        let callee = ast.fn_expr.visit_expression(self, &mut expr_ctx);
        let args = ast
            .args
            .iter()
            .map(|arg| arg.visit_expression(self, &mut expr_ctx))
            .collect();
        let call = if is_safe_invoke(ast) {
            self.factory
                .create_call_chain(callee, args, ast.pure, ast.is_optional)
        } else {
            self.factory.create_call_expression(callee, args, ast.pure)
        };
        let mapped = self.set_expr_source_map_range(call, ast.source_span.as_ref());
        self.attach_expr_comments(mapped, &ast.leading_comments)
    }

    fn visit_tagged_template_literal_expr(
        &mut self,
        ast: &TaggedTemplateLiteralExpr,
        context: &mut Self::Context,
    ) -> Self::Result {
        let mut expr_ctx = context.with_expression_mode();
        let tag = ast.tag.visit_expression(self, &mut expr_ctx);
        let tpl = self.get_template_literal_from_ast(&ast.template, &mut expr_ctx);
        let tagged = self.create_tagged_template_expression(tag, tpl);
        let mapped = self.set_expr_source_map_range(tagged, ast.source_span.as_ref());
        self.attach_expr_comments(mapped, &ast.leading_comments)
    }

    fn visit_template_literal_expr(
        &mut self,
        ast: &TemplateLiteralExpr,
        context: &mut Self::Context,
    ) -> Self::Result {
        let tpl = self.get_template_literal_from_ast(ast, context);
        let node = self.factory.create_template_literal(tpl);
        let mapped = self.set_expr_source_map_range(node, ast.source_span.as_ref());
        self.attach_expr_comments(mapped, &ast.leading_comments)
    }

    fn visit_template_literal_element_expr(
        &mut self,
        ast: &TemplateLiteralElementExpr,
        _context: &mut Self::Context,
    ) -> Self::Result {
        let lit = self
            .factory
            .create_literal(&LiteralValue::String(ast.text.clone()));
        let mapped = self.set_expr_source_map_range(lit, ast.source_span.as_ref());
        self.attach_expr_comments(mapped, &ast.leading_comments)
    }

    fn visit_instantiate_expr(
        &mut self,
        ast: &InstantiateExpr,
        context: &mut Self::Context,
    ) -> Self::Result {
        let mut expr_ctx = context.with_expression_mode();
        let class_expr = ast.class_expr.visit_expression(self, &mut expr_ctx);
        let args = ast
            .args
            .iter()
            .map(|arg| arg.visit_expression(self, &mut expr_ctx))
            .collect();
        let node = self.factory.create_new_expression(class_expr, args);
        self.attach_expr_comments(node, &ast.leading_comments)
    }

    fn visit_literal_expr(&mut self, ast: &LiteralExpr, _context: &mut Self::Context) -> Self::Result {
        let lit = self.factory.create_literal(&ast.value);
        let mapped = self.set_expr_source_map_range(lit, ast.source_span.as_ref());
        self.attach_expr_comments(mapped, &ast.leading_comments)
    }

    fn visit_regular_expression_literal(
        &mut self,
        ast: &RegularExpressionLiteralExpr,
        _context: &mut Self::Context,
    ) -> Self::Result {
        let regex = self
            .factory
            .create_regular_expression_literal(&ast.body, ast.flags.as_deref());
        let mapped = self.set_expr_source_map_range(regex, ast.source_span.as_ref());
        self.attach_expr_comments(mapped, &ast.leading_comments)
    }

    fn visit_localized_string(
        &mut self,
        ast: &LocalizedString,
        context: &mut Self::Context,
    ) -> Self::Result {
        let mut expr_ctx = context.with_expression_mode();
        let mut elements = Vec::with_capacity(ast.expressions.len() + 1);
        elements.push(TemplateElement::from_cooked_raw(ast.serialize_i18n_head()));

        let mut expressions = Vec::with_capacity(ast.expressions.len());
        for (i, expr) in ast.expressions.iter().enumerate() {
            let visited = expr.visit_expression(self, &mut expr_ctx);
            let placeholder_span = ast.get_placeholder_source_span(i);
            let placeholder = self.set_expr_source_map_range(visited, placeholder_span.as_ref());
            expressions.push(placeholder);
            elements.push(TemplateElement::from_cooked_raw(
                ast.serialize_i18n_template_part(i + 1),
            ));
        }

        let localize_tag = self.factory.create_identifier("$localize");
        let tagged = self.create_tagged_template_expression(
            localize_tag,
            TemplateLiteral {
                elements,
                expressions,
            },
        );
        let mapped = self.set_expr_source_map_range(tagged, ast.source_span.as_ref());
        self.attach_expr_comments(mapped, &ast.leading_comments)
    }

    fn visit_external_expr(
        &mut self,
        ast: &ExternalExpr,
        _context: &mut Self::Context,
    ) -> Self::Result {
        let result = match (&ast.value.module_name, &ast.value.name) {
            (Some(module_name), None) => self
                .imports
                .add_import(ImportRequest::namespace(self.context_file, module_name.clone())),
            (None, None) => panic!("Invalid ExternalExpr import without name nor module_name"),
            (Some(module_name), Some(symbol_name)) => self.imports.add_import(ImportRequest::named(
                self.context_file,
                module_name.clone(),
                symbol_name.clone(),
            )),
            (None, Some(ambient_name)) => self.factory.create_identifier(ambient_name),
        };
        self.attach_expr_comments(result, &ast.leading_comments)
    }

    fn visit_conditional_expr(
        &mut self,
        ast: &ConditionalExpr,
        context: &mut Self::Context,
    ) -> Self::Result {
        let mut expr_ctx = context.with_expression_mode();
        let cond = ast.condition.visit_expression(self, &mut expr_ctx);
        let true_case = ast.true_case.visit_expression(self, &mut expr_ctx);
        let false_case = match &ast.false_case {
            Some(fc) => fc.visit_expression(self, &mut expr_ctx),
            None => self.factory.create_literal(&LiteralValue::Undefined),
        };
        let node = self.factory.create_conditional(cond, true_case, false_case);
        self.attach_expr_comments(node, &ast.leading_comments)
    }

    fn visit_dynamic_import_expr(
        &mut self,
        ast: &DynamicImportExpr,
        context: &mut Self::Context,
    ) -> Self::Result {
        let mut expr_ctx = context.with_expression_mode();
        let url_expr = match &ast.url {
            DynamicImportUrl::String(s) => self
                .factory
                .create_literal(&LiteralValue::String(s.clone())),
            DynamicImportUrl::Expr(e) => e.visit_expression(self, &mut expr_ctx),
        };
        if let Some(comment) = &ast.url_comment {
            self.factory.attach_comments(
                &url_expr,
                &[LeadingComment::new(comment.clone(), true, false)],
            );
        }
        let dyn_import = self
            .factory
            .create_dynamic_import(DynamicImportTarget::Expression(url_expr));
        self.attach_expr_comments(dyn_import, &ast.leading_comments)
    }

    fn visit_not_expr(&mut self, ast: &NotExpr, context: &mut Self::Context) -> Self::Result {
        let mut expr_ctx = context.with_expression_mode();
        let operand = ast.condition.visit_expression(self, &mut expr_ctx);
        let node = self
            .factory
            .create_unary_expression(AstUnaryOperator::Not, operand, true);
        self.attach_expr_comments(node, &ast.leading_comments)
    }

    fn visit_function_expr(
        &mut self,
        ast: &FunctionExpr,
        context: &mut Self::Context,
    ) -> Self::Result {
        let params = self.translate_params(&ast.params, context);
        let mut stmt_ctx = context.with_statement_mode();
        let stmts = self.visit_statements(&ast.statements, &mut stmt_ctx);
        let block = self.factory.create_block(stmts);
        let return_type = ast
            .r#type
            .as_ref()
            .and_then(|t| t.visit_type(self, context));
        let fn_expr = self.factory.create_function_expression(
            ast.name.as_deref(),
            params,
            block,
            return_type,
        );
        self.attach_expr_comments(fn_expr, &ast.leading_comments)
    }

    fn visit_arrow_function_expr(
        &mut self,
        ast: &ArrowFunctionExpr,
        context: &mut Self::Context,
    ) -> Self::Result {
        let params = self.translate_params(&ast.params, context);
        let body = match &ast.body {
            ArrowFunctionBody::Statements(stmts) => {
                let mut stmt_ctx = context.with_statement_mode();
                let visited = self.visit_statements(stmts, &mut stmt_ctx);
                ArrowFunctionBodyNode::Statement(self.factory.create_block(visited))
            }
            ArrowFunctionBody::Expr(expr) => {
                let mut expr_ctx = context.with_expression_mode();
                ArrowFunctionBodyNode::Expression(expr.visit_expression(self, &mut expr_ctx))
            }
        };
        let return_type = ast
            .r#type
            .as_ref()
            .and_then(|t| t.visit_type(self, context));
        let arrow = self
            .factory
            .create_arrow_function_expression(params, body, return_type);
        self.attach_expr_comments(arrow, &ast.leading_comments)
    }

    fn visit_unary_operator_expr(
        &mut self,
        ast: &UnaryOperatorExpr,
        context: &mut Self::Context,
    ) -> Self::Result {
        let mut expr_ctx = context.with_expression_mode();
        let operand = ast.expr.visit_expression(self, &mut expr_ctx);
        let unary = self.factory.create_unary_expression(
            AstUnaryOperator::from(ast.operator),
            operand,
            ast.is_prefix,
        );
        let maybe_paren = if ast.parens {
            self.factory.create_parenthesized_expression(unary)
        } else {
            unary
        };
        self.attach_expr_comments(maybe_paren, &ast.leading_comments)
    }

    fn visit_parenthesized_expr(
        &mut self,
        ast: &ParenthesizedExpr,
        context: &mut Self::Context,
    ) -> Self::Result {
        let mut expr_ctx = context.with_expression_mode();
        let inner = ast.expr.visit_expression(self, &mut expr_ctx);
        let paren = self.factory.create_parenthesized_expression(inner);
        self.attach_expr_comments(paren, &ast.leading_comments)
    }

    fn visit_binary_operator_expr(
        &mut self,
        ast: &BinaryOperatorExpr,
        context: &mut Self::Context,
    ) -> Self::Result {
        let mut expr_ctx = context.with_expression_mode();
        let lhs = if ast.is_assignment() {
            match &*ast.lhs {
                Expression::ReadProp(rp) if !rp.is_optional && is_safe_access(&rp.receiver) => {
                    let raw_recv = rp.receiver.visit_expression(self, &mut expr_ctx);
                    let recv = self.factory.create_parenthesized_expression(raw_recv);
                    let prop = self.factory.create_property_access(recv, &rp.name);
                    let mapped_prop = self.set_expr_source_map_range(prop, rp.source_span.as_ref());
                    self.attach_expr_comments(mapped_prop, &rp.leading_comments)
                }
                Expression::ReadKey(rk) if !rk.is_optional && is_safe_access(&rk.receiver) => {
                    let raw_recv = rk.receiver.visit_expression(self, &mut expr_ctx);
                    let recv = self.factory.create_parenthesized_expression(raw_recv);
                    let index = rk.index.visit_expression(self, &mut expr_ctx);
                    let elem = self.factory.create_element_access(recv, index);
                    let mapped_elem = self.set_expr_source_map_range(elem, rk.source_span.as_ref());
                    self.attach_expr_comments(mapped_elem, &rk.leading_comments)
                }
                _ => ast.lhs.visit_expression(self, &mut expr_ctx),
            }
        } else {
            ast.lhs.visit_expression(self, &mut expr_ctx)
        };
        let rhs = ast.rhs.visit_expression(self, &mut expr_ctx);
        let op = AstBinaryOperator::from(ast.operator);
        let node = if ast.is_assignment() {
            self.factory.create_assignment(lhs, op, rhs)
        } else {
            self.factory.create_binary_expression(lhs, op, rhs)
        };
        let mapped = self.set_expr_source_map_range(node, ast.source_span.as_ref());
        self.attach_expr_comments(mapped, &ast.leading_comments)
    }

    fn visit_read_prop_expr(
        &mut self,
        ast: &ReadPropExpr,
        context: &mut Self::Context,
    ) -> Self::Result {
        let mut expr_ctx = context.with_expression_mode();
        let receiver = ast.receiver.visit_expression(self, &mut expr_ctx);
        let node = if is_safe_prop(ast) {
            self.factory
                .create_property_access_chain(receiver, &ast.name, ast.is_optional)
        } else {
            self.factory.create_property_access(receiver, &ast.name)
        };
        let mapped = self.set_expr_source_map_range(node, ast.source_span.as_ref());
        self.attach_expr_comments(mapped, &ast.leading_comments)
    }

    fn visit_read_key_expr(
        &mut self,
        ast: &ReadKeyExpr,
        context: &mut Self::Context,
    ) -> Self::Result {
        let mut expr_ctx = context.with_expression_mode();
        let receiver = ast.receiver.visit_expression(self, &mut expr_ctx);
        let index = ast.index.visit_expression(self, &mut expr_ctx);
        let node = if is_safe_key(ast) {
            self.factory
                .create_element_access_chain(receiver, index, ast.is_optional)
        } else {
            self.factory.create_element_access(receiver, index)
        };
        let mapped = self.set_expr_source_map_range(node, ast.source_span.as_ref());
        self.attach_expr_comments(mapped, &ast.leading_comments)
    }

    fn visit_literal_array_expr(
        &mut self,
        ast: &LiteralArrayExpr,
        context: &mut Self::Context,
    ) -> Self::Result {
        let mut expr_ctx = context.with_expression_mode();
        let entries = ast
            .entries
            .iter()
            .map(|expr| {
                let visited = expr.visit_expression(self, &mut expr_ctx);
                self.set_expr_source_map_range(visited, ast.source_span.as_ref())
            })
            .collect();
        let arr = self.factory.create_array_literal(entries);
        self.attach_expr_comments(arr, &ast.leading_comments)
    }

    fn visit_literal_map_expr(
        &mut self,
        ast: &LiteralMapExpr,
        context: &mut Self::Context,
    ) -> Self::Result {
        let mut expr_ctx = context.with_expression_mode();
        let properties = ast
            .entries
            .iter()
            .map(|entry| match entry {
                LiteralMapEntry::Property(prop) => {
                    let value = prop.value.visit_expression(self, &mut expr_ctx);
                    ObjectLiteralProperty::Property(ObjectLiteralAssignment {
                        property_name: prop.key.clone(),
                        value,
                        quoted: prop.quoted,
                        leading_comments: prop.leading_comments.clone(),
                    })
                }
                LiteralMapEntry::Spread(spread) => {
                    let expression = spread.expression.visit_expression(self, &mut expr_ctx);
                    ObjectLiteralProperty::Spread(ObjectLiteralSpread { expression })
                }
            })
            .collect();
        let obj = self.factory.create_object_literal(properties);
        let mapped = self.set_expr_source_map_range(obj, ast.source_span.as_ref());
        self.attach_expr_comments(mapped, &ast.leading_comments)
    }

    fn visit_comma_expr(&mut self, ast: &CommaExpr, context: &mut Self::Context) -> Self::Result {
        assert!(!ast.parts.is_empty(), "CommaExpr cannot have empty parts");
        let mut expr_ctx = context.with_expression_mode();
        let mut iter = ast.parts.iter();
        let first = iter
            .next()
            .expect("non-empty")
            .visit_expression(self, &mut expr_ctx);
        let combined = iter.fold(first, |acc, part| {
            let rhs = part.visit_expression(self, &mut expr_ctx);
            self.factory
                .create_binary_expression(acc, AstBinaryOperator::Comma, rhs)
        });
        let result = if !context.is_statement && ast.parts.len() > 1 {
            self.factory.create_parenthesized_expression(combined)
        } else {
            combined
        };
        let mapped = self.set_expr_source_map_range(result, ast.source_span.as_ref());
        self.attach_expr_comments(mapped, &ast.leading_comments)
    }

    fn visit_wrapped_node_expr(
        &mut self,
        ast: &WrappedNodeExpr,
        _context: &mut Self::Context,
    ) -> Self::Result {
        if let Some(cb) = &mut self.record_wrapped_node {
            cb(ast);
        }
        let node = self.unwrap_ts_node(ast);
        let mapped = self.set_expr_source_map_range(node, ast.source_span.as_ref());
        self.attach_expr_comments(mapped, &ast.leading_comments)
    }

    fn visit_typeof_expr(&mut self, ast: &TypeofExpr, context: &mut Self::Context) -> Self::Result {
        let mut expr_ctx = context.with_expression_mode();
        let inner = ast.expr.visit_expression(self, &mut expr_ctx);
        let node = self.factory.create_type_of_expression(inner);
        self.attach_expr_comments(node, &ast.leading_comments)
    }

    fn visit_void_expr(&mut self, ast: &VoidExpr, context: &mut Self::Context) -> Self::Result {
        let mut expr_ctx = context.with_expression_mode();
        let inner = ast.expr.visit_expression(self, &mut expr_ctx);
        let node = self.factory.create_void_expression(inner);
        self.attach_expr_comments(node, &ast.leading_comments)
    }

    fn visit_spread_element_expr(
        &mut self,
        ast: &SpreadElementExpr,
        context: &mut Self::Context,
    ) -> Self::Result {
        let mut expr_ctx = context.with_expression_mode();
        let expr = ast.expression.visit_expression(self, &mut expr_ctx);
        let spread = self.factory.create_spread_element(expr);
        let mapped = self.set_expr_source_map_range(spread, ast.source_span.as_ref());
        self.attach_expr_comments(mapped, &ast.leading_comments)
    }
}

impl<F, I> TypeVisitor for ExpressionTranslatorVisitor<'_, F, I>
where
    F: AstFactory<Expression = P<Node>, Type = P<Node>>,
    I: ImportGenerator,
{
    type Context = Context;
    type Result = Option<F::Type>;

    fn visit_builtin_type(
        &mut self,
        r#type: &BuiltinType,
        _context: &mut Self::Context,
    ) -> Self::Result {
        let built_in = match r#type.name {
            BuiltinTypeName::Bool => BuiltInType::Boolean,
            BuiltinTypeName::String => BuiltInType::String,
            BuiltinTypeName::Dynamic => BuiltInType::Any,
            BuiltinTypeName::Number | BuiltinTypeName::Int => BuiltInType::Number,
            BuiltinTypeName::Function => BuiltInType::Function,
            BuiltinTypeName::None => BuiltInType::Never,
            BuiltinTypeName::Inferred => return None,
        };
        Some(self.factory.create_built_in_type(built_in))
    }

    fn visit_expression_type(
        &mut self,
        r#type: &ExpressionType,
        context: &mut Self::Context,
    ) -> Self::Result {
        let expr = r#type.value.visit_expression(self, context);
        let type_params = match &r#type.type_params {
            None => None,
            Some(params) if params.is_empty() => None,
            Some(params) => Some(
                params
                    .iter()
                    .map(|p| {
                        p.visit_type(self, context)
                            .unwrap_or_else(|| self.factory.create_built_in_type(BuiltInType::Any))
                    })
                    .collect(),
            ),
        };
        Some(self.factory.create_expression_type(expr, type_params))
    }

    fn visit_array_type(
        &mut self,
        r#type: &ArrayType,
        context: &mut Self::Context,
    ) -> Self::Result {
        let elem = r#type
            .of
            .visit_type(self, context)
            .unwrap_or_else(|| self.factory.create_built_in_type(BuiltInType::Any));
        Some(self.factory.create_array_type(elem))
    }

    fn visit_map_type(&mut self, r#type: &MapType, context: &mut Self::Context) -> Self::Result {
        let value_type = match &r#type.value_type {
            None => self.factory.create_built_in_type(BuiltInType::Unknown),
            Some(vt) => vt
                .visit_type(self, context)
                .unwrap_or_else(|| self.factory.create_built_in_type(BuiltInType::Unknown)),
        };
        Some(self.factory.create_map_type(value_type))
    }

    fn visit_transplanted_type(
        &mut self,
        r#type: &TransplantedType,
        _context: &mut Self::Context,
    ) -> Self::Result {
        let node = unwrap_node_from_wrapped(&r#type.r#type).unwrap_or_else(|| {
            panic!(
                "TransplantedType in ExpressionTranslatorVisitor must wrap a tsrs_ast::P<Node>, got {:?}",
                r#type.r#type
            )
        });
        Some(self.factory.transplant_type(node))
    }
}
