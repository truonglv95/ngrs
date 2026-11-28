//! Ultra-fast direct string emitters for ES2022+ Ivy JavaScript (`OutputAst` -> JS string) and
//! parallel `.d.ts` static Ivy declarations (`IvyDeclarationField` -> `.d.ts` string), bypassing
//! synthetic `tsrs_ast` node construction and `tsrs_printer` re-walks on the hot path.

use std::fmt::Write as _;

use indexmap::{IndexMap, IndexSet};
use ngrs_compiler::expression_parser::ast::format_js_number;
use ngrs_compiler::output::output_ast::{
    ArrowFunctionBody, ArrowFunctionExpr, BinaryOperator, BinaryOperatorExpr, BuiltinTypeName,
    CommaExpr, ConditionalExpr, DeclareFunctionStmt, DeclareVarStmt, DynamicImportExpr,
    DynamicImportUrl, Expression, ExpressionStmt, ExternalExpr, FunctionExpr, IfStmt,
    InstantiateExpr, InvokeFunctionExpr, LeadingComment, LiteralArrayExpr, LiteralMapEntry,
    LiteralMapExpr, LiteralValue, NotExpr, ParenthesizedExpr, ReadKeyExpr, ReadPropExpr,
    ReturnStmt, SpreadElementExpr, Statement, StmtModifier, Type, TypeofExpr, UnaryOperator,
    UnaryOperatorExpr, VoidExpr, WrappedNodeExpr,
};
use ngrs_compiler::render3::util::is_unsafe_object_key;
use rustc_hash::{FxHashMap, FxHashSet};
use tsrs_ast::{
    Kind, Node, SourceFile, get_source_file_of_node, is_class_declaration, is_identifier,
    is_literal_expression, is_literal_type_node, is_type_node, is_type_parameter_declaration,
    is_type_query_node, is_type_reference_node,
};
use tsrs_core::{CompilerOptions, P};
use tsrs_printer::{EmitContext, PrintHandlers, Printer, PrinterOptions, new_printer};

use crate::imports::{DefaultImportTracker, get_default_import_declaration};
use crate::translator::typescript_ast_factory::unwrap_node_from_wrapped;

use super::declaration::IvyDeclarationField;
use super::transform::{PreparedIvyTransform, collect_lexical_idents_in_wrapped};

const INDENT_STEP: &str = "    ";

#[inline]
fn write_indent(out: &mut String, indent: usize) {
    for _ in 0..indent {
        out.push_str(INDENT_STEP);
    }
}

