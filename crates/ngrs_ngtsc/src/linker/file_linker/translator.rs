//! Linker Output AST -> `tsrs_ast` translator (`Translator`).
//!
//! 1:1 port of `@angular/compiler-cli/linker/src/file_linker/translator.ts` combined with the
//! `.js`/`.ts` `typesEnabled` gating from
//! `@angular/compiler-cli/linker/babel/src/ast/babel_ast_factory.ts`.

use std::cell::RefCell;
use std::rc::Rc;

use ngrs_compiler::output::output_ast::{Expression, LeadingComment, LiteralValue, Statement};
use tsrs_ast::{Node, SourceFile, SourceFileParseOptions, get_source_file_of_node};
use tsrs_core::{P, ScriptKind};
use tsrs_parser::parse_source_file;

use super::super::ast::is_ts_source_path;
use super::super::fatal_linker_error::FatalLinkerError;
use super::super::linker_import_generator::LinkerImportGenerator;
use crate::translator::{
    ArrowFunctionBodyNode, AstBinaryOperator, AstFactory, AstUnaryOperator, BuiltInType, Context,
    DynamicImportTarget, ExpressionTranslatorVisitor, ImportGenerator, ObjectLiteralProperty,
    Parameter, SourceMapRange, TemplateLiteral, TranslatorOptions, TypeScriptAstFactory,
    VariableDeclarationType,
};

thread_local! {
    static LINKER_SYNTHETIC_SOURCE_FILE: RefCell<Option<P<SourceFile>>> = const { RefCell::new(None) };
}

fn linker_synthetic_source_file() -> P<SourceFile> {
    LINKER_SYNTHETIC_SOURCE_FILE.with(|slot| {
        let mut borrow = slot.borrow_mut();
        *borrow.get_or_insert_with(|| {
            let _arena_guard = tsrs_core::arena::enter_thread_arena();
            let opts = SourceFileParseOptions {
                file_name: "/__ngrs_linker_synthetic__.js".to_owned(),
                path: tsrs_core::tspath::Path::new("/__ngrs_linker_synthetic__.js"),
                ..Default::default()
            };
            parse_source_file(opts, "", ScriptKind::JS)
        })
    })
}

/// Adapter around [`TypeScriptAstFactory`] that omits TypeScript type annotations (`: any`,
/// `: number`, etc.) when emitting JavaScript/ESM files (`types_enabled == false`), matching
/// `BabelAstFactory.typesEnabled` in `babel_ast_factory.ts`.
struct LinkerAstFactoryAdapter<'a> {
    inner: &'a mut TypeScriptAstFactory,
    types_enabled: bool,
}

impl LinkerAstFactoryAdapter<'_> {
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
    fn strip_type(&self, ty: Option<P<Node>>) -> Option<P<Node>> {
        if self.types_enabled { ty } else { None }
    }
}

impl AstFactory for LinkerAstFactoryAdapter<'_> {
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
        self.inner.create_assignment(target, operator, value)
    }

    fn create_binary_expression(
        &mut self,
        left_operand: Self::Expression,
        operator: AstBinaryOperator,
        right_operand: Self::Expression,
    ) -> Self::Expression {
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
        self.inner.set_source_map_range(node, source_map_range)
    }

    fn set_statement_source_map_range(
        &mut self,
        node: Self::Statement,
        source_map_range: Option<SourceMapRange>,
    ) -> Self::Statement {
        self.inner
            .set_statement_source_map_range(node, source_map_range)
    }
}

/// Translates Angular Output AST [`Expression`] and [`Statement`] nodes into `tsrs_ast`
/// [`P<Node>`] expressions and statements using a shared [`TypeScriptAstFactory`].
///
/// Mirrors `Translator<TStatement, TExpression, TType>` in
/// `@angular/compiler-cli/linker/src/file_linker/translator.ts`.
#[derive(Clone)]
pub struct Translator {
    factory: Rc<RefCell<TypeScriptAstFactory>>,
    context_file: Option<P<SourceFile>>,
    types_enabled: bool,
}

impl Translator {
    /// Creates a new [`Translator`] wrapping a shared [`TypeScriptAstFactory`] (defaulting to pure
    /// JavaScript emission without TypeScript type annotations).
    #[must_use]
    pub fn new(factory: Rc<RefCell<TypeScriptAstFactory>>) -> Self {
        Self {
            factory,
            context_file: None,
            types_enabled: false,
        }
    }

    /// Creates a new [`Translator`] from an owned [`TypeScriptAstFactory`].
    #[must_use]
    pub fn from_factory(factory: TypeScriptAstFactory) -> Self {
        Self::new(Rc::new(RefCell::new(factory)))
    }

