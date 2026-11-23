//! Comprehensive unit tests for `expression_parser` porting Angular's
//! `lexer_spec.ts`, `parser_spec.ts`, `serializer_spec.ts`, and `ast_spec.ts`.

use std::sync::Arc;

use crate::core::SecurityContext;
use crate::expression_parser::*;
use crate::util::{ParseLocation, ParseSourceFile, ParseSourceSpan};

fn fake_span() -> ParseSourceSpan {
    fake_span_with_url("foo.html")
}

fn fake_span_with_url(url: &str) -> ParseSourceSpan {
    let file = Arc::new(ParseSourceFile::new("", url));
    let start = ParseLocation::new(Arc::clone(&file), 0, 0, 0);
    let end = ParseLocation::new(file, 0, 0, 0);
    ParseSourceSpan::new(start, end)
}

fn lex(text: &str) -> Vec<Token> {
    Lexer::new().tokenize(text)
}

fn create_parser() -> Parser {
    Parser::new(Lexer::new())
}

fn parse_action(text: &str) -> ASTWithSource {
    create_parser().parse_action(text, &fake_span(), 0)
}

fn parse_binding(text: &str) -> ASTWithSource {
    create_parser().parse_binding(text, &fake_span(), 0)
}

fn parse_simple_binding(text: &str) -> ASTWithSource {
    create_parser().parse_simple_binding(text, &fake_span(), 0)
}

fn parse_interpolation(text: &str) -> Option<ASTWithSource> {
    create_parser().parse_interpolation(text, &fake_span(), 0, None)
}

// ============================================================================
// Test Unparser & Span Validator (matching Angular's test/expression_parser/utils)
// ============================================================================

struct Unparser;

impl AstVisitor for Unparser {
    type Result = String;

    fn visit_empty_expr(&mut self, _ast: &EmptyExpr) -> String {
        String::new()
    }

    fn visit_implicit_receiver(&mut self, _ast: &ImplicitReceiver) -> String {
        String::new()
    }

    fn visit_this_receiver(&mut self, _ast: &ThisReceiver) -> String {
        String::new()
    }

    fn visit_property_read(&mut self, ast: &PropertyRead) -> String {
        let recv = ast.receiver.visit(self);
        if matches!(
            *ast.receiver,
            AST::ImplicitReceiver(_) | AST::ThisReceiver(_)
        ) {
            format!("{recv}{}", ast.name)
        } else {
            format!("{recv}.{}", ast.name)
        }
    }

    fn visit_safe_property_read(&mut self, ast: &SafePropertyRead) -> String {
        format!("{}?.{}", ast.receiver.visit(self), ast.name)
    }

    fn visit_unary(&mut self, ast: &Unary) -> String {
        let inner = ast.expr.visit(self);
        if ast.is_prefix {
            let op_first = ast.operator.chars().next().unwrap_or_default();
            let space = if inner.starts_with(op_first) { " " } else { "" };
            format!("{}{}{}", ast.operator, space, inner)
        } else {
            format!("{}{}", inner, ast.operator)
        }
    }

    fn visit_binary(&mut self, ast: &Binary) -> String {
        format!(
            "{} {} {}",
            ast.left.visit(self),
            ast.operation,
            ast.right.visit(self)
        )
    }

    fn visit_chain(&mut self, ast: &Chain) -> String {
        let len = ast.expressions.len();
        let mut out = String::new();
        for (i, e) in ast.expressions.iter().enumerate() {
            out.push_str(&e.visit(self));
            out.push_str(if i + 1 == len { ";" } else { "; " });
        }
        out
    }

    fn visit_conditional(&mut self, ast: &Conditional) -> String {
        format!(
            "{} ? {} : {}",
            ast.condition.visit(self),
            ast.true_exp.visit(self),
            ast.false_exp.visit(self)
        )
    }

    fn visit_pipe(&mut self, ast: &BindingPipe) -> String {
        let mut out = format!("({} | {}", ast.exp.visit(self), ast.name);
        for arg in &ast.args {
            out.push(':');
            out.push_str(&arg.visit(self));
        }
        out.push(')');
        out
    }

    fn visit_call(&mut self, ast: &Call) -> String {
        let args = ast
            .args
            .iter()
            .map(|a| a.visit(self))
            .collect::<Vec<_>>()
            .join(", ");
        format!("{}({args})", ast.receiver.visit(self))
    }

    fn visit_safe_call(&mut self, ast: &SafeCall) -> String {
        let args = ast
            .args
            .iter()
            .map(|a| a.visit(self))
            .collect::<Vec<_>>()
            .join(", ");
        format!("{}?.({args})", ast.receiver.visit(self))
    }

    fn visit_interpolation(&mut self, ast: &Interpolation) -> String {
        let mut out = String::new();
        for (i, s) in ast.strings.iter().enumerate() {
            out.push_str(s);
            if let Some(expr) = ast.expressions.get(i) {
                out.push_str("{{ ");
                out.push_str(&expr.visit(self));
                out.push_str(" }}");
            }
        }
        out
    }

    fn visit_keyed_read(&mut self, ast: &KeyedRead) -> String {
        format!("{}[{}]", ast.receiver.visit(self), ast.key.visit(self))
    }

    fn visit_safe_keyed_read(&mut self, ast: &SafeKeyedRead) -> String {
        format!("{}?.[{}]", ast.receiver.visit(self), ast.key.visit(self))
    }

    fn visit_literal_array(&mut self, ast: &LiteralArray) -> String {
        let items = ast
            .expressions
            .iter()
            .map(|e| e.visit(self))
            .collect::<Vec<_>>()
            .join(", ");
        format!("[{items}]")
    }