/// Escapes `s` as a double-quoted JavaScript/TypeScript string literal, preserving non-ASCII BMP
/// characters (like `ɵ`) verbatim while escaping control chars, `U+FFFD` (`\uFFFD`), `U+2028` /
/// `U+2029`, and astral code points (`> U+FFFF`) as UTF-16 surrogate pairs (`\uXXXX\uYYYY`).
pub(crate) fn write_double_quoted_js_string(out: &mut String, s: &str) {
    out.push('"');
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000C}' => out.push_str("\\f"),
            '\0' => {
                if chars.peek().is_some_and(char::is_ascii_digit) {
                    out.push_str("\\u0000");
                } else {
                    out.push_str("\\0");
                }
            }
            '\u{FFFD}' => out.push_str("\\uFFFD"),
            c if (c as u32) < 0x20 || c == '\u{2028}' || c == '\u{2029}' => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c if c > '\u{FFFF}' => {
                let mut buf = [0u16; 2];
                for code_unit in c.encode_utf16(&mut buf) {
                    let _ = write!(out, "\\u{code_unit:04X}");
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Tracks generated namespace imports (`import * as i0 from "...";`) with exact collision avoidance
/// matching `ImportManagerConfig::force_namespace_imports()`.
struct FastNamespaceImports {
    used_i_tokens: FxHashSet<String>,
    next_index: usize,
    namespaces: IndexMap<String, String>,
    side_effects: IndexSet<String>,
}

impl FastNamespaceImports {
    fn from_used_i_tokens(used_i_tokens: FxHashSet<String>) -> Self {
        Self {
            used_i_tokens,
            next_index: 0,
            namespaces: IndexMap::new(),
            side_effects: IndexSet::new(),
        }
    }

    fn from_source_file(sf: P<SourceFile>) -> Self {
        let mut used = FxHashSet::default();
        collect_i_prefixed_tokens_ast(sf.as_node(), &mut used);
        Self::from_used_i_tokens(used)
    }

    fn add_side_effect(&mut self, module_specifier: &str) {
        self.side_effects.insert(module_specifier.to_owned());
    }

    fn get_or_insert_namespace(&mut self, module_specifier: &str) -> &str {
        if !self.namespaces.contains_key(module_specifier) {
            let idx = self.next_index;
            self.next_index += 1;
            let base = format!("i{idx}");
            let chosen = if !self.used_i_tokens.contains(&base) {
                self.used_i_tokens.insert(base.clone());
                base
            } else {
                let mut counter = 1usize;
                loop {
                    let candidate = format!("{base}_{counter}");
                    counter += 1;
                    if !self.used_i_tokens.contains(&candidate) {
                        self.used_i_tokens.insert(candidate.clone());
                        break candidate;
                    }
                }
            };
            self.namespaces.insert(module_specifier.to_owned(), chosen);
        }
        self.namespaces
            .get(module_specifier)
            .expect("inserted above")
            .as_str()
    }

    fn is_empty(&self) -> bool {
        self.namespaces.is_empty() && self.side_effects.is_empty()
    }

    fn render_imports_block(&self, out: &mut String) {
        for mod_spec in &self.side_effects {
            out.push_str("import ");
            write_double_quoted_js_string(out, mod_spec);
            out.push_str(";\n");
        }
        for (mod_spec, ns) in &self.namespaces {
            out.push_str("import * as ");
            out.push_str(ns);
            out.push_str(" from ");
            write_double_quoted_js_string(out, mod_spec);
            out.push_str(";\n");
        }
    }
}

fn collect_i_prefixed_tokens_ast(node: P<Node>, out: &mut FxHashSet<String>) {
    match node.kind() {
        Kind::Identifier
        | Kind::PrivateIdentifier
        | Kind::StringLiteral
        | Kind::NoSubstitutionTemplateLiteral => {
            let t = node.text();
            if t.starts_with('i') && t.len() <= 16 {
                out.insert(t.to_owned());
            }
        }
        _ => {}
    }
    node.for_each_child(&mut |child| {
        collect_i_prefixed_tokens_ast(child, out);
        false
    });
}

#[derive(Debug, Clone, Copy)]
struct ScannedClassSpan {
    open_brace: usize,
    close_brace: usize,
    after_line: usize,
}

struct ScannedTopLevelModule {
    import_insert_offset: usize,
    classes: FxHashMap<String, ScannedClassSpan>,
    used_i_tokens: FxHashSet<String>,
}

#[inline]
fn is_ident_start_byte(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b == b'$' || b >= 0x80
}

#[inline]
fn is_ident_continue_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$' || b >= 0x80
}

/// Scans top-level `import` statements and top-level `class <Name> { ... }` declarations in a JS or
/// `.d.ts` module string. Bails out (`None`) on ambient `namespace`/`module` blocks, duplicate
/// top-level class names, or ambiguous regex literals containing braces/quotes.
#[allow(clippy::too_many_lines)]
fn scan_top_level_module(text: &str, check_js_regex_safety: bool) -> Option<ScannedTopLevelModule> {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut brace_depth = 0usize;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut tpl_brace_stack: Vec<usize> = Vec::new();
    let mut at_stmt_start = true;
    let mut import_insert_offset = 0usize;
    let mut classes: FxHashMap<String, ScannedClassSpan> = FxHashMap::default();
    let mut used_i_tokens: FxHashSet<String> = FxHashSet::default();

    // Pending class header state when scanning `[export] [declare] [default] [abstract] class Foo ... {`
    let mut pending_class_name: Option<String> = None;
    let mut class_header_angle_depth = 0usize;
    let mut seen_class_kw = false;

    while i < len {
        let b = bytes[i];

        // Whitespace
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }

        // Comments (or JS slash check)
        if b == b'/' {
            if i + 1 < len && bytes[i + 1] == b'/' {
                i += 2;
                while i < len && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            if i + 1 < len && bytes[i + 1] == b'*' {
                i += 2;
                while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                i = (i + 2).min(len);
                continue;
            }
            if check_js_regex_safety {
                // Check if there is a closing `/` on the same line whose body contains braces or quotes.
                let line_end = bytes[i + 1..]
                    .iter()
                    .position(|&c| c == b'\n')
                    .map_or(len, |rel| i + 1 + rel);
                let rest_line = &bytes[i + 1..line_end];
                if rest_line.contains(&b'/')
                    && rest_line
                        .iter()
                        .any(|&c| matches!(c, b'{' | b'}' | b'\'' | b'"' | b'`'))
                {
                    return None;
                }
            }
            at_stmt_start = false;
            i += 1;
            continue;
        }

        // Single or double quoted string literal
        if b == b'\'' || b == b'"' {
            let quote = b;
            let content_start = i + 1;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(len);
                    continue;
                }
                if bytes[i] == quote {
                    break;
                }
                i += 1;
            }
            let content_end = i.min(len);
            if content_end > content_start
                && bytes[content_start] == b'i'
                && (content_end - content_start) <= 16
            {
                used_i_tokens.insert(text[content_start..content_end].to_owned());
            }
            i = (i + 1).min(len);
            at_stmt_start = false;
            continue;
        }

        // Template literal `` `...` ``
        if b == b'`' {
            i += 1;
            while i < len {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(len);
                    continue;
                }
                if bytes[i] == b'`' {
                    i += 1;
                    break;
                }
                if bytes[i] == b'$' && i + 1 < len && bytes[i + 1] == b'{' {
                    tpl_brace_stack.push(brace_depth);
                    brace_depth += 1;
                    i += 2;
                    break;
                }
                i += 1;
            }
            at_stmt_start = false;
            continue;
        }

        // Resume template literal when closing `${ ... }`
        if b == b'}' && tpl_brace_stack.last().copied() == Some(brace_depth.saturating_sub(1)) {
            tpl_brace_stack.pop();
            brace_depth -= 1;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(len);
                    continue;
                }
                if bytes[i] == b'`' {
                    i += 1;
                    break;
                }
                if bytes[i] == b'$' && i + 1 < len && bytes[i + 1] == b'{' {
                    tpl_brace_stack.push(brace_depth);
                    brace_depth += 1;
                    i += 2;
                    break;
                }
                i += 1;
            }
            continue;
        }

        if pending_class_name.is_some() && brace_depth == 0 && paren_depth == 0 && bracket_depth == 0
        {
            if b == b'<' {
                class_header_angle_depth += 1;
                i += 1;
                continue;
            }
            if b == b'>' && class_header_angle_depth > 0 {
                // Guard against `=>` inside type parameter default/constraint
                if i == 0 || bytes[i - 1] != b'=' {
                    class_header_angle_depth -= 1;
                }
                i += 1;
                continue;
            }
        }

        match b {
            b'(' => {
                paren_depth += 1;
                at_stmt_start = false;
                i += 1;
                continue;
            }
            b')' => {
                paren_depth = paren_depth.saturating_sub(1);
                at_stmt_start = false;
                i += 1;
                continue;
            }
            b'[' => {
                bracket_depth += 1;
                at_stmt_start = false;
                i += 1;
                continue;
            }
            b']' => {
                bracket_depth = bracket_depth.saturating_sub(1);
                at_stmt_start = false;
                i += 1;
                continue;
            }
            b'{' => {
                if brace_depth == 0
                    && paren_depth == 0
                    && bracket_depth == 0
                    && class_header_angle_depth == 0
                    && let Some(cls_name) = pending_class_name.take()
                {
                    seen_class_kw = false;
                    let open_brace = i;
                    brace_depth = 1;
                    i += 1;
                    // Advance until matching top-level `}` of this class body, reusing main loop!
                    // Store open_brace temporarily via a marker entry; finalize when brace_depth -> 0.
                    if classes.contains_key(&cls_name) {
                        return None;
                    }
                    classes.insert(
                        cls_name.clone(),
                        ScannedClassSpan {
                            open_brace,
                            close_brace: usize::MAX,
                            after_line: usize::MAX,
                        },
                    );
                    // Track active class name until brace_depth returns to 0
                    pending_class_name = Some(cls_name);
                    continue;
                }
                if pending_class_name.is_some() && brace_depth == 0 {
                    // `{` inside generic constraint like `class Foo<T extends { a: number }>` — bail out cleanly!
                    return None;
                }
                brace_depth += 1;
                at_stmt_start = false;
                i += 1;
                continue;
            }
            b'}' => {
                brace_depth = brace_depth.saturating_sub(1);
                let close_pos = i;
                i += 1;
                if brace_depth == 0 {
                    if let Some(active_cls) = pending_class_name.take()
                        && let Some(span) = classes.get_mut(&active_cls)
                        && span.close_brace == usize::MAX
                    {
                        span.close_brace = close_pos;
                        let mut after = i;
                        if after < len && bytes[after] == b';' {
                            after += 1;
                        }
                        if after < len && bytes[after] == b'\r' {
                            after += 1;
                        }
                        if after < len && bytes[after] == b'\n' {
                            after += 1;
                        }
                        span.after_line = after;
                    }
                    seen_class_kw = false;
                    at_stmt_start = true;
                }
                continue;
            }
            b';' => {
                i += 1;
                if brace_depth == 0 && paren_depth == 0 && bracket_depth == 0 {
                    pending_class_name = None;
                    seen_class_kw = false;
                    class_header_angle_depth = 0;
                    at_stmt_start = true;
                }
                continue;
            }
            _ => {}
        }

        if is_ident_start_byte(b) {
            let start = i;
            i += 1;
            while i < len && is_ident_continue_byte(bytes[i]) {
                i += 1;
            }
            let ident = &text[start..i];
            if ident.starts_with('i') && ident.len() <= 16 {
                used_i_tokens.insert(ident.to_owned());
            }

            if brace_depth == 0 && paren_depth == 0 && bracket_depth == 0 {
                if seen_class_kw && pending_class_name.is_none() {
                    pending_class_name = Some(ident.to_owned());
                    seen_class_kw = false;
                    at_stmt_start = false;
                    continue;
                }

                if at_stmt_start {
                    match ident {
                        "import" => {
                            // Check next non-whitespace byte: `import(...)` or `import.meta` is an expression, not an ImportDeclaration.
                            let mut peek = i;
                            while peek < len && bytes[peek].is_ascii_whitespace() {
                                peek += 1;
                            }
                            if peek < len && bytes[peek] != b'(' && bytes[peek] != b'.' {
                                // Scan forward to the terminating `;` at depth 0.
                                let mut imp_brace = 0usize;
                                let mut imp_paren = 0usize;
                                while i < len {
                                    let cb = bytes[i];
                                    if cb == b'\'' || cb == b'"' {
                                        let q = cb;
                                        let cs = i + 1;
                                        i += 1;
                                        while i < len {
                                            if bytes[i] == b'\\' {
                                                i = (i + 2).min(len);
                                                continue;
                                            }
                                            if bytes[i] == q {
                                                break;
                                            }
                                            i += 1;
                                        }
                                        let ce = i.min(len);
                                        if ce > cs && bytes[cs] == b'i' && (ce - cs) <= 16 {
                                            used_i_tokens.insert(text[cs..ce].to_owned());
                                        }
                                        i = (i + 1).min(len);
                                        continue;
                                    }
                                    if cb == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
                                        i += 2;
                                        while i < len && bytes[i] != b'\n' {
                                            i += 1;
                                        }
                                        continue;
                                    }
                                    if cb == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                                        i += 2;
                                        while i + 1 < len
                                            && !(bytes[i] == b'*' && bytes[i + 1] == b'/')
                                        {
                                            i += 1;
                                        }
                                        i = (i + 2).min(len);
                                        continue;
                                    }
                                    if is_ident_start_byte(cb) {
                                        let s = i;
                                        i += 1;
                                        while i < len && is_ident_continue_byte(bytes[i]) {
                                            i += 1;
                                        }
                                        let id_tok = &text[s..i];
                                        if id_tok.starts_with('i') && id_tok.len() <= 16 {
                                            used_i_tokens.insert(id_tok.to_owned());
                                        }
                                        continue;
                                    }
                                    match cb {
                                        b'{' => imp_brace += 1,
                                        b'}' => imp_brace = imp_brace.saturating_sub(1),
                                        b'(' => imp_paren += 1,
                                        b')' => imp_paren = imp_paren.saturating_sub(1),
                                        b';' if imp_brace == 0 && imp_paren == 0 => {
                                            i += 1;
                                            let mut end_off = i;
                                            if end_off < len && bytes[end_off] == b'\r' {
                                                end_off += 1;
                                            }
                                            if end_off < len && bytes[end_off] == b'\n' {
                                                end_off += 1;
                                            }
                                            import_insert_offset = end_off;
                                            at_stmt_start = true;
                                            break;
                                        }
                                        _ => {}
                                    }
                                    i += 1;
                                }
                                continue;
                            }
                            at_stmt_start = false;
                        }
                        "export" | "declare" | "default" | "abstract" => {
                            // Keep `at_stmt_start = true` so `export declare abstract class Foo` or `export namespace` is recognized!
                        }
                        "namespace" | "module" => {
                            return None;
                        }
                        "class" => {
                            seen_class_kw = true;
                            class_header_angle_depth = 0;
                            at_stmt_start = false;
                        }
                        _ => {
                            at_stmt_start = false;
                        }
                    }
                }
            }
            continue;
        }

        at_stmt_start = false;
        i += 1;
    }

    if brace_depth != 0 || classes.values().any(|s| s.close_brace == usize::MAX) {
        return None;
    }

    Some(ScannedTopLevelModule {
        import_insert_offset,
        classes,
        used_i_tokens,
    })
}

// ============================================================================
// Wave 1A: Direct `.d.ts` String Splicer
// ============================================================================

fn format_dts_wrapped_ident(id: P<Node>, imports: &mut FastNamespaceImports, out: &mut String) -> Option<()> {
    if !is_identifier(id) {
        return None;
    }
    if id.parent().is_none() {
        out.push_str(id.text());
        return Some(());
    }
    let lookup = crate::reflection::typescript::try_bound_direct_import_lookup(id, false)?;
    if let Some(imp) = lookup {
        let ns = imports.get_or_insert_namespace(&imp.from);
        out.push_str(ns);
        out.push('.');
        out.push_str(&imp.name);
    } else {
        out.push_str(id.text());
    }
    Some(())
}

