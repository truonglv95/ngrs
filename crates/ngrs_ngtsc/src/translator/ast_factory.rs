//! Abstract target AST factory trait and supporting types (`AstFactory`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/translator/src/api/ast_factory.ts`.

use std::sync::Arc;

use ngrs_compiler::output::output_ast::{
    BinaryOperator as OutputBinaryOperator, CookedRawString, LeadingComment, LiteralValue,
    UnaryOperator as OutputUnaryOperator,
};
use ngrs_compiler::util::{ParseSourceFile, ParseSourceSpan};

/// Variable declaration keyword (`const`, `let`, or `var`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VariableDeclarationType {
    Const,
    Let,
    Var,
}

impl VariableDeclarationType {
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Const => "const",
            Self::Let => "let",
            Self::Var => "var",
        }
    }
}

/// Unary operators supported by [`AstFactory`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AstUnaryOperator {
    Plus,
    Minus,
    Not,
    Increment,
    Decrement,
}

impl AstUnaryOperator {
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Plus => "+",
            Self::Minus => "-",
            Self::Not => "!",
            Self::Increment => "++",
            Self::Decrement => "--",
        }
    }
}

impl From<OutputUnaryOperator> for AstUnaryOperator {
    fn from(op: OutputUnaryOperator) -> Self {
        match op {
            OutputUnaryOperator::Plus => Self::Plus,
            OutputUnaryOperator::Minus => Self::Minus,
            OutputUnaryOperator::Increment => Self::Increment,
            OutputUnaryOperator::Decrement => Self::Decrement,
        }
    }
}

/// Built-in TypeScript/JavaScript type keywords supported by [`AstFactory`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BuiltInType {
    Any,
    Boolean,
    Number,
    String,
    Function,
    Never,
    Unknown,
}

impl BuiltInType {
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Any => "any",
            Self::Boolean => "boolean",
            Self::Number => "number",
            Self::String => "string",
            Self::Function => "function",
            Self::Never => "never",
            Self::Unknown => "unknown",
        }
    }
}

/// Parameter descriptor passed to function and arrow-function factory methods.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parameter<TType> {
    pub name: String,
    pub r#type: Option<TType>,
}

impl<TType> Parameter<TType> {
    pub fn new(name: impl Into<String>, r#type: Option<TType>) -> Self {
        Self {
            name: name.into(),
            r#type,
        }
    }
}

/// Binary and assignment operators supported by [`AstFactory`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AstBinaryOperator {
    And,
    Bigger,
    BiggerEquals,
    BitwiseAnd,
    BitwiseOr,
    Divide,
    Equals,
    Identical,
    Lower,
    LowerEquals,
    Minus,
    Modulo,
    Multiply,
    Exponentiation,
    NotEquals,
    NotIdentical,
    Or,
    Plus,
    NullishCoalesce,
    In,
    InstanceOf,
    Comma,
    // Assignment operators
    Assign,
    AdditionAssignment,
    SubtractionAssignment,
    MultiplicationAssignment,
    DivisionAssignment,
    RemainderAssignment,
    ExponentiationAssignment,
    AndAssignment,
    OrAssignment,
    NullishCoalesceAssignment,
    BitwiseAndAssignment,
    BitwiseOrAssignment,
    RightShiftAssignment,
    UnsignedRightShiftAssignment,
    LeftShiftAssignment,
    BitwiseXorAssignment,
}