    fn visit_literal_map(&mut self, ast: &LiteralMap) -> String {
        let items = ast
            .keys
            .iter()
            .zip(ast.values.iter())
            .map(|(k, v)| match k {
                LiteralMapKey::Spread(_) => format!("...{}", v.visit(self)),
                LiteralMapKey::Property(p) => {
                    let key_s = if p.quoted {
                        format!("\"{}\"", p.key.replace('\\', "\\\\").replace('"', "\\\""))
                    } else {
                        p.key.clone()
                    };
                    format!("{key_s}: {}", v.visit(self))
                }
            })
            .collect::<Vec<_>>()
            .join(", ");
        format!("{{{items}}}")
    }

    fn visit_literal_primitive(&mut self, ast: &LiteralPrimitive) -> String {
        match &ast.value {
            LiteralPrimitiveValue::String(s) => format!("\"{s}\""),
            other => other.to_string(),
        }
    }

    fn visit_prefix_not(&mut self, ast: &PrefixNot) -> String {
        format!("!{}", ast.expression.visit(self))
    }

    fn visit_typeof_expression(&mut self, ast: &TypeofExpression) -> String {
        format!("typeof {}", ast.expression.visit(self))
    }

    fn visit_void_expression(&mut self, ast: &VoidExpression) -> String {
        format!("void {}", ast.expression.visit(self))
    }

    fn visit_non_null_assert(&mut self, ast: &NonNullAssert) -> String {
        format!("{}!", ast.expression.visit(self))
    }

    fn visit_template_literal(&mut self, ast: &TemplateLiteral) -> String {
        let mut out = String::from("`");
        for (i, el) in ast.elements.iter().enumerate() {
            out.push_str(&el.text);
            if let Some(expr) = ast.expressions.get(i) {
                out.push_str("${");
                out.push_str(&expr.visit(self));
                out.push('}');
            }
        }
        out.push('`');
        out
    }

    fn visit_template_literal_element(&mut self, ast: &TemplateLiteralElement) -> String {
        ast.text.clone()
    }

    fn visit_tagged_template_literal(&mut self, ast: &TaggedTemplateLiteral) -> String {
        format!(
            "{}{}",
            ast.tag.visit(self),
            self.visit_template_literal(&ast.template)
        )
    }

    fn visit_parenthesized_expression(&mut self, ast: &ParenthesizedExpression) -> String {
        format!("({})", ast.expression.visit(self))
    }

    fn visit_regular_expression_literal(&mut self, ast: &RegularExpressionLiteral) -> String {
        format!("/{}/{}", ast.body, ast.flags.as_deref().unwrap_or(""))
    }

    fn visit_spread_element(&mut self, ast: &SpreadElement) -> String {
        format!("...{}", ast.expression.visit(self))
    }

    fn visit_arrow_function(&mut self, ast: &ArrowFunction) -> String {
        let params = if ast.parameters.len() == 1 {
            ast.parameters[0].name.clone()
        } else {
            let joined = ast
                .parameters
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            format!("({joined})")
        };
        format!("{params} => {}", ast.body.visit(self))
    }
}

fn unparse<T: AsRef<AST>>(ast: &T) -> String {
    let mut u = Unparser;
    ast.as_ref().visit(&mut u)
}

#[derive(Default)]
struct AstSpanValidator {
    root_len: usize,
    parent_span: Option<ParseSpan>,
}

impl RecursiveAstVisitor for AstSpanValidator {
    fn visit(&mut self, ast: &AST) {
        let sp = ast.span();
        assert!(
            sp.start <= sp.end && sp.end <= self.root_len,
            "Invalid AST span ({}, {}) outside input length {} for {}",
            sp.start,
            sp.end,
            self.root_len,
            unparse(ast)
        );
        if !matches!(
            ast,
            AST::EmptyExpr(_)
                | AST::ImplicitReceiver(_)
                | AST::NonNullAssert(_)
                | AST::ThisReceiver(_)
        ) {
            if let Some(parent) = self.parent_span {
                assert!(
                    sp.start >= parent.start && sp.end <= parent.end,
                    "Invalid AST span ({}, {}) not within parent ({}, {}) for {}",
                    sp.start,
                    sp.end,
                    parent.start,
                    parent.end,
                    unparse(ast)
                );
            }
            let prev = self.parent_span;
            self.parent_span = Some(sp);
            walk_ast(self, ast);
            self.parent_span = prev;
        } else {
            walk_ast(self, ast);
        }
    }
}

fn validate_ast(ast: &ASTWithSource) {
    let mut validator = AstSpanValidator {
        root_len: ast.source.as_deref().map_or(0, str::len),
        parent_span: None,
    };
    validator.visit(&ast.ast);
}

fn check_binding(exp: &str, expected: &str) {
    let ast = parse_binding(exp);
    assert!(
        ast.errors.is_empty(),
        "Unexpected errors for `{exp}`: {:?}",
        ast.errors
    );
    assert_eq!(unparse(&ast), expected, "for `{exp}`");
    validate_ast(&ast);
}

fn check_action(exp: &str, expected: &str) {
    let ast = parse_action(exp);
    assert!(
        ast.errors.is_empty(),
        "Unexpected errors for `{exp}`: {:?}",
        ast.errors
    );
    assert_eq!(unparse(&ast), expected, "for `{exp}`");
    validate_ast(&ast);
}

fn check_interpolation(exp: &str, expected: &str) {
    let ast =
        parse_interpolation(exp).unwrap_or_else(|| panic!("Expected interpolation for `{exp}`"));
    assert!(
        ast.errors.is_empty(),
        "Unexpected errors for `{exp}`: {:?}",
        ast.errors
    );
    assert_eq!(unparse(&ast), expected, "for `{exp}`");
    validate_ast(&ast);
}