fn format_dts_wrapped_type_node(
    node: P<Node>,
    imports: &mut FastNamespaceImports,
    out: &mut String,
) -> Option<()> {
    if is_type_reference_node(node) {
        let tr = node.as_type_reference_node();
        format_dts_wrapped_ident(tr.type_name(), imports, out)?;
        if let Some(args) = tr.type_arguments()
            && !args.nodes().is_empty()
        {
            out.push('<');
            for (idx, &arg) in args.nodes().iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                format_dts_wrapped_type_node(arg, imports, out)?;
            }
            out.push('>');
        }
        return Some(());
    }
    if is_type_query_node(node) {
        let tq = node.as_type_query_node();
        out.push_str("typeof ");
        format_dts_wrapped_ident(tq.expr_name(), imports, out)?;
        if let Some(args) = tq.type_arguments()
            && !args.nodes().is_empty()
        {
            out.push('<');
            for (idx, &arg) in args.nodes().iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                format_dts_wrapped_type_node(arg, imports, out)?;
            }
            out.push('>');
        }
        return Some(());
    }
    if is_literal_type_node(node) {
        let lit = node.as_literal_type_node().literal();
        match lit.kind() {
            Kind::NullKeyword => out.push_str("null"),
            Kind::TrueKeyword => out.push_str("true"),
            Kind::FalseKeyword => out.push_str("false"),
            Kind::StringLiteral => write_double_quoted_js_string(out, lit.text()),
            Kind::NumericLiteral | Kind::BigIntLiteral => out.push_str(lit.text()),
            _ => return None,
        }
        return Some(());
    }
    let kw = match node.kind() {
        Kind::AnyKeyword => "any",
        Kind::UnknownKeyword => "unknown",
        Kind::StringKeyword => "string",
        Kind::NumberKeyword => "number",
        Kind::BooleanKeyword => "boolean",
        Kind::NeverKeyword => "never",
        Kind::VoidKeyword => "void",
        Kind::UndefinedKeyword => "undefined",
        Kind::NullKeyword => "null",
        Kind::ObjectKeyword => "object",
        _ => return None,
    };
    out.push_str(kw);
    Some(())
}

fn format_dts_type_expr(
    expr: &Expression,
    imports: &mut FastNamespaceImports,
    out: &mut String,
) -> Option<()> {
    match expr {
        Expression::Fixup(f) => format_dts_type_expr(&f.resolved(), imports, out),
        Expression::ReadVar(rv) => {
            if rv.name.is_empty() {
                return None;
            }
            out.push_str("typeof ");
            out.push_str(&rv.name);
            Some(())
        }
        Expression::Literal(lit) => {
            match &lit.value {
                LiteralValue::Null => out.push_str("null"),
                LiteralValue::Undefined => out.push_str("undefined"),
                LiteralValue::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
                LiteralValue::Int(i) => {
                    let _ = write!(out, "{i}");
                }
                LiteralValue::Number(n) => {
                    if *n < 0.0 || (*n == 0.0 && n.is_sign_negative()) {
                        out.push('-');
                        out.push_str(&format_js_number(n.abs()));
                    } else {
                        out.push_str(&format_js_number(*n));
                    }
                }
                LiteralValue::String(s) => write_double_quoted_js_string(out, s),
            }
            Some(())
        }
        Expression::External(ext) => {
            let (Some(mod_name), Some(sym_name)) = (&ext.value.module_name, &ext.value.name) else {
                return None;
            };
            let ns = imports.get_or_insert_namespace(mod_name);
            out.push_str(ns);
            out.push('.');
            out.push_str(sym_name);
            if let Some(params) = ext.type_params.as_deref().filter(|p| !p.is_empty()) {
                out.push('<');
                for (idx, param) in params.iter().enumerate() {
                    if idx > 0 {
                        out.push_str(", ");
                    }
                    format_dts_type(param, imports, out)?;
                }
                out.push('>');
            }
            Some(())
        }
        Expression::LiteralArray(arr) => {
            out.push('[');
            for (idx, elem) in arr.entries.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                format_dts_type_expr(elem, imports, out)?;
            }
            out.push(']');
            Some(())
        }
        Expression::LiteralMap(map) => {
            if map.entries.is_empty() {
                out.push_str("{}");
                return Some(());
            }
            out.push_str("{ ");
            for (idx, entry) in map.entries.iter().enumerate() {
                if idx > 0 {
                    out.push(' ');
                }
                let LiteralMapEntry::Property(prop) = entry else {
                    return None;
                };
                if prop.quoted {
                    write_double_quoted_js_string(out, &prop.key);
                } else {
                    out.push_str(&prop.key);
                }
                out.push_str(": ");
                format_dts_type_expr(&prop.value, imports, out)?;
                out.push(';');
            }
            out.push_str(" }");
            Some(())
        }
        Expression::Typeof(t) => {
            out.push_str("typeof ");
            let mut inner = String::new();
            format_dts_type_expr(&t.expr, imports, &mut inner)?;
            if inner.starts_with("typeof ") || inner.contains('<') || inner.contains('[') {
                return None;
            }
            out.push_str(&inner);
            Some(())
        }
        Expression::SpreadElement(s) => {
            out.push_str("...");
            format_dts_type_expr(&s.expression, imports, out)
        }
        Expression::WrappedNode(w) => {
            let node = unwrap_node_from_wrapped(&w.node)?;
            if is_identifier(node) {
                format_dts_wrapped_ident(node, imports, out)
            } else if is_type_node(node) {
                format_dts_wrapped_type_node(node, imports, out)
            } else if is_literal_expression(node) {
                match node.kind() {
                    Kind::StringLiteral => {
                        write_double_quoted_js_string(out, node.text());
                        Some(())
                    }
                    Kind::NumericLiteral | Kind::BigIntLiteral => {
                        out.push_str(node.text());
                        Some(())
                    }
                    _ => None,
                }
            } else if is_type_parameter_declaration(node) {
                out.push_str(node.name()?.text());
                Some(())
            } else {
                None
            }
        }
        _ => None,
    }
}

fn format_dts_type(ty: &Type, imports: &mut FastNamespaceImports, out: &mut String) -> Option<()> {
    match ty {
        Type::Builtin(b) => {
            let s = match b.name {
                BuiltinTypeName::Bool => "boolean",
                BuiltinTypeName::Dynamic => "any",
                BuiltinTypeName::Int | BuiltinTypeName::Number => "number",
                BuiltinTypeName::String => "string",
                BuiltinTypeName::None => "never",
                BuiltinTypeName::Function => "Function",
                BuiltinTypeName::Inferred => return None,
            };
            out.push_str(s);
            Some(())
        }
        Type::Array(a) => {
            format_dts_type(&a.of, imports, out)?;
            out.push_str("[]");
            Some(())
        }
        Type::Map(m) => {
            out.push_str("{ [key: string]: ");
            match &m.value_type {
                Some(vt) => format_dts_type(vt, imports, out)?,
                None => out.push_str("unknown"),
            }
            out.push_str("; }");
            Some(())
        }
        Type::Expression(e) => {
            format_dts_type_expr(&e.value, imports, out)?;
            if let Some(params) = e.type_params.as_deref().filter(|p| !p.is_empty()) {
                out.push('<');
                for (idx, param) in params.iter().enumerate() {
                    if idx > 0 {
                        out.push_str(", ");
                    }
                    format_dts_type(param, imports, out)?;
                }
                out.push('>');
            }
            Some(())
        }
        Type::Transplanted(_) => None,
    }
}