impl AstBinaryOperator {
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::And => "&&",
            Self::Bigger => ">",
            Self::BiggerEquals => ">=",
            Self::BitwiseAnd => "&",
            Self::BitwiseOr => "|",
            Self::Divide => "/",
            Self::Equals => "==",
            Self::Identical => "===",
            Self::Lower => "<",
            Self::LowerEquals => "<=",
            Self::Minus => "-",
            Self::Modulo => "%",
            Self::Multiply => "*",
            Self::Exponentiation => "**",
            Self::NotEquals => "!=",
            Self::NotIdentical => "!==",
            Self::Or => "||",
            Self::Plus => "+",
            Self::NullishCoalesce => "??",
            Self::In => "in",
            Self::InstanceOf => "instanceof",
            Self::Comma => ",",
            Self::Assign => "=",
            Self::AdditionAssignment => "+=",
            Self::SubtractionAssignment => "-=",
            Self::MultiplicationAssignment => "*=",
            Self::DivisionAssignment => "/=",
            Self::RemainderAssignment => "%=",
            Self::ExponentiationAssignment => "**=",
            Self::AndAssignment => "&&=",
            Self::OrAssignment => "||=",
            Self::NullishCoalesceAssignment => "??=",
            Self::BitwiseAndAssignment => "&=",
            Self::BitwiseOrAssignment => "|=",
            Self::RightShiftAssignment => ">>=",
            Self::UnsignedRightShiftAssignment => ">>>=",
            Self::LeftShiftAssignment => "<<=",
            Self::BitwiseXorAssignment => "^=",
        }
    }

    #[inline]
    pub const fn is_assignment(self) -> bool {
        matches!(
            self,
            Self::Assign
                | Self::AdditionAssignment
                | Self::SubtractionAssignment
                | Self::MultiplicationAssignment
                | Self::DivisionAssignment
                | Self::RemainderAssignment
                | Self::ExponentiationAssignment
                | Self::AndAssignment
                | Self::OrAssignment
                | Self::NullishCoalesceAssignment
                | Self::BitwiseAndAssignment
                | Self::BitwiseOrAssignment
                | Self::RightShiftAssignment
                | Self::UnsignedRightShiftAssignment
                | Self::LeftShiftAssignment
                | Self::BitwiseXorAssignment
        )
    }
}

impl From<OutputBinaryOperator> for AstBinaryOperator {
    fn from(op: OutputBinaryOperator) -> Self {
        match op {
            OutputBinaryOperator::Equals => Self::Equals,
            OutputBinaryOperator::NotEquals => Self::NotEquals,
            OutputBinaryOperator::Assign => Self::Assign,
            OutputBinaryOperator::Identical => Self::Identical,
            OutputBinaryOperator::NotIdentical => Self::NotIdentical,
            OutputBinaryOperator::Minus => Self::Minus,
            OutputBinaryOperator::Plus => Self::Plus,
            OutputBinaryOperator::Divide => Self::Divide,
            OutputBinaryOperator::Multiply => Self::Multiply,
            OutputBinaryOperator::Modulo => Self::Modulo,
            OutputBinaryOperator::And => Self::And,
            OutputBinaryOperator::Or => Self::Or,
            OutputBinaryOperator::BitwiseOr => Self::BitwiseOr,
            OutputBinaryOperator::BitwiseAnd => Self::BitwiseAnd,
            OutputBinaryOperator::Lower => Self::Lower,
            OutputBinaryOperator::LowerEquals => Self::LowerEquals,
            OutputBinaryOperator::Bigger => Self::Bigger,
            OutputBinaryOperator::BiggerEquals => Self::BiggerEquals,
            OutputBinaryOperator::NullishCoalesce => Self::NullishCoalesce,
            OutputBinaryOperator::Exponentiation => Self::Exponentiation,
            OutputBinaryOperator::In => Self::In,
            OutputBinaryOperator::InstanceOf => Self::InstanceOf,
            OutputBinaryOperator::AdditionAssignment => Self::AdditionAssignment,
            OutputBinaryOperator::SubtractionAssignment => Self::SubtractionAssignment,
            OutputBinaryOperator::MultiplicationAssignment => Self::MultiplicationAssignment,
            OutputBinaryOperator::DivisionAssignment => Self::DivisionAssignment,
            OutputBinaryOperator::RemainderAssignment => Self::RemainderAssignment,
            OutputBinaryOperator::ExponentiationAssignment => Self::ExponentiationAssignment,
            OutputBinaryOperator::AndAssignment => Self::AndAssignment,
            OutputBinaryOperator::OrAssignment => Self::OrAssignment,
            OutputBinaryOperator::NullishCoalesceAssignment => Self::NullishCoalesceAssignment,
        }
    }
}

/// Original 0-based location of the start or end of a node created by [`AstFactory`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SourceMapLocation {
    /// 0-based byte/character offset in the original source file.
    pub offset: usize,
    /// 0-based line index in the original source file.
    pub line: usize,
    /// 0-based column position in the original source file.
    pub column: usize,
}

/// Original source-map range of a node created by [`AstFactory`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SourceMapRange {
    pub file: Arc<ParseSourceFile>,
    pub start: SourceMapLocation,
    pub end: SourceMapLocation,
}

impl SourceMapRange {
    /// Creates a [`SourceMapRange`] from owned `url` and `content` strings.
    pub fn new(
        url: impl Into<String>,
        content: impl Into<String>,
        start: SourceMapLocation,
        end: SourceMapLocation,
    ) -> Self {
        Self {
            file: Arc::new(ParseSourceFile::new(content, url)),
            start,
            end,
        }
    }

