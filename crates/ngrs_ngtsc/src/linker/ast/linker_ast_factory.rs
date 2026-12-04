//! Linker AST factory (`LinkerAstFactory`, `LinkerSourceMapLocation`, `LinkerLineCol`).
//!
//! 1:1 port of `@angular/compiler-cli/linker/babel/src/ast/babel_ast_factory.ts` backed by
//! `tsrs_ast::Node` and [`TypeScriptAstFactory`].

use ngrs_compiler::output::output_ast::{LeadingComment, LiteralValue};
use rustc_hash::FxHashMap;
use tsrs_ast::{
    Node, is_array_literal_expression, is_element_access_expression, is_identifier,
    is_object_literal_expression, is_parenthesized_expression, is_property_access_expression,
};
use tsrs_core::P;
use tsrs_printer::EmitContext;

use crate::translator::{
    ArrowFunctionBodyNode, AstBinaryOperator, AstFactory, AstUnaryOperator, BuiltInType,
    DynamicImportTarget, ObjectLiteralProperty, Parameter, SourceMapRange, TemplateLiteral,
    TypeScriptAstFactory, VariableDeclarationType,
};

/// 1-based line and 0-based column position attached to a node by
/// [`LinkerAstFactory::set_source_map_range`], mirroring Babel's `SourceLocation` (`line` is
/// 1-based, `column` is 0-based).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LinkerLineCol {
    /// 1-based line number (`range.start.line + 1`).
    pub line: usize,
    /// 0-based column number (`range.start.column`).
    pub column: usize,
}

/// Source-map location metadata attached to an AST node by
/// [`LinkerAstFactory::set_source_map_range`].
///
/// Mirrors `node.loc`, `node.start`, and `node.end` in
/// `@angular/compiler-cli/linker/babel/src/ast/babel_ast_factory.ts`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkerSourceMapLocation {
    /// External filename when `range.url != source_path`, or `None` (`undefined` in Babel) when
    /// `range.url == source_path`.
    pub filename: Option<String>,
    /// 1-based start line and 0-based start column.
    pub start: LinkerLineCol,
    /// 1-based end line and 0-based end column.
    pub end: LinkerLineCol,
    /// Byte/character start offset (`node.start`).
    pub start_offset: usize,
    /// Byte/character end offset (`node.end`).
    pub end_offset: usize,
}

/// Returns `true` if `path` has a TypeScript extension (`.ts`, `.mts`, `.cts`, `.tsx`).
#[must_use]
pub fn is_ts_source_path(path: &str) -> bool {
    std::path::Path::new(path).extension().is_some_and(|ext| {
        ext.eq_ignore_ascii_case("ts")
            || ext.eq_ignore_ascii_case("mts")
            || ext.eq_ignore_ascii_case("cts")
            || ext.eq_ignore_ascii_case("tsx")
    })
}

const fn is_assignment_operator(op: AstBinaryOperator) -> bool {
    matches!(
        op,
        AstBinaryOperator::Assign
            | AstBinaryOperator::AdditionAssignment
            | AstBinaryOperator::SubtractionAssignment
            | AstBinaryOperator::MultiplicationAssignment
            | AstBinaryOperator::DivisionAssignment
            | AstBinaryOperator::RemainderAssignment
            | AstBinaryOperator::ExponentiationAssignment
            | AstBinaryOperator::AndAssignment
            | AstBinaryOperator::OrAssignment
            | AstBinaryOperator::NullishCoalesceAssignment
            | AstBinaryOperator::BitwiseAndAssignment
            | AstBinaryOperator::BitwiseOrAssignment
            | AstBinaryOperator::RightShiftAssignment
            | AstBinaryOperator::UnsignedRightShiftAssignment
            | AstBinaryOperator::LeftShiftAssignment
            | AstBinaryOperator::BitwiseXorAssignment
    )
}

fn is_lhs_expression(mut expr: P<Node>) -> bool {
    while is_parenthesized_expression(expr) {
        expr = expr.as_parenthesized_expression().expression();
    }
    is_identifier(expr)
        || is_property_access_expression(expr)
        || is_element_access_expression(expr)
        || is_object_literal_expression(expr)
        || is_array_literal_expression(expr)
}