fn expect_error(ast: &ASTWithSource, expected_substr: &str) {
    assert!(
        !ast.errors.is_empty(),
        "Expected error containing `{expected_substr}`, got no errors"
    );
    assert!(
        ast.errors.iter().any(|e| e.msg.contains(expected_substr)),
        "Expected error containing `{expected_substr}`, got: {:?}",
        ast.errors.iter().map(|e| &e.msg).collect::<Vec<_>>()
    );
}

// ============================================================================
// 1. Lexer Tests
// ============================================================================

#[test]
fn lexer_identifiers_and_keywords() {
    let toks = lex("j.k $foo _bar");
    assert_eq!(toks.len(), 5);
    assert!(toks[0].is_identifier());
    assert_eq!(toks[0].to_string(), "j");
    assert_eq!((toks[0].index, toks[0].end), (0, 1));
    assert!(toks[1].is_character(u32::from('.')));
    assert!(toks[2].is_identifier());
    assert_eq!(toks[2].to_string(), "k");
    assert!(toks[3].is_identifier());
    assert_eq!(toks[3].to_string(), "$foo");
    assert!(toks[4].is_identifier());
    assert_eq!(toks[4].to_string(), "_bar");

    for kw in [
        "var",
        "let",
        "as",
        "null",
        "undefined",
        "true",
        "false",
        "if",
        "else",
        "this",
        "typeof",
        "void",
        "in",
        "instanceof",
    ] {
        let t = lex(kw);
        assert_eq!(t.len(), 1);
        assert!(t[0].is_keyword(), "{kw} should be keyword");
        assert_eq!(t[0].to_string(), kw);
    }
}

#[test]
fn lexer_private_identifiers_and_whitespace() {
    let priv_toks = lex("j.#k");
    assert_eq!(priv_toks.len(), 3);
    assert!(priv_toks[2].is_private_identifier());
    assert_eq!(priv_toks[2].to_string(), "#k");
    assert_eq!((priv_toks[2].index, priv_toks[2].end), (2, 4));

    let bad_hash = lex("#0");
    assert!(bad_hash[0].is_error());
    assert_eq!(
        bad_hash[0].to_string(),
        "Lexer Error: Invalid character [#] at column 0 in expression [#0]"
    );

    // ASCII + NBSP whitespace skipping
    let ws = lex("a \t \n \r \u{00A0} b");
    assert_eq!(ws.len(), 2);
    assert_eq!(ws[0].to_string(), "a");
    assert_eq!(ws[1].to_string(), "b");
}

#[test]
fn lexer_numbers_decimal_hex_exponents_and_separators() {
    let t = lex("88 0.5 .5 0.5E-10 0.5E+10 123_456 1_2_3.4_5_6 0x1A 0XFF 0x1a_2b");
    assert_eq!(t.len(), 10);
    assert_eq!(t[0].to_number(), 88.0);
    assert_eq!(t[1].to_number(), 0.5);
    assert_eq!(t[2].to_number(), 0.5);
    assert_eq!(t[3].to_number(), 0.5e-10);
    assert_eq!(t[4].to_number(), 0.5e10);
    assert_eq!(t[5].to_number(), 123_456.0);
    assert_eq!(t[6].to_number(), 123.456);
    assert_eq!(t[7].to_number(), 26.0);
    assert_eq!(t[8].to_number(), 255.0);
    assert_eq!(t[9].to_number(), 0x1a2b as f64);

    // Leading underscore is an identifier
    let id = lex("_1_2_3_");
    assert_eq!(id.len(), 1);
    assert!(id[0].is_identifier());

    // Invalid exponent and separators
    let bad_exp = lex("0.5E-A");
    assert!(bad_exp[0].is_error());
    assert_eq!(
        bad_exp[0].to_string(),
        "Lexer Error: Invalid exponent at column 4 in expression [0.5E-A]"
    );

    for bad_sep in ["123_", "12__3", "1_2_3_.456", "1_2_3._456", "0x1_"] {
        let errs = lex(bad_sep);
        assert!(errs[0].is_error(), "expected error for {bad_sep}");
        assert!(errs[0].to_string().contains("Invalid numeric separator"));
    }
}

#[test]
fn lexer_strings_escapes_and_unicode() {
    let toks = lex("j-a.bc[22]+1.3|f:'a\\'c':\"d\\\"e\"");
    assert_eq!(toks.len(), 16);
    assert!(toks[13].is_string());
    assert_eq!(toks[13].kind, Some(StringTokenKind::Plain));
    assert_eq!(toks[13].to_string(), "a'c");
    assert_eq!(toks[15].to_string(), "d\"e");

    let escaped = lex("\"\\\"\\n\\f\\r\\t\\v\\u00A0\"");
    assert_eq!(escaped.len(), 1);
    assert_eq!(escaped[0].to_string(), "\"\n\x0c\r\t\x0b\u{00A0}");

    let bad_unicode = lex("'\\u1''bla'");
    assert!(bad_unicode[0].is_error());
    assert_eq!(
        bad_unicode[0].to_string(),
        "Lexer Error: Invalid unicode escape [\\u1''b] at column 2 in expression ['\\u1''bla']"
    );

    let unterm = lex("'unterminated");
    assert!(unterm[0].is_error());
    assert!(unterm[0].to_string().contains("Unterminated quote"));
}