/// Directly formats `fields_by_class` (`static ɵfac`, `static ɵcmp`, `static ɵdir`, `static ɵpipe`,
/// `static ɵmod`, `static ɵprov`) and `import * as i0 from "...";` into `raw_dts_text` without
/// `parse_source_file`, `NodeFactory`, or `print_source_file`. Returns `None` on complex `.d.ts`
/// structures (`namespace` / `module` blocks) so callers fall back to the AST pipeline.
pub fn try_splice_parallel_dts_text(
    raw_dts_text: &str,
    fields_by_class: &[(String, Vec<IvyDeclarationField>)],
) -> Option<String> {
    if fields_by_class.is_empty() {
        return Some(raw_dts_text.to_owned());
    }
    let scanned = scan_top_level_module(raw_dts_text, false)?;
    for (cls_name, _) in fields_by_class {
        if !scanned.classes.contains_key(cls_name.as_str()) {
            return None;
        }
    }

    let mut imports = FastNamespaceImports::from_used_i_tokens(scanned.used_i_tokens);
    let mut class_patches: Vec<(ScannedClassSpan, String)> =
        Vec::with_capacity(fields_by_class.len());

    for (cls_name, fields) in fields_by_class {
        if fields.is_empty() {
            continue;
        }
        let span = scanned.classes[cls_name.as_str()];
        let mut rendered = String::with_capacity(fields.len() * 192);
        for decl in fields {
            rendered.push_str(INDENT_STEP);
            rendered.push_str("static ");
            if is_unsafe_object_key(&decl.name) {
                write_double_quoted_js_string(&mut rendered, &decl.name);
            } else {
                rendered.push_str(&decl.name);
            }
            rendered.push_str(": ");
            format_dts_type(&decl.type_, &mut imports, &mut rendered)?;
            rendered.push_str(";\n");
        }
        class_patches.push((span, rendered));
    }

    class_patches.sort_by_key(|(s, _)| s.close_brace);

    let mut imports_text = String::new();
    imports.render_imports_block(&mut imports_text);

    let extra_cap: usize =
        imports_text.len() + class_patches.iter().map(|(_, t)| t.len() + 2).sum::<usize>();
    let mut out = String::with_capacity(raw_dts_text.len() + extra_cap);

    let mut cursor = 0usize;
    let imp_off = scanned.import_insert_offset;
    if !imports_text.is_empty() {
        out.push_str(&raw_dts_text[cursor..imp_off]);
        out.push_str(&imports_text);
        cursor = imp_off;
    }

    for (span, fields_str) in class_patches {
        let interior = &raw_dts_text[span.open_brace + 1..span.close_brace];
        if interior.trim().is_empty() && !interior.contains('\n') {
            // Empty single-line class `export declare class Foo {}` -> expand braces across lines.
            out.push_str(&raw_dts_text[cursor..span.open_brace + 1]);
            out.push('\n');
            out.push_str(&fields_str);
            out.push('}');
            cursor = span.close_brace + 1;
        } else {
            out.push_str(&raw_dts_text[cursor..span.close_brace]);
            if !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(&fields_str);
            cursor = span.close_brace;
        }
    }

    if cursor < raw_dts_text.len() {
        out.push_str(&raw_dts_text[cursor..]);
    }

    Some(out)
}

// ============================================================================
// Wave 1B: Direct `OutputAst` -> ES2022+ JavaScript String Emitter & Splicer
// ============================================================================

fn expr_contains_unsupported_direct_js(expr: &Expression) -> bool {
    match expr {
        Expression::Localized(_) | Expression::TaggedTemplateLiteral(_) => true,
        Expression::TemplateLiteral(t) => {
            t.elements.iter().any(|e| e.text != e.raw_text)
                || t.expressions.iter().any(expr_contains_unsupported_direct_js)
        }
        Expression::Fixup(f) => expr_contains_unsupported_direct_js(&f.resolved()),
        Expression::Literal(_)
        | Expression::ReadVar(_)
        | Expression::External(_)
        | Expression::RegularExpressionLiteral(_)
        | Expression::TemplateLiteralElement(_)
        | Expression::WrappedNode(_) => false,
        Expression::LiteralArray(a) => a.entries.iter().any(expr_contains_unsupported_direct_js),
        Expression::LiteralMap(m) => m.entries.iter().any(|e| match e {
            LiteralMapEntry::Property(p) => expr_contains_unsupported_direct_js(&p.value),
            LiteralMapEntry::Spread(s) => expr_contains_unsupported_direct_js(&s.expression),
        }),
        Expression::InvokeFunction(c) => {
            expr_contains_unsupported_direct_js(&c.fn_expr)
                || c.args.iter().any(expr_contains_unsupported_direct_js)
        }
        Expression::Instantiate(i) => {
            expr_contains_unsupported_direct_js(&i.class_expr)
                || i.args.iter().any(expr_contains_unsupported_direct_js)
        }
        Expression::Function(f) => f.statements.iter().any(stmt_contains_unsupported_direct_js),
        Expression::ArrowFunction(f) => match &f.body {
            ArrowFunctionBody::Expr(e) => expr_contains_unsupported_direct_js(e),
            ArrowFunctionBody::Statements(stmts) => {
                stmts.iter().any(stmt_contains_unsupported_direct_js)
            }
        },
        Expression::ReadProp(p) => expr_contains_unsupported_direct_js(&p.receiver),
        Expression::ReadKey(k) => {
            expr_contains_unsupported_direct_js(&k.receiver)
                || expr_contains_unsupported_direct_js(&k.index)
        }
        Expression::WriteVar(w) => expr_contains_unsupported_direct_js(&w.value),
        Expression::WriteProp(w) => {
            expr_contains_unsupported_direct_js(&w.receiver)
                || expr_contains_unsupported_direct_js(&w.value)
        }
        Expression::WriteKey(w) => {
            expr_contains_unsupported_direct_js(&w.receiver)
                || expr_contains_unsupported_direct_js(&w.index)
                || expr_contains_unsupported_direct_js(&w.value)
        }
        Expression::Conditional(c) => {
            expr_contains_unsupported_direct_js(&c.condition)
                || expr_contains_unsupported_direct_js(&c.true_case)
                || c.false_case
                    .as_deref()
                    .is_some_and(expr_contains_unsupported_direct_js)
        }
        Expression::BinaryOperator(b) => {
            expr_contains_unsupported_direct_js(&b.lhs)
                || expr_contains_unsupported_direct_js(&b.rhs)
        }
        Expression::UnaryOperator(u) => expr_contains_unsupported_direct_js(&u.expr),
        Expression::Not(n) => expr_contains_unsupported_direct_js(&n.condition),
        Expression::Parenthesized(p) => expr_contains_unsupported_direct_js(&p.expr),
        Expression::Typeof(t) => expr_contains_unsupported_direct_js(&t.expr),
        Expression::Void(v) => expr_contains_unsupported_direct_js(&v.expr),
        Expression::SpreadElement(s) => expr_contains_unsupported_direct_js(&s.expression),
        Expression::Comma(c) => c.parts.iter().any(expr_contains_unsupported_direct_js),
        Expression::DynamicImport(d) => match &d.url {
            DynamicImportUrl::String(_) => false,
            DynamicImportUrl::Expr(e) => expr_contains_unsupported_direct_js(e),
        },
    }
}

fn stmt_contains_unsupported_direct_js(stmt: &Statement) -> bool {
    match stmt {
        Statement::DeclareVar(d) => d
            .value
            .as_ref()
            .is_some_and(expr_contains_unsupported_direct_js),
        Statement::DeclareFunction(f) => {
            f.statements.iter().any(stmt_contains_unsupported_direct_js)
        }
        Statement::Expression(e) => expr_contains_unsupported_direct_js(&e.expr),
        Statement::Return(r) => expr_contains_unsupported_direct_js(&r.value),
        Statement::If(i) => {
            expr_contains_unsupported_direct_js(&i.condition)
                || i.true_case.iter().any(stmt_contains_unsupported_direct_js)
                || i.false_case.iter().any(stmt_contains_unsupported_direct_js)
        }
    }
}

#[inline]
fn binary_op_precedence(op: BinaryOperator) -> u8 {
    match op {
        BinaryOperator::Assign
        | BinaryOperator::AdditionAssignment
        | BinaryOperator::SubtractionAssignment
        | BinaryOperator::MultiplicationAssignment
        | BinaryOperator::DivisionAssignment
        | BinaryOperator::RemainderAssignment
        | BinaryOperator::ExponentiationAssignment
        | BinaryOperator::AndAssignment
        | BinaryOperator::OrAssignment
        | BinaryOperator::NullishCoalesceAssignment => 2,
        BinaryOperator::Or | BinaryOperator::NullishCoalesce => 4,
        BinaryOperator::And => 5,
        BinaryOperator::BitwiseOr => 6,
        BinaryOperator::BitwiseAnd => 8,
        BinaryOperator::Equals
        | BinaryOperator::NotEquals
        | BinaryOperator::Identical
        | BinaryOperator::NotIdentical => 9,
        BinaryOperator::Lower
        | BinaryOperator::LowerEquals
        | BinaryOperator::Bigger
        | BinaryOperator::BiggerEquals
        | BinaryOperator::In
        | BinaryOperator::InstanceOf => 10,
        BinaryOperator::Plus | BinaryOperator::Minus => 12,
        BinaryOperator::Multiply | BinaryOperator::Divide | BinaryOperator::Modulo => 13,
        BinaryOperator::Exponentiation => 14,
    }
}

fn expr_js_precedence(expr: &Expression, is_stmt_root: bool) -> u8 {
    match expr {
        Expression::Fixup(f) => expr_js_precedence(&f.resolved(), is_stmt_root),
        Expression::Parenthesized(_) => 20,
        Expression::ReadVar(_)
        | Expression::External(_)
        | Expression::LiteralArray(_)
        | Expression::LiteralMap(_)
        | Expression::RegularExpressionLiteral(_)
        | Expression::TemplateLiteral(_)
        | Expression::TemplateLiteralElement(_)
        | Expression::DynamicImport(_) => 19,
        Expression::Literal(l) => match &l.value {
            LiteralValue::Int(i) if *i < 0 => 15,
            LiteralValue::Number(n) if *n < 0.0 || (*n == 0.0 && n.is_sign_negative()) => 15,
            _ => 19,
        },
        Expression::WrappedNode(w) => {
            if let Some(n) = unwrap_node_from_wrapped(&w.node)
                && (is_identifier(n)
                    || matches!(
                        n.kind(),
                        Kind::ArrayLiteralExpression
                            | Kind::ObjectLiteralExpression
                            | Kind::StringLiteral
                            | Kind::NumericLiteral
                            | Kind::TrueKeyword
                            | Kind::FalseKeyword
                            | Kind::NullKeyword
                    ))
            {
                19
            } else {
                // Conservatively parenthesize arbitrary user AST expressions when used inside higher-precedence operators.
                1
            }
        }
        Expression::ReadProp(_) | Expression::ReadKey(_) | Expression::InvokeFunction(_) => 18,
        Expression::Instantiate(_) => 17,
        Expression::UnaryOperator(u) => {
            if u.parens {
                20
            } else if u.is_prefix {
                15
            } else {
                16
            }
        }
        Expression::Not(_) | Expression::Typeof(_) | Expression::Void(_) => 15,
        Expression::BinaryOperator(b) => binary_op_precedence(b.operator),
        Expression::Conditional(_) => 3,
        Expression::ArrowFunction(_) => 2,
        Expression::Function(_) => 19,
        Expression::WriteVar(_) | Expression::WriteProp(_) | Expression::WriteKey(_) => {
            if is_stmt_root { 2 } else { 20 }
        }
        Expression::Comma(c) => {
            if !is_stmt_root && c.parts.len() > 1 {
                20
            } else {
                1
            }
        }
        Expression::SpreadElement(_) | Expression::Localized(_) | Expression::TaggedTemplateLiteral(_) => 1,
    }
}

