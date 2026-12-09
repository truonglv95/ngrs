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

use crate::imports::{
    DefaultImportTracker, get_alias_import_declaration, get_default_import_declaration,
};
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
            out.push_str(&raw_dts_text[cursor..=span.open_brace]);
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
    emit_ctx: Option<P<EmitContext>>,
    const_enum_check: Option<&'a FxHashSet<&'static str>>,
    bailed_needs_lowering: bool,
    imports: FastNamespaceImports,
    used_default_imports: Vec<P<Node>>,
    wrapped_ident_names: FxHashSet<String>,
    lazy_printer: Option<Printer>,
}

impl<'a> DirectJsEmitter<'a> {
    fn new(
        orig_sf: P<SourceFile>,
        ts_options: P<CompilerOptions>,
        emit_ctx: Option<P<EmitContext>>,
        const_enum_check: Option<&'a FxHashSet<&'static str>>,
        imports: FastNamespaceImports,
    ) -> Self {
        Self {
            orig_sf,
            ts_options,
            emit_ctx,
            const_enum_check,
            bailed_needs_lowering: false,
            imports,
            used_default_imports: Vec::new(),
            wrapped_ident_names: FxHashSet::default(),
            lazy_printer: None,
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
                self.emit_write_member_receiver(&wp.receiver, indent, out);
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
                self.emit_write_member_receiver(&wk.receiver, indent, out);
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

    fn emit_write_member_receiver(&mut self, recv: &Expression, indent: usize, out: &mut String) {
        if let Expression::Fixup(f) = recv {
            self.emit_write_member_receiver(&f.resolved(), indent, out);
            return;
        }
        if is_optional_chain_expr(recv) {
            out.push('(');
            self.emit_expr(recv, false, indent, out);
            out.push(')');
        } else {
            self.emit_member_receiver(recv, indent, out);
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

        if b.is_assignment() {
            match &*b.lhs {
                Expression::ReadProp(rp)
                    if !rp.is_optional && is_optional_chain_expr(&rp.receiver) =>
                {
                    Self::emit_leading_comments(out, &rp.leading_comments, indent, false);
                    out.push('(');
                    self.emit_expr(&rp.receiver, false, indent, out);
                    out.push_str(").");
                    out.push_str(&rp.name);
                }
                Expression::ReadKey(rk)
                    if !rk.is_optional && is_optional_chain_expr(&rk.receiver) =>
                {
                    Self::emit_leading_comments(out, &rk.leading_comments, indent, false);
                    out.push('(');
                    self.emit_expr(&rk.receiver, false, indent, out);
                    out.push_str(")[");
                    self.emit_expr(&rk.index, false, indent, out);
                    out.push(']');
                }
                _ if force_lhs_paren => {
                    out.push('(');
                    self.emit_expr(&b.lhs, false, indent, out);
                    out.push(')');
                }
                _ => {
                    let lhs_min = if is_right_assoc { prec + 1 } else { prec };
                    self.emit_expr_with_min_prec(&b.lhs, lhs_min, indent, out);
                }
            }
        } else if force_lhs_paren {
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
        if self.bailed_needs_lowering {
            return;
        }
        Self::emit_leading_comments(out, &w.leading_comments, indent, false);
        if let Some(import_decl) = get_default_import_declaration(w)
            .or_else(|| get_alias_import_declaration(w))
        {
            self.used_default_imports.push(import_decl);
        }
        let wn = unwrap_node_from_wrapped(&w.node)
            .expect("WrappedNodeExpr must wrap a tsrs_ast::P<Node>");
        if let Some(ce) = self.const_enum_check
            && super::transform::wrapped_ts_node_needs_lowering(wn, ce)
        {
            self.bailed_needs_lowering = true;
            return;
        }
        if is_identifier(wn) {
            let text = wn.text();
            self.wrapped_ident_names.insert(text.to_owned());
            out.push_str(text);
            return;
        }
        let saved_len = out.len();
        let saved_idents_len = self.wrapped_ident_names.len();
        if try_emit_wrapped_ts_node_direct(
            wn,
            self.orig_sf,
            indent,
            &mut self.wrapped_ident_names,
            out,
        ) {
            return;
        }
        out.truncate(saved_len);
        if self.wrapped_ident_names.len() != saved_idents_len {
            // Recompute cleanly via AST walk below; extra lexical idents from partial walk are a subset anyway.
        }
        collect_lexical_idents_in_wrapped(wn, None, &mut self.wrapped_ident_names);
        let orig_sf = self.orig_sf;
        let ts_options = self.ts_options;
        let emit_ctx = *self
            .emit_ctx
            .get_or_insert_with(tsrs_printer::new_emit_context);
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

fn is_optional_chain_expr(expr: &Expression) -> bool {
    match expr {
        Expression::Fixup(f) => is_optional_chain_expr(&f.resolved()),
        Expression::ReadProp(rp) => rp.is_optional || is_optional_chain_expr(&rp.receiver),
        Expression::ReadKey(rk) => rk.is_optional || is_optional_chain_expr(&rk.receiver),
        Expression::InvokeFunction(inv) => inv.is_optional || is_optional_chain_expr(&inv.fn_expr),
        _ => false,
    }
}

fn write_single_quoted_js_string(out: &mut String, s: &str) {
    out.push('\'');
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\'' => out.push_str("\\'"),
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
    out.push('\'');
}

#[inline]
fn skip_js_trivia(bytes: &[u8], mut i: usize, end: usize) -> usize {
    let limit = end.min(bytes.len());
    while i < limit {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < limit {
            if bytes[i + 1] == b'/' {
                i += 2;
                while i < limit && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            if bytes[i + 1] == b'*' {
                i += 2;
                while i + 1 < limit && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                i = (i + 2).min(limit);
                continue;
            }
        }
        break;
    }
    i
}

#[inline]
fn slice_has_non_bmp_or_replacement(s: &str) -> bool {
    s.as_bytes().iter().any(|&b| b >= 0xEF)
        && s.chars().any(|c| c == '\u{FFFD}' || c > '\u{FFFF}')
}

#[inline]
fn tpos(p: tsrs_core::TextPos) -> Option<usize> {
    p.source_offset().map(|o| o as usize)
}

/// Directly formats common `WrappedNodeExpr` TypeScript AST subtrees (identifiers, literals, arrays,
/// `@Component` metadata object literals, property accesses, parenthesized expressions, calls, and
/// simple `() => Expr` arrow functions) into `out` without allocating a `tsrs_printer::Printer`.
fn try_emit_wrapped_ts_node_direct(
    wn: P<Node>,
    orig_sf: P<SourceFile>,
    indent: usize,
    wrapped_idents: &mut FxHashSet<String>,
    out: &mut String,
) -> bool {
    match wn.kind() {
        Kind::Identifier => {
            let text = wn.text();
            wrapped_idents.insert(text.to_owned());
            out.push_str(text);
            true
        }
        Kind::TrueKeyword => {
            out.push_str("true");
            true
        }
        Kind::FalseKeyword => {
            out.push_str("false");
            true
        }
        Kind::NullKeyword => {
            out.push_str("null");
            true
        }
        Kind::NumericLiteral => {
            let (Some(pos), Some(end_raw)) = (tpos(wn.pos()), tpos(wn.end())) else {
                out.push_str(wn.text());
                return true;
            };
            let sf = get_source_file_of_node(wn).unwrap_or(orig_sf);
            let src = sf.text();
            let start = skip_js_trivia(src.as_bytes(), pos, end_raw);
            let end = end_raw.min(src.len());
            if start >= end || !src.is_char_boundary(start) || !src.is_char_boundary(end) {
                return false;
            }
            let raw = &src[start..end];
            if raw.contains('_') {
                return false;
            }
            out.push_str(raw);
            true
        }
        Kind::StringLiteral => {
            let (Some(pos), Some(end_raw)) = (tpos(wn.pos()), tpos(wn.end())) else {
                if wn
                    .as_string_literal()
                    .token_flags()
                    .intersects(tsrs_ast::TokenFlags::SingleQuote)
                {
                    write_single_quoted_js_string(out, wn.text());
                } else {
                    write_double_quoted_js_string(out, wn.text());
                }
                return true;
            };
            let sf = get_source_file_of_node(wn).unwrap_or(orig_sf);
            let src = sf.text();
            let start = skip_js_trivia(src.as_bytes(), pos, end_raw);
            let end = end_raw.min(src.len());
            if start >= end || !src.is_char_boundary(start) || !src.is_char_boundary(end) {
                return false;
            }
            let raw = &src[start..end];
            if !(raw.starts_with('\'') || raw.starts_with('"'))
                || slice_has_non_bmp_or_replacement(raw)
            {
                return false;
            }
            out.push_str(raw);
            true
        }
        Kind::NoSubstitutionTemplateLiteral => {
            let (Some(pos), Some(end_raw)) = (tpos(wn.pos()), tpos(wn.end())) else {
                return false;
            };
            let sf = get_source_file_of_node(wn).unwrap_or(orig_sf);
            let src = sf.text();
            let start = skip_js_trivia(src.as_bytes(), pos, end_raw);
            let end = end_raw.min(src.len());
            if start >= end || !src.is_char_boundary(start) || !src.is_char_boundary(end) {
                return false;
            }
            let raw = &src[start..end];
            if !raw.starts_with('`') || slice_has_non_bmp_or_replacement(raw) {
                return false;
            }
            out.push_str(raw);
            true
        }
        Kind::ArrayLiteralExpression => {
            let arr = wn.as_array_literal_expression();
            let elems = arr.elements().nodes();
            if elems.is_empty() {
                out.push_str("[]");
                return true;
            }
            if !arr.multi_line {
                out.push('[');
                for (idx, &el) in elems.iter().enumerate() {
                    if idx > 0 {
                        out.push_str(", ");
                    }
                    if !try_emit_wrapped_ts_node_direct(el, orig_sf, indent, wrapped_idents, out) {
                        return false;
                    }
                }
                out.push(']');
                true
            } else {
                out.push_str("[\n");
                for (idx, &el) in elems.iter().enumerate() {
                    write_indent(out, indent + 1);
                    if !try_emit_wrapped_ts_node_direct(
                        el,
                        orig_sf,
                        indent + 1,
                        wrapped_idents,
                        out,
                    ) {
                        return false;
                    }
                    if idx + 1 < elems.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                write_indent(out, indent);
                out.push(']');
                true
            }
        }
        Kind::ObjectLiteralExpression => {
            let obj = wn.as_object_literal_expression();
            let props = obj.properties().nodes();
            if props.is_empty() {
                out.push_str("{}");
                return true;
            }
            let multi = obj.multi_line;
            if multi {
                out.push_str("{\n");
            } else {
                out.push_str("{ ");
            }
            for (idx, &prop) in props.iter().enumerate() {
                if multi {
                    write_indent(out, indent + 1);
                } else if idx > 0 {
                    out.push_str(", ");
                }
                let child_indent = if multi { indent + 1 } else { indent };
                match prop.kind() {
                    Kind::PropertyAssignment => {
                        let pa = prop.as_property_assignment();
                        let name_node = pa.name();
                        match name_node.kind() {
                            Kind::Identifier | Kind::PrivateIdentifier => {
                                out.push_str(name_node.text());
                            }
                            Kind::StringLiteral | Kind::NumericLiteral => {
                                if !try_emit_wrapped_ts_node_direct(
                                    name_node,
                                    orig_sf,
                                    child_indent,
                                    wrapped_idents,
                                    out,
                                ) {
                                    return false;
                                }
                            }
                            _ => return false,
                        }
                        out.push_str(": ");
                        if !try_emit_wrapped_ts_node_direct(
                            pa.initializer(),
                            orig_sf,
                            child_indent,
                            wrapped_idents,
                            out,
                        ) {
                            return false;
                        }
                    }
                    Kind::ShorthandPropertyAssignment => {
                        let spa = prop.as_shorthand_property_assignment();
                        if spa.object_assignment_initializer().is_some() {
                            return false;
                        }
                        let name_text = spa.name().text();
                        wrapped_idents.insert(name_text.to_owned());
                        out.push_str(name_text);
                    }
                    Kind::SpreadAssignment => {
                        out.push_str("...");
                        if !try_emit_wrapped_ts_node_direct(
                            prop.as_spread_assignment().expression(),
                            orig_sf,
                            child_indent,
                            wrapped_idents,
                            out,
                        ) {
                            return false;
                        }
                    }
                    _ => return false,
                }
                if multi {
                    if idx + 1 < props.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
            }
            if multi {
                write_indent(out, indent);
                out.push('}');
            } else {
                out.push_str(" }");
            }
            true
        }
        Kind::PropertyAccessExpression => {
            let pa = wn.as_property_access_expression();
            if pa.question_dot_token().is_some() || !is_identifier(pa.name()) {
                return false;
            }
            if !try_emit_wrapped_ts_node_direct(
                pa.expression(),
                orig_sf,
                indent,
                wrapped_idents,
                out,
            ) {
                return false;
            }
            out.push('.');
            out.push_str(pa.name().text());
            true
        }
        Kind::ParenthesizedExpression => {
            out.push('(');
            if !try_emit_wrapped_ts_node_direct(
                wn.as_parenthesized_expression().expression(),
                orig_sf,
                indent,
                wrapped_idents,
                out,
            ) {
                return false;
            }
            out.push(')');
            true
        }
        Kind::CallExpression => {
            let call = wn.as_call_expression();
            if call.question_dot_token().is_some() || !wn.type_arguments().is_empty() {
                return false;
            }
            if !try_emit_wrapped_ts_node_direct(
                call.expression(),
                orig_sf,
                indent,
                wrapped_idents,
                out,
            ) {
                return false;
            }
            out.push('(');
            for (idx, &arg) in call.arguments().nodes().iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                if !try_emit_wrapped_ts_node_direct(arg, orig_sf, indent, wrapped_idents, out) {
                    return false;
                }
            }
            out.push(')');
            true
        }
        Kind::ArrowFunction => {
            let af = wn.as_arrow_function();
            let Some(af_body) = af.body() else {
                return false;
            };
            if wn.modifiers().is_some()
                || !wn.type_parameters().is_empty()
                || af.type_().is_some()
                || tsrs_ast::is_block(af_body)
                || !wn.parameters().is_empty()
            {
                return false;
            }
            out.push_str("() => ");
            try_emit_wrapped_ts_node_direct(af_body, orig_sf, indent, wrapped_idents, out)
        }
        Kind::SpreadElement => {
            out.push_str("...");
            try_emit_wrapped_ts_node_direct(
                wn.as_spread_element().expression(),
                orig_sf,
                indent,
                wrapped_idents,
                out,
            )
        }
        _ => false,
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
    if ts_options.source_map.is_true()
        || ts_options.inline_source_map.is_true()
        || prepared.file.text().contains("@fileoverview")
        || prepared.file.text().contains("@license")
    {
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
    let mut emitter = DirectJsEmitter::new(
        prepared.file,
        ts_options,
        Some(emit_ctx),
        None,
        imports,
    );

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
                out.push_str(&printed_user_js[cursor..=span.open_brace]);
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

#[derive(Debug, Clone)]
struct SpanEdit {
    start: usize,
    end: usize,
    order: u32,
    replacement: String,
}

impl SpanEdit {
    #[inline]
    fn delete(start: usize, end: usize) -> Self {
        Self {
            start,
            end,
            order: 10,
            replacement: String::new(),
        }
    }

    #[inline]
    fn replace(start: usize, end: usize, order: u32, replacement: String) -> Self {
        Self {
            start,
            end,
            order,
            replacement,
        }
    }
}

struct SpanImportSpecifier<'a> {
    is_type_only: bool,
    local_name: &'a str,
    raw_slice: &'a str,
}

enum SpanImportBindings<'a> {
    None,
    Namespace(&'a str),
    Named(Vec<SpanImportSpecifier<'a>>),
}

struct SpanImportDecl<'a> {
    stmt: P<Node>,
    line_del: (usize, usize),
    tok_start: usize,
    stmt_end: usize,
    after_line: usize,
    is_side_effect: bool,
    is_type_only_clause: bool,
    is_deferrable: bool,
    default_name: Option<&'a str>,
    bindings: SpanImportBindings<'a>,
    module_raw: &'a str,
}

#[inline]
fn skip_spaces_tabs(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
        i += 1;
    }
    i
}

#[inline]
fn line_delete_bounds(bytes: &[u8], tok_start: usize, node_end: usize) -> (usize, usize) {
    let mut bol = tok_start;
    while bol > 0 && bytes[bol - 1] != b'\n' {
        bol -= 1;
    }
    let clean_prefix = bytes[bol..tok_start]
        .iter()
        .all(|&b| b == b' ' || b == b'\t');
    let after_ws = skip_spaces_tabs(bytes, node_end);
    if clean_prefix && after_ws < bytes.len() && bytes[after_ws] == b'\n' {
        (bol, after_ws + 1)
    } else if clean_prefix && after_ws == bytes.len() {
        (bol, after_ws)
    } else {
        (tok_start, after_ws)
    }
}

#[inline]
fn after_stmt_line(bytes: &[u8], mut end: usize) -> usize {
    if end < bytes.len() && bytes[end] == b';' {
        end += 1;
    }
    let ws = skip_spaces_tabs(bytes, end);
    if ws < bytes.len() && bytes[ws] == b'\n' {
        ws + 1
    } else {
        end
    }
}

fn find_angle_bracket_span(bytes: &[u8], search_from: usize, nodes: &[P<Node>]) -> Option<(usize, usize)> {
    let first = *nodes.first()?;
    let last = *nodes.last()?;
    let open = skip_js_trivia(bytes, search_from, tpos(first.end())?);
    if open >= bytes.len() || bytes[open] != b'<' {
        return None;
    }
    let mut close = tpos(last.end())?;
    close = skip_js_trivia(bytes, close, bytes.len());
    if close < bytes.len() && bytes[close] == b',' {
        close = skip_js_trivia(bytes, close + 1, bytes.len());
    }
    if close >= bytes.len() || bytes[close] != b'>' {
        return None;
    }
    Some((open, close + 1))
}

fn find_colon_type_span(bytes: &[u8], search_from: usize, ty_node: P<Node>) -> Option<(usize, usize)> {
    let ty_end = tpos(ty_node.end())?;
    let colon = skip_js_trivia(bytes, search_from, ty_end);
    if colon >= ty_end || bytes[colon] != b':' {
        return None;
    }
    Some((search_from, ty_end))
}

struct SpanEraseCollector<'a> {
    src: &'a str,
    bytes: &'a [u8],
    prepared: &'a PreparedIvyTransform,
    verified_signals: &'a FxHashSet<P<Node>>,
    const_enum_names: &'a FxHashSet<&'static str>,
    imported_names: FxHashSet<&'a str>,
    user_used_idents: FxHashSet<&'a str>,
    used_i_tokens: FxHashSet<String>,
    edits: Vec<SpanEdit>,
}

impl<'a> SpanEraseCollector<'a> {
    #[inline]
    fn record_i_token(&mut self, s: &str) {
        if s.starts_with('i') && s.len() <= 16 {
            self.used_i_tokens.insert(s.to_owned());
        }
    }

    #[inline]
    fn check_not_const_enum(&self, s: &str) -> Option<()> {
        if !self.const_enum_names.is_empty() && self.const_enum_names.contains(s) {
            None
        } else {
            Some(())
        }
    }

    fn check_binding_name(&mut self, name_node: P<Node>) -> Option<()> {
        match name_node.kind() {
            Kind::Identifier => {
                let t = name_node.text();
                self.check_not_const_enum(t)?;
                self.record_i_token(t);
                if self.imported_names.contains(t) {
                    return None;
                }
                Some(())
            }
            Kind::ObjectBindingPattern | Kind::ArrayBindingPattern => {
                let mut ok = true;
                name_node.for_each_child(&mut |el| {
                    if el.kind() == Kind::OmittedExpression {
                        return false;
                    }
                    if el.kind() != Kind::BindingElement {
                        ok = false;
                        return true;
                    }
                    let Some(bn) = el.name() else {
                        ok = false;
                        return true;
                    };
                    if let Some(prop_n) = el.as_binding_element().property_name()
                        && prop_n.kind() == Kind::ComputedPropertyName
                        && self
                            .visit_expr(prop_n.as_computed_property_name().expression())
                            .is_none()
                    {
                        ok = false;
                        return true;
                    }
                    if self.check_binding_name(bn).is_none() {
                        ok = false;
                        return true;
                    }
                    if let Some(init) = el.initializer()
                        && self.visit_expr(init).is_none()
                    {
                        ok = false;
                        return true;
                    }
                    false
                });
                ok.then_some(())
            }
            _ => None,
        }
    }

    fn strip_member_or_param_modifiers(
        &mut self,
        owner: P<Node>,
        is_ctor_param: bool,
    ) -> Option<()> {
        let mods = owner.modifier_nodes();
        if mods.is_empty() {
            return Some(());
        }
        let core_decs = self.prepared.core_decorators_by_decl.get(&owner);
        for &m in mods {
            let mk = m.kind();
            let me = tpos(m.end())?;
            let ms = skip_js_trivia(self.bytes, tpos(m.pos())?, me);
            match mk {
                Kind::Decorator => {
                    if !core_decs.is_some_and(|set| set.contains(&m)) {
                        return None;
                    }
                    let (ds, de) = line_delete_bounds(self.bytes, ms, me);
                    self.edits.push(SpanEdit::delete(ds, de));
                }
                Kind::PublicKeyword
                | Kind::PrivateKeyword
                | Kind::ProtectedKeyword
                | Kind::ReadonlyKeyword
                | Kind::OverrideKeyword
                | Kind::AbstractKeyword => {
                    if is_ctor_param {
                        return None;
                    }
                    self.edits
                        .push(SpanEdit::delete(ms, skip_spaces_tabs(self.bytes, me)));
                }
                Kind::AsyncKeyword | Kind::StaticKeyword => {}
                _ => return None,
            }
        }
        Some(())
    }

    fn visit_parameters(
        &mut self,
        params: &[P<Node>],
        is_ctor: bool,
        after_open_paren_hint: Option<usize>,
    ) -> Option<usize> {
        let mut last_end = after_open_paren_hint.unwrap_or(0);
        for (idx, &param) in params.iter().enumerate() {
            self.strip_member_or_param_modifiers(param, is_ctor)?;
            let pd = param.as_parameter_declaration();
            let p_name = pd.name();
            let param_end = tpos(param.end())?;
            if idx == 0
                && let Some(hint) = after_open_paren_hint
                && (pd.question_token().is_some()
                    || pd.type_().is_some()
                    || pd.dot_dot_dot_token().is_some()
                    || pd.initializer().is_some())
            {
                let open_p = skip_js_trivia(self.bytes, hint, param_end);
                if open_p >= self.bytes.len() || self.bytes[open_p] != b'(' {
                    return None;
                }
            }
            if p_name.kind() == Kind::Identifier && p_name.text() == "this" {
                // TypeScript `this: Foo` fake parameter -> bail out so `new_type_eraser_transformer` strips it cleanly!
                return None;
            }
            self.check_binding_name(p_name)?;
            let name_end = tpos(p_name.end())?;
            if let Some(ty) = pd.type_() {
                self.edits.push(SpanEdit::delete(name_end, tpos(ty.end())?));
            } else if let Some(q) = pd.question_token() {
                self.edits.push(SpanEdit::delete(name_end, tpos(q.end())?));
            }
            if let Some(init) = pd.initializer() {
                self.visit_expr(init)?;
            }
            last_end = param_end;
        }
        Some(last_end)
    }

    fn find_closing_paren_after_params(&self, search_from: usize, limit: usize) -> Option<usize> {
        let mut i = skip_js_trivia(self.bytes, search_from, limit);
        if i < limit && self.bytes[i] == b',' {
            i = skip_js_trivia(self.bytes, i + 1, limit);
        }
        if i < limit && self.bytes[i] == b')' {
            Some(i + 1)
        } else {
            None
        }
    }

    fn emit_signal_debug_name_edit(&mut self, call_node: P<Node>, debug_name: &str) -> Option<()> {
        let call = call_node.as_call_expression();
        let callee = call.expression();
        let args = call.arguments().nodes();
        if args.last().is_some_and(|&a| tsrs_ast::is_spread_element(a)) {
            return Some(());
        }
        let is_required_input = if tsrs_ast::is_property_access_expression(callee) {
            let pa = callee.as_property_access_expression();
            is_identifier(pa.name())
                && is_identifier(pa.expression())
                && pa.name().text() == "required"
                && matches!(pa.expression().text(), "input" | "model")
        } else {
            false
        };
        let is_obj_only_def = if is_identifier(callee) {
            let t = callee.text();
            t == "resource"
                || t == "rxResource"
                || (t == "linkedSignal"
                    && args
                        .first()
                        .is_some_and(|&a| tsrs_ast::is_object_literal_expression(a)))
        } else {
            false
        };
        let has_no_args = args.is_empty();
        let config_pos = usize::from(!(has_no_args || is_obj_only_def || is_required_input));
        let existing_arg = args.get(config_pos).copied();

        let mut quoted_debug_name = String::with_capacity(debug_name.len() + 2);
        write_double_quoted_js_string(&mut quoted_debug_name, debug_name);

        if let Some(existing) = existing_arg {
            if !tsrs_ast::is_object_literal_expression(existing) {
                return Some(());
            }
            let props = existing
                .as_object_literal_expression()
                .properties()
                .nodes();
            let already_has_debug_name = props.iter().any(|&prop| {
                (tsrs_ast::is_property_assignment(prop)
                    && prop
                        .name()
                        .is_some_and(|n| is_identifier(n) && n.text() == "debugName"))
                    || (tsrs_ast::is_spread_assignment(prop)
                        && tsrs_ast::is_parenthesized_expression(
                            prop.as_spread_assignment().expression(),
                        )
                        && tsrs_ast::is_conditional_expression(
                            prop.as_spread_assignment()
                                .expression()
                                .as_parenthesized_expression()
                                .expression(),
                        ))
            });
            if already_has_debug_name {
                return Some(());
            }
            let open_brace = skip_js_trivia(
                self.bytes,
                tpos(existing.pos())?,
                tpos(existing.end())?,
            );
            if open_brace >= self.bytes.len() || self.bytes[open_brace] != b'{' {
                return None;
            }
            let insert_pos = open_brace + 1;
            let text = if props.is_empty() {
                format!(
                    " ...(ngDevMode ? {{ debugName: {quoted_debug_name} }} : /* istanbul ignore next */ {{}}) "
                )
            } else {
                format!(
                    " ...(ngDevMode ? {{ debugName: {quoted_debug_name} }} : /* istanbul ignore next */ {{}}),"
                )
            };
            self.edits.push(SpanEdit::replace(insert_pos, insert_pos, 20, text));
        } else {
            let call_end = tpos(call_node.end())?;
            if call_end == 0 || self.bytes[call_end - 1] != b')' {
                return None;
            }
            let close_paren = call_end - 1;
            if let Some(&last_arg) = args.last() {
                let after_last = skip_js_trivia(self.bytes, tpos(last_arg.end())?, close_paren);
                let (rep_start, rep_end) = if after_last == close_paren {
                    (close_paren, close_paren)
                } else if after_last < close_paren
                    && self.bytes[after_last] == b','
                    && skip_js_trivia(self.bytes, after_last + 1, close_paren) == close_paren
                {
                    (after_last, close_paren)
                } else {
                    // Unexpected trivia before `)` -> let AST fallback handle it.
                    return None;
                };
                let text = format!(
                    ", /* @ts-ignore */\n...(ngDevMode ? [{{ debugName: {quoted_debug_name} }}] : /* istanbul ignore next */ [])"
                );
                self.edits
                    .push(SpanEdit::replace(rep_start, rep_end, 20, text));
            } else {
                let prefix = if has_no_args && !is_required_input {
                    "undefined, "
                } else {
                    ""
                };
                let text = format!(
                    "/* @ts-ignore */\n...(ngDevMode ? [{prefix}{{ debugName: {quoted_debug_name} }}] : /* istanbul ignore next */ [])"
                );
                self.edits
                    .push(SpanEdit::replace(close_paren, close_paren, 20, text));
            }
        }
        Some(())
    }

    fn visit_member_name(&mut self, name_node: P<Node>) -> Option<()> {
        match name_node.kind() {
            Kind::Identifier => {
                let t = name_node.text();
                self.record_i_token(t);
                Some(())
            }
            Kind::StringLiteral | Kind::NumericLiteral | Kind::NoSubstitutionTemplateLiteral => {
                self.record_i_token(name_node.text());
                let name_end = tpos(name_node.end())?;
                let start = skip_js_trivia(self.bytes, tpos(name_node.pos())?, name_end);
                if name_node.kind() == Kind::NumericLiteral
                    && self.src[start..name_end].contains('_')
                {
                    return None;
                }
                Some(())
            }
            Kind::ComputedPropertyName => {
                self.visit_expr(name_node.as_computed_property_name().expression())
            }
            _ => None,
        }
    }

    fn visit_function_like_parts(
        &mut self,
        node: P<Node>,
        after_head: usize,
        is_ctor: bool,
        is_arrow: bool,
    ) -> Option<()> {
        let mut cursor = after_head;
        let tps = node.type_parameters();
        if !tps.is_empty() {
            let (open_a, close_a) = find_angle_bracket_span(self.bytes, cursor, tps)?;
            self.edits.push(SpanEdit::delete(open_a, close_a));
            cursor = close_a;
        }
        let body = node.body()?;
        let body_start = tpos(body.pos())?;
        let params = node.parameters();
        let open_paren_opt = {
            let p = skip_js_trivia(self.bytes, cursor, body_start);
            (p < body_start && self.bytes[p] == b'(').then_some(p)
        };
        if !is_arrow && open_paren_opt.is_none() {
            return None;
        }
        let params_end = if params.is_empty() {
            open_paren_opt.map_or(cursor, |op| op + 1)
        } else {
            self.visit_parameters(params, is_ctor, Some(cursor))?
        };
        if let Some(ret_ty) = node.type_node() {
            let after_close_paren =
                self.find_closing_paren_after_params(params_end, tpos(ret_ty.end())?)?;
            let (cs, ce) = find_colon_type_span(self.bytes, after_close_paren, ret_ty)?;
            self.edits.push(SpanEdit::delete(cs, ce));
        }
        if body.kind() == Kind::Block {
            self.visit_block(body)
        } else {
            self.visit_expr(body)
        }
    }

    fn visit_block(&mut self, block: P<Node>) -> Option<()> {
        let mut ok = true;
        block.for_each_child(&mut |stmt| {
            if self.visit_stmt(stmt).is_none() {
                ok = false;
                return true;
            }
            false
        });
        ok.then_some(())
    }

    #[allow(clippy::too_many_lines)]
    fn visit_stmt(&mut self, stmt: P<Node>) -> Option<()> {
        let k = stmt.kind();
        let s_end = tpos(stmt.end())?;
        let s_tok = skip_js_trivia(self.bytes, tpos(stmt.pos())?, s_end);
        match k {
            Kind::InterfaceDeclaration | Kind::TypeAliasDeclaration => {
                let (ds, de) = line_delete_bounds(self.bytes, s_tok, s_end);
                self.edits.push(SpanEdit::delete(ds, de));
                Some(())
            }
            Kind::EmptyStatement | Kind::DebuggerStatement => Some(()),
            Kind::Block => self.visit_block(stmt),
            Kind::VariableStatement => {
                let mods = stmt.modifier_nodes();
                if mods.iter().any(|&m| m.kind() == Kind::DeclareKeyword) {
                    let (ds, de) = line_delete_bounds(self.bytes, s_tok, s_end);
                    self.edits.push(SpanEdit::delete(ds, de));
                    return Some(());
                }
                for &m in mods {
                    if m.kind() != Kind::ExportKeyword {
                        return None;
                    }
                }
                let decl_list = stmt.as_variable_statement().declaration_list();
                if decl_list.flags().intersects(tsrs_ast::NodeFlags::Using) {
                    return None;
                }
                for &vd_node in decl_list.as_variable_declaration_list().declarations().nodes() {
                    let vd = vd_node.as_variable_declaration();
                    let v_name = vd.name();
                    self.check_binding_name(v_name)?;
                    let name_end = tpos(v_name.end())?;
                    if let Some(ty) = vd.type_() {
                        self.edits
                            .push(SpanEdit::delete(name_end, tpos(ty.end())?));
                    } else if let Some(excl) = vd.exclamation_token() {
                        self.edits
                            .push(SpanEdit::delete(name_end, tpos(excl.end())?));
                    }
                    if let Some(init) = vd.initializer() {
                        if self.verified_signals.contains(&init)
                            && (is_identifier(v_name) || tsrs_ast::is_private_identifier(v_name))
                        {
                            self.emit_signal_debug_name_edit(init, v_name.text())?;
                        }
                        self.visit_expr(init)?;
                    }
                }
                Some(())
            }
            Kind::FunctionDeclaration => {
                let mods = stmt.modifier_nodes();
                if mods.iter().any(|&m| m.kind() == Kind::DeclareKeyword) || stmt.body().is_none() {
                    let (ds, de) = line_delete_bounds(self.bytes, s_tok, s_end);
                    self.edits.push(SpanEdit::delete(ds, de));
                    return Some(());
                }
                for &m in mods {
                    if !matches!(
                        m.kind(),
                        Kind::ExportKeyword | Kind::DefaultKeyword | Kind::AsyncKeyword
                    ) {
                        return None;
                    }
                }
                let fd = stmt.as_function_declaration();
                let after_head = {
                    let fn_name = fd.name()?;
                    self.check_binding_name(fn_name)?;
                    tpos(fn_name.end())?
                };
                self.visit_function_like_parts(stmt, after_head, false, false)
            }
            Kind::ExpressionStatement => {
                let expr = stmt.as_expression_statement().expression();
                if tsrs_ast::is_binary_expression(expr) {
                    let bin = expr.as_binary_expression();
                    if bin.operator_token().kind() == Kind::EqualsToken
                        && tsrs_ast::is_property_access_expression(bin.left())
                        && is_identifier(bin.left().as_property_access_expression().name())
                        && self.verified_signals.contains(&bin.right())
                    {
                        let prop_name = bin.left().as_property_access_expression().name().text();
                        self.emit_signal_debug_name_edit(bin.right(), prop_name)?;
                    }
                }
                self.visit_expr(expr)
            }
            Kind::ReturnStatement | Kind::ThrowStatement => {
                if let Some(e) = stmt.expression() {
                    self.visit_expr(e)?;
                }
                Some(())
            }
            Kind::IfStatement => {
                let ifs = stmt.as_if_statement();
                self.visit_expr(ifs.expression())?;
                self.visit_stmt(ifs.then_statement())?;
                if let Some(el) = ifs.else_statement() {
                    self.visit_stmt(el)?;
                }
                Some(())
            }
            Kind::WhileStatement | Kind::DoStatement => {
                let mut ok = true;
                stmt.for_each_child(&mut |ch| {
                    let res = if tsrs_ast::is_statement_but_not_declaration(ch)
                        || ch.kind() == Kind::Block
                    {
                        self.visit_stmt(ch)
                    } else {
                        self.visit_expr(ch)
                    };
                    if res.is_none() {
                        ok = false;
                        return true;
                    }
                    false
                });
                ok.then_some(())
            }
            Kind::ForStatement | Kind::ForOfStatement | Kind::ForInStatement => {
                let mut ok = true;
                stmt.for_each_child(&mut |ch| {
                    if ch.kind() == Kind::AwaitKeyword {
                        return false;
                    }
                    let res = if ch.kind() == Kind::VariableDeclarationList {
                        if ch.flags().intersects(tsrs_ast::NodeFlags::Using) {
                            None
                        } else {
                            let mut list_ok = true;
                            for &vd_node in ch.as_variable_declaration_list().declarations().nodes()
                            {
                                let vd = vd_node.as_variable_declaration();
                                if self.check_binding_name(vd.name()).is_none() {
                                    list_ok = false;
                                    break;
                                }
                                let Some(ne) = tpos(vd.name().end()) else {
                                    list_ok = false;
                                    break;
                                };
                                if let Some(ty) = vd.type_() {
                                    let Some(te) = tpos(ty.end()) else {
                                        list_ok = false;
                                        break;
                                    };
                                    self.edits.push(SpanEdit::delete(ne, te));
                                } else if let Some(ex) = vd.exclamation_token() {
                                    let Some(ee) = tpos(ex.end()) else {
                                        list_ok = false;
                                        break;
                                    };
                                    self.edits.push(SpanEdit::delete(ne, ee));
                                }
                                if let Some(init) = vd.initializer()
                                    && self.visit_expr(init).is_none()
                                {
                                    list_ok = false;
                                    break;
                                }
                            }
                            list_ok.then_some(())
                        }
                    } else if tsrs_ast::is_statement_but_not_declaration(ch)
                        || ch.kind() == Kind::Block
                    {
                        self.visit_stmt(ch)
                    } else {
                        self.visit_expr(ch)
                    };
                    if res.is_none() {
                        ok = false;
                        return true;
                    }
                    false
                });
                ok.then_some(())
            }
            Kind::SwitchStatement => {
                let sw = stmt.as_switch_statement();
                self.visit_expr(sw.expression())?;
                let mut ok = true;
                sw.case_block().for_each_child(&mut |clause| {
                    clause.for_each_child(&mut |ch| {
                        let res = if matches!(
                            ch.kind(),
                            Kind::InterfaceDeclaration
                                | Kind::TypeAliasDeclaration
                                | Kind::VariableStatement
                                | Kind::FunctionDeclaration
                                | Kind::Block
                        ) || tsrs_ast::is_statement_but_not_declaration(ch)
                        {
                            self.visit_stmt(ch)
                        } else {
                            self.visit_expr(ch)
                        };
                        if res.is_none() {
                            ok = false;
                            return true;
                        }
                        false
                    });
                    !ok
                });
                ok.then_some(())
            }
            Kind::TryStatement => {
                let tr = stmt.as_try_statement();
                self.visit_block(tr.try_block())?;
                if let Some(cc) = tr.catch_clause() {
                    if let Some(vd_node) = cc.as_catch_clause().variable_declaration() {
                        let vd = vd_node.as_variable_declaration();
                        self.check_binding_name(vd.name())?;
                        if let Some(ty) = vd.type_() {
                            self.edits.push(SpanEdit::delete(
                                tpos(vd.name().end())?,
                                tpos(ty.end())?,
                            ));
                        }
                    }
                    self.visit_block(cc.as_catch_clause().block())?;
                }
                if let Some(fb) = tr.finally_block() {
                    self.visit_block(fb)?;
                }
                Some(())
            }
            Kind::BreakStatement | Kind::ContinueStatement => {
                if stmt.label().is_some() {
                    return None;
                }
                Some(())
            }
            _ => None,
        }
    }

    #[allow(clippy::too_many_lines)]
    fn visit_expr(&mut self, expr: P<Node>) -> Option<()> {
        match expr.kind() {
            Kind::Identifier => {
                let t: &'a str = unsafe { std::mem::transmute::<&str, &'a str>(expr.text()) };
                self.check_not_const_enum(t)?;
                self.record_i_token(t);
                self.user_used_idents.insert(t);
                Some(())
            }
            Kind::TrueKeyword
            | Kind::FalseKeyword
            | Kind::NullKeyword
            | Kind::ThisKeyword
            | Kind::SuperKeyword
            | Kind::ImportKeyword => Some(()),
            Kind::StringLiteral | Kind::NoSubstitutionTemplateLiteral => {
                let t = expr.text();
                self.check_not_const_enum(t)?;
                self.record_i_token(t);
                Some(())
            }
            Kind::NumericLiteral => {
                let expr_end = tpos(expr.end())?;
                let start = skip_js_trivia(self.bytes, tpos(expr.pos())?, expr_end);
                if self.src[start..expr_end].contains('_') {
                    return None;
                }
                Some(())
            }
            Kind::BigIntLiteral | Kind::RegularExpressionLiteral => Some(()),
            Kind::TemplateExpression => {
                let mut ok = true;
                expr.for_each_child(&mut |ch| {
                    if ch.kind() == Kind::TemplateHead {
                        return false;
                    }
                    if ch.kind() == Kind::TemplateSpan {
                        if self
                            .visit_expr(ch.as_template_span().expression())
                            .is_none()
                        {
                            ok = false;
                            return true;
                        }
                        return false;
                    }
                    ok = false;
                    true
                });
                ok.then_some(())
            }
            Kind::PropertyAccessExpression => {
                let pa = expr.as_property_access_expression();
                self.visit_expr(pa.expression())?;
                let name = pa.name();
                if tsrs_ast::is_private_identifier(name) {
                    return None;
                }
                self.record_i_token(name.text());
                Some(())
            }
            Kind::ElementAccessExpression => {
                let ea = expr.as_element_access_expression();
                self.visit_expr(ea.expression())?;
                self.visit_expr(ea.argument_expression())
            }
            Kind::CallExpression => {
                let call = expr.as_call_expression();
                let callee = call.expression();
                self.visit_expr(callee)?;
                let mut after_callee = tpos(callee.end())?;
                if let Some(qd) = call.question_dot_token() {
                    after_callee = tpos(qd.end())?;
                }
                let targs = expr.type_arguments();
                if !targs.is_empty() {
                    let (oa, ca) = find_angle_bracket_span(self.bytes, after_callee, targs)?;
                    self.edits.push(SpanEdit::delete(oa, ca));
                }
                for &arg in call.arguments().nodes() {
                    self.visit_expr(arg)?;
                }
                Some(())
            }
            Kind::NewExpression => {
                let ne = expr.as_new_expression();
                let callee = ne.expression();
                self.visit_expr(callee)?;
                let targs = expr.type_arguments();
                if !targs.is_empty() {
                    let (oa, ca) =
                        find_angle_bracket_span(self.bytes, tpos(callee.end())?, targs)?;
                    self.edits.push(SpanEdit::delete(oa, ca));
                }
                if let Some(args) = ne.arguments() {
                    for &arg in args.nodes() {
                        self.visit_expr(arg)?;
                    }
                }
                Some(())
            }
            Kind::TaggedTemplateExpression => {
                let tte = expr.as_tagged_template_expression();
                let tag = tte.tag();
                self.visit_expr(tag)?;
                let targs = expr.type_arguments();
                if !targs.is_empty() {
                    let (oa, ca) =
                        find_angle_bracket_span(self.bytes, tpos(tag.end())?, targs)?;
                    self.edits.push(SpanEdit::delete(oa, ca));
                }
                self.visit_expr(tte.template())
            }
            Kind::ParenthesizedExpression => {
                self.visit_expr(expr.as_parenthesized_expression().expression())
            }
            Kind::ArrayLiteralExpression => {
                for &el in expr.as_array_literal_expression().elements().nodes() {
                    if el.kind() != Kind::OmittedExpression {
                        self.visit_expr(el)?;
                    }
                }
                Some(())
            }
            Kind::SpreadElement => self.visit_expr(expr.as_spread_element().expression()),
            Kind::ObjectLiteralExpression => {
                for &prop in expr.as_object_literal_expression().properties().nodes() {
                    match prop.kind() {
                        Kind::PropertyAssignment => {
                            let pa = prop.as_property_assignment();
                            self.visit_member_name(pa.name())?;
                            self.visit_expr(pa.initializer())?;
                        }
                        Kind::ShorthandPropertyAssignment => {
                            let spa = prop.as_shorthand_property_assignment();
                            if spa.object_assignment_initializer().is_some() {
                                return None;
                            }
                            self.visit_expr(spa.name())?;
                        }
                        Kind::SpreadAssignment => {
                            self.visit_expr(prop.as_spread_assignment().expression())?;
                        }
                        Kind::MethodDeclaration => {
                            if !prop.modifier_nodes().iter().all(|&m| m.kind() == Kind::AsyncKeyword)
                            {
                                return None;
                            }
                            let md = prop.as_method_declaration();
                            if md.postfix_token().is_some() {
                                return None;
                            }
                            self.visit_member_name(md.name())?;
                            self.visit_function_like_parts(
                                prop,
                                tpos(md.name().end())?,
                                false,
                                false,
                            )?;
                        }
                        Kind::GetAccessor | Kind::SetAccessor => {
                            if !prop.modifier_nodes().is_empty() {
                                return None;
                            }
                            let m_name = prop.name()?;
                            self.visit_member_name(m_name)?;
                            self.visit_function_like_parts(
                                prop,
                                tpos(m_name.end())?,
                                false,
                                false,
                            )?;
                        }
                        _ => return None,
                    }
                }
                Some(())
            }
            Kind::ArrowFunction => {
                for &m in expr.modifier_nodes() {
                    if m.kind() != Kind::AsyncKeyword {
                        return None;
                    }
                }
                let start_hint = match expr.modifier_nodes().last() {
                    Some(&m) => tpos(m.end())?,
                    None => skip_js_trivia(self.bytes, tpos(expr.pos())?, tpos(expr.end())?),
                };
                self.visit_function_like_parts(expr, start_hint, false, true)
            }
            Kind::FunctionExpression => {
                for &m in expr.modifier_nodes() {
                    if m.kind() != Kind::AsyncKeyword {
                        return None;
                    }
                }
                let fe = expr.as_function_expression();
                if fe.asterisk_token().is_some() {
                    return None;
                }
                let after_head = if let Some(fn_name) = fe.name() {
                    self.check_binding_name(fn_name)?;
                    tpos(fn_name.end())?
                } else {
                    let kw_pos = match expr.modifier_nodes().last() {
                        Some(&m) => tpos(m.end())?,
                        None => tpos(expr.pos())?,
                    };
                    let fn_kw = skip_js_trivia(self.bytes, kw_pos, tpos(expr.end())?);
                    if !self.src[fn_kw..].starts_with("function") {
                        return None;
                    }
                    fn_kw + "function".len()
                };
                self.visit_function_like_parts(expr, after_head, false, false)
            }
            Kind::BinaryExpression => {
                let bin = expr.as_binary_expression();
                self.visit_expr(bin.left())?;
                self.visit_expr(bin.right())
            }
            Kind::PrefixUnaryExpression => {
                self.visit_expr(expr.as_prefix_unary_expression().operand())
            }
            Kind::PostfixUnaryExpression => {
                self.visit_expr(expr.as_postfix_unary_expression().operand())
            }
            Kind::ConditionalExpression => {
                let ce = expr.as_conditional_expression();
                self.visit_expr(ce.condition())?;
                self.visit_expr(ce.when_true())?;
                self.visit_expr(ce.when_false())
            }
            Kind::DeleteExpression
            | Kind::TypeOfExpression
            | Kind::VoidExpression
            | Kind::AwaitExpression => self.visit_expr(expr.expression()?),
            Kind::YieldExpression => {
                if let Some(inner) = expr.expression() {
                    self.visit_expr(inner)?;
                }
                Some(())
            }
            Kind::AsExpression | Kind::SatisfiesExpression | Kind::NonNullExpression => {
                let inner = expr.expression()?;
                self.visit_expr(inner)?;
                self.edits
                    .push(SpanEdit::delete(tpos(inner.end())?, tpos(expr.end())?));
                Some(())
            }
            Kind::ExpressionWithTypeArguments => {
                let inner = expr.expression()?;
                self.visit_expr(inner)?;
                if !expr.type_arguments().is_empty() {
                    self.edits
                        .push(SpanEdit::delete(tpos(inner.end())?, tpos(expr.end())?));
                }
                Some(())
            }
            _ => None,
        }
    }

    fn visit_top_level_class(&mut self, stmt: P<Node>) -> Option<Option<(&'a str, ScannedClassSpan)>> {
        let s_end = tpos(stmt.end())?;
        let s_tok = skip_js_trivia(self.bytes, tpos(stmt.pos())?, s_end);
        let mods = stmt.modifier_nodes();
        if mods.iter().any(|&m| m.kind() == Kind::DeclareKeyword) {
            if self.prepared.class_compilation_map.contains_key(&stmt) {
                return None;
            }
            let (ds, de) = line_delete_bounds(self.bytes, s_tok, s_end);
            self.edits.push(SpanEdit::delete(ds, de));
            return Some(None);
        }

        let to_remove = self
            .prepared
            .class_decorators_to_remove
            .get(&stmt)
            .map_or(&[][..], Vec::as_slice);
        for &m in mods {
            let mk = m.kind();
            let me = tpos(m.end())?;
            let ms = skip_js_trivia(self.bytes, tpos(m.pos())?, me);
            match mk {
                Kind::Decorator => {
                    if !to_remove.contains(&m) {
                        return None;
                    }
                    let (ds, de) = line_delete_bounds(self.bytes, ms, me);
                    self.edits.push(SpanEdit::delete(ds, de));
                }
                Kind::AbstractKeyword => {
                    self.edits
                        .push(SpanEdit::delete(ms, skip_spaces_tabs(self.bytes, me)));
                }
                Kind::ExportKeyword | Kind::DefaultKeyword => {}
                _ => return None,
            }
        }

        let cd = stmt.as_class_declaration();
        let cls_name_node = cd.name()?;
        let cls_name: &'a str =
            unsafe { std::mem::transmute::<&str, &'a str>(cls_name_node.text()) };
        self.check_binding_name(cls_name_node)?;

        let mut header_cursor = tpos(cls_name_node.end())?;
        let tps = stmt.type_parameters();
        if !tps.is_empty() {
            let (oa, ca) = find_angle_bracket_span(self.bytes, header_cursor, tps)?;
            self.edits.push(SpanEdit::delete(oa, ca));
            header_cursor = ca;
        }
        if let Some(hcs) = cd.heritage_clauses() {
            for &hc_node in hcs.nodes() {
                let hc = hc_node.as_heritage_clause();
                let hc_end = tpos(hc_node.end())?;
                if hc.token() == Kind::ImplementsKeyword {
                    let tok_s = skip_js_trivia(self.bytes, tpos(hc_node.pos())?, hc_end);
                    let ws_before = if tok_s > header_cursor
                        && self.bytes[header_cursor..tok_s]
                            .iter()
                            .all(|&b| b == b' ' || b == b'\t' || b == b'\n')
                    {
                        header_cursor
                    } else {
                        tok_s
                    };
                    self.edits.push(SpanEdit::delete(ws_before, hc_end));
                } else if hc.token() == Kind::ExtendsKeyword {
                    for &ewta in hc.types().nodes() {
                        let base_expr = ewta.expression()?;
                        self.visit_expr(base_expr)?;
                        let targs = ewta.type_arguments();
                        if !targs.is_empty() {
                            let (oa, ca) = find_angle_bracket_span(
                                self.bytes,
                                tpos(base_expr.end())?,
                                targs,
                            )?;
                            self.edits.push(SpanEdit::delete(oa, ca));
                        }
                    }
                } else {
                    return None;
                }
                header_cursor = hc_end;
            }
        }

        if s_end == 0 || self.bytes[s_end - 1] != b'}' {
            return None;
        }
        let close_brace = s_end - 1;
        let open_brace = skip_js_trivia(self.bytes, header_cursor, close_brace);
        if open_brace >= close_brace || self.bytes[open_brace] != b'{' {
            return None;
        }

        for &member in stmt.members() {
            let mk = member.kind();
            let m_end = tpos(member.end())?;
            let m_tok = skip_js_trivia(self.bytes, tpos(member.pos())?, m_end);
            match mk {
                Kind::SemicolonClassElement => {}
                Kind::IndexSignature => {
                    let (ds, de) = line_delete_bounds(self.bytes, m_tok, m_end);
                    self.edits.push(SpanEdit::delete(ds, de));
                }
                Kind::PropertyDeclaration => {
                    let m_mods = member.modifier_nodes();
                    if m_mods
                        .iter()
                        .any(|&m| matches!(m.kind(), Kind::DeclareKeyword | Kind::AbstractKeyword))
                    {
                        let (ds, de) = line_delete_bounds(self.bytes, m_tok, m_end);
                        self.edits.push(SpanEdit::delete(ds, de));
                        continue;
                    }
                    let pd = member.as_property_declaration();
                    let Some(init) = pd.initializer() else {
                        // Let TypeScript's type eraser handle uninitialized properties (`useDefineForClassFields` edge cases).
                        return None;
                    };
                    self.strip_member_or_param_modifiers(member, false)?;
                    let m_name = pd.name();
                    self.visit_member_name(m_name)?;
                    let name_end = tpos(m_name.end())?;
                    if let Some(ty) = pd.type_() {
                        self.edits
                            .push(SpanEdit::delete(name_end, tpos(ty.end())?));
                    } else if let Some(post) = pd.postfix_token() {
                        self.edits
                            .push(SpanEdit::delete(name_end, tpos(post.end())?));
                    }
                    if self.verified_signals.contains(&init) && is_identifier(m_name) {
                        self.emit_signal_debug_name_edit(init, m_name.text())?;
                    }
                    self.visit_expr(init)?;
                }
                Kind::MethodDeclaration | Kind::GetAccessor | Kind::SetAccessor => {
                    if member.body().is_none()
                        || member
                            .modifier_nodes()
                            .iter()
                            .any(|&m| m.kind() == Kind::DeclareKeyword)
                    {
                        let (ds, de) = line_delete_bounds(self.bytes, m_tok, m_end);
                        self.edits.push(SpanEdit::delete(ds, de));
                        continue;
                    }
                    if mk == Kind::MethodDeclaration
                        && member.as_method_declaration().asterisk_token().is_some()
                    {
                        return None;
                    }
                    self.strip_member_or_param_modifiers(member, false)?;
                    let m_name = member.name()?;
                    self.visit_member_name(m_name)?;
                    let mut after_name = tpos(m_name.end())?;
                    if mk == Kind::MethodDeclaration
                        && let Some(post) = member.as_method_declaration().postfix_token()
                    {
                        let post_end = tpos(post.end())?;
                        self.edits.push(SpanEdit::delete(after_name, post_end));
                        after_name = post_end;
                    }
                    self.visit_function_like_parts(member, after_name, false, false)?;
                }
                Kind::Constructor => {
                    if member.body().is_none() {
                        let (ds, de) = line_delete_bounds(self.bytes, m_tok, m_end);
                        self.edits.push(SpanEdit::delete(ds, de));
                        continue;
                    }
                    self.strip_member_or_param_modifiers(member, false)?;
                    let kw_from = match member.modifier_nodes().last() {
                        Some(&m) => tpos(m.end())?,
                        None => m_tok,
                    };
                    let ctor_kw = skip_js_trivia(self.bytes, kw_from, m_end);
                    if !self.src[ctor_kw..].starts_with("constructor") {
                        return None;
                    }
                    self.visit_function_like_parts(
                        member,
                        ctor_kw + "constructor".len(),
                        true,
                        false,
                    )?;
                }
                _ => return None,
            }
        }

        let after_line = after_stmt_line(self.bytes, s_end);
        Some(Some((
            cls_name,
            ScannedClassSpan {
                open_brace,
                close_brace,
                after_line,
            },
        )))
    }
}

/// Zero-AST-clone ES2022+ ESM JavaScript emitter: walks `prepared.file` (`orig_sf`) **once**
/// read-only, erasing TypeScript type annotations/modifiers/Angular decorators via exact byte
/// spans, injecting `ngDevMode` signal `debugName` metadata, eliding unused/type-only/deferrable
/// imports, and splicing Ivy `import * as i0`, `ConstantPool`, `static ɵfac/ɵcmp`, and
/// `ɵsetClassMetadata` directly into a single output buffer without allocating `EmitContext`,
/// `NodeFactory`, `TypeEraserTransformer`, or `tsrs_printer::Printer`!
///
/// Automatically returns `None` on any non-standard TypeScript construct so the caller falls back
/// cleanly to `lower_user_sf_fast_es2022`.
#[allow(clippy::too_many_lines)]
pub fn try_emit_es2022_from_orig_sf_spans(
    prepared: &PreparedIvyTransform,
    ts_options: P<CompilerOptions>,
    const_enum_names: &FxHashSet<&'static str>,
) -> Option<String> {
    use tsrs_core::{ModuleKind, ScriptTarget};

    if prepared.is_closure_compiler_enabled
        || ts_options.get_emit_script_target() < ScriptTarget::ES2022
        || ts_options.use_define_for_class_fields.is_false()
        || ts_options.emit_decorator_metadata.is_true()
        || ts_options.verbatim_module_syntax.is_true()
        || ts_options.remove_comments.is_true()
        || ts_options.source_map.is_true()
        || ts_options.inline_source_map.is_true()
        || ts_options.inline_sources.is_true()
        || !matches!(
            ts_options.get_emit_module_kind(),
            ModuleKind::ES2015 | ModuleKind::ES2020 | ModuleKind::ES2022 | ModuleKind::ES_NEXT
        )
    {
        return None;
    }

    let orig_sf = prepared.file;
    if tsrs_ast::is_in_js_file(Some(orig_sf.as_node())) {
        return None;
    }
    let src = orig_sf.text();
    if src.contains("@fileoverview")
        || src.contains("@license")
        || src.contains('\r')
        || slice_has_non_bmp_or_replacement(src)
    {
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

    let bytes = src.as_bytes();
    let empty_signals = FxHashSet::default();
    let verified_signals = prepared
        .verified_signal_calls
        .as_ref()
        .unwrap_or(&empty_signals);

    // Pre-scan top-level `ImportDeclaration`s and check ESM eligibility.
    let mut imported_names: FxHashSet<&str> = FxHashSet::default();
    let mut import_decls: Vec<SpanImportDecl<'_>> = Vec::new();
    let mut has_esm_syntax = false;
    let mut seen_non_import = false;

    for &stmt in orig_sf.statements().nodes() {
        let sk = stmt.kind();
        if matches!(
            sk,
            Kind::ExportDeclaration
                | Kind::ExportAssignment
                | Kind::ImportEqualsDeclaration
                | Kind::ModuleDeclaration
                | Kind::EnumDeclaration
                | Kind::NamespaceExportDeclaration
        ) {
            return None;
        }
        if stmt
            .modifier_nodes()
            .iter()
            .any(|&m| m.kind() == Kind::ExportKeyword)
        {
            has_esm_syntax = true;
        }
        if tsrs_ast::is_import_declaration(stmt) {
            if seen_non_import {
                // Non-leading import declaration -> let full AST pipeline handle ordering.
                return None;
            }
            has_esm_syntax = true;
            let id = stmt.as_import_declaration();
            if id.attributes().is_some() || !stmt.modifier_nodes().is_empty() {
                return None;
            }
            let mod_spec = id.module_specifier();
            if !tsrs_ast::is_string_literal(mod_spec) {
                return None;
            }
            let mod_end = tpos(mod_spec.end())?;
            let mod_start = skip_js_trivia(bytes, tpos(mod_spec.pos())?, mod_end);
            let module_raw = &src[mod_start..mod_end];
            let s_end = tpos(stmt.end())?;
            let s_tok = skip_js_trivia(bytes, tpos(stmt.pos())?, s_end);
            let line_del = line_delete_bounds(bytes, s_tok, s_end);
            let after_line = after_stmt_line(bytes, s_end);
            let is_deferrable = prepared.deferrable_imports.contains(&stmt);

            if let Some(clause) = id.import_clause() {
                let ic = clause.as_import_clause();
                let is_type_only_clause = ic.phase_modifier() == Kind::TypeKeyword;
                let default_name = ic.name().map(|n| n.text());
                if let Some(dn) = default_name
                    && !is_deferrable
                {
                    imported_names.insert(dn);
                }
                let bindings = match ic.named_bindings() {
                    None => SpanImportBindings::None,
                    Some(nb) if tsrs_ast::is_namespace_import(nb) => {
                        let ns_n = nb.as_namespace_import().name().text();
                        if !is_deferrable {
                            imported_names.insert(ns_n);
                        }
                        SpanImportBindings::Namespace(ns_n)
                    }
                    Some(nb) if tsrs_ast::is_named_imports(nb) => {
                        let elems = nb.as_named_imports().elements().nodes();
                        let mut specs = Vec::with_capacity(elems.len());
                        for &el in elems {
                            let sp = el.as_import_specifier();
                            let orig_name = sp.property_name().unwrap_or_else(|| sp.name()).text();
                            if !const_enum_names.is_empty() && const_enum_names.contains(orig_name)
                            {
                                return None;
                            }
                            let local_name = sp.name().text();
                            if !is_deferrable {
                                imported_names.insert(local_name);
                            }
                            let el_end = tpos(el.end())?;
                            let sp_start = skip_js_trivia(bytes, tpos(el.pos())?, el_end);
                            specs.push(SpanImportSpecifier {
                                is_type_only: sp.is_type_only(),
                                local_name,
                                raw_slice: &src[sp_start..el_end],
                            });
                        }
                        SpanImportBindings::Named(specs)
                    }
                    Some(_) => return None,
                };
                import_decls.push(SpanImportDecl {
                    stmt,
                    line_del,
                    tok_start: s_tok,
                    stmt_end: s_end,
                    after_line,
                    is_side_effect: false,
                    is_type_only_clause,
                    is_deferrable,
                    default_name,
                    bindings,
                    module_raw,
                });
            } else {
                import_decls.push(SpanImportDecl {
                    stmt,
                    line_del,
                    tok_start: s_tok,
                    stmt_end: s_end,
                    after_line,
                    is_side_effect: true,
                    is_type_only_clause: false,
                    is_deferrable,
                    default_name: None,
                    bindings: SpanImportBindings::None,
                    module_raw,
                });
            }
        } else {
            seen_non_import = true;
        }
    }

    if !has_esm_syntax {
        return None;
    }

    let mut collector = SpanEraseCollector {
        src,
        bytes,
        prepared,
        verified_signals,
        const_enum_names,
        imported_names,
        user_used_idents: FxHashSet::default(),
        used_i_tokens: FxHashSet::default(),
        edits: Vec::with_capacity(32),
    };

    for imp in &import_decls {
        collector.record_i_token(imp.stmt.as_import_declaration().module_specifier().text());
        if let Some(dn) = imp.default_name {
            collector.record_i_token(dn);
        }
        match &imp.bindings {
            SpanImportBindings::Namespace(ns) => collector.record_i_token(ns),
            SpanImportBindings::Named(specs) => {
                for s in specs {
                    collector.record_i_token(s.local_name);
                }
            }
            SpanImportBindings::None => {}
        }
    }

    let mut compiled_classes_ordered: Vec<(
        &str,
        ScannedClassSpan,
        &[super::api::CompileResult],
    )> = Vec::with_capacity(prepared.class_compilation_map.len());
    let mut seen_class_names: FxHashSet<&str> = FxHashSet::default();

    for &stmt in orig_sf.statements().nodes() {
        if tsrs_ast::is_import_declaration(stmt) {
            continue;
        }
        if is_class_declaration(stmt) {
            if let Some((cls_name, cls_span)) = collector.visit_top_level_class(stmt)? {
                if !seen_class_names.insert(cls_name) {
                    return None;
                }
                if let Some(results) = prepared.class_compilation_map.get(&stmt) {
                    compiled_classes_ordered.push((cls_name, cls_span, results.as_slice()));
                }
            }
        } else {
            collector.visit_stmt(stmt)?;
        }
    }

    if compiled_classes_ordered.len() != prepared.class_compilation_map.len() {
        return None;
    }

    // Emit Ivy `OutputAst` in a SINGLE pass, checking `wrapped_ts_node_needs_lowering` inline!
    let mut fast_imports = FastNamespaceImports::from_used_i_tokens(collector.used_i_tokens);
    for mod_name in &prepared.extra_side_effect_imports {
        fast_imports.add_side_effect(mod_name);
    }
    let mut emitter = DirectJsEmitter::new(
        orig_sf,
        ts_options,
        None,
        Some(const_enum_names),
        fast_imports,
    );

    let mut rendered_classes: Vec<(ScannedClassSpan, String, String)> =
        Vec::with_capacity(compiled_classes_ordered.len());
    for (_, cls_span, results) in &compiled_classes_ordered {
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
            if emitter.bailed_needs_lowering {
                return None;
            }
            static_fields_js.push_str(";\n");

            for stmt in &field.statements {
                emitter.emit_stmt(stmt, 0, &mut after_stmts_js);
                if emitter.bailed_needs_lowering {
                    return None;
                }
            }
        }
        rendered_classes.push((*cls_span, static_fields_js, after_stmts_js));
    }

    let mut const_pool_js = String::with_capacity(prepared.constant_pool.statements.len() * 128);
    for stmt in &prepared.constant_pool.statements {
        emitter.emit_stmt(stmt, 0, &mut const_pool_js);
        if emitter.bailed_needs_lowering {
            return None;
        }
    }

    if !emitter.used_default_imports.is_empty() {
        return None;
    }

    let is_ident_used = |name: &str| -> bool {
        collector.user_used_idents.contains(name) || emitter.wrapped_ident_names.contains(name)
    };

    // Resolve `ImportDeclaration` elision / specifier pruning and determine `import_insert_offset`.
    let mut import_insert_offset = if src.starts_with("#!") {
        bytes
            .iter()
            .position(|&b| b == b'\n')
            .map_or(src.len(), |idx| idx + 1)
    } else {
        0usize
    };

    let mut edits = collector.edits;
    for imp in &import_decls {
        let _ = imp.stmt;
        if imp.is_deferrable || imp.is_type_only_clause {
            edits.push(SpanEdit::delete(imp.line_del.0, imp.line_del.1));
            continue;
        }
        if imp.is_side_effect {
            import_insert_offset = imp.after_line;
            continue;
        }

        let keep_default = imp.default_name.filter(|&dn| is_ident_used(dn));
        match &imp.bindings {
            SpanImportBindings::None => {
                if keep_default.is_some() {
                    import_insert_offset = imp.after_line;
                } else {
                    edits.push(SpanEdit::delete(imp.line_del.0, imp.line_del.1));
                }
            }
            SpanImportBindings::Namespace(ns) => {
                let keep_ns = is_ident_used(ns);
                match (keep_default, keep_ns) {
                    (None, false) => {
                        edits.push(SpanEdit::delete(imp.line_del.0, imp.line_del.1));
                    }
                    (Some(_), true) | (None, true) if imp.default_name.is_none() => {
                        import_insert_offset = imp.after_line;
                    }
                    (Some(_), true) => {
                        import_insert_offset = imp.after_line;
                    }
                    (Some(dn), false) => {
                        let rewritten = format!("import {dn} from {};", imp.module_raw);
                        edits.push(SpanEdit::replace(
                            imp.tok_start,
                            imp.stmt_end,
                            10,
                            rewritten,
                        ));
                        import_insert_offset = imp.after_line;
                    }
                    (None, true) => {
                        let rewritten = format!("import * as {ns} from {};", imp.module_raw);
                        edits.push(SpanEdit::replace(
                            imp.tok_start,
                            imp.stmt_end,
                            10,
                            rewritten,
                        ));
                        import_insert_offset = imp.after_line;
                    }
                }
            }
            SpanImportBindings::Named(specs) => {
                let kept_specs: Vec<&str> = specs
                    .iter()
                    .filter(|s| !s.is_type_only && is_ident_used(s.local_name))
                    .map(|s| s.raw_slice)
                    .collect();
                let all_specs_unchanged = kept_specs.len() == specs.len()
                    && keep_default.is_some() == imp.default_name.is_some();

                if kept_specs.is_empty() && keep_default.is_none() {
                    edits.push(SpanEdit::delete(imp.line_del.0, imp.line_del.1));
                } else if all_specs_unchanged {
                    import_insert_offset = imp.after_line;
                } else {
                    let mut rewritten = String::from("import ");
                    if let Some(dn) = keep_default {
                        rewritten.push_str(dn);
                        if !kept_specs.is_empty() {
                            rewritten.push_str(", ");
                        }
                    }
                    if !kept_specs.is_empty() {
                        rewritten.push_str("{ ");
                        rewritten.push_str(&kept_specs.join(", "));
                        rewritten.push_str(" }");
                    }
                    rewritten.push_str(" from ");
                    rewritten.push_str(imp.module_raw);
                    rewritten.push(';');
                    edits.push(SpanEdit::replace(imp.tok_start, imp.stmt_end, 10, rewritten));
                    import_insert_offset = imp.after_line;
                }
            }
        }
    }

    let mut imports_and_pool_js = String::new();
    if !emitter.imports.is_empty() {
        emitter.imports.render_imports_block(&mut imports_and_pool_js);
    }
    imports_and_pool_js.push_str(&const_pool_js);
    if !imports_and_pool_js.is_empty() {
        if import_insert_offset > 0 && bytes[import_insert_offset - 1] != b'\n' {
            imports_and_pool_js.insert(0, '\n');
        }
        edits.push(SpanEdit::replace(
            import_insert_offset,
            import_insert_offset,
            5,
            imports_and_pool_js,
        ));
    }

    // Add Ivy `static ɵfac/ɵcmp` and trailing `ɵsetClassMetadata` edits for each compiled class.
    for (span, static_js, after_js) in rendered_classes {
        if !static_js.is_empty() {
            let interior = &src[span.open_brace + 1..span.close_brace];
            let has_interior_edits = edits
                .iter()
                .any(|e| e.start > span.open_brace && e.end <= span.close_brace);
            if !has_interior_edits && interior.trim().is_empty() && !interior.contains('\n') {
                let mut block_rep = String::with_capacity(static_js.len() + 2);
                block_rep.push('\n');
                block_rep.push_str(&static_js);
                block_rep.push('}');
                edits.push(SpanEdit::replace(
                    span.open_brace + 1,
                    span.close_brace + 1,
                    900,
                    block_rep,
                ));
            } else {
                edits.push(SpanEdit::replace(
                    span.close_brace,
                    span.close_brace,
                    900,
                    static_js,
                ));
            }
        }
        if !after_js.is_empty() {
            let needs_nl = span.after_line > 0 && bytes[span.after_line - 1] != b'\n';
            let payload = if needs_nl {
                format!("\n{after_js}")
            } else {
                after_js
            };
            edits.push(SpanEdit::replace(span.after_line, span.after_line, 5, payload));
        }
    }

    edits.sort_by(|a, b| a.start.cmp(&b.start).then(a.order.cmp(&b.order)).then(a.end.cmp(&b.end)));

    // Verify strict disjointness of all spans; if any overlap ever occurred, bail out cleanly.
    let mut prev_end = 0usize;
    let mut extra_bytes = 0usize;
    for e in &edits {
        if e.start < prev_end || e.end < e.start || e.end > src.len() {
            return None;
        }
        prev_end = e.end;
        extra_bytes += e.replacement.len();
    }

    let mut out = String::with_capacity(src.len() + extra_bytes + 8);
    let mut cursor = 0usize;
    for e in edits {
        if e.start > cursor {
            out.push_str(&src[cursor..e.start]);
        }
        if e.order == 900 && e.start == e.end && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(&e.replacement);
        cursor = e.end;
    }
    if cursor < src.len() {
        out.push_str(&src[cursor..]);
    }
    if !out.ends_with('\n') {
        out.push('\n');
    }

    if slice_has_non_bmp_or_replacement(&out) {
        out = escape_replacement_and_astral_chars_str(&out);
    }

    Some(out)
}
