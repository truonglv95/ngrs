//! Comprehensive unit tests for `ml_parser` (lexer, HTML/XML parser, and whitespace removal).

use crate::ml_parser::ast::{self, Node, StartTagCommentType};
use crate::ml_parser::entities::NGSP_UNICODE;
use crate::ml_parser::html_parser::HtmlParser;
use crate::ml_parser::html_tags::get_html_tag_definition;
use crate::ml_parser::html_whitespaces::{remove_whitespace_nodes, remove_whitespaces};
use crate::ml_parser::lexer::{
    tokenize, InterpolationConfig, LexerRange, TokenizeOptions, TokenizeResult,
};
use crate::ml_parser::tags::TagDefinition;
use crate::ml_parser::tokens::TokenType;
use crate::ml_parser::xml_parser::XmlParser;

fn tokenize_html(source: &str, options: &TokenizeOptions) -> TokenizeResult {
    tokenize(
        source,
        "someUrl",
        &|name| get_html_tag_definition(name) as &dyn TagDefinition,
        options,
    )
}

fn tokenize_default(source: &str) -> TokenizeResult {
    tokenize_html(source, &TokenizeOptions::default())
}

fn parse_html(source: &str) -> crate::ml_parser::parser::ParseTreeResult {
    HtmlParser::new().parse(source, "someUrl", &TokenizeOptions::default())
}

fn parse_html_with_options(
    source: &str,
    options: &TokenizeOptions,
) -> crate::ml_parser::parser::ParseTreeResult {
    HtmlParser::new().parse(source, "someUrl", options)
}

fn expect_element(node: &Node) -> &ast::Element {
    match node {
        Node::Element(el) => el,
        other => panic!("Expected Element, got {:?}", other),
    }
}

fn expect_text(node: &Node) -> &ast::Text {
    match node {
        Node::Text(t) => t,
        other => panic!("Expected Text, got {:?}", other),
    }
}

fn expect_comment(node: &Node) -> &ast::Comment {
    match node {
        Node::Comment(c) => c,
        other => panic!("Expected Comment, got {:?}", other),
    }
}

fn expect_block(node: &Node) -> &ast::Block {
    match node {
        Node::Block(b) => b,
        other => panic!("Expected Block, got {:?}", other),
    }
}

fn expect_let(node: &Node) -> &ast::LetDeclaration {
    match node {
        Node::LetDeclaration(l) => l,
        other => panic!("Expected LetDeclaration, got {:?}", other),
    }
}

fn expect_expansion(node: &Node) -> &ast::Expansion {
    match node {
        Node::Expansion(e) => e,
        other => panic!("Expected Expansion, got {:?}", other),
    }
}

// ============================================================================
// 1. Lexer: Basic Text, Line Endings, Range, Escaped Strings, Trivia
// ============================================================================

#[test]
fn lexer_simple_text_and_eof() {
    let res = tokenize_default("hello world");
    assert!(res.errors.is_empty());
    assert_eq!(res.tokens.len(), 2);
    assert_eq!(res.tokens[0].token_type, TokenType::Text);
    assert_eq!(res.tokens[0].parts, vec!["hello world"]);
    assert_eq!(res.tokens[1].token_type, TokenType::Eof);
}

#[test]
fn lexer_normalizes_crlf_and_cr_by_default() {
    let res = tokenize_default("line1\r\nline2\rline3\nline4");
    assert!(res.errors.is_empty());
    assert_eq!(res.tokens[0].token_type, TokenType::Text);
    assert_eq!(res.tokens[0].parts, vec!["line1\nline2\nline3\nline4"]);
    // Verify line/col tracking on EOF
    let eof_span = &res.tokens[1].source_span;
    assert_eq!(eof_span.start.line, 2); // Two `\n` characters encountered (`\r\n` and `\n`)
}

#[test]
fn lexer_preserve_line_endings_option() {
    let opts = TokenizeOptions {
        preserve_line_endings: Some(true),
        ..Default::default()
    };
    let res = tokenize_html("a\r\nb\rc", &opts);
    assert!(res.errors.is_empty());
    assert_eq!(res.tokens[0].parts, vec!["a\r\nb\rc"]);
}

#[test]
fn lexer_range_option() {
    let source = "PREFIX<span>inner</span>SUFFIX";
    let start_pos = "PREFIX".len();
    let end_pos = source.len() - "SUFFIX".len();
    let opts = TokenizeOptions {
        range: Some(LexerRange {
            start_pos,
            start_line: 1,
            start_col: 6,
            end_pos,
        }),
        ..Default::default()
    };
    let res = tokenize_html(source, &opts);
    assert!(res.errors.is_empty());
    assert_eq!(res.tokens[0].token_type, TokenType::TagOpenStart);
    assert_eq!(res.tokens[0].parts, vec!["", "span"]);
    assert_eq!(res.tokens[0].source_span.start.line, 1);
    assert_eq!(res.tokens[0].source_span.start.col, 6);
    assert_eq!(res.tokens[2].token_type, TokenType::Text);
    assert_eq!(res.tokens[2].parts, vec!["inner"]);
}