    /// Original source URL.
    #[inline]
    pub fn url(&self) -> &str {
        &self.file.url
    }

    /// Original source content.
    #[inline]
    pub fn content(&self) -> &str {
        &self.file.content
    }

    /// Converts an Output AST [`ParseSourceSpan`] into a [`SourceMapRange`], returning `None` if
    /// `span` is `None` or has an empty file URL.
    ///
    /// Mirrors `createRange(span)` in `translator.ts`.
    pub fn from_parse_source_span(span: Option<&ParseSourceSpan>) -> Option<Self> {
        let span = span?;
        if span.start.file.url.is_empty() {
            return None;
        }
        Some(Self {
            file: Arc::clone(&span.start.file),
            start: SourceMapLocation {
                offset: span.start.offset,
                line: span.start.line as usize,
                column: span.start.col as usize,
            },
            end: SourceMapLocation {
                offset: span.end.offset,
                line: span.end.line as usize,
                column: span.end.col as usize,
            },
        })
    }
}

/// Key-value property assignment in an object literal expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectLiteralAssignment<TExpression> {
    pub property_name: String,
    pub value: TExpression,
    pub quoted: bool,
    pub leading_comments: Vec<LeadingComment>,
}

/// Spread assignment (`...expr`) in an object literal expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectLiteralSpread<TExpression> {
    pub expression: TExpression,
}

/// Property entry inside an object literal expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObjectLiteralProperty<TExpression> {
    Property(ObjectLiteralAssignment<TExpression>),
    Spread(ObjectLiteralSpread<TExpression>),
}

/// Static text piece of an interpolated template literal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateElement {
    /// Raw string as found in source code.
    pub raw: String,
    /// Cooked string with escape sequences processed.
    pub cooked: String,
    /// Original source location of this template chunk, if known.
    pub range: Option<SourceMapRange>,
}

impl TemplateElement {
    pub fn new(
        cooked: impl Into<String>,
        raw: impl Into<String>,
        range: Option<SourceMapRange>,
    ) -> Self {
        Self {
            raw: raw.into(),
            cooked: cooked.into(),
            range,
        }
    }

    pub fn from_cooked_raw(piece: CookedRawString) -> Self {
        Self {
            raw: piece.raw,
            cooked: piece.cooked,
            range: SourceMapRange::from_parse_source_span(piece.range.as_ref()),
        }
    }
}

/// Interpolated template literal (`elements.len() == expressions.len() + 1`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateLiteral<TExpression> {
    pub elements: Vec<TemplateElement>,
    pub expressions: Vec<TExpression>,
}

/// Body passed to [`AstFactory::create_arrow_function_expression`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArrowFunctionBodyNode<TStatement, TExpression> {
    Statement(TStatement),
    Expression(TExpression),
}

/// URL argument passed to [`AstFactory::create_dynamic_import`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DynamicImportTarget<TExpression> {
    Url(String),
    Expression(TExpression),
}

/// Abstract factory creating target AST nodes (`Statement`, `Expression`, `Type`) from Angular
/// Output AST nodes.
///
/// Mirrors `AstFactory<TStatement, TExpression, TType>` in
/// `@angular/compiler-cli/src/ngtsc/translator/src/api/ast_factory.ts`.
pub trait AstFactory {
    type Statement;
    type Expression;
    type Type;

    /// Attaches `leading_comments` to `expression`.
    fn attach_comments(
        &mut self,
        expression: &Self::Expression,
        leading_comments: &[LeadingComment],
    );

    /// Attaches `leading_comments` to `statement`.
    fn attach_statement_comments(
        &mut self,
        statement: &Self::Statement,
        leading_comments: &[LeadingComment],
    );

    fn create_array_literal(&mut self, elements: Vec<Self::Expression>) -> Self::Expression;

    fn create_assignment(
        &mut self,
        target: Self::Expression,
        operator: AstBinaryOperator,
        value: Self::Expression,
    ) -> Self::Expression;

    fn create_binary_expression(
        &mut self,
        left_operand: Self::Expression,
        operator: AstBinaryOperator,
        right_operand: Self::Expression,
    ) -> Self::Expression;

    fn create_block(&mut self, body: Vec<Self::Statement>) -> Self::Statement;