#[test]
fn lexer_template_literals_and_nested_interpolations() {
    let plain_tpl = lex("`hello world`");
    assert_eq!(plain_tpl.len(), 1);
    assert!(plain_tpl[0].is_template_literal_end());
    assert_eq!(plain_tpl[0].to_string(), "hello world");

    let interp_tpl = lex("`foo ${{$: true}} baz`");
    assert_eq!(interp_tpl.len(), 9);
    assert!(interp_tpl[0].is_template_literal_part());
    assert_eq!(interp_tpl[0].to_string(), "foo ");
    assert!(interp_tpl[1].is_template_literal_interpolation_start());
    assert!(interp_tpl[2].is_character(u32::from('{')));
    assert!(interp_tpl[6].is_character(u32::from('}')));
    assert!(interp_tpl[7].is_character(u32::from('}')));
    assert!(interp_tpl[8].is_template_literal_end());
    assert_eq!(interp_tpl[8].to_string(), " baz");

    let nested_tpl = lex("`foo ${`hello ${`${a} - b`}`} baz`");
    assert_eq!(nested_tpl.len(), 13);
    assert!(nested_tpl[12].is_template_literal_end());
    assert_eq!(nested_tpl[12].to_string(), " baz");

    let unterm_tpl = lex("`hello ${name}!");
    assert_eq!(unterm_tpl.len(), 5);
    assert!(unterm_tpl[4].is_error());
    assert!(unterm_tpl[4]
        .to_string()
        .contains("Unterminated template literal"));
}

#[test]
fn lexer_operators_and_maximal_munch() {
    let expected = [
        "!", "==", "!=", "<", ">", "<=", ">=", "===", "!==", "?.", "??", "??=", "&&", "&&=", "||",
        "||=", "=>", "...", "+=", "-=", "*=", "/=", "%=", "**", "**=", "++", "--",
    ];
    for op in expected {
        let sample = format!("a {op} b");
        let t = lex(&sample);
        assert!(
            t[1].is_operator(op),
            "expected operator `{op}` in `{sample}`, got {:?}",
            t[1]
        );
    }

    let p = lex("a+++++b");
    assert_eq!(p.len(), 5);
    assert!(p[1].is_operator("++"));
    assert!(p[2].is_operator("++"));
    assert!(p[3].is_operator("+"));

    let two_dots = lex("{..foo}");
    assert_eq!(two_dots.len(), 4);
    assert!(two_dots[1].is_error());
    assert!(two_dots[1].to_string().contains("Unexpected character [.]"));
}

#[test]
fn lexer_regex_literals_vs_division() {
    let re = lex("/abc/gim");
    assert_eq!(re.len(), 2);
    assert!(re[0].is_reg_exp_body());
    assert_eq!(re[0].to_string(), "abc");
    assert!(re[1].is_reg_exp_flags());
    assert_eq!(re[1].to_string(), "gim");

    let re_char_class = lex("/[a/]$/");
    assert_eq!(re_char_class.len(), 1);
    assert!(re_char_class[0].is_reg_exp_body());
    assert_eq!(re_char_class[0].to_string(), "[a/]$");

    let re_after_neg = lex("log(!!/a/.test('1'))");
    assert!(re_after_neg[4].is_reg_exp_body());

    for non_regex in [
        "foo! / 2",
        "foo()! / 2",
        "[1]! / 2",
        "a / b",
        "(a) / b",
        "this / b",
    ] {
        let toks = lex(non_regex);
        assert!(
            toks.iter().any(|t| t.is_operator("/")),
            "expected `/` division operator in `{non_regex}`, got {toks:?}"
        );
    }

    let unterm_re = lex("/abc");
    assert!(unterm_re[0].is_error());
    assert!(unterm_re[0]
        .to_string()
        .contains("Unterminated regular expression"));
}

// ============================================================================
// 2. Binding Expressions, Pipes, Safe Navigation, Calls, Conditionals, Arrows
// ============================================================================

#[test]
fn parser_operator_precedence_and_binary_expressions() {
    check_binding("1 * 2 ** 3", "1 * 2 ** 3");
    check_binding("3 * 4 / 2 % 5", "3 * 4 / 2 % 5");
    check_binding("3 + 6 - 2", "3 + 6 - 2");
    check_binding("(1 + 2) * 3", "(1 + 2) * 3");
    check_binding("2 < 3", "2 < 3");
    check_binding("2 <= 2 && 3 >= 2", "2 <= 2 && 3 >= 2");
    check_binding("2 === 3 || 2 !== 3", "2 === 3 || 2 !== 3");
    check_binding("null ?? undefined ?? 0", "null ?? undefined ?? 0");
    check_binding("'key' in obj", "\"key\" in obj");
    check_binding("foo instanceof Foo", "foo instanceof Foo");
    check_binding("typeof {} === 'object'", "typeof {} === \"object\"");
    check_binding("void 0", "void 0");

    for bad in [
        "-a ** 2",
        "+a ** 2",
        "!a ** 2",
        "typeof a ** 2",
        "void a ** 2",
    ] {
        expect_error(
            &parse_binding(bad),
            "Unary operator used immediately before exponentiation expression",
        );
    }
}

#[test]
fn parser_conditionals_and_literals() {
    check_binding("a < b ? a : b", "a < b ? a : b");
    check_binding("7 == 3 + 4 ? 10 : 20", "7 == 3 + 4 ? 10 : 20");
    expect_error(
        &parse_binding("true?1"),
        "Conditional expression true?1 requires all 3 expressions",
    );

    check_binding("[1, ...foo, 2,]", "[1, ...foo, 2]");
    check_binding(
        "{a: 1, b, 'c': 3, ...rest}",
        "{a: 1, b: b, \"c\": 3, ...rest}",
    );

    let shorthand = parse_binding("{bla}");
    if let AST::LiteralMap(map) = &shorthand.ast {
        match &map.keys[0] {
            LiteralMapKey::Property(p) => assert!(p.is_shorthand_initialized),
            LiteralMapKey::Spread(_) => panic!("expected property key"),
        }
    } else {
        panic!("expected LiteralMap");
    }

    expect_error(&parse_binding("{\"a-b\"}"), "Missing expected :");
    expect_error(
        &parse_binding("{1234: 0}"),
        "expected identifier, keyword, or string",
    );
}