#[test]
fn lexer_leading_trivia_chars_sets_full_start() {
    let opts = TokenizeOptions {
        leading_trivia_chars: Some(vec![' ', '\n', '\t']),
        ..Default::default()
    };
    let res = tokenize_html("   hello", &opts);
    assert!(res.errors.is_empty());
    let span = &res.tokens[0].source_span;
    assert_eq!(span.full_start.offset, 0);
    assert_eq!(span.start.offset, 3);
    assert_eq!(span.end.offset, 8);
}

#[test]
fn lexer_escaped_string_sequences() {
    let opts = TokenizeOptions {
        escaped_string: Some(true),
        ..Default::default()
    };
    // Escaped quotes `\"` (for JS double-quoted strings), \n, line continuation `\<LF>`,
    // hex `\x41` ('A'), unicode `\u0042` ('B'), `\u{43}` ('C'), octal `\104` ('D')
    let src = r#"<div title='a\"b'>line1\nline2\
continued \"quoted\" \x41\u0042\u{43}\104</div>"#;
    let res = tokenize_html(src, &opts);
    assert!(res.errors.is_empty(), "errors: {:?}", res.errors);

    // Find attribute value and text tokens
    let attr_val = res
        .tokens
        .iter()
        .find(|t| t.token_type == TokenType::AttrValueText)
        .unwrap();
    assert_eq!(attr_val.parts, vec!["a\"b"]);

    let text_tok = res
        .tokens
        .iter()
        .find(|t| t.token_type == TokenType::Text)
        .unwrap();
    assert_eq!(text_tok.parts, vec!["line1\nline2continued \"quoted\" ABCD"]);
}

#[test]
fn lexer_escaped_string_invalid_hex_reports_error() {
    let opts = TokenizeOptions {
        escaped_string: Some(true),
        ..Default::default()
    };
    let res = tokenize_html(r"\xZZ", &opts);
    assert!(!res.errors.is_empty());
    assert!(res.errors[0]
        .msg
        .contains("Invalid hexadecimal escape sequence"));
}

// ============================================================================
// 2. Comments, CDATA, DOCTYPE, Processing Instructions, Raw/Escapable Raw Text
// ============================================================================

#[test]
fn lexer_and_parser_comments_cdata_doctype_pi() {
    let src = "<!DOCTYPE html><?xml version=\"1.0\"?><!-- my comment --><![CDATA[<not-a-tag>]]>";
    let lex = tokenize_default(src);
    assert!(lex.errors.is_empty());
    let types: Vec<TokenType> = lex.tokens.iter().map(|t| t.token_type).collect();
    assert_eq!(
        types,
        vec![
            TokenType::DocType,
            TokenType::ProcessingInstruction,
            TokenType::CommentStart,
            TokenType::RawText,
            TokenType::CommentEnd,
            TokenType::CdataStart,
            TokenType::RawText,
            TokenType::CdataEnd,
            TokenType::Eof,
        ]
    );
    assert_eq!(lex.tokens[0].parts, vec!["DOCTYPE html"]);
    assert_eq!(lex.tokens[1].parts, vec!["xml version=\"1.0\""]);

    let parsed = parse_html(src);
    assert!(parsed.errors.is_empty());
    assert_eq!(parsed.root_nodes.len(), 2); // Comment + CDATA text
    assert_eq!(
        expect_comment(&parsed.root_nodes[0]).value.as_deref(),
        Some("my comment")
    );
    assert_eq!(expect_text(&parsed.root_nodes[1]).value, "<not-a-tag>");
}

#[test]
fn lexer_and_parser_in_element_comments() {
    let src = "<button // single comment\n /* multi\ncomment */ disabled>Click</button>";
    let parsed = parse_html(src);
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);
    let el = expect_element(&parsed.root_nodes[0]);
    assert_eq!(el.name, "button");
    assert_eq!(el.attrs.len(), 1);
    assert_eq!(el.attrs[0].name, "disabled");
    assert_eq!(el.comments.len(), 2);
    assert_eq!(el.comments[0].comment_type, StartTagCommentType::Single);
    assert_eq!(el.comments[0].value, " single comment");
    assert_eq!(el.comments[1].comment_type, StartTagCommentType::Multi);
    assert_eq!(el.comments[1].value, " multi\ncomment ");
}

#[test]
fn raw_text_and_escapable_raw_text_elements() {
    let src = "<script>if (a < b && c > d) {}</script><textarea>\nhello &amp; {{world}}</textarea><title>A &lt; B</title>";
    let parsed = parse_html(src);
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);
    assert_eq!(parsed.root_nodes.len(), 3);

    let script = expect_element(&parsed.root_nodes[0]);
    assert_eq!(script.name, "script");
    assert_eq!(
        expect_text(&script.children[0]).value,
        "if (a < b && c > d) {}"
    );

    // <textarea> strips first leading LF and decodes entities, but does NOT tokenize interpolations or child tags!
    let textarea = expect_element(&parsed.root_nodes[1]);
    assert_eq!(textarea.name, "textarea");
    // In EscapableRawText: first token "hello " (after stripping \n), then EncodedEntity "&", then EscapableRawText " {{world}}"
    assert_eq!(textarea.children.len(), 2);
    assert_eq!(expect_text(&textarea.children[0]).value, "hello &");
    assert_eq!(expect_text(&textarea.children[1]).value, " {{world}}");

    let title = expect_element(&parsed.root_nodes[2]);
    assert_eq!(title.name, "title");
    assert_eq!(expect_text(&title.children[0]).value, "A <");
    assert_eq!(expect_text(&title.children[1]).value, " B");
}

