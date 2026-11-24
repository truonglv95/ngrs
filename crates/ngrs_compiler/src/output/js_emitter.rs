//! Concrete JavaScript emitter for Angular Output AST (`Statement` / `Expression` -> JS +
//! `SourceMap`).

use indexmap::IndexMap;

use crate::output::abstract_emitter::{
    AbstractEmitter, AbstractEmitterState, EmitterVisitorContext, escape_identifier,
};
use crate::output::abstract_js_emitter::AbstractJsEmitterVisitor;
use crate::output::output_ast::{
    ArrayType, ArrowFunctionBody, ArrowFunctionExpr, BinaryOperatorExpr, BuiltinType, CommaExpr,
    ConditionalExpr, DeclareFunctionStmt, DeclareVarStmt, DynamicImportExpr, Expression,
    ExpressionStmt, ExpressionType, ExpressionVisitor, ExternalExpr, FunctionExpr, IfStmt,
    InstantiateExpr, InvokeFunctionExpr, LiteralArrayExpr, LiteralExpr, LiteralMapExpr,
    LocalizedString, MapType, NotExpr, ParenthesizedExpr, ReadKeyExpr, ReadPropExpr, ReadVarExpr,
    RegularExpressionLiteralExpr, ReturnStmt, SpreadElementExpr, Statement, StatementVisitor,
    StmtModifier, TaggedTemplateLiteralExpr, TemplateLiteralElementExpr, TemplateLiteralExpr,
    TransplantedType, TypeVisitor, TypeofExpr, UnaryOperatorExpr, VoidExpr, WrappedNodeExpr,
    WriteKeyExpr, WritePropExpr, WriteVarExpr,
};
use crate::output::source_map::{SourceMap, SourceMapGenerator};

/// Configuration options for [`JsEmitter`].
#[derive(Debug, Clone)]
pub struct JsEmitterOptions {
    /// Emit leading comments and `JSDoc` annotations.
    pub print_comments: bool,
    /// Automatically synthesize `import * as i0 from '...';` namespace imports for
    /// [`ExternalExpr`] references with a `module_name`.
    pub auto_imports: bool,
    /// Emit `export ` prefix on top-level `DeclareVarStmt` / `DeclareFunctionStmt` carrying
    /// `StmtModifier::Exported`.
    pub emit_exports: bool,
    /// Downlevel `let`/`const`, tagged templates, and `$localize` via [`AbstractJsEmitterVisitor`].
    pub downlevel: bool,
}

impl Default for JsEmitterOptions {
    fn default() -> Self {
        Self {
            print_comments: true,
            auto_imports: true,
            emit_exports: true,
            downlevel: false,
        }
    }
}

/// High-level JavaScript emitter producing ES2015+ (or downlevelled) JS source and `SourceMap` v3
/// mappings from Output AST nodes.
#[derive(Debug, Clone, Default)]
pub struct JsEmitter {
    pub options: JsEmitterOptions,
}

impl JsEmitter {
    pub fn new() -> Self {
        Self::default()
    }

    pub const fn with_options(options: JsEmitterOptions) -> Self {
        Self { options }
    }

    pub const fn downlevel() -> Self {
        Self {
            options: JsEmitterOptions {
                print_comments: false,
                auto_imports: false,
                emit_exports: false,
                downlevel: true,
            },
        }
    }

    /// Emits a single [`Expression`] as a JavaScript string.
    pub fn emit_expression(&self, expr: &Expression) -> String {
        let mut ctx = EmitterVisitorContext::create_root();
        if self.options.downlevel {
            let mut visitor = AbstractJsEmitterVisitor::with_comments(self.options.print_comments);
            expr.visit_expression(&mut visitor, &mut ctx);
        } else {
            let mut visitor = ModernJsEmitterVisitor::new(&self.options);
            expr.visit_expression(&mut visitor, &mut ctx);
        }
        ctx.to_source()
    }

    /// Emits a slice of [`Statement`]s as a JavaScript string.
    pub fn emit_statements(&self, statements: &[Statement]) -> String {
        let (ctx, import_lines) = self.emit_to_context(statements);
        prepend_imports(&import_lines, &ctx.to_source())
    }