#[test]
fn parser_pipes_and_incomplete_pipes() {
    check_binding("a(b | c)", "a((b | c))");
    check_binding("a | b:c | d", "((a | b:c) | d)");
    check_binding("a | b:(c | d)", "(a | b:((c | d)))");
    check_binding("[1, 2, 3] | a", "([1, 2, 3] | a)");

    let incomplete = parse_binding("foo | ");
    expect_error(&incomplete, "expected identifier or keyword");
    if let AST::BindingPipe(pipe) = &incomplete.ast {
        assert_eq!(pipe.source_span, AbsoluteSourceSpan::new(0, 6));
        assert_eq!(pipe.name_span, AbsoluteSourceSpan::new(6, 6));
    } else {
        panic!("expected BindingPipe");
    }
}

#[test]
fn parser_safe_navigation_calls_keyed_reads_and_non_null() {
    check_binding("this.a", "a");
    check_binding("a?.b", "a?.b");
    check_binding("a.b?.c", "a.b?.c");
    check_binding("a['b']", "a[\"b\"]");
    check_binding("a?.['b'] | c", "(a?.[\"b\"] | c)");
    check_binding("fn(1, 2)", "fn(1, 2)");
    check_binding("fn?.(1, ...rest)", "fn?.(1, ...rest)");
    check_binding("a!.b!()", "a!.b!()");

    let call_ast = parse_action("fn(1, )");
    if let AST::Call(call) = &call_ast.ast {
        assert!(matches!(call.args[1], AST::EmptyExpr(_)));
        assert_eq!(call.args[1].source_span(), AbsoluteSourceSpan::new(5, 6));
    } else {
        panic!("expected Call");
    }
}

#[test]
fn parser_template_literals_and_tagged_templates() {
    check_binding("`hello world`", "`hello world`");
    check_binding("`hello ${name}`", "`hello ${name}`");
    check_binding(
        "`hello ${name | capitalize}!!!`",
        "`hello ${(name | capitalize)}!!!`",
    );
    check_binding("tag`hello ${name}!`", "tag`hello ${name}!`");
    check_binding("tags[0]`hello!`", "tags[0]`hello!`");
    check_binding("typeof `hello ${name}!`", "typeof `hello ${name}!`");

    expect_error(
        &parse_binding("`hello ${}`"),
        "Template literal interpolation cannot be empty",
    );
    expect_error(
        &parse_binding("`hello ${a b} world`"),
        "Missing expected }",
    );
}

#[test]
fn parser_regex_literals_and_flag_validation() {
    check_binding("/abc/", "/abc/");
    check_binding("/abc/gim", "/abc/gim");
    check_binding("/^https?:\\/\\//", "/^https?:\\/\\//");
    check_binding(
        "url.replace(/^\\//, '') //comment",
        "url.replace(/^\\//, \"\")",
    );

    expect_error(
        &parse_binding("'foo'.match(/abc/O)"),
        "Unsupported regular expression flag \"O\"",
    );
    expect_error(
        &parse_binding("'foo'.match(/abc/gig)"),
        "Duplicate regular expression flag \"g\"",
    );
}

#[test]
fn parser_arrow_functions() {
    check_binding("a => a", "a => a");
    check_binding("(a) => a", "a => a");
    check_binding("() => 1", "() => 1");
    check_binding("() => ({a: 1, b: 2})", "() => ({a: 1, b: 2})");
    check_binding("(a, b) => c = a + b", "(a, b) => c = a + b");
    check_binding("a => a++", "a => a++");
    check_binding("(a, b) => a + b | pipe", "((a, b) => a + b | pipe)");
    check_binding("((a, b) => a + b)(1, 2)", "((a, b) => a + b)(1, 2)");

    expect_error(
        &parse_binding("() => {}"),
        "Multi-line arrow functions are not supported",
    );
    expect_error(
        &parse_binding("(a, b) => (a + b | pipe)"),
        "Cannot have a pipe in an action expression",
    );
}

#[test]
fn parser_simple_binding_validation() {
    let ok = parse_simple_binding("a.b + c");
    assert!(ok.errors.is_empty());

    expect_error(
        &parse_simple_binding("a | somePipe"),
        "Host binding expression cannot contain pipes",
    );
    expect_error(
        &parse_simple_binding("getId(true, id | myPipe)"),
        "Host binding expression cannot contain pipes",
    );
    expect_error(
        &parse_simple_binding("a = b"),
        "Bindings cannot contain assignments",
    );
    expect_error(
        &parse_simple_binding("a++"),
        "Bindings cannot contain assignments",
    );
}

// ============================================================================
// 3. Action Expressions & Error Recovery
// ============================================================================

#[test]
fn parser_actions_chains_assignments_and_updates() {
    check_action("", "");
    check_action("a(); b()", "a(); b();");
    check_action("a = 123; b = 234;", "a = 123; b = 234;");

    for op in [
        "=", "+=", "-=", "*=", "/=", "%=", "**=", "&&=", "||=", "??=",
    ] {
        let expr = format!("a {op} b");
        check_action(&expr, &expr);
        let keyed = format!("a[0] {op} b");
        check_action(&keyed, &keyed);
    }

    check_action("++a", "++a");
    check_action("a++", "a++");
    check_action("++(a!)", "++(a!)");
    check_action("a+++b", "a++ + b");
    check_action("a++ ** 2", "a++ ** 2");
    check_action("++a ** 2", "++a ** 2");

    expect_error(&parse_binding("1; 2"), "contain chained expression");
    expect_error(
        &parse_binding("a = 2"),
        "Bindings cannot contain assignments",
    );
    expect_error(&parse_action("x | blah"), "Cannot have a pipe");
    expect_error(
        &parse_action("a?.b = 1"),
        "cannot be used in the assignment",
    );
    expect_error(
        &parse_action("a?.['b'] = 1"),
        "cannot be used in the assignment",
    );
    expect_error(&parse_action("5++"), "cannot be used in the assignment");
    expect_error(&parse_action("++foo()"), "cannot be used in the assignment");
    expect_error(
        &parse_action("#privateField"),
        "Private identifiers are not supported",
    );
    expect_error(
        &parse_action("{{a()}}"),
        "Got interpolation ({{}}) where expression was expected",
    );
    assert!(parse_action("\"{{a()}}\"").errors.is_empty());
}