// ============================================================================
// 3. HTML Elements, Void Elements, Auto-closed <p>/<li>, SVG/MathML Namespaces
// ============================================================================

#[test]
fn html_void_elements_and_self_closing_rules() {
    let parsed = parse_html("<div><img src=\"a.png\"><br><input type=\"text\" /><my-comp /></div>");
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);
    let div = expect_element(&parsed.root_nodes[0]);
    assert_eq!(div.children.len(), 4);

    let img = expect_element(&div.children[0]);
    assert_eq!(img.name, "img");
    assert!(img.is_void);
    assert!(!img.is_self_closing);
    assert!(img.children.is_empty());

    let br = expect_element(&div.children[1]);
    assert_eq!(br.name, "br");
    assert!(br.is_void);

    let input = expect_element(&div.children[2]);
    assert_eq!(input.name, "input");
    assert!(input.is_void);
    assert!(input.is_self_closing);

    let custom = expect_element(&div.children[3]);
    assert_eq!(custom.name, "my-comp");
    assert!(!custom.is_void);
    assert!(custom.is_self_closing);

    // Non-void standard HTML element cannot self-close
    let bad = parse_html("<div />");
    assert_eq!(bad.errors.len(), 1);
    assert!(bad.errors[0]
        .msg
        .contains("Only void, custom and foreign elements can be self closed"));

    // Void element cannot have end tag
    let bad_void_end = parse_html("<br></br>");
    assert_eq!(bad_void_end.errors.len(), 1);
    assert!(bad_void_end.errors[0]
        .msg
        .contains("Void elements do not have end tags"));
}

#[test]
fn html_nested_auto_closed_p_and_li_and_table() {
    let parsed = parse_html("<div><p>first<p>second<div>block</div></div><ul><li>one<li>two</ul>");
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);
    assert_eq!(parsed.root_nodes.len(), 2);

    let outer_div = expect_element(&parsed.root_nodes[0]);
    assert_eq!(outer_div.children.len(), 3);
    assert_eq!(expect_element(&outer_div.children[0]).name, "p");
    assert_eq!(
        expect_text(&expect_element(&outer_div.children[0]).children[0]).value,
        "first"
    );
    assert_eq!(expect_element(&outer_div.children[1]).name, "p");
    assert_eq!(
        expect_text(&expect_element(&outer_div.children[1]).children[0]).value,
        "second"
    );
    assert_eq!(expect_element(&outer_div.children[2]).name, "div");

    let ul = expect_element(&parsed.root_nodes[1]);
    assert_eq!(ul.children.len(), 2);
    assert_eq!(expect_element(&ul.children[0]).name, "li");
    assert_eq!(
        expect_text(&expect_element(&ul.children[0]).children[0]).value,
        "one"
    );
    assert_eq!(expect_element(&ul.children[1]).name, "li");
    assert_eq!(
        expect_text(&expect_element(&ul.children[1]).children[0]).value,
        "two"
    );

    // Unclosed `<p>` at EOF preserves children without error
    let unclosed_p = parse_html("<p>unclosed paragraph");
    assert!(unclosed_p.errors.is_empty());
    assert_eq!(
        expect_text(&expect_element(&unclosed_p.root_nodes[0]).children[0]).value,
        "unclosed paragraph"
    );
}

#[test]
fn svg_and_mathml_namespaces_and_foreign_object() {
    let src = "<svg><circle cx=\"10\" /><foreignObject><div>html inside svg</div></foreignObject></svg><math><mi>x</mi></math>";
    let parsed = parse_html(src);
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);
    assert_eq!(parsed.root_nodes.len(), 2);

    let svg = expect_element(&parsed.root_nodes[0]);
    assert_eq!(svg.name, ":svg:svg");
    let circle = expect_element(&svg.children[0]);
    assert_eq!(circle.name, ":svg:circle");
    assert!(circle.is_self_closing);

    let foreign = expect_element(&svg.children[1]);
    assert_eq!(foreign.name, ":svg:foreignObject");
    // Children of foreignObject do NOT inherit :svg: namespace!
    let inner_div = expect_element(&foreign.children[0]);
    assert_eq!(inner_div.name, "div");

    let math = expect_element(&parsed.root_nodes[1]);
    assert_eq!(math.name, ":math:math");
    let mi = expect_element(&math.children[0]);
    assert_eq!(mi.name, ":math:mi");
}

#[test]
fn incomplete_tag_open_and_less_than_in_text() {
    // `<` followed by space is treated as text, not a tag
    let text_lt = parse_html("1 < 2 && 3 > 1");
    assert!(text_lt.errors.is_empty());
    assert_eq!(expect_text(&text_lt.root_nodes[0]).value, "1 < 2 && 3 > 1");

    // Incomplete tag at EOF reports error
    let incomplete = parse_html("<div attr=\"val\"");
    assert_eq!(incomplete.errors.len(), 1);
    assert!(incomplete.errors[0]
        .msg
        .contains("Opening tag \"div\" not terminated."));
}