struct DirectJsEmitter<'a> {
    orig_sf: P<SourceFile>,
    ts_options: P<CompilerOptions>,
    emit_ctx: P<EmitContext>,
    imports: FastNamespaceImports,
    used_default_imports: Vec<P<Node>>,
    wrapped_ident_names: FxHashSet<String>,
    lazy_printer: Option<Printer>,
    _marker: std::marker::PhantomData<&'a ()>,
}

impl DirectJsEmitter<'_> {
    fn new(
        orig_sf: P<SourceFile>,
        ts_options: P<CompilerOptions>,
        emit_ctx: P<EmitContext>,
        imports: FastNamespaceImports,
    ) -> Self {
        Self {
            orig_sf,
            ts_options,
            emit_ctx,
            imports,
            used_default_imports: Vec::new(),
            wrapped_ident_names: FxHashSet::default(),
            lazy_printer: None,
            _marker: std::marker::PhantomData,
        }
    }

    fn emit_leading_comments(
        out: &mut String,
        comments: &[LeadingComment],
        indent: usize,
        is_stmt: bool,
    ) {
        for c in comments {
            let rendered = c.to_string();
            if c.multiline {
                out.push_str("/*");
                out.push_str(&rendered);
                out.push_str("*/");
                if c.trailing_newline {
                    out.push('\n');
                    write_indent(out, indent);
                } else {
                    out.push(' ');
                }
            } else {
                for line in rendered.split('\n') {
                    out.push_str("//");
                    out.push_str(line);
                    out.push('\n');
                    write_indent(out, indent);
                }
            }
        }
        let _ = is_stmt;
    }

    fn emit_stmt(&mut self, stmt: &Statement, indent: usize, out: &mut String) {
        match stmt {
            Statement::DeclareVar(dv) => self.emit_declare_var(dv, indent, out),
            Statement::DeclareFunction(df) => self.emit_declare_fn(df, indent, out),
            Statement::Expression(es) => self.emit_expr_stmt(es, indent, out),
            Statement::Return(rs) => self.emit_return_stmt(rs, indent, out),
            Statement::If(ifs) => self.emit_if_stmt(ifs, indent, out),
        }
    }

    fn emit_declare_var(&mut self, stmt: &DeclareVarStmt, indent: usize, out: &mut String) {
        write_indent(out, indent);
        Self::emit_leading_comments(out, &stmt.leading_comments, indent, true);
        if stmt.has_modifier(StmtModifier::Final) {
            out.push_str("const ");
        } else {
            out.push_str("let ");
        }
        out.push_str(&stmt.name);
        if let Some(val) = &stmt.value {
            out.push_str(" = ");
            self.emit_expr(val, false, indent, out);
        }
        out.push_str(";\n");
    }

    fn emit_declare_fn(&mut self, stmt: &DeclareFunctionStmt, indent: usize, out: &mut String) {
        write_indent(out, indent);
        Self::emit_leading_comments(out, &stmt.leading_comments, indent, true);
        out.push_str("function ");
        out.push_str(&stmt.name);
        out.push('(');
        for (i, p) in stmt.params.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            out.push_str(&p.name);
        }
        out.push_str(") ");
        if stmt.statements.is_empty() {
            out.push_str("{}\n");
        } else {
            out.push_str("{\n");
            for s in &stmt.statements {
                self.emit_stmt(s, indent + 1, out);
            }
            write_indent(out, indent);
            out.push_str("}\n");
        }
    }

    fn emit_expr_stmt(&mut self, stmt: &ExpressionStmt, indent: usize, out: &mut String) {
        write_indent(out, indent);
        Self::emit_leading_comments(out, &stmt.leading_comments, indent, true);
        let needs_stmt_parens = starts_with_ambiguous_stmt_token(&stmt.expr);
        if needs_stmt_parens {
            out.push('(');
        }
        self.emit_expr(&stmt.expr, !needs_stmt_parens, indent, out);
        if needs_stmt_parens {
            out.push(')');
        }
        out.push_str(";\n");
    }

    fn emit_return_stmt(&mut self, stmt: &ReturnStmt, indent: usize, out: &mut String) {
        write_indent(out, indent);
        Self::emit_leading_comments(out, &stmt.leading_comments, indent, true);
        out.push_str("return ");
        self.emit_expr(&stmt.value, false, indent, out);
        out.push_str(";\n");
    }

    fn emit_if_stmt(&mut self, stmt: &IfStmt, indent: usize, out: &mut String) {
        write_indent(out, indent);
        Self::emit_leading_comments(out, &stmt.leading_comments, indent, true);
        out.push_str("if (");
        self.emit_expr(&stmt.condition, false, indent, out);
        out.push_str(") ");
        if stmt.true_case.is_empty() {
            out.push_str("{}");
        } else {
            out.push_str("{\n");
            for s in &stmt.true_case {
                self.emit_stmt(s, indent + 1, out);
            }
            write_indent(out, indent);
            out.push('}');
        }
        if !stmt.false_case.is_empty() {
            out.push_str(" else {\n");
            for s in &stmt.false_case {
                self.emit_stmt(s, indent + 1, out);
            }
            write_indent(out, indent);
            out.push_str("}\n");
        } else {
            out.push('\n');
        }
    }

    fn emit_expr_with_min_prec(
        &mut self,
        expr: &Expression,
        min_prec: u8,
        indent: usize,
        out: &mut String,
    ) {
        let prec = expr_js_precedence(expr, false);
        if prec < min_prec {
            out.push('(');
            self.emit_expr(expr, false, indent, out);
            out.push(')');
        } else {
            self.emit_expr(expr, false, indent, out);
        }
    }

    #[allow(clippy::too_many_lines)]
    fn emit_expr(
        &mut self,
        expr: &Expression,
        is_stmt_root: bool,
        indent: usize,
        out: &mut String,
    ) {
        match expr {
            Expression::Fixup(f) => self.emit_expr(&f.resolved(), is_stmt_root, indent, out),
            Expression::ReadVar(rv) => {
                Self::emit_leading_comments(out, &rv.leading_comments, indent, false);
                out.push_str(&rv.name);
            }
            Expression::WriteVar(wv) => {
                Self::emit_leading_comments(out, &wv.leading_comments, indent, false);
                if !is_stmt_root {
                    out.push('(');
                }
                out.push_str(&wv.name);
                out.push_str(" = ");
                self.emit_expr_with_min_prec(&wv.value, 2, indent, out);
                if !is_stmt_root {
                    out.push(')');
                }
            }
            Expression::WriteProp(wp) => {
                Self::emit_leading_comments(out, &wp.leading_comments, indent, false);
                if !is_stmt_root {
                    out.push('(');
                }
                self.emit_member_receiver(&wp.receiver, indent, out);
                out.push('.');
                out.push_str(&wp.name);
                out.push_str(" = ");
                self.emit_expr_with_min_prec(&wp.value, 2, indent, out);
                if !is_stmt_root {
                    out.push(')');
                }
            }
            Expression::WriteKey(wk) => {
                Self::emit_leading_comments(out, &wk.leading_comments, indent, false);
                if !is_stmt_root {
                    out.push('(');
                }
                self.emit_member_receiver(&wk.receiver, indent, out);
                out.push('[');
                self.emit_expr(&wk.index, false, indent, out);
                out.push_str("] = ");
                self.emit_expr_with_min_prec(&wk.value, 2, indent, out);
                if !is_stmt_root {
                    out.push(')');
                }
            }
            Expression::InvokeFunction(inv) => self.emit_invoke(inv, indent, out),
            Expression::Instantiate(inst) => self.emit_instantiate(inst, indent, out),
            Expression::Literal(lit) => {
                Self::emit_leading_comments(out, &lit.leading_comments, indent, false);
                match &lit.value {
                    LiteralValue::Null => out.push_str("null"),
                    LiteralValue::Undefined => out.push_str("undefined"),
                    LiteralValue::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
                    LiteralValue::Int(i) => {
                        let _ = write!(out, "{i}");
                    }
                    LiteralValue::Number(n) => {
                        if *n < 0.0 || (*n == 0.0 && n.is_sign_negative()) {
                            out.push('-');
                            out.push_str(&format_js_number(n.abs()));
                        } else {
                            out.push_str(&format_js_number(*n));
                        }
                    }
                    LiteralValue::String(s) => write_double_quoted_js_string(out, s),
                }
            }
            Expression::RegularExpressionLiteral(re) => {
                Self::emit_leading_comments(out, &re.leading_comments, indent, false);
                out.push('/');
                out.push_str(&re.body);
                out.push('/');
                if let Some(flags) = &re.flags {
                    out.push_str(flags);
                }
            }
            Expression::External(ext) => self.emit_external(ext, indent, out),
            Expression::Conditional(cond) => self.emit_conditional(cond, indent, out),
            Expression::DynamicImport(di) => self.emit_dynamic_import(di, indent, out),
            Expression::Not(n) => self.emit_not(n, indent, out),
            Expression::Typeof(t) => self.emit_typeof(t, indent, out),
            Expression::Void(v) => self.emit_void(v, indent, out),
            Expression::UnaryOperator(u) => self.emit_unary(u, indent, out),
            Expression::BinaryOperator(b) => self.emit_binary(b, indent, out),
            Expression::Parenthesized(p) => self.emit_paren(p, indent, out),
            Expression::Function(f) => self.emit_fn_expr(f, indent, out),
            Expression::ArrowFunction(af) => self.emit_arrow_fn(af, indent, out),
            Expression::ReadProp(rp) => self.emit_read_prop(rp, indent, out),
            Expression::ReadKey(rk) => self.emit_read_key(rk, indent, out),
            Expression::LiteralArray(arr) => self.emit_array(arr, indent, out),
            Expression::LiteralMap(map) => self.emit_map(map, indent, out),
            Expression::Comma(c) => self.emit_comma(c, is_stmt_root, indent, out),
            Expression::SpreadElement(s) => self.emit_spread(s, indent, out),
            Expression::WrappedNode(w) => self.emit_wrapped(w, indent, out),
            Expression::TemplateLiteral(tl) => {
                Self::emit_leading_comments(out, &tl.leading_comments, indent, false);
                out.push('`');
                for (idx, el) in tl.elements.iter().enumerate() {
                    out.push_str(&el.raw_text);
                    if let Some(sub) = tl.expressions.get(idx) {
                        out.push_str("${");
                        self.emit_expr(sub, false, indent, out);
                        out.push('}');
                    }
                }
                out.push('`');
            }
            Expression::TemplateLiteralElement(tle) => {
                Self::emit_leading_comments(out, &tle.leading_comments, indent, false);
                write_double_quoted_js_string(out, &tle.text);
            }
            Expression::Localized(_) | Expression::TaggedTemplateLiteral(_) => {
                unreachable!("excluded by expr_contains_unsupported_direct_js")
            }
        }
    }

    fn emit_member_receiver(&mut self, recv: &Expression, indent: usize, out: &mut String) {
        let needs_paren = match recv {
            Expression::Fixup(f) => {
                self.emit_member_receiver(&f.resolved(), indent, out);
                return;
            }
            Expression::Literal(l) => matches!(l.value, LiteralValue::Int(_) | LiteralValue::Number(_)),
            Expression::Function(_) | Expression::ArrowFunction(_) => true,
            _ => expr_js_precedence(recv, false) < 18,
        };
        if needs_paren {
            out.push('(');
            self.emit_expr(recv, false, indent, out);
            out.push(')');
        } else {
            self.emit_expr(recv, false, indent, out);
        }
    }

    fn emit_invoke(&mut self, inv: &InvokeFunctionExpr, indent: usize, out: &mut String) {
        Self::emit_leading_comments(out, &inv.leading_comments, indent, false);
        if inv.pure {
            out.push_str("/*@__PURE__*/ ");
        }
        let needs_callee_paren = matches!(
            &*inv.fn_expr,
            Expression::Function(_) | Expression::ArrowFunction(_) | Expression::Instantiate(_)
        ) || expr_js_precedence(&inv.fn_expr, false) < 18;
        if needs_callee_paren {
            out.push('(');
            self.emit_expr(&inv.fn_expr, false, indent, out);
            out.push(')');
        } else {
            self.emit_expr(&inv.fn_expr, false, indent, out);
        }
        out.push_str(if inv.is_optional { "?.(" } else { "(" });
        for (i, arg) in inv.args.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            self.emit_expr_with_min_prec(arg, 2, indent, out);
        }
        out.push(')');
    }

    fn emit_instantiate(&mut self, inst: &InstantiateExpr, indent: usize, out: &mut String) {
        Self::emit_leading_comments(out, &inst.leading_comments, indent, false);
        out.push_str("new ");
        let needs_paren = matches!(
            &*inst.class_expr,
            Expression::InvokeFunction(_) | Expression::Function(_) | Expression::ArrowFunction(_)
        ) || expr_js_precedence(&inst.class_expr, false) < 17;
        if needs_paren {
            out.push('(');
            self.emit_expr(&inst.class_expr, false, indent, out);
            out.push(')');
        } else {
            self.emit_expr(&inst.class_expr, false, indent, out);
        }
        out.push('(');
        for (i, arg) in inst.args.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            self.emit_expr_with_min_prec(arg, 2, indent, out);
        }
        out.push(')');
    }

    fn emit_external(&mut self, ext: &ExternalExpr, indent: usize, out: &mut String) {
        Self::emit_leading_comments(out, &ext.leading_comments, indent, false);
        match (&ext.value.module_name, &ext.value.name) {
            (Some(mod_name), Some(sym_name)) => {
                let ns = self.imports.get_or_insert_namespace(mod_name);
                out.push_str(ns);
                out.push('.');
                out.push_str(sym_name);
            }
            (Some(mod_name), None) => {
                let ns = self.imports.get_or_insert_namespace(mod_name);
                out.push_str(ns);
            }
            (None, Some(ambient)) => out.push_str(ambient),
            (None, None) => unreachable!("ExternalExpr missing module and symbol"),
        }
    }

    fn emit_conditional(&mut self, cond: &ConditionalExpr, indent: usize, out: &mut String) {
        Self::emit_leading_comments(out, &cond.leading_comments, indent, false);
        self.emit_expr_with_min_prec(&cond.condition, 4, indent, out);
        out.push_str(" ? ");
        self.emit_expr_with_min_prec(&cond.true_case, 2, indent, out);
        out.push_str(" : ");
        if let Some(fc) = &cond.false_case {
            self.emit_expr_with_min_prec(fc, 2, indent, out);
        } else {
            out.push_str("undefined");
        }
    }

    fn emit_dynamic_import(&mut self, di: &DynamicImportExpr, indent: usize, out: &mut String) {
        Self::emit_leading_comments(out, &di.leading_comments, indent, false);
        out.push_str("import(");
        if let Some(comment) = &di.url_comment {
            out.push_str("/* ");
            out.push_str(comment);
            out.push_str(" */ ");
        }
        match &di.url {
            DynamicImportUrl::String(s) => write_double_quoted_js_string(out, s),
            DynamicImportUrl::Expr(e) => self.emit_expr_with_min_prec(e, 2, indent, out),
        }
        out.push(')');
    }

    fn emit_not(&mut self, n: &NotExpr, indent: usize, out: &mut String) {
        Self::emit_leading_comments(out, &n.leading_comments, indent, false);
        out.push('!');
        self.emit_expr_with_min_prec(&n.condition, 15, indent, out);
    }

    fn emit_typeof(&mut self, t: &TypeofExpr, indent: usize, out: &mut String) {
        Self::emit_leading_comments(out, &t.leading_comments, indent, false);
        out.push_str("typeof ");
        self.emit_expr_with_min_prec(&t.expr, 15, indent, out);
    }

    fn emit_void(&mut self, v: &VoidExpr, indent: usize, out: &mut String) {
        Self::emit_leading_comments(out, &v.leading_comments, indent, false);
        out.push_str("void ");
        self.emit_expr_with_min_prec(&v.expr, 15, indent, out);
    }

    fn emit_unary(&mut self, u: &UnaryOperatorExpr, indent: usize, out: &mut String) {
        Self::emit_leading_comments(out, &u.leading_comments, indent, false);
        if u.parens {
            out.push('(');
        }
        let op_str = u.operator.as_str();
        if u.is_prefix {
            out.push_str(op_str);
            let before_len = out.len();
            self.emit_expr_with_min_prec(&u.expr, 15, indent, out);
            // Prevent `--x` or `++x` ambiguity when unary `-`/`+` precedes `-`/`+`.
            if matches!(u.operator, UnaryOperator::Minus | UnaryOperator::Plus)
                && out.as_bytes().get(before_len) == Some(&op_str.as_bytes()[0])
            {
                out.insert(before_len, ' ');
            }
        } else {
            self.emit_expr_with_min_prec(&u.expr, 16, indent, out);
            out.push_str(op_str);
        }
        if u.parens {
            out.push(')');
        }
    }

    fn emit_binary(&mut self, b: &BinaryOperatorExpr, indent: usize, out: &mut String) {
        Self::emit_leading_comments(out, &b.leading_comments, indent, false);
        let prec = binary_op_precedence(b.operator);
        let is_right_assoc = b.is_assignment() || b.operator == BinaryOperator::Exponentiation;

        // JS syntax forbids mixing `??` directly with `||` or `&&` without parentheses.
        let force_lhs_paren = (b.operator == BinaryOperator::NullishCoalesce
            && matches!(
                &*b.lhs,
                Expression::BinaryOperator(inner)
                    if matches!(inner.operator, BinaryOperator::And | BinaryOperator::Or)
            ))
            || (matches!(b.operator, BinaryOperator::And | BinaryOperator::Or)
                && matches!(
                    &*b.lhs,
                    Expression::BinaryOperator(inner)
                        if inner.operator == BinaryOperator::NullishCoalesce
                ))
            || (b.operator == BinaryOperator::Exponentiation
                && expr_js_precedence(&b.lhs, false) <= 15);

        let force_rhs_paren = (b.operator == BinaryOperator::NullishCoalesce
            && matches!(
                &*b.rhs,
                Expression::BinaryOperator(inner)
                    if matches!(inner.operator, BinaryOperator::And | BinaryOperator::Or)
            ))
            || (matches!(b.operator, BinaryOperator::And | BinaryOperator::Or)
                && matches!(
                    &*b.rhs,
                    Expression::BinaryOperator(inner)
                        if inner.operator == BinaryOperator::NullishCoalesce
                ));

        if force_lhs_paren {
            out.push('(');
            self.emit_expr(&b.lhs, false, indent, out);
            out.push(')');
        } else {
            let lhs_min = if is_right_assoc { prec + 1 } else { prec };
            self.emit_expr_with_min_prec(&b.lhs, lhs_min, indent, out);
        }

        out.push(' ');
        out.push_str(b.operator.as_str());
        out.push(' ');

        if force_rhs_paren {
            out.push('(');
            self.emit_expr(&b.rhs, false, indent, out);
            out.push(')');
        } else {
            let rhs_min = if is_right_assoc { prec } else { prec + 1 };
            self.emit_expr_with_min_prec(&b.rhs, rhs_min, indent, out);
        }
    }

    fn emit_paren(&mut self, p: &ParenthesizedExpr, indent: usize, out: &mut String) {
        Self::emit_leading_comments(out, &p.leading_comments, indent, false);
        out.push('(');
        self.emit_expr(&p.expr, false, indent, out);
        out.push(')');
    }

    fn emit_fn_expr(&mut self, f: &FunctionExpr, indent: usize, out: &mut String) {
        Self::emit_leading_comments(out, &f.leading_comments, indent, false);
        out.push_str("function ");
        if let Some(name) = f.name.as_deref().filter(|n| !n.is_empty()) {
            out.push_str(name);
        }
        out.push('(');
        for (i, p) in f.params.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            out.push_str(&p.name);
        }
        out.push_str(") ");
        if f.statements.is_empty() {
            out.push_str("{}");
        } else {
            out.push_str("{\n");
            for s in &f.statements {
                self.emit_stmt(s, indent + 1, out);
            }
            write_indent(out, indent);
            out.push('}');
        }
    }

    fn emit_arrow_fn(&mut self, af: &ArrowFunctionExpr, indent: usize, out: &mut String) {
        Self::emit_leading_comments(out, &af.leading_comments, indent, false);
        out.push('(');
        for (i, p) in af.params.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            out.push_str(&p.name);
        }
        out.push_str(") => ");
        match &af.body {
            ArrowFunctionBody::Statements(stmts) => {
                if stmts.is_empty() {
                    out.push_str("{}");
                } else {
                    out.push_str("{\n");
                    for s in stmts {
                        self.emit_stmt(s, indent + 1, out);
                    }
                    write_indent(out, indent);
                    out.push('}');
                }
            }
            ArrowFunctionBody::Expr(body_expr) => {
                let needs_paren = starts_with_object_literal(body_expr)
                    || expr_js_precedence(body_expr, false) < 2;
                if needs_paren {
                    out.push('(');
                    self.emit_expr(body_expr, false, indent, out);
                    out.push(')');
                } else {
                    self.emit_expr(body_expr, false, indent, out);
                }
            }
        }
    }

    fn emit_read_prop(&mut self, rp: &ReadPropExpr, indent: usize, out: &mut String) {
        Self::emit_leading_comments(out, &rp.leading_comments, indent, false);
        self.emit_member_receiver(&rp.receiver, indent, out);
        out.push_str(if rp.is_optional { "?." } else { "." });
        out.push_str(&rp.name);
    }

    fn emit_read_key(&mut self, rk: &ReadKeyExpr, indent: usize, out: &mut String) {
        Self::emit_leading_comments(out, &rk.leading_comments, indent, false);
        self.emit_member_receiver(&rk.receiver, indent, out);
        out.push_str(if rk.is_optional { "?.[" } else { "[" });
        self.emit_expr(&rk.index, false, indent, out);
        out.push(']');
    }

    fn emit_array(&mut self, arr: &LiteralArrayExpr, indent: usize, out: &mut String) {
        Self::emit_leading_comments(out, &arr.leading_comments, indent, false);
        out.push('[');
        for (i, elem) in arr.entries.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            self.emit_expr_with_min_prec(elem, 2, indent, out);
        }
        out.push(']');
    }

    fn emit_map(&mut self, map: &LiteralMapExpr, indent: usize, out: &mut String) {
        Self::emit_leading_comments(out, &map.leading_comments, indent, false);
        if map.entries.is_empty() {
            out.push_str("{}");
            return;
        }
        out.push_str("{ ");
        for (i, entry) in map.entries.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            match entry {
                LiteralMapEntry::Spread(s) => {
                    out.push_str("...");
                    self.emit_expr_with_min_prec(&s.expression, 2, indent, out);
                }
                LiteralMapEntry::Property(p) => {
                    Self::emit_leading_comments(out, &p.leading_comments, indent, false);
                    if p.quoted || is_unsafe_object_key(&p.key) {
                        write_double_quoted_js_string(out, &p.key);
                    } else {
                        out.push_str(&p.key);
                    }
                    out.push_str(": ");
                    self.emit_expr_with_min_prec(&p.value, 2, indent, out);
                }
            }
        }
        out.push_str(" }");
    }

    fn emit_comma(
        &mut self,
        c: &CommaExpr,
        is_stmt_root: bool,
        indent: usize,
        out: &mut String,
    ) {
        Self::emit_leading_comments(out, &c.leading_comments, indent, false);
        let wrap = !is_stmt_root && c.parts.len() > 1;
        if wrap {
            out.push('(');
        }
        for (i, part) in c.parts.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            self.emit_expr_with_min_prec(part, 2, indent, out);
        }
        if wrap {
            out.push(')');
        }
    }

    fn emit_spread(&mut self, s: &SpreadElementExpr, indent: usize, out: &mut String) {
        Self::emit_leading_comments(out, &s.leading_comments, indent, false);
        out.push_str("...");
        self.emit_expr_with_min_prec(&s.expression, 2, indent, out);
    }

    fn emit_wrapped(&mut self, w: &WrappedNodeExpr, indent: usize, out: &mut String) {
        Self::emit_leading_comments(out, &w.leading_comments, indent, false);
        if let Some(import_decl) = get_default_import_declaration(w) {
            self.used_default_imports.push(import_decl);
        }
        let wn = unwrap_node_from_wrapped(&w.node)
            .expect("WrappedNodeExpr must wrap a tsrs_ast::P<Node>");
        if is_identifier(wn) {
            let text = wn.text();
            self.wrapped_ident_names.insert(text.to_owned());
            out.push_str(text);
            return;
        }
        collect_lexical_idents_in_wrapped(wn, None, &mut self.wrapped_ident_names);
        let orig_sf = self.orig_sf;
        let ts_options = self.ts_options;
        let emit_ctx = self.emit_ctx;
        let printer = self.lazy_printer.get_or_insert_with(|| {
            new_printer(
                PrinterOptions {
                    never_ascii_escape: true,
                    terminate_unterminated_literals: true,
                    target: ts_options.target,
                    ..PrinterOptions::default()
                },
                PrintHandlers::default(),
                Some(emit_ctx),
            )
        });
        let sf = get_source_file_of_node(wn).unwrap_or(orig_sf);
        out.push_str(&printer.emit(wn, Some(sf)));
    }
}