    fn create_call_expression(
        &mut self,
        callee: Self::Expression,
        args: Vec<Self::Expression>,
        pure: bool,
    ) -> Self::Expression;

    fn create_call_chain(
        &mut self,
        callee: Self::Expression,
        args: Vec<Self::Expression>,
        pure: bool,
        is_optional: bool,
    ) -> Self::Expression;

    fn create_conditional(
        &mut self,
        condition: Self::Expression,
        then_expression: Self::Expression,
        else_expression: Self::Expression,
    ) -> Self::Expression;

    fn create_element_access(
        &mut self,
        expression: Self::Expression,
        element: Self::Expression,
    ) -> Self::Expression;

    fn create_element_access_chain(
        &mut self,
        expression: Self::Expression,
        element: Self::Expression,
        is_optional: bool,
    ) -> Self::Expression;

    fn create_expression_statement(&mut self, expression: Self::Expression) -> Self::Statement;

    fn create_function_declaration(
        &mut self,
        function_name: &str,
        parameters: Vec<Parameter<Self::Type>>,
        body: Self::Statement,
        return_type: Option<Self::Type>,
    ) -> Self::Statement;

    fn create_function_expression(
        &mut self,
        function_name: Option<&str>,
        parameters: Vec<Parameter<Self::Type>>,
        body: Self::Statement,
        return_type: Option<Self::Type>,
    ) -> Self::Expression;

    fn create_arrow_function_expression(
        &mut self,
        parameters: Vec<Parameter<Self::Type>>,
        body: ArrowFunctionBodyNode<Self::Statement, Self::Expression>,
        return_type: Option<Self::Type>,
    ) -> Self::Expression;

    fn create_dynamic_import(
        &mut self,
        url: DynamicImportTarget<Self::Expression>,
    ) -> Self::Expression;

    fn create_identifier(&mut self, name: &str) -> Self::Expression;

    fn create_if_statement(
        &mut self,
        condition: Self::Expression,
        then_statement: Self::Statement,
        else_statement: Option<Self::Statement>,
    ) -> Self::Statement;

    fn create_literal(&mut self, value: &LiteralValue) -> Self::Expression;

    fn create_new_expression(
        &mut self,
        expression: Self::Expression,
        args: Vec<Self::Expression>,
    ) -> Self::Expression;

    fn create_object_literal(
        &mut self,
        properties: Vec<ObjectLiteralProperty<Self::Expression>>,
    ) -> Self::Expression;

    fn create_parenthesized_expression(&mut self, expression: Self::Expression)
        -> Self::Expression;

    fn create_property_access(
        &mut self,
        expression: Self::Expression,
        property_name: &str,
    ) -> Self::Expression;

    fn create_property_access_chain(
        &mut self,
        expression: Self::Expression,
        property_name: &str,
        is_optional: bool,
    ) -> Self::Expression;

    fn create_return_statement(&mut self, expression: Option<Self::Expression>) -> Self::Statement;

    fn create_tagged_template(
        &mut self,
        tag: Self::Expression,
        template: TemplateLiteral<Self::Expression>,
    ) -> Self::Expression;

    fn create_template_literal(
        &mut self,
        template: TemplateLiteral<Self::Expression>,
    ) -> Self::Expression;

    fn create_throw_statement(&mut self, expression: Self::Expression) -> Self::Statement;

    fn create_type_of_expression(&mut self, expression: Self::Expression) -> Self::Expression;

    fn create_void_expression(&mut self, expression: Self::Expression) -> Self::Expression;

    fn create_unary_expression(
        &mut self,
        operator: AstUnaryOperator,
        operand: Self::Expression,
        is_prefix: bool,
    ) -> Self::Expression;

    fn create_variable_declaration(
        &mut self,
        variable_name: &str,
        initializer: Option<Self::Expression>,
        variable_type: VariableDeclarationType,
        r#type: Option<Self::Type>,
    ) -> Self::Statement;

    fn create_regular_expression_literal(
        &mut self,
        body: &str,
        flags: Option<&str>,
    ) -> Self::Expression;

    fn create_spread_element(&mut self, expression: Self::Expression) -> Self::Expression;