// ============================================================================
// 4. Attributes, Bindings, Interpolations
// ============================================================================

#[test]
fn attributes_bindings_events_and_tailwind_brackets() {
    let src = r#"<input [value]="user.name" (input)="onInput($event)" [(ngModel)]="val" [attr.aria-label]="'hi'" #inputRef *ngIf="show" unquoted=123 single='sq' [&_p]:mt-4="tw" xlink:href="https://angular.dev" />"#;
    let parsed = parse_html(src);
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);
    let el = expect_element(&parsed.root_nodes[0]);
    let attrs: Vec<(&str, &str)> = el
        .attrs
        .iter()
        .map(|a| (a.name.as_str(), a.value.as_str()))
        .collect();
    assert_eq!(
        attrs,
        vec![
            ("[value]", "user.name"),
            ("(input)", "onInput($event)"),
            ("[(ngModel)]", "val"),
            ("[attr.aria-label]", "'hi'"),
            ("#inputRef", ""),
            ("*ngIf", "show"),
            ("unquoted", "123"),
            ("single", "sq"),
            ("[&_p]:mt-4", "tw"),
            (":xlink:href", "https://angular.dev"),
        ]
    );
}

#[test]
fn text_and_attribute_interpolations_with_quotes_and_comments() {
    let src = r#"<div title="Hello {{ user.name }}!">{{ '}} still string' }} and {{ a // 'not a quote' }}</div>"#;
    let lex = tokenize_default(src);
    assert!(lex.errors.is_empty(), "errors: {:?}", lex.errors);

    let attr_interp = lex
        .tokens
        .iter()
        .find(|t| t.token_type == TokenType::AttrValueInterpolation)
        .unwrap();
    assert_eq!(attr_interp.parts, vec!["{{", " user.name ", "}}"]);

    let text_interps: Vec<_> = lex
        .tokens
        .iter()
        .filter(|t| t.token_type == TokenType::Interpolation)
        .collect();
    assert_eq!(text_interps.len(), 2);
    assert_eq!(
        text_interps[0].parts,
        vec!["{{", " '}} still string' ", "}}"]
    );
    assert_eq!(
        text_interps[1].parts,
        vec!["{{", " a // 'not a quote' ", "}}"]
    );

    let parsed = parse_html(src);
    assert!(parsed.errors.is_empty());
    let div = expect_element(&parsed.root_nodes[0]);
    assert_eq!(div.attrs[0].value, "Hello {{ user.name }}!");
    assert_eq!(div.attrs[0].value_tokens.as_ref().unwrap().len(), 3);
    assert_eq!(
        expect_text(&div.children[0]).value,
        "{{ '}} still string' }} and {{ a // 'not a quote' }}"
    );
}

#[test]
fn custom_interpolation_config() {
    let opts = TokenizeOptions {
        interpolation_config: Some(InterpolationConfig::new("{%", "%}")),
        ..Default::default()
    };
    let lex = tokenize_html("Hello {% user.name %}!", &opts);
    assert!(lex.errors.is_empty());
    assert_eq!(lex.tokens[0].token_type, TokenType::Text);
    assert_eq!(lex.tokens[0].parts, vec!["Hello "]);
    assert_eq!(lex.tokens[1].token_type, TokenType::Interpolation);
    assert_eq!(lex.tokens[1].parts, vec!["{%", " user.name ", "%}"]);
    assert_eq!(lex.tokens[2].token_type, TokenType::Text);
    assert_eq!(lex.tokens[2].parts, vec!["!"]);
}

// ============================================================================
// 5. Named & Numeric HTML Entities
// ============================================================================

#[test]
fn named_and_numeric_entities_in_text_and_attributes() {
    let src = "<p data-val=\"&quot;&amp;&lt;&gt;\">&amp; &lt; &#123; &#x1F600; &#X41; a & b &ngsp;</p>";
    let lex = tokenize_default(src);
    assert!(lex.errors.is_empty(), "errors: {:?}", lex.errors);

    let entities: Vec<(&str, &str)> = lex
        .tokens
        .iter()
        .filter(|t| t.token_type == TokenType::EncodedEntity)
        .map(|t| (t.parts[0].as_str(), t.parts[1].as_str()))
        .collect();

    assert_eq!(
        entities,
        vec![
            ("\"", "&quot;"),
            ("&", "&amp;"),
            ("<", "&lt;"),
            (">", "&gt;"),
            ("&", "&amp;"),
            ("<", "&lt;"),
            ("{", "&#123;"),
            ("😀", "&#x1F600;"),
            ("A", "&#X41;"),
            (&NGSP_UNICODE.to_string(), "&ngsp;"),
        ]
    );

    let parsed = parse_html(src);
    assert!(parsed.errors.is_empty());
    let p = expect_element(&parsed.root_nodes[0]);
    assert_eq!(p.attrs[0].value, "\"&<>");
    assert_eq!(
        expect_text(&p.children[0]).value,
        format!("& < {{ 😀 A a & b {}", NGSP_UNICODE)
    );
}

