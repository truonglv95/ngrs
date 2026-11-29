//! Port of `@angular/compiler/src/output/abstract_emitter.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/output/abstract_emitter.ts`

use std::fmt::Write as _;

use crate::output::output_ast::{
    ArrayType, ArrowFunctionBody, ArrowFunctionExpr, BinaryOperatorExpr, BuiltinType,
    BuiltinTypeName, CommaExpr, ConditionalExpr, DeclareFunctionStmt, DeclareVarStmt,
    DynamicImportExpr, DynamicImportUrl, Expression, ExpressionStmt, ExpressionType,
    ExpressionVisitor, ExternalExpr, FnParam, FunctionExpr, IfStmt, InstantiateExpr,
    InvokeFunctionExpr, LeadingComment, LiteralArrayExpr, LiteralExpr, LiteralMapEntry,
    LiteralMapExpr, LiteralValue, LocalizedString, MapType, NotExpr, ParenthesizedExpr,
    ReadKeyExpr, ReadPropExpr, ReadVarExpr, RegularExpressionLiteralExpr, ReturnStmt,
    SpreadElementExpr, Statement, StatementVisitor, StmtModifier, TaggedTemplateLiteralExpr,
    TemplateLiteralElementExpr, TemplateLiteralExpr, TransplantedType, TypeVisitor, TypeofExpr,
    UnaryOperatorExpr, VoidExpr, WrappedNodeExpr, WriteKeyExpr, WritePropExpr, WriteVarExpr,
};
use crate::output::source_map::SourceMapGenerator;
use crate::util::ParseSourceSpan;

const INDENT_WITH: &str = "  ";

fn expr_is_optional_chain(expr: &Expression) -> bool {
    match expr {
        Expression::Fixup(f) => expr_is_optional_chain(&f.resolved()),
        Expression::ReadProp(rp) => rp.is_optional || expr_is_optional_chain(&rp.receiver),
        Expression::ReadKey(rk) => rk.is_optional || expr_is_optional_chain(&rk.receiver),
        Expression::InvokeFunction(inv) => inv.is_optional || expr_is_optional_chain(&inv.fn_expr),
        _ => false,
    }
}

#[derive(Debug, Clone)]
struct EmittedLine {
    indent: usize,
    parts_length: usize,
    parts: Vec<String>,
    src_spans: Vec<Option<ParseSourceSpan>>,
}

impl EmittedLine {
    const fn new(indent: usize) -> Self {
        Self {
            indent,
            parts_length: 0,
            parts: Vec::new(),
            src_spans: Vec::new(),
        }
    }
}

/// Output buffer and source-span tracker used by AST emitters.
#[derive(Debug, Clone)]
pub struct EmitterVisitorContext {
    indent: usize,
    lines: Vec<EmittedLine>,
}

impl Default for EmitterVisitorContext {
    fn default() -> Self {
        Self::create_root()
    }
}

impl EmitterVisitorContext {
    pub fn create_root() -> Self {
        Self::new(0)
    }

    pub fn new(indent: usize) -> Self {
        Self {
            indent,
            lines: vec![EmittedLine::new(indent)],
        }
    }

    fn current_line(&self) -> &EmittedLine {
        self.lines
            .last()
            .expect("EmitterVisitorContext always maintains at least one line")
    }

    fn current_line_mut(&mut self) -> &mut EmittedLine {
        self.lines
            .last_mut()
            .expect("EmitterVisitorContext always maintains at least one line")
    }

    pub fn println(&mut self, from: Option<&ParseSourceSpan>, last_part: &str) {
        self.print(from, last_part, true);
    }

    pub fn line_is_empty(&self) -> bool {
        self.current_line().parts.is_empty()
    }

    pub fn line_length(&self) -> usize {
        self.current_line().indent * INDENT_WITH.len() + self.current_line().parts_length
    }

    pub fn print(&mut self, from: Option<&ParseSourceSpan>, part: &str, new_line: bool) {
        if !part.is_empty() {
            let utf16_len = part.encode_utf16().count();
            let line = self.current_line_mut();
            line.parts.push(part.to_string());
            line.parts_length += utf16_len;
            line.src_spans.push(from.cloned());
        }
        if new_line {
            self.lines.push(EmittedLine::new(self.indent));
        }
    }

    pub fn remove_empty_last_line(&mut self) {
        if self.line_is_empty() && self.lines.len() > 1 {
            self.lines.pop();
        }
    }

    pub fn inc_indent(&mut self) {
        self.indent += 1;
        if self.line_is_empty() {
            let indent = self.indent;
            self.current_line_mut().indent = indent;
        }
    }

    pub fn dec_indent(&mut self) {
        self.indent = self.indent.saturating_sub(1);
        if self.line_is_empty() {
            let indent = self.indent;
            self.current_line_mut().indent = indent;
        }
    }

    fn source_lines(&self) -> &[EmittedLine] {
        if let Some(last) = self.lines.last()
            && last.parts.is_empty()
        {
            &self.lines[..self.lines.len() - 1]
        } else {
            &self.lines
        }
    }