/// Linker [`AstFactory`] implementation mirroring `BabelAstFactory` in
/// `@angular/compiler-cli/linker/babel/src/ast/babel_ast_factory.ts`:
/// - Emits TypeScript type annotations only when `source_path` has a `.ts`/`.mts`/`.cts`/`.tsx`
///   extension (or when `types_enabled` is explicitly enabled).
/// - Emits `NaN` numeric literals as `Identifier("NaN")`.
/// - Rejects assignment operators in `create_binary_expression` and non-LVal targets in
///   `create_assignment`.
/// - Records external vs same-file source-map locations matching Babel's `setSourceMapRange`.
pub struct LinkerAstFactory {
    source_path: String,
    types_enabled: bool,
    inner: TypeScriptAstFactory,
    locations: FxHashMap<P<Node>, LinkerSourceMapLocation>,
}

impl LinkerAstFactory {
    /// Creates a new [`LinkerAstFactory`] for `source_path` using the thread-local default
    /// [`EmitContext`].
    #[must_use]
    pub fn new(source_path: impl Into<String>) -> Self {
        let source_path = source_path.into();
        let types_enabled = is_ts_source_path(&source_path);
        Self {
            source_path,
            types_enabled,
            inner: TypeScriptAstFactory::new(false),
            locations: FxHashMap::default(),
        }
    }

    /// Creates a new [`LinkerAstFactory`] backed by an explicit [`EmitContext`].
    #[must_use]
    pub fn with_emit_context(
        source_path: impl Into<String>,
        annotate_for_closure_compiler: bool,
        emit_context: P<EmitContext>,
    ) -> Self {
        let source_path = source_path.into();
        let types_enabled = is_ts_source_path(&source_path);
        Self {
            source_path,
            types_enabled,
            inner: TypeScriptAstFactory::with_emit_context(
                annotate_for_closure_compiler,
                emit_context,
            ),
            locations: FxHashMap::default(),
        }
    }

    /// Overrides whether TypeScript type annotations are emitted on declarations and parameters.
    #[must_use]
    pub const fn with_types_enabled(mut self, types_enabled: bool) -> Self {
        self.types_enabled = types_enabled;
        self
    }

    /// Returns the source path passed to the constructor.
    #[inline]
    #[must_use]
    pub fn source_path(&self) -> &str {
        &self.source_path
    }

    /// Returns `true` if TypeScript type annotations are enabled for this factory.
    #[inline]
    #[must_use]
    pub const fn types_enabled(&self) -> bool {
        self.types_enabled
    }

    /// Returns the underlying [`EmitContext`].
    #[inline]
    #[must_use]
    pub fn emit_context(&self) -> P<EmitContext> {
        self.inner.emit_context()
    }

    /// Borrows the underlying [`TypeScriptAstFactory`].
    #[inline]
    #[must_use]
    pub const fn inner(&self) -> &TypeScriptAstFactory {
        &self.inner
    }

    /// Mutably borrows the underlying [`TypeScriptAstFactory`].
    #[inline]
    pub fn inner_mut(&mut self) -> &mut TypeScriptAstFactory {
        &mut self.inner
    }

    /// Returns the [`LinkerSourceMapLocation`] attached to `node`, if any.
    #[inline]
    #[must_use]
    pub fn get_source_map_location(&self, node: P<Node>) -> Option<&LinkerSourceMapLocation> {
        self.locations.get(&node)
    }

    /// Creates a prefix unary expression (`is_prefix = true`), mirroring the default
    /// `isPrefix = true` parameter on `BabelAstFactory.createUnaryExpression`.
    #[inline]
    pub fn create_prefix_unary_expression(
        &mut self,
        operator: AstUnaryOperator,
        operand: P<Node>,
    ) -> P<Node> {
        self.create_unary_expression(operator, operand, true)
    }

    fn strip_params(&self, parameters: Vec<Parameter<P<Node>>>) -> Vec<Parameter<P<Node>>> {
        if self.types_enabled {
            parameters
        } else {
            parameters
                .into_iter()
                .map(|p| Parameter::new(p.name, None))
                .collect()
        }
    }

    #[inline]
    const fn strip_type(&self, ty: Option<P<Node>>) -> Option<P<Node>> {
        if self.types_enabled { ty } else { None }
    }

    fn record_location(&mut self, node: P<Node>, range: Option<SourceMapRange>) -> P<Node> {
        let Some(r) = range else {
            return node;
        };
        let filename = (r.url() != self.source_path).then(|| r.url().to_owned());
        self.locations.insert(
            node,
            LinkerSourceMapLocation {
                filename,
                start: LinkerLineCol {
                    line: r.start.line + 1,
                    column: r.start.column,
                },
                end: LinkerLineCol {
                    line: r.end.line + 1,
                    column: r.end.column,
                },
                start_offset: r.start.offset,
                end_offset: r.end.offset,
            },
        );
        self.inner.set_source_map_range(node, Some(r))
    }
}