    /// Associates an explicit target [`SourceFile`] with this translator, automatically enabling
    /// TypeScript type annotations only if `context_file` has a `.ts`/`.mts`/`.cts`/`.tsx`
    /// extension (matching `BabelAstFactory.typesEnabled`).
    #[must_use]
    pub fn with_context_file(mut self, context_file: P<SourceFile>) -> Self {
        self.types_enabled = is_ts_source_path(context_file.file_name());
        self.context_file = Some(context_file);
        self
    }

    /// Explicitly sets whether TypeScript type annotations should be emitted on translated AST
    /// nodes.
    #[must_use]
    pub const fn with_types_enabled(mut self, enabled: bool) -> Self {
        self.types_enabled = enabled;
        self
    }

    /// Returns a clone of the shared [`TypeScriptAstFactory`] handle.
    #[inline]
    pub fn factory(&self) -> Rc<RefCell<TypeScriptAstFactory>> {
        Rc::clone(&self.factory)
    }

    /// Translates `expression` in expression context (`Context::new(false)`) using a
    /// [`LinkerImportGenerator`], propagating any [`FatalLinkerError`] raised by non-core imports.
    pub fn translate_expression(
        &self,
        expression: &Expression,
        imports: &mut LinkerImportGenerator,
        options: TranslatorOptions<'_>,
    ) -> Result<P<Node>, FatalLinkerError> {
        let sf = self
            .context_file
            .or_else(|| get_source_file_of_node(imports.ng_import()))
            .unwrap_or_else(linker_synthetic_source_file);
        let node = {
            let mut factory_borrow = self.factory.borrow_mut();
            let adapter = LinkerAstFactoryAdapter {
                inner: &mut factory_borrow,
                types_enabled: self.types_enabled,
            };
            let mut visitor =
                ExpressionTranslatorVisitor::new(adapter, &mut *imports, sf, options);
            let mut ctx = Context::new(false);
            expression.visit_expression(&mut visitor, &mut ctx)
        };
        if let Some(err) = imports.take_error() {
            return Err(err);
        }
        Ok(node)
    }

    /// Translates `statement` in statement context (`Context::new(true)`) using a
    /// [`LinkerImportGenerator`], propagating any [`FatalLinkerError`] raised by non-core imports.
    pub fn translate_statement(
        &self,
        statement: &Statement,
        imports: &mut LinkerImportGenerator,
        options: TranslatorOptions<'_>,
    ) -> Result<P<Node>, FatalLinkerError> {
        let sf = self
            .context_file
            .or_else(|| get_source_file_of_node(imports.ng_import()))
            .unwrap_or_else(linker_synthetic_source_file);
        let node = {
            let mut factory_borrow = self.factory.borrow_mut();
            let adapter = LinkerAstFactoryAdapter {
                inner: &mut factory_borrow,
                types_enabled: self.types_enabled,
            };
            let mut visitor =
                ExpressionTranslatorVisitor::new(adapter, &mut *imports, sf, options);
            let mut ctx = Context::new(true);
            statement.visit_statement(&mut visitor, &mut ctx)
        };
        if let Some(err) = imports.take_error() {
            return Err(err);
        }
        Ok(node)
    }

    /// Translates `expression` with any generic [`ImportGenerator`].
    pub fn translate_expression_with_imports<I: ImportGenerator>(
        &self,
        expression: &Expression,
        imports: I,
        options: TranslatorOptions<'_>,
    ) -> P<Node> {
        let sf = self
            .context_file
            .unwrap_or_else(linker_synthetic_source_file);
        let mut factory_borrow = self.factory.borrow_mut();
        let adapter = LinkerAstFactoryAdapter {
            inner: &mut factory_borrow,
            types_enabled: self.types_enabled,
        };
        let mut visitor = ExpressionTranslatorVisitor::new(adapter, imports, sf, options);
        let mut ctx = Context::new(false);
        expression.visit_expression(&mut visitor, &mut ctx)
    }

    /// Translates `statement` with any generic [`ImportGenerator`].
    pub fn translate_statement_with_imports<I: ImportGenerator>(
        &self,
        statement: &Statement,
        imports: I,
        options: TranslatorOptions<'_>,
    ) -> P<Node> {
        let sf = self
            .context_file
            .unwrap_or_else(linker_synthetic_source_file);
        let mut factory_borrow = self.factory.borrow_mut();
        let adapter = LinkerAstFactoryAdapter {
            inner: &mut factory_borrow,
            types_enabled: self.types_enabled,
        };
        let mut visitor = ExpressionTranslatorVisitor::new(adapter, imports, sf, options);
        let mut ctx = Context::new(true);
        statement.visit_statement(&mut visitor, &mut ctx)
    }
}