    pub fn to_source(&self) -> String {
        let lines = self.source_lines();
        let mut out = String::new();
        for (i, line) in lines.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            if !line.parts.is_empty() {
                for _ in 0..line.indent {
                    out.push_str(INDENT_WITH);
                }
                for part in &line.parts {
                    out.push_str(part);
                }
            }
        }
        out
    }

    pub fn to_source_map_generator(
        &self,
        gen_file_path: &str,
        starts_at_line: usize,
    ) -> SourceMapGenerator {
        let mut map = SourceMapGenerator::new(Some(gen_file_path));
        let mut first_offset_mapped = false;

        let map_first_offset_if_needed =
            |map: &mut SourceMapGenerator, first_offset_mapped: &mut bool| {
                if !*first_offset_mapped {
                    map.add_source(gen_file_path, Some(" ".to_string()));
                    let _ = map.add_mapping(0, Some(gen_file_path), Some(0), Some(0));
                    *first_offset_mapped = true;
                }
            };

        for _ in 0..starts_at_line {
            map.add_line();
            map_first_offset_if_needed(&mut map, &mut first_offset_mapped);
        }

        for (line_idx, line) in self.source_lines().iter().enumerate() {
            map.add_line();

            let spans = &line.src_spans;
            let parts = &line.parts;
            let mut col0 = line.indent * INDENT_WITH.len();
            let mut span_idx = 0;

            while span_idx < spans.len() && spans[span_idx].is_none() {
                col0 += parts[span_idx].encode_utf16().count();
                span_idx += 1;
            }

            if span_idx < spans.len() && line_idx == 0 && col0 == 0 {
                first_offset_mapped = true;
            } else {
                map_first_offset_if_needed(&mut map, &mut first_offset_mapped);
            }

            while span_idx < spans.len() {
                let span = spans[span_idx]
                    .as_ref()
                    .expect("span at span_idx was verified to be Some");
                let source = &span.start.file;
                let source_line = span.start.line as usize;
                let source_col = span.start.col as usize;

                map.add_source(source.url.clone(), Some(source.content.clone()));
                let _ = map.add_mapping(
                    col0,
                    Some(&source.url),
                    Some(source_line),
                    Some(source_col),
                );

                col0 += parts[span_idx].encode_utf16().count();
                span_idx += 1;

                while span_idx < spans.len()
                    && (spans[span_idx].as_ref() == Some(span) || spans[span_idx].is_none())
                {
                    col0 += parts[span_idx].encode_utf16().count();
                    span_idx += 1;
                }
            }
        }

        map
    }

    pub fn span_of(&self, line: usize, column: usize) -> Option<&ParseSourceSpan> {
        let emitted_line = self.lines.get(line)?;
        let indent_len = emitted_line.indent * INDENT_WITH.len();
        let mut columns_left = (column as isize) - (indent_len as isize);
        for (part_index, part) in emitted_line.parts.iter().enumerate() {
            let part_len = part.encode_utf16().count() as isize;
            if part_len > columns_left {
                return emitted_line.src_spans[part_index].as_ref();
            }
            columns_left -= part_len;
        }
        None
    }

    pub fn add_unique_single_line_comment(&mut self, comment_text: &str) {
        let comment = format!("//{comment_text}");
        if self.lines.len() >= 2 {
            let prev = &self.lines[self.lines.len() - 2];
            if prev.parts.len() == 1 && prev.parts[0] == comment {
                return;
            }
        }
        let mut line = EmittedLine::new(self.current_line().indent);
        line.parts_length = comment.encode_utf16().count();
        line.parts.push(comment);
        line.src_spans.push(None);
        let insert_idx = self.lines.len() - 1;
        self.lines.insert(insert_idx, line);
    }
}

/// Shared mutable state for [`AbstractEmitter`] implementations.
#[derive(Debug, Clone, Default)]
pub struct AbstractEmitterState {
    pub print_comments: bool,
    pub print_types: bool,
    pub last_if_condition: Option<usize>,
}

impl AbstractEmitterState {
    pub const fn new(print_comments: bool, print_types: bool) -> Self {
        Self {
            print_comments,
            print_types,
            last_if_condition: None,
        }
    }
}