#[test]
fn invalid_entities_report_errors() {
    let unknown_named = tokenize_default("&doesNotExist;");
    assert_eq!(unknown_named.errors.len(), 1);
    assert!(unknown_named.errors[0]
        .msg
        .contains("Unknown entity \"doesNotExist\""));

    let missing_semi_dec = tokenize_default("&#123 abc");
    assert_eq!(missing_semi_dec.errors.len(), 1);
    assert!(missing_semi_dec.errors[0]
        .msg
        .contains("decimal character reference entities must end with \";\""));

    let missing_semi_hex = tokenize_default("&#x1F abc");
    assert_eq!(missing_semi_hex.errors.len(), 1);
    assert!(missing_semi_hex.errors[0]
        .msg
        .contains("hexadecimal character reference entities must end with \";\""));
}

// ============================================================================
// 6. Control Flow Blocks (`@if`, `@for`, `@switch`, `@defer`) & `@let`
// ============================================================================

#[test]
fn blocks_if_else_if_else() {
    let src = "@if (user.isAdmin) {<span>Admin</span>} @else   if (user.isGuest) {<span>Guest</span>} @else {<span>User</span>}";
    let parsed = parse_html(src);
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);

    let blocks: Vec<&ast::Block> = parsed
        .root_nodes
        .iter()
        .filter_map(|n| match n {
            Node::Block(b) => Some(b),
            _ => None,
        })
        .collect();
    assert_eq!(blocks.len(), 3);

    assert_eq!(blocks[0].name, "if");
    assert_eq!(blocks[0].parameters.len(), 1);
    assert_eq!(blocks[0].parameters[0].expression, "user.isAdmin");
    assert_eq!(expect_element(&blocks[0].children[0]).name, "span");

    // `@else   if` normalizes horizontal whitespace to `"else if"`
    assert_eq!(blocks[1].name, "else if");
    assert_eq!(blocks[1].parameters[0].expression, "user.isGuest");

    assert_eq!(blocks[2].name, "else");
    assert!(blocks[2].parameters.is_empty());
}

#[test]
fn blocks_for_with_track_let_and_empty() {
    let src = "@for (item of items; track item.id; let idx = $index, first = $first) {<li>{{ item.name }}</li>} @empty {<li>None</li>}";
    let parsed = parse_html(src);
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);

    let blocks: Vec<&ast::Block> = parsed
        .root_nodes
        .iter()
        .filter_map(|n| match n {
            Node::Block(b) => Some(b),
            _ => None,
        })
        .collect();
    assert_eq!(blocks.len(), 2);

    assert_eq!(blocks[0].name, "for");
    let params: Vec<&str> = blocks[0]
        .parameters
        .iter()
        .map(|p| p.expression.as_str())
        .collect();
    assert_eq!(
        params,
        vec![
            "item of items",
            "track item.id",
            "let idx = $index, first = $first",
        ]
    );
    assert_eq!(expect_element(&blocks[0].children[0]).name, "li");

    assert_eq!(blocks[1].name, "empty");
}

#[test]
fn blocks_switch_consecutive_cases_default_and_default_never() {
    let src = "@switch (mode) {@case ('a') @case ('b') {<p>AB</p>} @default {<p>Other</p>}}";
    let parsed = parse_html(src);
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);

    let sw = expect_block(&parsed.root_nodes[0]);
    assert_eq!(sw.name, "switch");
    assert_eq!(sw.parameters[0].expression, "mode");

    let inner_blocks: Vec<&ast::Block> = sw
        .children
        .iter()
        .filter_map(|n| match n {
            Node::Block(b) => Some(b),
            _ => None,
        })
        .collect();
    assert_eq!(inner_blocks.len(), 3);
    assert_eq!(inner_blocks[0].name, "case");
    assert_eq!(inner_blocks[0].parameters[0].expression, "'a'");
    assert!(inner_blocks[0].children.is_empty());

    assert_eq!(inner_blocks[1].name, "case");
    assert_eq!(inner_blocks[1].parameters[0].expression, "'b'");
    assert_eq!(expect_element(&inner_blocks[1].children[0]).name, "p");

    assert_eq!(inner_blocks[2].name, "default");

    // Exhaustive `@default never;`
    let exhaustive = parse_html("@switch (x) {@case (1) {one} @default never;}");
    assert!(exhaustive.errors.is_empty(), "errors: {:?}", exhaustive.errors);
    let sw2 = expect_block(&exhaustive.root_nodes[0]);
    let def_never = sw2
        .children
        .iter()
        .find_map(|n| match n {
            Node::Block(b) if b.name == "default never" => Some(b),
            _ => None,
        })
        .unwrap();
    assert_eq!(def_never.name, "default never");
}