fn starts_with_object_literal(expr: &Expression) -> bool {
    match expr {
        Expression::Fixup(f) => starts_with_object_literal(&f.resolved()),
        Expression::LiteralMap(_) => true,
        Expression::BinaryOperator(b) => starts_with_object_literal(&b.lhs),
        Expression::Conditional(c) => starts_with_object_literal(&c.condition),
        Expression::ReadProp(p) => starts_with_object_literal(&p.receiver),
        Expression::ReadKey(k) => starts_with_object_literal(&k.receiver),
        Expression::InvokeFunction(i) if !i.pure => starts_with_object_literal(&i.fn_expr),
        _ => false,
    }
}

fn starts_with_ambiguous_stmt_token(expr: &Expression) -> bool {
    match expr {
        Expression::Fixup(f) => starts_with_ambiguous_stmt_token(&f.resolved()),
        Expression::LiteralMap(_) | Expression::Function(_) => true,
        Expression::BinaryOperator(b) => starts_with_ambiguous_stmt_token(&b.lhs),
        Expression::Conditional(c) => starts_with_ambiguous_stmt_token(&c.condition),
        Expression::ReadProp(p) => starts_with_ambiguous_stmt_token(&p.receiver),
        Expression::ReadKey(k) => starts_with_ambiguous_stmt_token(&k.receiver),
        Expression::InvokeFunction(i) if !i.pure => starts_with_ambiguous_stmt_token(&i.fn_expr),
        _ => false,
    }
}