/// Shared emission algorithms mirroring Angular's `AbstractEmitterVisitor`.
pub trait AbstractEmitter:
    StatementVisitor<Context = EmitterVisitorContext, Result = ()>
    + ExpressionVisitor<Context = EmitterVisitorContext, Result = ()>
    + TypeVisitor<Context = EmitterVisitorContext, Result = ()>
    + Sized
{
    fn state(&self) -> &AbstractEmitterState;
    fn state_mut(&mut self) -> &mut AbstractEmitterState;

    fn should_parenthesize(
        &self,
        expression: &Expression,
        containing_expression_is_invoke: bool,
        containing_expression_is_arrow: bool,
    ) -> bool {
        ((matches!(
            expression,
            Expression::ArrowFunction(_) | Expression::Function(_)
        )) && containing_expression_is_invoke)
            || (matches!(expression, Expression::LiteralMap(_)) && containing_expression_is_arrow)
    }

    fn print_leading_comments(
        &self,
        comments: &[LeadingComment],
        source_span: Option<&ParseSourceSpan>,
        ctx: &mut EmitterVisitorContext,
    ) {
        if !self.state().print_comments || comments.is_empty() {
            return;
        }
        for comment in comments {
            if let Some(jsdoc) = &comment.jsdoc {
                ctx.print(
                    source_span,
                    &format!("/*{jsdoc}*/"),
                    comment.trailing_newline,
                );
            } else if comment.multiline {
                ctx.print(
                    source_span,
                    &format!("/* {} */", comment.text),
                    comment.trailing_newline,
                );
            } else {
                for line in comment.text.split('\n') {
                    ctx.println(source_span, &format!("// {line}"));
                }
            }
        }
    }

    fn escape_string_or_identifier(
        &self,
        input: &str,
        always_quote: bool,
        escape_non_ascii: bool,
    ) -> String {
        escape_identifier(input, always_quote, escape_non_ascii)
    }

    fn visit_all_expressions(
        &mut self,
        expressions: &[Expression],
        ctx: &mut EmitterVisitorContext,
        separator: &str,
    ) {
        for (i, expr) in expressions.iter().enumerate() {
            if i > 0 {
                ctx.print(None, separator, false);
            }
            expr.visit_expression(self, ctx);
        }
    }

    fn visit_all_statements(&mut self, statements: &[Statement], ctx: &mut EmitterVisitorContext) {
        for stmt in statements {
            stmt.visit_statement(self, ctx);
        }
    }

    fn visit_params(&mut self, params: &[FnParam], ctx: &mut EmitterVisitorContext) {
        for (i, param) in params.iter().enumerate() {
            if i > 0 {
                ctx.print(None, ", ", false);
            }
            ctx.print(None, &param.name, false);
            if let Some(ty) = &param.r#type {
                ty.visit_type(self, ctx);
            }
        }
    }

    // ========================================================================
    // Default Statement Emitters
    // ========================================================================

    fn emit_expression_stmt(&mut self, stmt: &ExpressionStmt, ctx: &mut EmitterVisitorContext) {
        self.print_leading_comments(&stmt.leading_comments, stmt.source_span.as_ref(), ctx);
        stmt.expr.visit_expression(self, ctx);
        ctx.println(stmt.source_span.as_ref(), ";");
    }

    fn emit_return_stmt(&mut self, stmt: &ReturnStmt, ctx: &mut EmitterVisitorContext) {
        self.print_leading_comments(&stmt.leading_comments, stmt.source_span.as_ref(), ctx);
        ctx.print(stmt.source_span.as_ref(), "return ", false);
        stmt.value.visit_expression(self, ctx);
        ctx.println(stmt.source_span.as_ref(), ";");
    }

    fn emit_if_stmt(&mut self, stmt: &IfStmt, ctx: &mut EmitterVisitorContext) {
        self.print_leading_comments(&stmt.leading_comments, stmt.source_span.as_ref(), ctx);
        ctx.print(stmt.source_span.as_ref(), "if (", false);
        self.state_mut().last_if_condition = Some(stmt.condition.inner_ptr());
        stmt.condition.visit_expression(self, ctx);
        self.state_mut().last_if_condition = None;
        ctx.print(stmt.source_span.as_ref(), ") {", false);

        let has_else_case = !stmt.false_case.is_empty();
        if stmt.true_case.len() <= 1 && !has_else_case {
            ctx.print(stmt.source_span.as_ref(), " ", false);
            self.visit_all_statements(&stmt.true_case, ctx);
            ctx.remove_empty_last_line();
            ctx.print(stmt.source_span.as_ref(), " ", false);
        } else {
            ctx.println(None, "");
            ctx.inc_indent();
            self.visit_all_statements(&stmt.true_case, ctx);
            ctx.dec_indent();
            if has_else_case {
                ctx.println(stmt.source_span.as_ref(), "} else {");
                ctx.inc_indent();
                self.visit_all_statements(&stmt.false_case, ctx);
                ctx.dec_indent();
            }
        }
        ctx.println(stmt.source_span.as_ref(), "}");
    }

    fn emit_declare_var_stmt(&mut self, stmt: &DeclareVarStmt, ctx: &mut EmitterVisitorContext) {
        let var_kind = if stmt.has_modifier(StmtModifier::Final) {
            "const"
        } else {
            "let"
        };
        self.print_leading_comments(&stmt.leading_comments, stmt.source_span.as_ref(), ctx);
        ctx.print(
            stmt.source_span.as_ref(),
            &format!("{var_kind} {}", stmt.name),
            false,
        );
        if let Some(ty) = &stmt.r#type {
            ty.visit_type(self, ctx);
        }
        if let Some(val) = &stmt.value {
            ctx.print(stmt.source_span.as_ref(), " = ", false);
            val.visit_expression(self, ctx);
        }
        ctx.println(stmt.source_span.as_ref(), ";");
    }

    fn emit_declare_function_stmt(
        &mut self,
        stmt: &DeclareFunctionStmt,
        ctx: &mut EmitterVisitorContext,
    ) {
        self.print_leading_comments(&stmt.leading_comments, stmt.source_span.as_ref(), ctx);
        ctx.print(
            stmt.source_span.as_ref(),
            &format!("function {}(", stmt.name),
            false,
        );
        self.visit_params(&stmt.params, ctx);
        ctx.print(stmt.source_span.as_ref(), ")", false);
        if let Some(ty) = &stmt.r#type {
            ty.visit_type(self, ctx);
        }
        ctx.print(stmt.source_span.as_ref(), " {", false);
        ctx.println(stmt.source_span.as_ref(), "");
        ctx.inc_indent();
        self.visit_all_statements(&stmt.statements, ctx);
        ctx.dec_indent();
        ctx.println(stmt.source_span.as_ref(), "}");
    }

    // ========================================================================
    // Default Expression Emitters
    // ========================================================================

    fn emit_read_var_expr(&mut self, ast: &ReadVarExpr, ctx: &mut EmitterVisitorContext) {
        self.print_leading_comments(&ast.leading_comments, ast.source_span.as_ref(), ctx);
        ctx.print(ast.source_span.as_ref(), &ast.name, false);
    }

    fn emit_write_var_expr(&mut self, ast: &WriteVarExpr, ctx: &mut EmitterVisitorContext) {
        self.print_leading_comments(&ast.leading_comments, ast.source_span.as_ref(), ctx);
        let line_was_empty = ctx.line_is_empty();
        if !line_was_empty {
            ctx.print(ast.source_span.as_ref(), "(", false);
        }
        ctx.print(ast.source_span.as_ref(), &format!("{} = ", ast.name), false);
        ast.value.visit_expression(self, ctx);
        if !line_was_empty {
            ctx.print(ast.source_span.as_ref(), ")", false);
        }
    }

    fn emit_write_key_expr(&mut self, ast: &WriteKeyExpr, ctx: &mut EmitterVisitorContext) {
        self.print_leading_comments(&ast.leading_comments, ast.source_span.as_ref(), ctx);
        let line_was_empty = ctx.line_is_empty();
        if !line_was_empty {
            ctx.print(ast.source_span.as_ref(), "(", false);
        }
        let opt_recv = expr_is_optional_chain(&ast.receiver);
        if opt_recv {
            ctx.print(ast.source_span.as_ref(), "(", false);
        }
        ast.receiver.visit_expression(self, ctx);
        if opt_recv {
            ctx.print(ast.source_span.as_ref(), ")", false);
        }
        ctx.print(ast.source_span.as_ref(), "[", false);
        ast.index.visit_expression(self, ctx);
        ctx.print(ast.source_span.as_ref(), "] = ", false);
        ast.value.visit_expression(self, ctx);
        if !line_was_empty {
            ctx.print(ast.source_span.as_ref(), ")", false);
        }
    }

    fn emit_write_prop_expr(&mut self, ast: &WritePropExpr, ctx: &mut EmitterVisitorContext) {
        self.print_leading_comments(&ast.leading_comments, ast.source_span.as_ref(), ctx);
        let line_was_empty = ctx.line_is_empty();
        if !line_was_empty {
            ctx.print(ast.source_span.as_ref(), "(", false);
        }
        let opt_recv = expr_is_optional_chain(&ast.receiver);
        if opt_recv {
            ctx.print(ast.source_span.as_ref(), "(", false);
        }
        ast.receiver.visit_expression(self, ctx);
        if opt_recv {
            ctx.print(ast.source_span.as_ref(), ")", false);
        }
        ctx.print(
            ast.source_span.as_ref(),
            &format!(".{} = ", ast.name),
            false,
        );
        ast.value.visit_expression(self, ctx);
        if !line_was_empty {
            ctx.print(ast.source_span.as_ref(), ")", false);
        }
    }

    fn emit_invoke_function_expr(
        &mut self,
        expr: &InvokeFunctionExpr,
        ctx: &mut EmitterVisitorContext,
    ) {
        self.print_leading_comments(&expr.leading_comments, expr.source_span.as_ref(), ctx);
        let should_paren = self.should_parenthesize(&expr.fn_expr, true, false);
        if should_paren {
            ctx.print(expr.fn_expr.source_span(), "(", false);
        }
        expr.fn_expr.visit_expression(self, ctx);
        if should_paren {
            ctx.print(expr.fn_expr.source_span(), ")", false);
        }
        ctx.print(
            expr.source_span.as_ref(),
            if expr.is_optional { "?.(" } else { "(" },
            false,
        );
        self.visit_all_expressions(&expr.args, ctx, ",");
        ctx.print(expr.source_span.as_ref(), ")", false);
    }

    fn emit_tagged_template_literal_expr(
        &mut self,
        expr: &TaggedTemplateLiteralExpr,
        ctx: &mut EmitterVisitorContext,
    ) {
        self.print_leading_comments(&expr.leading_comments, expr.source_span.as_ref(), ctx);
        expr.tag.visit_expression(self, ctx);
        self.visit_template_literal_expr(&expr.template, ctx);
    }

    fn emit_template_literal_expr(
        &mut self,
        expr: &TemplateLiteralExpr,
        ctx: &mut EmitterVisitorContext,
    ) {
        self.print_leading_comments(&expr.leading_comments, expr.source_span.as_ref(), ctx);
        ctx.print(expr.source_span.as_ref(), "`", false);
        for (i, element) in expr.elements.iter().enumerate() {
            self.visit_template_literal_element_expr(element, ctx);
            if let Some(sub_expr) = expr.expressions.get(i) {
                ctx.print(sub_expr.source_span(), "${", false);
                sub_expr.visit_expression(self, ctx);
                ctx.print(sub_expr.source_span(), "}", false);
            }
        }
        ctx.print(expr.source_span.as_ref(), "`", false);
    }

    fn emit_template_literal_element_expr(
        &mut self,
        expr: &TemplateLiteralElementExpr,
        ctx: &mut EmitterVisitorContext,
    ) {
        self.print_leading_comments(&expr.leading_comments, expr.source_span.as_ref(), ctx);
        ctx.print(expr.source_span.as_ref(), &expr.raw_text, false);
    }

    fn emit_typeof_expr(&mut self, expr: &TypeofExpr, ctx: &mut EmitterVisitorContext) {
        self.print_leading_comments(&expr.leading_comments, expr.source_span.as_ref(), ctx);
        ctx.print(expr.source_span.as_ref(), "typeof ", false);
        expr.expr.visit_expression(self, ctx);
    }

    fn emit_void_expr(&mut self, expr: &VoidExpr, ctx: &mut EmitterVisitorContext) {
        self.print_leading_comments(&expr.leading_comments, expr.source_span.as_ref(), ctx);
        ctx.print(expr.source_span.as_ref(), "void ", false);
        expr.expr.visit_expression(self, ctx);
    }

    fn emit_instantiate_expr(&mut self, ast: &InstantiateExpr, ctx: &mut EmitterVisitorContext) {
        self.print_leading_comments(&ast.leading_comments, ast.source_span.as_ref(), ctx);
        ctx.print(ast.source_span.as_ref(), "new ", false);
        ast.class_expr.visit_expression(self, ctx);
        ctx.print(ast.source_span.as_ref(), "(", false);
        self.visit_all_expressions(&ast.args, ctx, ",");
        ctx.print(ast.source_span.as_ref(), ")", false);
    }

    fn emit_literal_expr(&mut self, ast: &LiteralExpr, ctx: &mut EmitterVisitorContext) {
        self.print_leading_comments(&ast.leading_comments, ast.source_span.as_ref(), ctx);
        match &ast.value {
            LiteralValue::String(s) => {
                let escaped = self.escape_string_or_identifier(s, true, false);
                ctx.print(ast.source_span.as_ref(), &escaped, false);
            }
            other => {
                ctx.print(ast.source_span.as_ref(), &other.to_string(), false);
            }
        }
    }

    fn emit_regular_expression_literal(
        &mut self,
        ast: &RegularExpressionLiteralExpr,
        ctx: &mut EmitterVisitorContext,
    ) {
        self.print_leading_comments(&ast.leading_comments, ast.source_span.as_ref(), ctx);
        let flags = ast.flags.as_deref().unwrap_or("");
        ctx.print(
            ast.source_span.as_ref(),
            &format!("/{}/{flags}", ast.body),
            false,
        );
    }

    fn emit_localized_string(&mut self, ast: &LocalizedString, ctx: &mut EmitterVisitorContext) {
        self.print_leading_comments(&ast.leading_comments, ast.source_span.as_ref(), ctx);
        let head = ast.serialize_i18n_head();
        ctx.print(
            ast.source_span.as_ref(),
            &format!("$localize `{}", head.raw),
            false,
        );
        for i in 1..ast.message_parts.len() {
            ctx.print(ast.source_span.as_ref(), "${", false);
            ast.expressions[i - 1].visit_expression(self, ctx);
            let tail = ast.serialize_i18n_template_part(i);
            ctx.print(ast.source_span.as_ref(), &format!("}}{}", tail.raw), false);
        }
        ctx.print(ast.source_span.as_ref(), "`", false);
    }

    fn emit_conditional_expr(&mut self, ast: &ConditionalExpr, ctx: &mut EmitterVisitorContext) {
        self.print_leading_comments(&ast.leading_comments, ast.source_span.as_ref(), ctx);
        ctx.print(ast.source_span.as_ref(), "(", false);
        ast.condition.visit_expression(self, ctx);
        ctx.print(ast.source_span.as_ref(), " ? ", false);
        ast.true_case.visit_expression(self, ctx);
        ctx.print(ast.source_span.as_ref(), " : ", false);
        if let Some(fc) = &ast.false_case {
            fc.visit_expression(self, ctx);
        }
        ctx.print(ast.source_span.as_ref(), ")", false);
    }

    fn emit_dynamic_import_expr(
        &mut self,
        ast: &DynamicImportExpr,
        ctx: &mut EmitterVisitorContext,
    ) {
        self.print_leading_comments(&ast.leading_comments, ast.source_span.as_ref(), ctx);
        ctx.print(ast.source_span.as_ref(), "import(", false);
        if let Some(comment) = &ast.url_comment
            && self.state().print_comments
        {
            ctx.print(ast.source_span.as_ref(), &format!("/* {comment} */ "), false);
        }
        match &ast.url {
            DynamicImportUrl::String(url) => {
                let escaped = self.escape_string_or_identifier(url, true, false);
                ctx.print(ast.source_span.as_ref(), &escaped, false);
            }
            DynamicImportUrl::Expr(url_expr) => {
                url_expr.visit_expression(self, ctx);
            }
        }
        ctx.print(ast.source_span.as_ref(), ")", false);
    }

    fn emit_not_expr(&mut self, ast: &NotExpr, ctx: &mut EmitterVisitorContext) {
        self.print_leading_comments(&ast.leading_comments, ast.source_span.as_ref(), ctx);
        ctx.print(ast.source_span.as_ref(), "!", false);
        ast.condition.visit_expression(self, ctx);
    }

    fn emit_function_expr(&mut self, ast: &FunctionExpr, ctx: &mut EmitterVisitorContext) {
        self.print_leading_comments(&ast.leading_comments, ast.source_span.as_ref(), ctx);
        match &ast.name {
            Some(name) if !name.is_empty() => {
                ctx.print(ast.source_span.as_ref(), &format!("function {name}("), false);
            }
            _ => ctx.print(ast.source_span.as_ref(), "function(", false),
        }
        self.visit_params(&ast.params, ctx);
        ctx.print(ast.source_span.as_ref(), ")", false);
        if let Some(ty) = &ast.r#type {
            ty.visit_type(self, ctx);
        }
        ctx.print(ast.source_span.as_ref(), " {", false);
        ctx.println(ast.source_span.as_ref(), "");
        ctx.inc_indent();
        self.visit_all_statements(&ast.statements, ctx);
        ctx.dec_indent();
        ctx.println(ast.source_span.as_ref(), "}");
    }

    fn emit_arrow_function_expr(
        &mut self,
        ast: &ArrowFunctionExpr,
        ctx: &mut EmitterVisitorContext,
    ) {
        self.print_leading_comments(&ast.leading_comments, ast.source_span.as_ref(), ctx);
        ctx.print(ast.source_span.as_ref(), "(", false);
        self.visit_params(&ast.params, ctx);
        ctx.print(ast.source_span.as_ref(), ")", false);
        if let Some(ty) = &ast.r#type {
            ty.visit_type(self, ctx);
        }
        ctx.print(ast.source_span.as_ref(), " => ", false);

        match &ast.body {
            ArrowFunctionBody::Statements(stmts) => {
                ctx.print(ast.source_span.as_ref(), "{", false);
                ctx.println(ast.source_span.as_ref(), "");
                ctx.inc_indent();
                self.visit_all_statements(stmts, ctx);
                ctx.dec_indent();
                ctx.println(ast.source_span.as_ref(), "}");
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

    fn emit_unary_operator_expr(
        &mut self,
        ast: &UnaryOperatorExpr,
        ctx: &mut EmitterVisitorContext,
    ) {
        self.print_leading_comments(&ast.leading_comments, ast.source_span.as_ref(), ctx);
        let op_str = ast.operator.as_str();
        let is_last_if = self.state().last_if_condition == Some(std::ptr::from_ref(ast) as usize);
        let parens = !is_last_if;
        if parens {
            ctx.print(ast.source_span.as_ref(), "(", false);
        }
        if ast.is_prefix {
            ctx.print(ast.source_span.as_ref(), op_str, false);
            ast.expr.visit_expression(self, ctx);
        } else {
            ast.expr.visit_expression(self, ctx);
            ctx.print(ast.source_span.as_ref(), op_str, false);
        }
        if parens {
            ctx.print(ast.source_span.as_ref(), ")", false);
        }
    }

    fn emit_binary_operator_expr(
        &mut self,
        ast: &BinaryOperatorExpr,
        ctx: &mut EmitterVisitorContext,
    ) {
        self.print_leading_comments(&ast.leading_comments, ast.source_span.as_ref(), ctx);
        let op_str = ast.operator.as_str();
        let is_last_if = self.state().last_if_condition == Some(std::ptr::from_ref(ast) as usize);
        let parens = !is_last_if;
        if parens {
            ctx.print(ast.source_span.as_ref(), "(", false);
        }
        if ast.is_assignment() {
            match &*ast.lhs {
                Expression::ReadProp(rp)
                    if !rp.is_optional && expr_is_optional_chain(&rp.receiver) =>
                {
                    self.print_leading_comments(
                        &rp.leading_comments,
                        rp.source_span.as_ref(),
                        ctx,
                    );
                    ctx.print(rp.source_span.as_ref(), "(", false);
                    rp.receiver.visit_expression(self, ctx);
                    ctx.print(rp.source_span.as_ref(), &format!(").{}", rp.name), false);
                }
                Expression::ReadKey(rk)
                    if !rk.is_optional && expr_is_optional_chain(&rk.receiver) =>
                {
                    self.print_leading_comments(
                        &rk.leading_comments,
                        rk.source_span.as_ref(),
                        ctx,
                    );
                    ctx.print(rk.source_span.as_ref(), "(", false);
                    rk.receiver.visit_expression(self, ctx);
                    ctx.print(rk.source_span.as_ref(), ")[", false);
                    rk.index.visit_expression(self, ctx);
                    ctx.print(rk.source_span.as_ref(), "]", false);
                }
                _ => ast.lhs.visit_expression(self, ctx),
            }
        } else {
            ast.lhs.visit_expression(self, ctx);
        }
        ctx.print(ast.source_span.as_ref(), &format!(" {op_str} "), false);
        ast.rhs.visit_expression(self, ctx);
        if parens {
            ctx.print(ast.source_span.as_ref(), ")", false);
        }
    }

    fn emit_read_prop_expr(&mut self, ast: &ReadPropExpr, ctx: &mut EmitterVisitorContext) {
        self.print_leading_comments(&ast.leading_comments, ast.source_span.as_ref(), ctx);
        ast.receiver.visit_expression(self, ctx);
        ctx.print(
            ast.source_span.as_ref(),
            if ast.is_optional { "?." } else { "." },
            false,
        );
        ctx.print(ast.source_span.as_ref(), &ast.name, false);
    }

    fn emit_read_key_expr(&mut self, ast: &ReadKeyExpr, ctx: &mut EmitterVisitorContext) {
        self.print_leading_comments(&ast.leading_comments, ast.source_span.as_ref(), ctx);
        ast.receiver.visit_expression(self, ctx);
        ctx.print(
            ast.source_span.as_ref(),
            if ast.is_optional { "?.[" } else { "[" },
            false,
        );
        ast.index.visit_expression(self, ctx);
        ctx.print(ast.source_span.as_ref(), "]", false);
    }

    fn emit_literal_array_expr(
        &mut self,
        ast: &LiteralArrayExpr,
        ctx: &mut EmitterVisitorContext,
    ) {
        self.print_leading_comments(&ast.leading_comments, ast.source_span.as_ref(), ctx);
        ctx.print(ast.source_span.as_ref(), "[", false);
        self.visit_all_expressions(&ast.entries, ctx, ", ");
        ctx.print(ast.source_span.as_ref(), "]", false);
    }

    fn emit_literal_map_expr(&mut self, ast: &LiteralMapExpr, ctx: &mut EmitterVisitorContext) {
        self.print_leading_comments(&ast.leading_comments, ast.source_span.as_ref(), ctx);
        ctx.print(ast.source_span.as_ref(), "{", false);
        for (i, entry) in ast.entries.iter().enumerate() {
            match entry {
                LiteralMapEntry::Spread(spread) => {
                    if i > 0 {
                        ctx.print(ast.source_span.as_ref(), ", ", false);
                    }
                    ctx.print(ast.source_span.as_ref(), "...", false);
                    spread.expression.visit_expression(self, ctx);
                }
                LiteralMapEntry::Property(prop) => {
                    let has_leading_comments =
                        self.state().print_comments && !prop.leading_comments.is_empty();
                    if i > 0 {
                        ctx.print(
                            ast.source_span.as_ref(),
                            if has_leading_comments { "," } else { ", " },
                            has_leading_comments,
                        );
                    } else if has_leading_comments {
                        ctx.println(ast.source_span.as_ref(), "");
                    }
                    self.print_leading_comments(&prop.leading_comments, None, ctx);
                    let escaped_key =
                        self.escape_string_or_identifier(&prop.key, prop.quoted, false);
                    ctx.print(
                        ast.source_span.as_ref(),
                        &format!("{escaped_key}: "),
                        false,
                    );
                    prop.value.visit_expression(self, ctx);
                }
            }
        }
        ctx.print(ast.source_span.as_ref(), "}", false);
    }

    fn emit_comma_expr(&mut self, ast: &CommaExpr, ctx: &mut EmitterVisitorContext) {
        self.print_leading_comments(&ast.leading_comments, ast.source_span.as_ref(), ctx);
        ctx.print(ast.source_span.as_ref(), "(", false);
        self.visit_all_expressions(&ast.parts, ctx, ", ");
        ctx.print(ast.source_span.as_ref(), ")", false);
    }

    fn emit_parenthesized_expr(
        &mut self,
        ast: &ParenthesizedExpr,
        ctx: &mut EmitterVisitorContext,
    ) {
        self.print_leading_comments(&ast.leading_comments, ast.source_span.as_ref(), ctx);
        let is_last_if = self.state().last_if_condition == Some(std::ptr::from_ref(ast) as usize);
        if is_last_if {
            self.state_mut().last_if_condition = Some(ast.expr.inner_ptr());
            ast.expr.visit_expression(self, ctx);
        } else {
            let preserve_parens = !matches!(
                &*ast.expr,
                Expression::BinaryOperator(_)
                    | Expression::UnaryOperator(_)
                    | Expression::Conditional(_)
                    | Expression::Comma(_)
                    | Expression::Parenthesized(_)
            );
            if preserve_parens {
                ctx.print(ast.source_span.as_ref(), "(", false);
            }
            ast.expr.visit_expression(self, ctx);
            if preserve_parens {
                ctx.print(ast.source_span.as_ref(), ")", false);
            }
        }
    }

    fn emit_spread_element_expr(
        &mut self,
        ast: &SpreadElementExpr,
        ctx: &mut EmitterVisitorContext,
    ) {
        self.print_leading_comments(&ast.leading_comments, ast.source_span.as_ref(), ctx);
        ctx.print(ast.source_span.as_ref(), "...", false);
        ast.expression.visit_expression(self, ctx);
    }

    // ========================================================================
    // Default Type Emitters
    // ========================================================================

    fn emit_builtin_type(&mut self, r#type: &BuiltinType, ctx: &mut EmitterVisitorContext) {
        if !self.state().print_types {
            return;
        }
        match r#type.name {
            BuiltinTypeName::Bool => ctx.print(None, ": boolean", false),
            BuiltinTypeName::Dynamic => ctx.print(None, ": any", false),
            BuiltinTypeName::Int | BuiltinTypeName::Number => ctx.print(None, ": number", false),
            BuiltinTypeName::String => ctx.print(None, ": string", false),
            BuiltinTypeName::None => ctx.print(None, ": void", false),
            BuiltinTypeName::Inferred => {}
            BuiltinTypeName::Function => ctx.print(None, ": Function", false),
        }
    }

    fn emit_expression_type(&mut self, r#type: &ExpressionType, ctx: &mut EmitterVisitorContext) {
        if !self.state().print_types {
            return;
        }
        ctx.print(None, ": ", false);
        r#type.value.visit_expression(self, ctx);
        if let Some(params) = &r#type.type_params
            && !params.is_empty()
        {
            ctx.print(None, "<", false);
            for (i, param) in params.iter().enumerate() {
                if i > 0 {
                    ctx.print(None, ",", false);
                }
                param.visit_type(self, ctx);
            }
            ctx.print(None, ">", false);
        }
    }

    fn emit_array_type(&mut self, r#type: &ArrayType, ctx: &mut EmitterVisitorContext) {
        if !self.state().print_types {
            return;
        }
        ctx.print(None, ": ", false);
        r#type.of.visit_type(self, ctx);
        ctx.print(None, "[]", false);
    }

    fn emit_map_type(&mut self, r#type: &MapType, ctx: &mut EmitterVisitorContext) {
        if !self.state().print_types {
            return;
        }
        ctx.print(None, ": { [key: string]: ", false);
        if let Some(vt) = &r#type.value_type {
            vt.visit_type(self, ctx);
        } else {
            ctx.print(None, "any", false);
        }
        ctx.print(None, "}", false);
    }

    fn emit_transplanted_type(
        &mut self,
        _type: &TransplantedType,
        _ctx: &mut EmitterVisitorContext,
    ) {
        panic!("TransplantedType nodes are not supported");
    }
}