    fn create_built_in_type(&mut self, r#type: BuiltInType) -> Self::Type;

    fn create_expression_type(
        &mut self,
        expression: Self::Expression,
        type_params: Option<Vec<Self::Type>>,
    ) -> Self::Type;

    fn create_array_type(&mut self, element_type: Self::Type) -> Self::Type;

    fn create_map_type(&mut self, value_type: Self::Type) -> Self::Type;

    fn transplant_type(&mut self, r#type: Self::Type) -> Self::Type;

    fn set_source_map_range(
        &mut self,
        node: Self::Expression,
        source_map_range: Option<SourceMapRange>,
    ) -> Self::Expression;

    fn set_statement_source_map_range(
        &mut self,
        node: Self::Statement,
        source_map_range: Option<SourceMapRange>,
    ) -> Self::Statement;
}

impl<F: AstFactory + ?Sized> AstFactory for &mut F {
    type Statement = F::Statement;
    type Expression = F::Expression;
    type Type = F::Type;

    fn attach_comments(
        &mut self,
        expression: &Self::Expression,
        leading_comments: &[LeadingComment],
    ) {
        (**self).attach_comments(expression, leading_comments);
    }

    fn attach_statement_comments(
        &mut self,
        statement: &Self::Statement,
        leading_comments: &[LeadingComment],
    ) {
        (**self).attach_statement_comments(statement, leading_comments);
    }

    fn create_array_literal(&mut self, elements: Vec<Self::Expression>) -> Self::Expression {
        (**self).create_array_literal(elements)
    }

    fn create_assignment(
        &mut self,
        target: Self::Expression,
        operator: AstBinaryOperator,
        value: Self::Expression,
    ) -> Self::Expression {
        (**self).create_assignment(target, operator, value)
    }

    fn create_binary_expression(
        &mut self,
        left_operand: Self::Expression,
        operator: AstBinaryOperator,
        right_operand: Self::Expression,
    ) -> Self::Expression {
        (**self).create_binary_expression(left_operand, operator, right_operand)
    }

    fn create_block(&mut self, body: Vec<Self::Statement>) -> Self::Statement {
        (**self).create_block(body)
    }

    fn create_call_expression(
        &mut self,
        callee: Self::Expression,
        args: Vec<Self::Expression>,
        pure: bool,
    ) -> Self::Expression {
        (**self).create_call_expression(callee, args, pure)
    }

    fn create_call_chain(
        &mut self,
        callee: Self::Expression,
        args: Vec<Self::Expression>,
        pure: bool,
        is_optional: bool,
    ) -> Self::Expression {
        (**self).create_call_chain(callee, args, pure, is_optional)
    }

    fn create_conditional(
        &mut self,
        condition: Self::Expression,
        then_expression: Self::Expression,
        else_expression: Self::Expression,
    ) -> Self::Expression {
        (**self).create_conditional(condition, then_expression, else_expression)
    }

    fn create_element_access(
        &mut self,
        expression: Self::Expression,
        element: Self::Expression,
    ) -> Self::Expression {
        (**self).create_element_access(expression, element)
    }

    fn create_element_access_chain(
        &mut self,
        expression: Self::Expression,
        element: Self::Expression,
        is_optional: bool,
    ) -> Self::Expression {
        (**self).create_element_access_chain(expression, element, is_optional)
    }

    fn create_expression_statement(&mut self, expression: Self::Expression) -> Self::Statement {
        (**self).create_expression_statement(expression)
    }

    fn create_function_declaration(
        &mut self,
        function_name: &str,
        parameters: Vec<Parameter<Self::Type>>,
        body: Self::Statement,
        return_type: Option<Self::Type>,
    ) -> Self::Statement {
        (**self).create_function_declaration(function_name, parameters, body, return_type)
    }

    fn create_function_expression(
        &mut self,
        function_name: Option<&str>,
        parameters: Vec<Parameter<Self::Type>>,
        body: Self::Statement,
        return_type: Option<Self::Type>,
    ) -> Self::Expression {
        (**self).create_function_expression(function_name, parameters, body, return_type)
    }

    fn create_arrow_function_expression(
        &mut self,
        parameters: Vec<Parameter<Self::Type>>,
        body: ArrowFunctionBodyNode<Self::Statement, Self::Expression>,
        return_type: Option<Self::Type>,
    ) -> Self::Expression {
        (**self).create_arrow_function_expression(parameters, body, return_type)
    }

    fn create_dynamic_import(
        &mut self,
        url: DynamicImportTarget<Self::Expression>,
    ) -> Self::Expression {
        (**self).create_dynamic_import(url)
    }

    fn create_identifier(&mut self, name: &str) -> Self::Expression {
        (**self).create_identifier(name)
    }

    fn create_if_statement(
        &mut self,
        condition: Self::Expression,
        then_statement: Self::Statement,
        else_statement: Option<Self::Statement>,
    ) -> Self::Statement {
        (**self).create_if_statement(condition, then_statement, else_statement)
    }

    fn create_literal(&mut self, value: &LiteralValue) -> Self::Expression {
        (**self).create_literal(value)
    }

    fn create_new_expression(
        &mut self,
        expression: Self::Expression,
        args: Vec<Self::Expression>,
    ) -> Self::Expression {
        (**self).create_new_expression(expression, args)
    }

    fn create_object_literal(
        &mut self,
        properties: Vec<ObjectLiteralProperty<Self::Expression>>,
    ) -> Self::Expression {
        (**self).create_object_literal(properties)
    }

    fn create_parenthesized_expression(
        &mut self,
        expression: Self::Expression,
    ) -> Self::Expression {
        (**self).create_parenthesized_expression(expression)
    }

    fn create_property_access(
        &mut self,
        expression: Self::Expression,
        property_name: &str,
    ) -> Self::Expression {
        (**self).create_property_access(expression, property_name)
    }

    fn create_property_access_chain(
        &mut self,
        expression: Self::Expression,
        property_name: &str,
        is_optional: bool,
    ) -> Self::Expression {
        (**self).create_property_access_chain(expression, property_name, is_optional)
    }

    fn create_return_statement(&mut self, expression: Option<Self::Expression>) -> Self::Statement {
        (**self).create_return_statement(expression)
    }

    fn create_tagged_template(
        &mut self,
        tag: Self::Expression,
        template: TemplateLiteral<Self::Expression>,
    ) -> Self::Expression {
        (**self).create_tagged_template(tag, template)
    }

    fn create_template_literal(
        &mut self,
        template: TemplateLiteral<Self::Expression>,
    ) -> Self::Expression {
        (**self).create_template_literal(template)
    }

    fn create_throw_statement(&mut self, expression: Self::Expression) -> Self::Statement {
        (**self).create_throw_statement(expression)
    }

    fn create_type_of_expression(&mut self, expression: Self::Expression) -> Self::Expression {
        (**self).create_type_of_expression(expression)
    }

    fn create_void_expression(&mut self, expression: Self::Expression) -> Self::Expression {
        (**self).create_void_expression(expression)
    }

    fn create_unary_expression(
        &mut self,
        operator: AstUnaryOperator,
        operand: Self::Expression,
        is_prefix: bool,
    ) -> Self::Expression {
        (**self).create_unary_expression(operator, operand, is_prefix)
    }

    fn create_variable_declaration(
        &mut self,
        variable_name: &str,
        initializer: Option<Self::Expression>,
        variable_type: VariableDeclarationType,
        r#type: Option<Self::Type>,
    ) -> Self::Statement {
        (**self).create_variable_declaration(variable_name, initializer, variable_type, r#type)
    }

    fn create_regular_expression_literal(
        &mut self,
        body: &str,
        flags: Option<&str>,
    ) -> Self::Expression {
        (**self).create_regular_expression_literal(body, flags)
    }

    fn create_spread_element(&mut self, expression: Self::Expression) -> Self::Expression {
        (**self).create_spread_element(expression)
    }

    fn create_built_in_type(&mut self, r#type: BuiltInType) -> Self::Type {
        (**self).create_built_in_type(r#type)
    }

    fn create_expression_type(
        &mut self,
        expression: Self::Expression,
        type_params: Option<Vec<Self::Type>>,
    ) -> Self::Type {
        (**self).create_expression_type(expression, type_params)
    }

    fn create_array_type(&mut self, element_type: Self::Type) -> Self::Type {
        (**self).create_array_type(element_type)
    }

    fn create_map_type(&mut self, value_type: Self::Type) -> Self::Type {
        (**self).create_map_type(value_type)
    }

    fn transplant_type(&mut self, r#type: Self::Type) -> Self::Type {
        (**self).transplant_type(r#type)
    }

    fn set_source_map_range(
        &mut self,
        node: Self::Expression,
        source_map_range: Option<SourceMapRange>,
    ) -> Self::Expression {
        (**self).set_source_map_range(node, source_map_range)
    }

    fn set_statement_source_map_range(
        &mut self,
        node: Self::Statement,
        source_map_range: Option<SourceMapRange>,
    ) -> Self::Statement {
        (**self).set_statement_source_map_range(node, source_map_range)
    }
}