/// Directly emits `ConstantPool`, `static ɵfac` / `static ɵcmp` / `static ɵdir` / `static ɵpipe` /
/// `static ɵprov` / `static ɵmod`, `ɵsetClassMetadata`, and `import * as i0` as JavaScript text
/// and splices them into the printed `lowered_user_sf` without constructing synthetic `tsrs_ast`
/// nodes or walking them with `tsrs_printer`.
///
/// Returns `None` without mutating `prepared` when `prepared` contains `$localize` / tagged
/// template overrides or non-top-level compiled classes, allowing callers to fall back to
/// `PreparedIvyTransform::splice_ivy_into_lowered_js`.
pub fn try_emit_fast_es2022_ivy_js_direct(
    prepared: &PreparedIvyTransform,
    lowered_user_sf: P<SourceFile>,
    ts_options: P<CompilerOptions>,
    emit_ctx: P<EmitContext>,
    elide_imports_fn: impl FnOnce(P<SourceFile>, P<EmitContext>, &FxHashSet<String>) -> P<SourceFile>,
) -> Option<String> {
    if prepared.file.text().contains("@fileoverview") || prepared.file.text().contains("@license") {
        return None;
    }
    if prepared
        .constant_pool
        .statements
        .iter()
        .any(stmt_contains_unsupported_direct_js)
    {
        return None;
    }
    for results in prepared.class_compilation_map.values() {
        for res in results {
            if res
                .initializer
                .as_ref()
                .is_some_and(expr_contains_unsupported_direct_js)
                || res
                    .statements
                    .iter()
                    .any(stmt_contains_unsupported_direct_js)
            {
                return None;
            }
        }
    }

    // Map each compiled class in `prepared.class_compilation_map` to its top-level `ClassDeclaration`
    // name in `lowered_user_sf`.
    let mut compiled_by_class_name: IndexMap<String, &[super::api::CompileResult]> =
        IndexMap::with_capacity(prepared.class_compilation_map.len());
    let mut matched_keys = 0usize;
    for &stmt in lowered_user_sf.statements().nodes() {
        if !is_class_declaration(stmt) {
            continue;
        }
        let orig = emit_ctx
            .most_original(Some(stmt))
            .filter(|&n| is_class_declaration(n))
            .unwrap_or(stmt);
        let Some(results) = prepared
            .class_compilation_map
            .get(&stmt)
            .or_else(|| prepared.class_compilation_map.get(&orig))
        else {
            continue;
        };
        let cls_name_node = stmt.as_class_declaration().name()?;
        let cls_name = cls_name_node.text().to_owned();
        if cls_name.is_empty() || compiled_by_class_name.contains_key(&cls_name) {
            return None;
        }
        compiled_by_class_name.insert(cls_name, results.as_slice());
        matched_keys += 1;
    }
    if matched_keys != prepared.class_compilation_map.len() {
        return None;
    }

    let mut imports = FastNamespaceImports::from_source_file(prepared.file);
    for mod_name in &prepared.extra_side_effect_imports {
        imports.add_side_effect(mod_name);
    }
    let mut emitter = DirectJsEmitter::new(prepared.file, ts_options, emit_ctx, imports);

    // Note: `PreparedIvyTransform::splice_ivy_into_lowered_js` visits classes FIRST (registering `i0`
    // for `@angular/core`, `i1` for dependencies, etc.) and `constant_pool.statements` SECOND!
    // Preserve that exact order so `i0`, `i1`, ... numbering is 100% identical!
    let mut rendered_classes: Vec<(String, String, String)> =
        Vec::with_capacity(compiled_by_class_name.len());
    for (cls_name, results) in &compiled_by_class_name {
        let mut static_fields_js = String::with_capacity(results.len() * 512);
        let mut after_stmts_js = String::new();
        for field in *results {
            let Some(initializer) = field.initializer.as_ref() else {
                continue;
            };
            static_fields_js.push_str(INDENT_STEP);
            static_fields_js.push_str("static ");
            if is_unsafe_object_key(&field.name) {
                write_double_quoted_js_string(&mut static_fields_js, &field.name);
            } else {
                static_fields_js.push_str(&field.name);
            }
            static_fields_js.push_str(" = ");
            emitter.emit_expr(initializer, false, 1, &mut static_fields_js);
            static_fields_js.push_str(";\n");

            for stmt in &field.statements {
                emitter.emit_stmt(stmt, 0, &mut after_stmts_js);
            }
        }
        rendered_classes.push((cls_name.clone(), static_fields_js, after_stmts_js));
    }

    let mut const_pool_js = String::with_capacity(prepared.constant_pool.statements.len() * 128);
    for stmt in &prepared.constant_pool.statements {
        emitter.emit_stmt(stmt, 0, &mut const_pool_js);
    }

    // Elide unused user imports on the small user-only `lowered_user_sf` and print it once.
    let mut js_user_sf = lowered_user_sf;
    if !emitter.used_default_imports.is_empty() {
        let mut tracker = DefaultImportTracker::new();
        for decl in &emitter.used_default_imports {
            tracker.record_used_import(*decl);
        }
        js_user_sf = tracker.preserve_used_imports_in_source_file(js_user_sf, emit_ctx);
    }
    js_user_sf = elide_imports_fn(js_user_sf, emit_ctx, &emitter.wrapped_ident_names);

    let mut user_printer = new_printer(
        PrinterOptions {
            never_ascii_escape: true,
            terminate_unterminated_literals: true,
            target: ts_options.target,
            ..PrinterOptions::default()
        },
        PrintHandlers::default(),
        Some(emit_ctx),
    );
    let mut printed_user_js = user_printer.emit_source_file(js_user_sf);
    let raw_overrides = crate::translator::typescript_ast_factory::take_raw_template_overrides();
    if !raw_overrides.is_empty() {
        printed_user_js =
            crate::translator::typescript_ast_factory::apply_raw_template_overrides_list(
                printed_user_js,
                &raw_overrides,
            );
    }
    let _ = crate::translator::typescript_ast_factory::take_recorded_synthetic_comments();
    super::transform::clear_tracked_synthetic_comments();

    if printed_user_js.contains("_1 = ") {
        return None;
    }

    let scanned = scan_top_level_module(&printed_user_js, true)?;
    let mut ordered_patches: Vec<(ScannedClassSpan, String, String)> =
        Vec::with_capacity(rendered_classes.len());
    for (cls_name, static_js, after_js) in rendered_classes {
        let span = *scanned.classes.get(&cls_name)?;
        ordered_patches.push((span, static_js, after_js));
    }
    ordered_patches.sort_by_key(|(s, _, _)| s.close_brace);

    let mut imports_js = String::new();
    if !emitter.imports.is_empty() {
        emitter.imports.render_imports_block(&mut imports_js);
    }

    let extra_len = imports_js.len()
        + const_pool_js.len()
        + ordered_patches
            .iter()
            .map(|(_, st, af)| st.len() + af.len() + 4)
            .sum::<usize>();
    let mut out = String::with_capacity(printed_user_js.len() + extra_len);

    let mut cursor = 0usize;
    let imp_off = scanned.import_insert_offset;
    if !imports_js.is_empty() || !const_pool_js.is_empty() {
        out.push_str(&printed_user_js[cursor..imp_off]);
        out.push_str(&imports_js);
        out.push_str(&const_pool_js);
        cursor = imp_off;
    }

    for (span, static_js, after_js) in ordered_patches {
        let interior = &printed_user_js[span.open_brace + 1..span.close_brace];
        if !static_js.is_empty() {
            if interior.trim().is_empty() && !interior.contains('\n') {
                out.push_str(&printed_user_js[cursor..span.open_brace + 1]);
                out.push('\n');
                out.push_str(&static_js);
                out.push('}');
                cursor = span.close_brace + 1;
            } else {
                out.push_str(&printed_user_js[cursor..span.close_brace]);
                if !out.ends_with('\n') {
                    out.push('\n');
                }
                out.push_str(&static_js);
                cursor = span.close_brace;
            }
        }
        if !after_js.is_empty() {
            out.push_str(&printed_user_js[cursor..span.after_line]);
            if !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(&after_js);
            cursor = span.after_line;
        }
    }

    if cursor < printed_user_js.len() {
        out.push_str(&printed_user_js[cursor..]);
    }

    if out.as_bytes().iter().any(|&b| b >= 0xEF)
        && out.chars().any(|c| c == '\u{FFFD}' || c > '\u{FFFF}')
    {
        out = escape_replacement_and_astral_chars_str(&out);
    }

    Some(out)
}

fn escape_replacement_and_astral_chars_str(js: &str) -> String {
    let mut out = String::with_capacity(js.len() + 32);
    for ch in js.chars() {
        if ch == '\u{FFFD}' {
            out.push_str("\\uFFFD");
        } else if ch > '\u{FFFF}' {
            let mut buf = [0u16; 2];
            for code_unit in ch.encode_utf16(&mut buf) {
                let _ = write!(out, "\\u{code_unit:04X}");
            }
        } else {
            out.push(ch);
        }
    }
    out
}