impl AstFactory for LinkerAstFactory {
    type Statement = P<Node>;
    type Expression = P<Node>;
    type Type = P<Node>;

    fn attach_comments(
        &mut self,
        expression: &Self::Expression,
        leading_comments: &[LeadingComment],
    ) {
        self.inner.attach_comments(expression, leading_comments);
    }

    fn attach_statement_comments(
        &mut self,
        statement: &Self::Statement,
        leading_comments: &[LeadingComment],
    ) {
        self.inner
            .attach_statement_comments(statement, leading_comments);
    }

    fn create_array_literal(&mut self, elements: Vec<Self::Expression>) -> Self::Expression {
        self.inner.create_array_literal(elements)
    }

    fn create_assignment(
        &mut self,
        target: Self::Expression,
        operator: AstBinaryOperator,
        value: Self::Expression,
    ) -> Self::Expression {
        assert!(
            is_lhs_expression(target),
            "Unsupported syntax, expected must be a left hand side expression."
        );
        self.inner.create_assignment(target, operator, value)
    }

    fn create_binary_expression(
        &mut self,
        left_operand: Self::Expression,
        operator: AstBinaryOperator,
        right_operand: Self::Expression,
    ) -> Self::Expression {
        assert!(
            !is_assignment_operator(operator),
            "Unexpected assignment operator {operator:?}"
        );
        self.inner
            .create_binary_expression(left_operand, operator, right_operand)
    }

    fn create_block(&mut self, body: Vec<Self::Statement>) -> Self::Statement {
        self.inner.create_block(body)
    }

    fn create_call_expression(
        &mut self,
        callee: Self::Expression,
        args: Vec<Self::Expression>,
        pure: bool,
    ) -> Self::Expression {
        self.inner.create_call_expression(callee, args, pure)
    }

    fn create_call_chain(
        &mut self,
        callee: Self::Expression,
        args: Vec<Self::Expression>,
        pure: bool,
        is_optional: bool,
    ) -> Self::Expression {
        self.inner
            .create_call_chain(callee, args, pure, is_optional)
    }

    fn create_conditional(
        &mut self,
        condition: Self::Expression,
        then_expression: Self::Expression,
        else_expression: Self::Expression,
    ) -> Self::Expression {
        self.inner
            .create_conditional(condition, then_expression, else_expression)
    }

    fn create_element_access(
        &mut self,
        expression: Self::Expression,
        element: Self::Expression,
    ) -> Self::Expression {
        self.inner.create_element_access(expression, element)
    }

    fn create_element_access_chain(
        &mut self,
        expression: Self::Expression,
        element: Self::Expression,
        is_optional: bool,
    ) -> Self::Expression {
        self.inner
            .create_element_access_chain(expression, element, is_optional)
    }

    fn create_expression_statement(&mut self, expression: Self::Expression) -> Self::Statement {
        self.inner.create_expression_statement(expression)
    }

    fn create_function_declaration(
        &mut self,
        function_name: &str,
        parameters: Vec<Parameter<Self::Type>>,
        body: Self::Statement,
        return_type: Option<Self::Type>,
    ) -> Self::Statement {
        let params = self.strip_params(parameters);
        let ret = self.strip_type(return_type);
        self.inner
            .create_function_declaration(function_name, params, body, ret)
    }

    fn create_function_expression(
        &mut self,
        function_name: Option<&str>,
        parameters: Vec<Parameter<Self::Type>>,
        body: Self::Statement,
        return_type: Option<Self::Type>,
    ) -> Self::Expression {
        let params = self.strip_params(parameters);
        let ret = self.strip_type(return_type);
        self.inner
            .create_function_expression(function_name, params, body, ret)
    }

    fn create_arrow_function_expression(
        &mut self,
        parameters: Vec<Parameter<Self::Type>>,
        body: ArrowFunctionBodyNode<Self::Statement, Self::Expression>,
        return_type: Option<Self::Type>,
    ) -> Self::Expression {
        let params = self.strip_params(parameters);
        let ret = self.strip_type(return_type);
        self.inner
            .create_arrow_function_expression(params, body, ret)
    }

    fn create_dynamic_import(
        &mut self,
        url: DynamicImportTarget<Self::Expression>,
    ) -> Self::Expression {
        self.inner.create_dynamic_import(url)
    }

    fn create_identifier(&mut self, name: &str) -> Self::Expression {
        self.inner.create_identifier(name)
    }