#[test]
fn parser_error_recovery() {
    let cases = [
        ("((a)))", "((a))"),
        ("[[a]]]", "[[a]]"),
        ("(a;b", "(a); b;"),
        ("[a,b", "[a, b]"),
        ("a.", "a."),
        ("[[a.], b, c]", "[[a.], b, c]"),
        (
            "foo(($event.target as HTMLElement).value)",
            "foo(($event.target).value)",
        ),
        ("`before ${expr.} after`", "`before ${expr.} after`"),
        ("a. = 1", "a. = 1"),
        ("a[1 + = 1", "a[1 + ] = 1"),
    ];

    for (input, expected_unparsed) in cases {
        let parsed = parse_action(input);
        assert!(!parsed.errors.is_empty(), "expected error for `{input}`");
        assert_eq!(
            unparse(&parsed),
            expected_unparsed,
            "recovery mismatch for `{input}`"
        );
        validate_ast(&parsed);
    }
}

// ============================================================================
// 4. Interpolations
// ============================================================================

#[test]
fn parser_interpolations_quotes_and_comments() {
    assert!(parse_interpolation("nothing").is_none());
    check_interpolation("Hello {{ name }}!", "Hello {{ name }}!");
    check_interpolation(
        "before {{ a }} middle {{ b }} after",
        "before {{ a }} middle {{ b }} after",
    );
    check_interpolation(
        "{{'It\\'s }} just Angular'}}",
        "{{ \"It's }} just Angular\" }}",
    );
    check_interpolation("{{foo.split('\\\\')}}", "{{ foo.split(\"\\\") }}");
    check_interpolation("{{a //comment}}", "{{ a }}");
    check_interpolation("\"{{name // \" }}\"", "\"{{ name }}\"");
    assert!(parse_interpolation("{{ \"{{a}}' }}").is_none());

    // Malformed second interpolation extends trailing string
    let malformed = parse_interpolation("{{a}} {{example}<!--->}").unwrap();
    if let AST::Interpolation(interp) = &malformed.ast {
        assert_eq!(interp.strings, vec!["", " {{example}<!--->}"]);
        assert_eq!(interp.expressions.len(), 1);
    } else {
        panic!("expected Interpolation");
    }

    let blank = parse_interpolation("foo {{  }}").unwrap();
    expect_error(
        &blank,
        "Blank expressions are not allowed in interpolated strings",
    );

    let comment_only = parse_interpolation("{{ // foobar }}").unwrap();
    expect_error(
        &comment_only,
        "Interpolation expression cannot only contain a comment",
    );
}

#[test]
fn parser_interpolation_offsets_and_icu_expression() {
    let mut split_errors = Vec::new();
    let split = create_parser().split_interpolation(
        "{{a}}  {{b}}  {{c}}",
        &fake_span(),
        &mut split_errors,
        None,
    );
    assert!(split_errors.is_empty());
    assert_eq!(split.offsets, vec![2, 9, 16]);

    let interp_ast = parse_interpolation("{{a}}  {{b}}  {{c}}").unwrap();
    if let AST::Interpolation(interp) = &interp_ast.ast {
        let starts: Vec<usize> = interp.expressions.iter().map(|e| e.span().start).collect();
        assert_eq!(starts, vec![2, 9, 16]);
    } else {
        panic!("expected Interpolation");
    }

    // Arrow function parameter span inside interpolation with non-zero absolute offset
    let arrow_interp = create_parser()
        .parse_interpolation("{{foo => foo}}", &fake_span(), 100, None)
        .unwrap();
    assert!(arrow_interp.errors.is_empty());
    if let AST::Interpolation(interp) = &arrow_interp.ast {
        if let AST::ArrowFunction(af) = &interp.expressions[0] {
            assert_eq!(af.parameters[0].span, ParseSpan::new(2, 5));
            assert_eq!(
                af.parameters[0].source_span,
                AbsoluteSourceSpan::new(102, 105)
            );
        } else {
            panic!("expected ArrowFunction");
        }
    }

    // ICU switch expression
    let icu_expr = create_parser().parse_interpolation_expression("count + 1", &fake_span(), 10);
    assert!(icu_expr.errors.is_empty());
    if let AST::Interpolation(interp) = &icu_expr.ast {
        assert_eq!(interp.strings, vec!["", ""]);
        assert_eq!(interp.expressions.len(), 1);
    }

    // Encoded entity offset mapping
    let tokens = vec![
        InterpolatedToken {
            is_encoded_entity: true,
            parts: vec!["&".to_string(), "&amp;".to_string()],
            source_span: fake_span(),
        },
        InterpolatedToken {
            is_encoded_entity: false,
            parts: vec!["{{".to_string(), "a".to_string(), "}}".to_string()],
            source_span: fake_span(),
        },
    ];
    let mut errs = Vec::new();
    let entity_split =
        create_parser().split_interpolation("&{{a}}", &fake_span(), &mut errs, Some(&tokens));
    assert_eq!(entity_split.offsets, vec![7]);
}