#[test]
fn blocks_defer_placeholder_loading_error_and_quoted_semicolons() {
    let src = r#"@defer (when isReady; prefetch on idle) {<heavy-comp />} @placeholder (minimum 500ms) {<p>Placeholder</p>} @loading (after 100ms; minimum 1s) {<p>Loading...</p>} @error {<p>Failed</p>}"#;
    let parsed = parse_html(src);
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);

    let blocks: Vec<&ast::Block> = parsed
        .root_nodes
        .iter()
        .filter_map(|n| match n {
            Node::Block(b) => Some(b),
            _ => None,
        })
        .collect();
    assert_eq!(blocks.len(), 4);
    assert_eq!(blocks[0].name, "defer");
    assert_eq!(blocks[0].parameters.len(), 2);
    assert_eq!(blocks[0].parameters[0].expression, "when isReady");
    assert_eq!(blocks[0].parameters[1].expression, "prefetch on idle");
    assert_eq!(blocks[1].name, "placeholder");
    assert_eq!(blocks[2].name, "loading");
    assert_eq!(blocks[3].name, "error");

    // Semicolons and parens inside quotes in block parameters should not split parameter
    let quoted = parse_html(r#"@if (fn("a;b)c") === true) {ok}"#);
    assert!(quoted.errors.is_empty(), "errors: {:?}", quoted.errors);
    let b = expect_block(&quoted.root_nodes[0]);
    assert_eq!(b.parameters.len(), 1);
    assert_eq!(b.parameters[0].expression, r#"fn("a;b)c") === true"#);
}

#[test]
fn let_declarations_and_incomplete_let() {
    let src = r#"@let fullName = user.first + "; " + user.last;<div>{{ fullName }}</div>"#;
    let parsed = parse_html(src);
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);
    assert_eq!(parsed.root_nodes.len(), 2);

    let decl = expect_let(&parsed.root_nodes[0]);
    assert_eq!(decl.name, "fullName");
    assert_eq!(decl.value, r#"user.first + "; " + user.last"#);
    assert_eq!(decl.name_span.to_string(), "fullName");
    assert_eq!(decl.value_span.to_string(), r#"user.first + "; " + user.last"#);

    let div = expect_element(&parsed.root_nodes[1]);
    assert_eq!(div.name, "div");

    // Incomplete @let missing semicolon
    let bad_let = parse_html("@let x = 123");
    assert_eq!(bad_let.errors.len(), 1);
    assert!(bad_let.errors[0].msg.contains("Incomplete @let declaration"));
}

#[test]
fn xml_parser_disables_blocks_and_let_and_treats_tags_uniformly() {
    let xml = XmlParser::new().parse(
        "<root><p>one<p>two</p></p><br>@if (a) {@let x = 1;}</root>",
        "test.xml",
        &TokenizeOptions::default(),
    );
    // Notice `<br>` is NOT void in XML, so `<br>` is unclosed before `</root>` -> 1 error, OR let's test self-closed `<br/>`!
    assert_eq!(xml.errors.len(), 1);

    let valid_xml = XmlParser::new().parse(
        "<root><p>one<p>two</p></p><br/>@if (a) {@let x = 1;}</root>",
        "test.xml",
        &TokenizeOptions::default(),
    );
    assert!(valid_xml.errors.is_empty(), "errors: {:?}", valid_xml.errors);
    let root = expect_element(&valid_xml.root_nodes[0]);
    // In XML, nested <p> inside <p> does NOT auto-close!
    let outer_p = expect_element(&root.children[0]);
    assert_eq!(outer_p.name, "p");
    assert_eq!(outer_p.children.len(), 2);
    assert_eq!(expect_element(&outer_p.children[1]).name, "p");
    // `@if` and `@let` are preserved as plain text in XML!
    assert_eq!(
        expect_text(&root.children[2]).value,
        "@if (a) {@let x = 1;}"
    );
}

#[test]
fn tokenize_let_false_with_blocks_true_does_not_hang() {
    let opts = TokenizeOptions {
        tokenize_blocks: Some(true),
        tokenize_let: Some(false),
        ..Default::default()
    };
    let parsed = parse_html_with_options("hello @let x = 1;", &opts);
    assert!(parsed.errors.is_empty());
    assert_eq!(expect_text(&parsed.root_nodes[0]).value, "hello @let x = 1;");
}

// ============================================================================
// 7. ICU Expansion Forms
// ============================================================================

#[test]
fn icu_expansion_forms_and_nested_icu() {
    let opts = TokenizeOptions {
        tokenize_expansion_forms: Some(true),
        ..Default::default()
    };
    let src = "{count, plural, =0 {none} =1 {<b>one</b> item} other {{{count}} {gender, select, male {men} other {people}}}}";
    let parsed = parse_html_with_options(src, &opts);
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);
    assert_eq!(parsed.root_nodes.len(), 1);

    let exp = expect_expansion(&parsed.root_nodes[0]);
    assert_eq!(exp.switch_value, "count");
    assert_eq!(exp.r#type, "plural");
    assert_eq!(exp.cases.len(), 3);

    assert_eq!(exp.cases[0].value, "=0");
    assert_eq!(expect_text(&exp.cases[0].expression[0]).value, "none");

    assert_eq!(exp.cases[1].value, "=1");
    assert_eq!(expect_element(&exp.cases[1].expression[0]).name, "b");
    assert_eq!(expect_text(&exp.cases[1].expression[1]).value, " item");

    assert_eq!(exp.cases[2].value, "other");
    assert_eq!(expect_text(&exp.cases[2].expression[0]).value, "{{count}} ");
    let nested = expect_expansion(&exp.cases[2].expression[1]);
    assert_eq!(nested.switch_value, "gender");
    assert_eq!(nested.r#type, "select");
    assert_eq!(nested.cases.len(), 2);
}

#[test]
fn icu_non_normalized_line_endings_tracking() {
    let src = "{\r\n  count\r\n, plural, =0 {none} other {many}}";
    let res_unnormalized = tokenize_html(
        src,
        &TokenizeOptions {
            tokenize_expansion_forms: Some(true),
            i18n_normalize_line_endings_in_icus: Some(false),
            ..Default::default()
        },
    );
    assert!(res_unnormalized.errors.is_empty());
    assert_eq!(res_unnormalized.non_normalized_icu_expressions.len(), 1);
    assert_eq!(
        res_unnormalized.non_normalized_icu_expressions[0].parts,
        vec!["\r\n  count\r\n"]
    );

    let res_normalized = tokenize_html(
        src,
        &TokenizeOptions {
            tokenize_expansion_forms: Some(true),
            i18n_normalize_line_endings_in_icus: Some(true),
            ..Default::default()
        },
    );
    assert!(res_normalized.errors.is_empty());
    assert!(res_normalized.non_normalized_icu_expressions.is_empty());
    assert_eq!(res_normalized.tokens[1].parts, vec!["\n  count\n"]);
}

// ============================================================================
// 8. Whitespace Removal (`remove_whitespaces` & `remove_whitespace_nodes`)
// ============================================================================

#[test]
fn whitespace_removal_drops_blank_nodes_and_collapses_spaces() {
    let src = "  <div>\n    <span>  hello   \n   world  </span>\n    <span>&ngsp;&nbsp;</span>\n  </div>  ";
    let parsed = parse_html(src);
    assert!(parsed.errors.is_empty());

    // preserve_significant_whitespace = false (trims leading/trailing inside tags too)
    let trimmed = remove_whitespaces(parsed.clone(), false);
    assert_eq!(trimmed.root_nodes.len(), 1);
    let div = expect_element(&trimmed.root_nodes[0]);
    assert_eq!(div.children.len(), 2); // Whitespace-only text nodes between elements dropped!

    let span1 = expect_element(&div.children[0]);
    assert_eq!(expect_text(&span1.children[0]).value, "hello world");

    let span2 = expect_element(&div.children[1]);
    // `&ngsp;` becomes `' '` and gets trimmed at start since preserve_significant_whitespace=false, while `&nbsp;` (`\u{00A0}`) is preserved!
    assert_eq!(expect_text(&span2.children[0]).value, "\u{00A0}");

    // preserve_significant_whitespace = true (keeps single leading/trailing space, collapses runs)
    let sig_nodes = remove_whitespace_nodes(&parsed.root_nodes, true);
    let div_sig = expect_element(&sig_nodes[0]);
    let span1_sig = expect_element(&div_sig.children[0]);
    assert_eq!(expect_text(&span1_sig.children[0]).value, " hello world ");
    let span2_sig = expect_element(&div_sig.children[1]);
    assert_eq!(expect_text(&span2_sig.children[0]).value, " \u{00A0}");
}

#[test]
fn whitespace_removal_respects_pre_and_ng_preserve_whitespaces() {
    let src = "<pre>\n  keep   all   spaces  </pre><div ngPreserveWhitespaces>  keep   me  </div>";
    let parsed = parse_html(src);
    let trimmed = remove_whitespaces(parsed, false);

    let pre = expect_element(&trimmed.root_nodes[0]);
    // `<pre>` strips the single first `\n` during parsing, then preserves remaining spaces
    assert_eq!(expect_text(&pre.children[0]).value, "  keep   all   spaces  ");

    let div = expect_element(&trimmed.root_nodes[1]);
    // `ngPreserveWhitespaces` marker attribute is stripped, and inner whitespace is untouched
    assert!(div.attrs.is_empty());
    assert_eq!(expect_text(&div.children[0]).value, "  keep   me  ");
}

// ============================================================================
// 9. Additional Edge Cases (UTF-8, Premature Interpolations, Error Recovery)
// ============================================================================

#[test]
fn multibyte_utf8_emoji_and_cjk_spans_and_values() {
    let src = "<div>こんにちは 😀 {{ '🚀' }}</div>@let greeting = 'héllo';<span>{{ greeting }}</span>";
    let parsed = parse_html(src);
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);
    assert_eq!(parsed.root_nodes.len(), 3);

    let div = expect_element(&parsed.root_nodes[0]);
    assert_eq!(expect_text(&div.children[0]).value, "こんにちは 😀 {{ '🚀' }}");
    assert_eq!(div.source_span.to_string(), "<div>こんにちは 😀 {{ '🚀' }}</div>");

    let decl = expect_let(&parsed.root_nodes[1]);
    assert_eq!(decl.name, "greeting");
    assert_eq!(decl.value, "'héllo'");
    assert_eq!(decl.name_span.to_string(), "greeting");
    assert_eq!(decl.value_span.to_string(), "'héllo'");
}

#[test]
fn escaped_string_surrogate_pair_combines_to_emoji() {
    let opts = TokenizeOptions {
        escaped_string: Some(true),
        ..Default::default()
    };
    let res = tokenize_html(r"hello \uD83D\uDE00 world", &opts);
    assert!(res.errors.is_empty(), "errors: {:?}", res.errors);
    assert_eq!(res.tokens[0].parts, vec!["hello 😀 world"]);
}

#[test]
fn premature_interpolation_end_on_tag_start_and_eof_and_quotes() {
    // Tag starting inside interpolation terminates interpolation before `<span`
    let parsed = parse_html("<div>{{ unclosed <span>inner</span></div>");
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);
    let div = expect_element(&parsed.root_nodes[0]);
    assert_eq!(expect_text(&div.children[0]).value, "{{ unclosed ");
    assert_eq!(expect_element(&div.children[1]).name, "span");

    // Unclosed interpolation at EOF has 2 parts `["{{", " expr"]`
    let lex_eof = tokenize_default("{{ expr");
    assert!(lex_eof.errors.is_empty());
    let interp = lex_eof
        .tokens
        .iter()
        .find(|t| t.token_type == TokenType::Interpolation)
        .unwrap();
    assert_eq!(interp.parts, vec!["{{", " expr"]);

    // Escaped quotes and backticks inside interpolation
    let bt = tokenize_default(r#"{{ "a \" }} b" + `c }} d` }}"#);
    assert!(bt.errors.is_empty());
    let bt_interp = bt
        .tokens
        .iter()
        .find(|t| t.token_type == TokenType::Interpolation)
        .unwrap();
    assert_eq!(
        bt_interp.parts,
        vec!["{{", r#" "a \" }} b" + `c }} d` "#, "}}"]
    );
}

#[test]
fn nested_parens_in_block_params_and_block_error_cases() {
    let ok = parse_html("@if ((a || b) && fn(1, (2 + 3))) {yes}");
    assert!(ok.errors.is_empty(), "errors: {:?}", ok.errors);
    let b = expect_block(&ok.root_nodes[0]);
    assert_eq!(b.parameters[0].expression, "(a || b) && fn(1, (2 + 3))");

    // Incomplete block (missing `{`)
    let inc = parse_html("@if (cond) <div>hi</div>");
    assert_eq!(inc.errors.len(), 1);
    assert!(inc.errors[0].msg.contains("Incomplete block \"if\""));

    // Unclosed block at EOF
    let unclosed = parse_html("@if (cond) {<span>hi</span>");
    assert_eq!(unclosed.errors.len(), 1);
    assert!(unclosed.errors[0].msg.contains("Unclosed block \"if\""));

    // Unexpected closing brace
    let extra_close = parse_html("<div>hi</div>}");
    assert_eq!(extra_close.errors.len(), 1);
    assert!(extra_close.errors[0]
        .msg
        .contains("Unexpected closing block"));
}

#[test]
fn svg_title_uses_parsable_data_and_colon_attr_errors() {
    // `<svg:title>` has content type ParsableData (child tags are parsed as elements!)
    let parsed = parse_html("<svg:title><b>bold</b></svg:title>");
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);
    let title = expect_element(&parsed.root_nodes[0]);
    assert_eq!(title.name, ":svg:title");
    assert_eq!(expect_element(&title.children[0]).name, ":svg:b");

    // Attribute starting with `:` reports error
    let bad_attr = parse_html("<div :bad=\"1\"></div>");
    assert_eq!(bad_attr.errors.len(), 1);
    assert!(bad_attr.errors[0]
        .msg
        .contains("Attribute names cannot start with a colon"));
}

#[test]
fn entities_decoded_in_interpolation_and_icu_unescaped_brace_hint() {
    let parsed = parse_html("{{ 'a &amp; &#x42; &#67;' }}");
    assert!(parsed.errors.is_empty());
    assert_eq!(
        expect_text(&parsed.root_nodes[0]).value,
        "{{ 'a & B C' }}"
    );

    // Unescaped `{` when `tokenize_expansion_forms: Some(true)` gives helpful error message
    let bad_icu = parse_html_with_options(
        "<div>{not_an_icu}</div>",
        &TokenizeOptions {
            tokenize_expansion_forms: Some(true),
            ..Default::default()
        },
    );
    assert!(!bad_icu.errors.is_empty());
    assert!(bad_icu.errors[0]
        .msg
        .contains("Do you have an unescaped \"{\" in your template?"));
}

#[test]
fn whitespace_visitor_preserves_space_adjacent_to_icu_expansion() {
    let parsed = parse_html_with_options(
        "<div>   {count, plural, =0 {none} other {many}}   </div>",
        &TokenizeOptions {
            tokenize_expansion_forms: Some(true),
            ..Default::default()
        },
    );
    assert!(parsed.errors.is_empty());
    let trimmed = remove_whitespaces(parsed, true);
    let div = expect_element(&trimmed.root_nodes[0]);
    // Whitespace text nodes adjacent to an Expansion sibling are kept (collapsed to single space)
    assert_eq!(div.children.len(), 3);
    assert_eq!(expect_text(&div.children[0]).value, " ");
    assert_eq!(expect_expansion(&div.children[1]).switch_value, "count");
    assert_eq!(expect_text(&div.children[2]).value, " ");
}