    fn create_if_statement(
        &mut self,
        condition: Self::Expression,
        then_statement: Self::Statement,
        else_statement: Option<Self::Statement>,
    ) -> Self::Statement {
        self.inner
            .create_if_statement(condition, then_statement, else_statement)
    }

    fn create_literal(&mut self, value: &LiteralValue) -> Self::Expression {
        if let LiteralValue::Number(n) = value
            && n.is_nan()
        {
            return self.inner.create_identifier("NaN");
        }
        self.inner.create_literal(value)
    }

    fn create_new_expression(
        &mut self,
        expression: Self::Expression,
        args: Vec<Self::Expression>,
    ) -> Self::Expression {
        self.inner.create_new_expression(expression, args)
    }

    fn create_object_literal(
        &mut self,
        properties: Vec<ObjectLiteralProperty<Self::Expression>>,
    ) -> Self::Expression {
        self.inner.create_object_literal(properties)
    }

    fn create_parenthesized_expression(
        &mut self,
        expression: Self::Expression,
    ) -> Self::Expression {
        self.inner.create_parenthesized_expression(expression)
    }

    fn create_property_access(
        &mut self,
        expression: Self::Expression,
        property_name: &str,
    ) -> Self::Expression {
        self.inner.create_property_access(expression, property_name)
    }

    fn create_property_access_chain(
        &mut self,
        expression: Self::Expression,
        property_name: &str,
        is_optional: bool,
    ) -> Self::Expression {
        self.inner
            .create_property_access_chain(expression, property_name, is_optional)
    }

    fn create_return_statement(&mut self, expression: Option<Self::Expression>) -> Self::Statement {
        self.inner.create_return_statement(expression)
    }

    fn create_tagged_template(
        &mut self,
        tag: Self::Expression,
        template: TemplateLiteral<Self::Expression>,
    ) -> Self::Expression {
        self.inner.create_tagged_template(tag, template)
    }

    fn create_template_literal(
        &mut self,
        template: TemplateLiteral<Self::Expression>,
    ) -> Self::Expression {
        self.inner.create_template_literal(template)
    }

    fn create_throw_statement(&mut self, expression: Self::Expression) -> Self::Statement {
        self.inner.create_throw_statement(expression)
    }

    fn create_type_of_expression(&mut self, expression: Self::Expression) -> Self::Expression {
        self.inner.create_type_of_expression(expression)
    }

    fn create_void_expression(&mut self, expression: Self::Expression) -> Self::Expression {
        self.inner.create_void_expression(expression)
    }

    fn create_unary_expression(
        &mut self,
        operator: AstUnaryOperator,
        operand: Self::Expression,
        is_prefix: bool,
    ) -> Self::Expression {
        self.inner
            .create_unary_expression(operator, operand, is_prefix)
    }

    fn create_variable_declaration(
        &mut self,
        variable_name: &str,
        initializer: Option<Self::Expression>,
        variable_type: VariableDeclarationType,
        r#type: Option<Self::Type>,
    ) -> Self::Statement {
        let stripped = self.strip_type(r#type);
        self.inner
            .create_variable_declaration(variable_name, initializer, variable_type, stripped)
    }

    fn create_regular_expression_literal(
        &mut self,
        body: &str,
        flags: Option<&str>,
    ) -> Self::Expression {
        self.inner.create_regular_expression_literal(body, flags)
    }

    fn create_spread_element(&mut self, expression: Self::Expression) -> Self::Expression {
        self.inner.create_spread_element(expression)
    }

    fn create_built_in_type(&mut self, r#type: BuiltInType) -> Self::Type {
        self.inner.create_built_in_type(r#type)
    }

    fn create_expression_type(
        &mut self,
        expression: Self::Expression,
        type_params: Option<Vec<Self::Type>>,
    ) -> Self::Type {
        self.inner.create_expression_type(expression, type_params)
    }

    fn create_array_type(&mut self, element_type: Self::Type) -> Self::Type {
        self.inner.create_array_type(element_type)
    }

    fn create_map_type(&mut self, value_type: Self::Type) -> Self::Type {
        self.inner.create_map_type(value_type)
    }

    fn transplant_type(&mut self, r#type: Self::Type) -> Self::Type {
        self.inner.transplant_type(r#type)
    }

    fn set_source_map_range(
        &mut self,
        node: Self::Expression,
        source_map_range: Option<SourceMapRange>,
    ) -> Self::Expression {
        self.record_location(node, source_map_range)
    }

    fn set_statement_source_map_range(
        &mut self,
        node: Self::Statement,
        source_map_range: Option<SourceMapRange>,
    ) -> Self::Statement {
        self.record_location(node, source_map_range)
    }
}