// ============================================================================
// 5. Template Microsyntax (`parse_template_bindings`)
// ============================================================================

fn parse_microsyntax(attr: &str) -> Vec<TemplateBinding> {
    let rest = attr.strip_prefix('*').expect("must start with *");
    let eq_idx = rest.find('=').expect("must contain =");
    let key = &rest[..eq_idx];
    let val_quoted = &rest[eq_idx + 1..];
    let value = &val_quoted[1..val_quoted.len() - 1];
    let abs_key_offset = 1;
    let abs_value_offset = attr.find('=').unwrap() + 2;
    let res = create_parser().parse_template_bindings(
        key,
        value,
        &fake_span_with_url("foo.html"),
        abs_key_offset,
        abs_value_offset,
    );
    assert!(res.errors.is_empty(), "Unexpected errors: {:?}", res.errors);
    assert!(res.warnings.is_empty());
    res.template_bindings
}

fn humanize_bindings(bindings: &[TemplateBinding]) -> Vec<(String, Option<String>, bool)> {
    bindings
        .iter()
        .map(|b| match b {
            TemplateBinding::Variable(v) => (
                v.key.source.clone(),
                v.value.as_ref().map(|id| id.source.clone()),
                true,
            ),
            TemplateBinding::Expression(e) => (
                e.key.source.clone(),
                e.value.as_ref().and_then(|v| v.source.clone()),
                false,
            ),
        })
        .collect()
}

fn humanize_binding_spans<'a>(
    bindings: &[TemplateBinding],
    attr: &'a str,
) -> Vec<(&'a str, &'a str, Option<&'a str>)> {
    bindings
        .iter()
        .map(|b| {
            let sp = b.source_span();
            let k = b.key();
            let val_str = match b {
                TemplateBinding::Variable(v) => v
                    .value
                    .as_ref()
                    .map(|id| &attr[id.span.start..id.span.end]),
                TemplateBinding::Expression(e) => e.value.as_ref().map(|aws| {
                    let vsp = aws.ast.source_span();
                    &attr[vsp.start..vsp.end]
                }),
            };
            (
                &attr[sp.start..sp.end],
                &attr[k.span.start..k.span.end],
                val_str,
            )
        })
        .collect()
}

#[test]
fn parser_template_microsyntax_ngfor_and_ngif() {
    let b1 = parse_microsyntax("*ngFor=\"let item of items; trackBy: trackFn; let i = index\"");
    assert_eq!(
        humanize_bindings(&b1),
        vec![
            ("ngFor".into(), None, false),
            ("item".into(), None, true),
            ("ngForOf".into(), Some("items".into()), false),
            ("ngForTrackBy".into(), Some("trackFn".into()), false),
            ("i".into(), Some("index".into()), true),
        ]
    );

    let attr = "*ngFor=\"let item; of items | slice:0:1 as collection, trackBy: func; index as i\"";
    let b2 = parse_microsyntax(attr);
    assert_eq!(
        humanize_bindings(&b2),
        vec![
            ("ngFor".into(), None, false),
            ("item".into(), None, true),
            ("ngForOf".into(), Some("items | slice:0:1".into()), false),
            ("collection".into(), Some("ngForOf".into()), true),
            ("ngForTrackBy".into(), Some("func".into()), false),
            ("i".into(), Some("index".into()), true),
        ]
    );
    assert_eq!(
        humanize_binding_spans(&b2, attr),
        vec![
            ("ngFor=\"", "ngFor", None),
            ("let item; ", "item", None),
            ("of items | slice:0:1 ", "of", Some("items | slice:0:1")),
            ("of items | slice:0:1 as collection, ", "collection", Some("of")),
            ("trackBy: func; ", "trackBy", Some("func")),
            ("index as i", "i", Some("index")),
        ]
    );

    let b3 = parse_microsyntax("*ngIf=\"cond | pipe as foo, let x; ngIf as y\"");
    assert_eq!(
        humanize_bindings(&b3),
        vec![
            ("ngIf".into(), Some("cond | pipe".into()), false),
            ("foo".into(), Some("ngIf".into()), true),
            ("x".into(), None, true),
            ("y".into(), Some("ngIf".into()), true),
        ]
    );

    let b_dash = parse_microsyntax("*key=\"let i-a = j-a,\"");
    assert_eq!(
        humanize_bindings(&b_dash),
        vec![
            ("key".into(), None, false),
            ("i-a".into(), Some("j-a".into()), true),
        ]
    );
}

// ============================================================================
// 6. Serializer & Visitor / Transformer Tests
// ============================================================================