/// Concrete emitter implementing [`AbstractEmitter`] (ES2015+ syntax with configurable comment and
/// type emission).
#[derive(Debug, Clone)]
pub struct AbstractEmitterVisitor {
    state: AbstractEmitterState,
}

impl AbstractEmitterVisitor {
    pub const fn new(print_comments: bool, print_types: bool) -> Self {
        Self {
            state: AbstractEmitterState::new(print_comments, print_types),
        }
    }
}

impl AbstractEmitter for AbstractEmitterVisitor {
    fn state(&self) -> &AbstractEmitterState {
        &self.state
    }

    fn state_mut(&mut self) -> &mut AbstractEmitterState {
        &mut self.state
    }
}

impl StatementVisitor for AbstractEmitterVisitor {
    type Context = EmitterVisitorContext;
    type Result = ();

    fn visit_declare_var_stmt(&mut self, stmt: &DeclareVarStmt, ctx: &mut EmitterVisitorContext) {
        self.emit_declare_var_stmt(stmt, ctx);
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

impl ExpressionVisitor for AbstractEmitterVisitor {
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
        panic!("Cannot emit a WrappedNodeExpr directly in AbstractEmitterVisitor.");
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

impl TypeVisitor for AbstractEmitterVisitor {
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

// ============================================================================
// String / Identifier Escaping
// ============================================================================

/// Escapes `'`, `\`, `\n`, and `\r` for use inside single-quoted JavaScript string literals.
pub fn single_quote_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\'' => out.push_str("\\'"),
            '\\' => out.push_str("\\\\"),
            c => out.push(c),
        }
    }
    out
}

fn is_legal_identifier(s: &str) -> bool {
    let bytes = s.as_bytes();
    let Some((&first, rest)) = bytes.split_first() else {
        return false;
    };
    let valid_start = first.is_ascii_alphabetic() || first == b'$' || first == b'_';
    if !valid_start {
        return false;
    }
    rest.iter()
        .all(|&b| b.is_ascii_alphanumeric() || b == b'$' || b == b'_')
}

/// Escapes an identifier or string literal, matching Angular's `escapeIdentifier`.
pub fn escape_identifier(input: &str, always_quote: bool, escape_non_ascii: bool) -> String {
    let mut body = single_quote_escape(input);

    let requires_quotes = always_quote || !is_legal_identifier(&body);
    if !requires_quotes {
        return body;
    }

    if escape_non_ascii {
        let utf16: Vec<u16> = body.encode_utf16().collect();
        let mut escaped = String::with_capacity(body.len());
        for (idx, &code) in utf16.iter().enumerate() {
            if code == 0 {
                let next = utf16.get(idx + 1).copied();
                if matches!(next, Some(0x30..=0x39)) {
                    escaped.push_str("\\x00");
                } else {
                    escaped.push_str("\\0");
                }
            } else if code == 0x09 {
                escaped.push_str("\\t");
            } else if code == 0x0b {
                escaped.push_str("\\v");
            } else if code == 0x0c {
                escaped.push_str("\\f");
            } else if code == 0x08 {
                escaped.push_str("\\b");
            } else if code <= 0x001f || code >= 0x0080 {
                let _ = write!(escaped, "\\u{code:04X}");
            } else {
                escaped.push(code as u8 as char);
            }
        }
        body = escaped;
    }

    format!("'{body}'")
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::output::output_ast::{
        LiteralMapPropertyAssignment, LiteralMapSpreadAssignment, UnaryOperator, arrow_fn,
        leading_comment, literal, not, typeof_expr, variable, void_expr,
    };
    use crate::util::{ParseLocation, ParseSourceFile};

    fn emit_expr(expr: &Expression, print_comments: bool) -> String {
        let mut ctx = EmitterVisitorContext::create_root();
        let mut visitor = AbstractEmitterVisitor::new(print_comments, false);
        expr.visit_expression(&mut visitor, &mut ctx);
        ctx.to_source()
    }

    fn create_source_span(file: &Arc<ParseSourceFile>, idx: usize) -> ParseSourceSpan {
        let col = 2 * idx;
        let start = ParseLocation::new(Arc::clone(file), col, 0, col);
        let end = ParseLocation::new(Arc::clone(file), col + 2, 0, col + 2);
        ParseSourceSpan::new(start, end)
    }

    fn nb_segments_per_line(ctx: &EmitterVisitorContext) -> Vec<usize> {
        let sm = ctx.to_source_map_generator("o.ts", 0).to_json().unwrap();
        sm.mappings
            .split(';')
            .map(|l| l.matches(',').count() + 1)
            .collect()
    }

    #[test]
    fn escape_identifier_matches_angular_spec() {
        assert_eq!(escape_identifier("'", true, false), "'\\''");
        assert_eq!(escape_identifier("\\", true, false), "'\\\\'");
        assert_eq!(escape_identifier("\n", true, false), "'\\n'");
        assert_eq!(escape_identifier("\r", true, false), "'\\r'");
        assert_eq!(escape_identifier("==", false, false), "'=='");
        assert_eq!(escape_identifier("class", false, false), "class");
        assert_eq!(
            escape_identifier("Jos\u{00e9} & 😊", true, true),
            "'Jos\\u00E9 & \\uD83D\\uDE0A'"
        );
        assert_eq!(
            escape_identifier("\u{fffd}0\u{fffd}", true, true),
            "'\\uFFFD0\\uFFFD'"
        );
        assert_eq!(
            escape_identifier("a\tb\0c\x009", true, true),
            "'a\\tb\\0c\\x009'"
        );
        assert_eq!(escape_identifier("fooBar", false, true), "fooBar");
        assert_eq!(
            escape_identifier("foo-bar\u{00e9}", false, true),
            "'foo-bar\\u00E9'"
        );
    }

    #[test]
    fn literal_map_leading_comments_and_spread_entries() {
        let expr1 = Expression::LiteralMap(LiteralMapExpr::new(
            vec![
                LiteralMapEntry::Property(LiteralMapPropertyAssignment::with_comments(
                    "a",
                    literal(1),
                    false,
                    vec![leading_comment("comment", false, true)],
                )),
                LiteralMapEntry::property("b", literal(2), false),
            ],
            None,
            None,
        ));
        assert_eq!(emit_expr(&expr1, true), "{\n// comment\na: 1, b: 2}");
        assert_eq!(emit_expr(&expr1, false), "{a: 1, b: 2}");

        let expr2 = Expression::LiteralMap(LiteralMapExpr::new(
            vec![
                LiteralMapEntry::property("a", literal(1), false),
                LiteralMapEntry::Property(LiteralMapPropertyAssignment::with_comments(
                    "b",
                    literal(2),
                    false,
                    vec![leading_comment("comment", false, true)],
                )),
            ],
            None,
            None,
        ));
        assert_eq!(emit_expr(&expr2, true), "{a: 1,\n// comment\nb: 2}");

        let expr3 = Expression::LiteralMap(LiteralMapExpr::new(
            vec![
                LiteralMapEntry::Spread(LiteralMapSpreadAssignment::new(variable("rest"))),
                LiteralMapEntry::Property(LiteralMapPropertyAssignment::with_comments(
                    "a",
                    literal(1),
                    false,
                    vec![leading_comment("comment", false, true)],
                )),
            ],
            None,
            None,
        ));
        assert_eq!(emit_expr(&expr3, true), "{...rest,\n// comment\na: 1}");
    }

    #[test]
    fn parenthesized_expressions_match_angular_spec() {
        let a = || variable("a");
        let b = || variable("b");
        let f = || variable("f");
        let x = || variable("x");
        let paren = |e| Expression::Parenthesized(ParenthesizedExpr::new(e));

        assert_eq!(
            emit_expr(
                &paren(not(not(a().prop("b"))))
                    .prop("toString")
                    .call_fn(vec![]),
                false
            ),
            "(!!a.b).toString()"
        );
        assert_eq!(emit_expr(&paren(not(a())).prop("b"), false), "(!a).b");
        assert_eq!(
            emit_expr(&paren(not(a())).key(variable("k")), false),
            "(!a)[k]"
        );
        assert_eq!(emit_expr(&paren(not(f())).call_fn(vec![]), false), "(!f)()");
        assert_eq!(
            emit_expr(&paren(typeof_expr(a())).prop("length"), false),
            "(typeof a).length"
        );
        assert_eq!(
            emit_expr(&paren(void_expr(a())).prop("b"), false),
            "(void a).b"
        );
        assert_eq!(
            emit_expr(&paren(not(a())).power(literal(2)), false),
            "((!a) ** 2)"
        );
        assert_eq!(
            emit_expr(&paren(typeof_expr(a())).power(literal(2)), false),
            "((typeof a) ** 2)"
        );
        assert_eq!(
            emit_expr(&paren(literal(1)).prop("toString").call_fn(vec![]), false),
            "(1).toString()"
        );
        assert_eq!(
            emit_expr(&paren(arrow_fn(vec![], x())).prop("name"), false),
            "(() => x).name"
        );
        assert_eq!(
            emit_expr(&paren(arrow_fn(vec![], x())).or(b()), false),
            "((() => x) || b)"
        );
        assert_eq!(
            emit_expr(&paren(f().call_fn(vec![])).instantiate(vec![]), false),
            "new (f())()"
        );

        // No double parenthesization
        assert_eq!(emit_expr(&paren(a().or(b())).prop("c"), false), "(a || b).c");
        assert_eq!(
            emit_expr(&paren(a().conditional(b(), Some(x()))).prop("c"), false),
            "(a ? b : x).c"
        );
        assert_eq!(
            emit_expr(&paren(paren(not(a()))).prop("b"), false),
            "(!a).b"
        );

        let unary_minus = Expression::UnaryOperator(UnaryOperatorExpr::new(
            UnaryOperator::Minus,
            literal(1),
            None,
            None,
            true,
            Vec::new(),
            true,
        ));
        assert_eq!(
            emit_expr(&paren(unary_minus.clone()).prop("toString").call_fn(vec![]), false),
            "(-1).toString()"
        );
        assert_eq!(
            emit_expr(&unary_minus.prop("toString").call_fn(vec![]), false),
            "(-1).toString()"
        );
        assert_eq!(
            emit_expr(&paren(literal(-1)).prop("toString").call_fn(vec![]), false),
            "(-1).toString()"
        );

        // Elide redundant parentheses around `if` statement condition
        let mut ctx = EmitterVisitorContext::create_root();
        let mut visitor = AbstractEmitterVisitor::new(false, false);
        let stmt = Statement::If(IfStmt::new(
            paren(a().or(b())),
            vec![x().to_stmt()],
            Vec::new(),
            None,
            Vec::new(),
        ));
        stmt.visit_statement(&mut visitor, &mut ctx);
        assert_eq!(ctx.to_source(), "if (a || b) { x; }");
    }

    #[test]
    fn emitter_visitor_context_source_maps_and_coalescing() {
        let file_a = Arc::new(ParseSourceFile::new("a0a1a2a3a4a5a6a7a8a9", "a.js"));
        let file_b = Arc::new(ParseSourceFile::new("b0b1b2b3b4b5b6b7b8b9", "b.js"));

        let mut ctx = EmitterVisitorContext::create_root();
        let span = create_source_span(&file_a, 0);
        ctx.print(Some(&span), "fileA-0", false);
        ctx.print(None, "...", false);
        ctx.print(Some(&span), "fileA-0", false);
        ctx.print(Some(&create_source_span(&file_b, 0)), "fileB-0", false);

        let sm = ctx.to_source_map_generator("o.ts", 0).to_json().unwrap();
        assert_eq!(sm.sources, vec!["a.js", "b.js"]);
        assert_eq!(nb_segments_per_line(&ctx), vec![2]);
        assert_eq!(ctx.span_of(0, 0), Some(&span));
    }
}