    /// Emits statements along with a [`SourceMapGenerator`] (and optional inline sourceMappingURL
    /// comment).
    pub fn emit_statements_with_source_map(
        &self,
        gen_file_path: &str,
        statements: &[Statement],
        include_inline_comment: bool,
    ) -> (String, Option<SourceMap>) {
        let (ctx, import_lines) = self.emit_to_context(statements);
        let starts_at_line = import_lines.len();
        let sm_gen: SourceMapGenerator = ctx.to_source_map_generator(gen_file_path, starts_at_line);
        let mut code = prepend_imports(&import_lines, &ctx.to_source());
        if include_inline_comment {
            let comment = sm_gen.to_js_comment();
            if !comment.is_empty() {
                if !code.is_empty() {
                    code.push('\n');
                }
                code.push_str(&comment);
            }
        }
        (code, sm_gen.to_json())
    }

    fn emit_to_context(&self, statements: &[Statement]) -> (EmitterVisitorContext, Vec<String>) {
        let mut ctx = EmitterVisitorContext::create_root();
        if self.options.downlevel {
            let mut visitor = AbstractJsEmitterVisitor::with_comments(self.options.print_comments);
            visitor.visit_all_statements(statements, &mut ctx);
            (ctx, Vec::new())
        } else {
            let mut visitor = ModernJsEmitterVisitor::new(&self.options);
            visitor.visit_all_statements(statements, &mut ctx);
            let import_lines = visitor
                .imports
                .iter()
                .map(|(module, alias)| {
                    format!(
                        "import * as {alias} from {};",
                        escape_identifier(module, true, false)
                    )
                })
                .collect();
            (ctx, import_lines)
        }
    }
}

fn prepend_imports(import_lines: &[String], body: &str) -> String {
    if import_lines.is_empty() {
        return body.to_string();
    }
    let header = import_lines.join("\n");
    if body.is_empty() {
        header
    } else {
        format!("{header}\n{body}")
    }
}

struct ModernJsEmitterVisitor {
    state: AbstractEmitterState,
    auto_imports: bool,
    emit_exports: bool,
    imports: IndexMap<String, String>,
}

impl ModernJsEmitterVisitor {
    fn new(options: &JsEmitterOptions) -> Self {
        Self {
            state: AbstractEmitterState::new(options.print_comments, false),
            auto_imports: options.auto_imports,
            emit_exports: options.emit_exports,
            imports: IndexMap::new(),
        }
    }

    fn resolve_module_alias(&mut self, module_name: &str) -> &str {
        let next_idx = self.imports.len();
        self.imports
            .entry(module_name.to_string())
            .or_insert_with(|| format!("i{next_idx}"))
    }
}

impl AbstractEmitter for ModernJsEmitterVisitor {
    fn state(&self) -> &AbstractEmitterState {
        &self.state
    }

    fn state_mut(&mut self) -> &mut AbstractEmitterState {
        &mut self.state
    }
}

impl StatementVisitor for ModernJsEmitterVisitor {
    type Context = EmitterVisitorContext;
    type Result = ();