#[test]
fn serializer_matches_angular_serializer_spec() {
    assert_eq!(serialize(&parse_binding(" + 1234 ")), "+1234");
    assert_eq!(serialize(&parse_binding(" - 1234 ")), "-1234");
    assert_eq!(serialize(&parse_binding(" 1234   +   4321 ")), "1234 + 4321");
    assert_eq!(serialize(&parse_binding(" 1  *  2  **  3 ")), "1 * 2 ** 3");
    assert_eq!(serialize(&parse_action(" 1234;   4321 ")), "1234; 4321");
    assert_eq!(
        serialize(&parse_binding(" cond   ?   1234   :   4321 ")),
        "cond ? 1234 : 4321"
    );
    assert_eq!(serialize(&parse_binding(" this ")), "this");
    assert_eq!(serialize(&parse_binding(" foo   [bar] ")), "foo[bar]");
    assert_eq!(
        serialize(&parse_binding(" foo   [bar]   =   baz ")),
        "foo[bar] = baz"
    );
    assert_eq!(
        serialize(&parse_binding(" [   foo,   bar,   baz   ] ")),
        "[foo, bar, baz]"
    );
    assert_eq!(
        serialize(&parse_binding(" {   foo:   bar,   'baz':   test,   ...rest   } ")),
        "{foo: bar, 'baz': test, ...: rest}"
    );
    assert_eq!(serialize(&parse_binding(" \"test\" ")), "'test'");
    assert_eq!(
        serialize(&parse_binding(" 'Hello, \\'World\\'...' ")),
        "'Hello, \\'World\\'...'"
    );
    assert_eq!(serialize(&parse_binding(" true ")), "true");
    assert_eq!(serialize(&parse_binding(" null ")), "null");
    assert_eq!(serialize(&parse_binding(" undefined ")), "undefined");
    assert_eq!(serialize(&parse_binding(" foo   |   pipe ")), "foo | pipe");
    assert_eq!(serialize(&parse_binding(" !   foo ")), "!foo");
    assert_eq!(serialize(&parse_binding(" foo   ! ")), "foo!");
    assert_eq!(serialize(&parse_binding(" foo   .   bar ")), "foo.bar");
    assert_eq!(
        serialize(&parse_action(" foo   .   bar   =   baz ")),
        "foo.bar = baz"
    );
    assert_eq!(serialize(&parse_binding(" foo   ?.   bar ")), "foo?.bar");
    assert_eq!(
        serialize(&parse_binding(" foo   ?.   [   bar   ] ")),
        "foo?.[bar]"
    );
    assert_eq!(serialize(&parse_binding(" foo   (   bar   ,   ) ")), "foo(bar, )");
    assert_eq!(
        serialize(&parse_binding(" foo   ?.   (   bar   ,   baz   ) ")),
        "foo?.(bar, baz)"
    );
    assert_eq!(serialize(&parse_binding(" void   0 ")), "void 0");
    assert_eq!(serialize(&parse_binding(" typeof   x ")), "typeof x");
    assert_eq!(serialize(&parse_binding(" foo   in   bar ")), "foo in bar");
    assert_eq!(
        serialize(&parse_binding(" foo   instanceof   Bar ")),
        "foo instanceof Bar"
    );
    assert_eq!(serialize(&parse_action(" ++ foo ")), "++foo");
    assert_eq!(serialize(&parse_action(" foo -- ")), "foo--");
    assert_eq!(serialize(&parse_action(" + ++foo ")), "+ ++foo");
    assert_eq!(serialize(&parse_action(" - --foo ")), "- --foo");
    assert_eq!(
        serialize(&parse_binding(" (a, b) => a + b ")),
        "(a, b) => a + b"
    );
    assert_eq!(serialize(&parse_binding(" a => a + 1 ")), "a => a + 1");
    assert_eq!(serialize(&parse_binding(" tag`hi ${x}` ")), "tag`hi ${x}`");
    assert_eq!(serialize(&parse_binding(" /abc/gi ")), "/abc/gi");
    assert_eq!(
        serialize(&parse_interpolation("Hi {{ name }}!").unwrap()),
        "Hi name!"
    );

    // Direct `&AST` serialization
    let parsed = parse_binding("1 + 2");
    assert_eq!(serialize(&parsed.ast), "1 + 2");
}

#[test]
fn ast_visitor_transformer_and_binding_metadata() {
    struct PathCollector {
        nodes: Vec<AST>,
    }
    impl RecursiveAstVisitor for PathCollector {
        fn visit(&mut self, ast: &AST) {
            self.nodes.push(ast.clone());
            walk_ast_dispatch(self, ast);
        }
    }

    struct RenameIdent;
    impl AstTransformer for RenameIdent {
        fn visit_property_read(&mut self, ast: &PropertyRead) -> AST {
            let new_recv = self.transform(&ast.receiver);
            let new_name = if ast.name == "x" {
                "renamedX".to_string()
            } else {
                ast.name.clone()
            };
            AST::PropertyRead(PropertyRead::new(
                ast.span,
                ast.source_span,
                ast.name_span,
                new_recv,
                new_name,
            ))
        }
    }

    let ast = parse_binding("x.y()");
    let mut collector = PathCollector { nodes: Vec::new() };
    collector.visit(&ast.ast);
    assert_eq!(collector.nodes.len(), 4);
    assert!(matches!(collector.nodes[0], AST::Call(_)));
    assert!(matches!(&collector.nodes[1], AST::PropertyRead(p) if p.name == "y"));
    assert!(matches!(&collector.nodes[2], AST::PropertyRead(p) if p.name == "x"));
    assert!(matches!(collector.nodes[3], AST::ImplicitReceiver(_)));

    let transformed = RenameIdent.transform(&ast.ast);
    assert_eq!(serialize(&transformed), "renamedX.y()");

    let span = fake_span();
    let prop = ParsedProperty::new(
        "title",
        create_parser().wrap_literal_primitive(Some("hello"), &span, 0),
        ParsedPropertyType::LiteralAttr,
        span.clone(),
        span.clone(),
        None,
    );
    assert!(prop.is_literal);
    assert!(!prop.is_animation);

    let bound = BoundElementProperty::new(
        "innerHTML",
        BindingType::Property,
        SecurityContext::HTML,
        parse_binding("trustedHtml"),
        None,
        span.clone(),
        Some(span.clone()),
        Some(span.clone()),
    );
    assert_eq!(bound.security_context, SecurityContext::HTML);

    let ev = ParsedEvent::new(
        "click",
        Some("window".to_string()),
        ParsedEventType::Regular,
        parse_action("onClick($event)"),
        span.clone(),
        span.clone(),
        span.clone(),
    );
    assert_eq!(ev.target_or_phase.as_deref(), Some("window"));

    let var = ParsedVariable::new("item", "$implicit", span.clone(), span, None);
    assert_eq!(var.name, "item");
}