    fn visit_declare_var_stmt(&mut self, stmt: &DeclareVarStmt, ctx: &mut EmitterVisitorContext) {
        self.print_leading_comments(&stmt.leading_comments, stmt.source_span.as_ref(), ctx);
        if self.emit_exports && stmt.has_modifier(StmtModifier::Exported) {
            ctx.print(stmt.source_span.as_ref(), "export ", false);
        }
        let var_kind = if stmt.has_modifier(StmtModifier::Final) {
            "const"
        } else {
            "let"
        };
        ctx.print(
            stmt.source_span.as_ref(),
            &format!("{var_kind} {}", stmt.name),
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
        self.print_leading_comments(&stmt.leading_comments, stmt.source_span.as_ref(), ctx);
        if self.emit_exports && stmt.has_modifier(StmtModifier::Exported) {
            ctx.print(stmt.source_span.as_ref(), "export ", false);
        }
        ctx.print(
            stmt.source_span.as_ref(),
            &format!("function {}(", stmt.name),
            false,
        );
        self.visit_params(&stmt.params, ctx);
        ctx.print(stmt.source_span.as_ref(), ") {", false);
        ctx.println(stmt.source_span.as_ref(), "");
        ctx.inc_indent();
        self.visit_all_statements(&stmt.statements, ctx);
        ctx.dec_indent();
        ctx.println(stmt.source_span.as_ref(), "}");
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

impl ExpressionVisitor for ModernJsEmitterVisitor {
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
        self.emit_tagged_template_literal_expr(ast, ctx);
    }

    fn visit_template_literal_expr(
        &mut self,
        ast: &TemplateLiteralExpr,
        ctx: &mut EmitterVisitorContext,
    ) {
        self.emit_template_literal_expr(ast, ctx);
    }

    fn visit_template_literal_element_expr(
        &mut self,
        ast: &TemplateLiteralElementExpr,
        ctx: &mut EmitterVisitorContext,
    ) {
        self.emit_template_literal_element_expr(ast, ctx);
    }

    fn visit_instantiate_expr(&mut self, ast: &InstantiateExpr, ctx: &mut EmitterVisitorContext) {
        self.emit_instantiate_expr(ast, ctx);
    }

    fn visit_literal_expr(&mut self, ast: &LiteralExpr, ctx: &mut EmitterVisitorContext) {
        self.emit_literal_expr(ast, ctx);
    }

    fn visit_localized_string(&mut self, ast: &LocalizedString, ctx: &mut EmitterVisitorContext) {
        self.emit_localized_string(ast, ctx);
    }

    fn visit_external_expr(&mut self, ast: &ExternalExpr, ctx: &mut EmitterVisitorContext) {
        self.print_leading_comments(&ast.leading_comments, ast.source_span.as_ref(), ctx);
        match (&ast.value.module_name, &ast.value.name) {
            (Some(module_name), Some(name)) if self.auto_imports => {
                let alias = self.resolve_module_alias(module_name).to_string();
                ctx.print(ast.source_span.as_ref(), &format!("{alias}.{name}"), false);
            }
            (Some(module_name), None) if self.auto_imports => {
                let alias = self.resolve_module_alias(module_name).to_string();
                ctx.print(ast.source_span.as_ref(), &alias, false);
            }
            (_, Some(name)) => {
                ctx.print(ast.source_span.as_ref(), name, false);
            }
            _ => {}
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
        self.print_leading_comments(&ast.leading_comments, ast.source_span.as_ref(), ctx);
        match &ast.name {
            Some(name) if !name.is_empty() => {
                ctx.print(ast.source_span.as_ref(), &format!("function {name}("), false);
            }
            _ => ctx.print(ast.source_span.as_ref(), "function(", false),
        }
        self.visit_params(&ast.params, ctx);
        ctx.print(ast.source_span.as_ref(), ") {", false);
        ctx.println(ast.source_span.as_ref(), "");
        ctx.inc_indent();
        self.visit_all_statements(&ast.statements, ctx);
        ctx.dec_indent();
        ctx.print(ast.source_span.as_ref(), "}", false);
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
        self.print_leading_comments(&ast.leading_comments, ast.source_span.as_ref(), ctx);
        ctx.print(ast.source_span.as_ref(), "(", false);
        self.visit_params(&ast.params, ctx);
        ctx.print(ast.source_span.as_ref(), ")", false);
        ctx.print(ast.source_span.as_ref(), " => ", false);

        match &ast.body {
            ArrowFunctionBody::Statements(stmts) => {
                ctx.print(ast.source_span.as_ref(), "{", false);
                ctx.println(ast.source_span.as_ref(), "");
                ctx.inc_indent();
                self.visit_all_statements(stmts, ctx);
                ctx.dec_indent();
                ctx.print(ast.source_span.as_ref(), "}", false);
            }
            ArrowFunctionBody::Expr(body_expr) => {
                let should_paren = self.should_parenthesize(body_expr, false, true);
                if should_paren {
                    ctx.print(ast.source_span.as_ref(), "(", false);
                }
                body_expr.visit_expression(self, ctx);
                if should_paren {
                    ctx.print(ast.source_span.as_ref(), ")", false);
                }
            }
        }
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

impl TypeVisitor for ModernJsEmitterVisitor {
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

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::output::abstract_js_emitter::MAKE_TEMPLATE_OBJECT_POLYFILL;
    use crate::output::output_ast::{
        ExternalReference, FnParam, I18nMetaBlock, LiteralPiece, PlaceholderPiece, UnaryOperator,
        arrow_fn, fn_expr_full, if_stmt, import_expr, literal, literal_arr, literal_map,
        localized_string, not, tagged_template, unary, variable,
    };
    use crate::util::{ParseLocation, ParseSourceFile, ParseSourceSpan};

    #[test]
    fn emits_variables_functions_and_arrow_functions() {
        let emitter = JsEmitter::new();

        let stmts = vec![
            Statement::DeclareVar(DeclareVarStmt::new(
                "count",
                Some(literal(0)),
                None,
                StmtModifier::None,
                None,
                Vec::new(),
            )),
            Statement::DeclareVar(DeclareVarStmt::new(
                "MAX",
                Some(literal(10)),
                None,
                StmtModifier::Final | StmtModifier::Exported,
                None,
                Vec::new(),
            )),
            Statement::DeclareFunction(DeclareFunctionStmt::new(
                "add",
                vec![FnParam::new("a", None), FnParam::new("b", None)],
                vec![Statement::Return(ReturnStmt::new(
                    variable("a").plus(variable("b")),
                    None,
                    Vec::new(),
                ))],
                None,
                StmtModifier::Exported,
                None,
                Vec::new(),
            )),
        ];

        assert_eq!(
            emitter.emit_statements(&stmts),
            "let count = 0;\nexport const MAX = 10;\nexport function add(a, b) {\n  return (a + b);\n}"
        );

        // Arrow functions: concise expression, object literal body (auto-parenthesized), block body, IIFE
        let concise = arrow_fn(
            vec![FnParam::new("x", None)],
            variable("x").multiply(literal(2)),
        );
        assert_eq!(emitter.emit_expression(&concise), "(x) => (x * 2)");

        let obj_arrow = arrow_fn(
            vec![],
            literal_map(vec![("ok".to_string(), literal(true), false)]),
        );
        assert_eq!(emitter.emit_expression(&obj_arrow), "() => ({ok: true})");

        let iife = concise.call_fn(vec![literal(5)]);
        assert_eq!(emitter.emit_expression(&iife), "((x) => (x * 2))(5)");

        let anon_fn = fn_expr_full(
            vec![FnParam::new("v", None)],
            vec![Statement::Return(ReturnStmt::new(
                variable("v"),
                None,
                Vec::new(),
            ))],
            None,
            None,
            Some("identity".to_string()),
        );
        assert_eq!(
            emitter.emit_expression(&anon_fn),
            "function identity(v) {\n  return v;\n}"
        );
    }

    #[test]
    fn emits_instantiations_operators_conditionals_and_writes() {
        let emitter = JsEmitter::new();

        let inst = variable("MyService").instantiate(vec![literal("cfg"), literal(42)]);
        assert_eq!(emitter.emit_expression(&inst), "new MyService('cfg',42)");

        let cond = variable("ok")
            .and(not(variable("disabled")))
            .conditional(unary(UnaryOperator::Minus, literal(1)), Some(literal(0)));
        assert_eq!(
            emitter.emit_expression(&cond),
            "((ok && !disabled) ? (-1) : 0)"
        );

        let write_stmts = vec![
            Expression::WriteVar(WriteVarExpr::new("x", literal(10), None, None)).to_stmt(),
            Expression::WriteProp(WritePropExpr::new(
                variable("this"),
                "title",
                literal("ngrs"),
                None,
                None,
            ))
            .to_stmt(),
            Expression::WriteKey(WriteKeyExpr::new(
                variable("arr"),
                literal(0),
                literal(true),
                None,
                None,
            ))
            .to_stmt(),
            if_stmt(
                variable("x").bigger(literal(5)),
                vec![variable("log").call_fn(vec![variable("x")]).to_stmt()],
                vec![variable("reset").call_fn(vec![]).to_stmt()],
            ),
        ];
        assert_eq!(
            emitter.emit_statements(&write_stmts),
            "x = 10;\nthis.title = 'ngrs';\narr[0] = true;\nif (x > 5) {\n  log(x);\n} else {\n  reset();\n}"
        );
    }

    #[test]
    fn emits_template_literals_localize_tagged_templates_downlevel_and_modern() {
        let modern = JsEmitter::new();
        let downlevel = JsEmitter::downlevel();

        let tpl = TemplateLiteralExpr::new(
            vec![
                TemplateLiteralElementExpr::new("Hello ", None, None),
                TemplateLiteralElementExpr::new("!", None, None),
            ],
            vec![variable("user")],
        );
        assert_eq!(
            modern.emit_expression(&Expression::TemplateLiteral(tpl.clone())),
            "`Hello ${user}!`"
        );

        let tagged = tagged_template(variable("html"), tpl);
        assert_eq!(modern.emit_expression(&tagged), "html`Hello ${user}!`");
        assert_eq!(
            downlevel.emit_expression(&tagged),
            format!(
                "html({MAKE_TEMPLATE_OBJECT_POLYFILL}(['Hello ', '!'], ['Hello ', '!']), user)"
            )
        );

        let loc = localized_string(
            I18nMetaBlock {
                id: None,
                custom_id: Some("welcomeId".to_string()),
                legacy_ids: Vec::new(),
                description: Some("Welcome message".to_string()),
                meaning: Some("header".to_string()),
            },
            vec![
                LiteralPiece::new("Welcome, ", None),
                LiteralPiece::new("!", None),
            ],
            vec![PlaceholderPiece::new("INTERPOLATION", None, None)],
            vec![variable("name")],
            None,
        );
        assert_eq!(
            modern.emit_expression(&loc),
            "$localize `:header|Welcome message@@welcomeId:Welcome, ${name}:INTERPOLATION:!`"
        );
        assert_eq!(
            downlevel.emit_expression(&loc),
            format!(
                "$localize({MAKE_TEMPLATE_OBJECT_POLYFILL}([':header|Welcome message@@welcomeId:Welcome, ', ':INTERPOLATION:!'], [':header|Welcome message@@welcomeId:Welcome, ', ':INTERPOLATION:!']), name)"
            )
        );

        // Downlevel `var` declaration check
        let decl = Statement::DeclareVar(DeclareVarStmt::new(
            "x",
            Some(literal(1)),
            None,
            StmtModifier::Final,
            None,
            Vec::new(),
        ));
        assert_eq!(downlevel.emit_statements(&[decl]), "var x = 1;");
    }

    #[test]
    fn emits_arrays_maps_regexes_dynamic_imports_external_imports_and_source_maps() {
        let emitter = JsEmitter::new();

        let arr = literal_arr(vec![
            literal(1),
            Expression::SpreadElement(SpreadElementExpr::new(variable("rest"), None)),
        ]);
        assert_eq!(emitter.emit_expression(&arr), "[1, ...rest]");

        let map = literal_map(vec![
            ("unquoted".to_string(), literal(1), false),
            ("quoted-key".to_string(), literal(2), true),
        ]);
        assert_eq!(
            emitter.emit_expression(&map),
            "{unquoted: 1, 'quoted-key': 2}"
        );

        let regex = Expression::RegularExpressionLiteral(RegularExpressionLiteralExpr::new(
            "^foo\\d+$",
            Some("gi".to_string()),
            None,
        ));
        assert_eq!(emitter.emit_expression(&regex), "/^foo\\d+$/gi");

        let dyn_imp = Expression::DynamicImport(DynamicImportExpr::new(
            "./lazy.chunk.js",
            None,
            Some("webpackChunkName: \"lazy\"".to_string()),
        ));
        assert_eq!(
            emitter.emit_expression(&dyn_imp),
            "import(/* webpackChunkName: \"lazy\" */ './lazy.chunk.js')"
        );

        // External module auto-imports + SourceMap generation
        let src_file = Arc::new(ParseSourceFile::new("<div>Hi</div>", "app.component.html"));
        let span = ParseSourceSpan::new(
            ParseLocation::new(Arc::clone(&src_file), 0, 0, 0),
            ParseLocation::new(Arc::clone(&src_file), 5, 0, 5),
        );
        let core_call = import_expr(ExternalReference::new(
            Some("@angular/core"),
            Some("ɵɵelementStart"),
        ))
        .call_fn_with_options(
            vec![literal(0), literal("div")],
            Some(span),
            false,
            Vec::new(),
        )
        .to_stmt();

        let (js, sm) =
            emitter.emit_statements_with_source_map("app.component.js", &[core_call], true);
        assert!(js.starts_with(
            "import * as i0 from '@angular/core';\ni0.ɵɵelementStart(0,'div');\n//# sourceMappingURL=data:application/json;base64,"
        ));
        let sm = sm.expect("source map should be generated");
        assert_eq!(sm.file, "app.component.js");
        assert!(sm.sources.contains(&"app.component.html".to_string()));
    }
}
