//! Template HTML + binding parser producing Render3 AST nodes.
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/view/template.ts`

use std::sync::{Arc, LazyLock};

use crate::expression_parser::lexer::Lexer;
use crate::expression_parser::parser::Parser;
use crate::ml_parser::html_parser::HtmlParser;
use crate::ml_parser::html_whitespaces::remove_whitespace_nodes_without_root_context_in_place;
use crate::ml_parser::lexer::{LexerRange, TokenizeOptions};
use crate::render3::r3_ast as t;
use crate::render3::r3_template_transform::{Render3ParseOptions, html_ast_to_render3_ast};
use crate::render3::view::i18n::meta::I18nMetaVisitor;
use crate::schema::DomElementSchemaRegistry;
use crate::template_parser::binding_parser::BindingParser;
use crate::util::{ParseError, ParseSourceFile};

/// Default leading trivia characters stripped from source-map segments.
pub const LEADING_TRIVIA_CHARS: &[char] = &[' ', '\n', '\r', '\t'];

static DEFAULT_EXPR_PARSER: LazyLock<Parser> = LazyLock::new(|| Parser::new(Lexer::new()));
static ELEMENT_REGISTRY: LazyLock<DomElementSchemaRegistry> =
    LazyLock::new(DomElementSchemaRegistry::new);

/// Options modifying how a template is parsed by [`parse_template`].
#[derive(Debug, Clone, Default)]
pub struct ParseTemplateOptions {
    /// Include whitespace nodes in the parsed output.
    pub preserve_whitespaces: Option<bool>,
    /// Preserve original line endings instead of normalizing `\r\n` endings to `\n`.
    pub preserve_line_endings: Option<bool>,
    /// Preserve whitespace significant to rendering.
    pub preserve_significant_whitespace: Option<bool>,
    /// Start and end point of the text to parse within the `source` string.
    pub range: Option<LexerRange>,
    /// Optional pre-allocated shared [`ParseSourceFile`] (avoids cloning large host files per template).
    pub source_file: Option<Arc<ParseSourceFile>>,
    /// Whether this text is stored in a JavaScript string with escape sequences.
    pub escaped_string: Option<bool>,
    /// Characters that should be considered as leading trivia.
    pub leading_trivia_chars: Option<Vec<char>>,
    /// Render `$localize` message IDs with additional legacy message IDs (defaults to `true`).
    pub enable_i18n_legacy_message_id_format: Option<bool>,
    /// Normalize `\r\n` line endings in ICU expressions when `true`.
    pub i18n_normalize_line_endings_in_icus: Option<bool>,
    /// Always attempt to convert the parsed HTML AST to an R3 AST despite HTML or i18n errors.
    pub always_attempt_html_to_r3_ast_conversion: Option<bool>,
    /// Collect HTML comment nodes in [`ParsedTemplate::comment_nodes`].
    pub collect_comment_nodes: Option<bool>,
    /// Whether the `@` block syntax is enabled (defaults to `true`).
    pub enable_block_syntax: Option<bool>,
    /// Whether the `@let` syntax is enabled (defaults to `true`).
    pub enable_let_syntax: Option<bool>,
    /// Whether to inject Angular 22+ `%NS%` CSS variable namespace placeholders (defaults to `false`).
    pub enable_css_var_namespacing: Option<bool>,
}

/// Information about a template extracted during [`parse_template`].
#[derive(Debug, Clone)]
pub struct ParsedTemplate {
    /// Whether whitespace nodes were preserved in the parsed output.
    pub preserve_whitespaces: Option<bool>,
    /// Any errors from parsing the template (`None` if there are no errors).
    pub errors: Option<Vec<ParseError>>,
    /// The Render3 template AST parsed from the template.
    pub nodes: Vec<t::Node>,
    /// Any `styleUrls` extracted from `<link rel="stylesheet">` elements in the template.
    pub style_urls: Vec<String>,
    /// Any inline `<style>` contents extracted from the template.
    pub styles: Vec<String>,
    /// Any `<ng-content>` selectors extracted from the template.
    pub ng_content_selectors: Vec<String>,
    /// Any R3 comment nodes extracted when `collect_comment_nodes` is enabled.
    pub comment_nodes: Option<Vec<t::Comment>>,
}

/// Constructs a [`BindingParser`] with the default [`Parser`] and [`DomElementSchemaRegistry`].
pub fn make_binding_parser() -> BindingParser<'static> {
    BindingParser::new(&DEFAULT_EXPR_PARSER, &*ELEMENT_REGISTRY, Vec::new())
}

/// Parses an Angular HTML template string into Render3 [`t::Node`]s and extracted metadata.
pub fn parse_template(
    template: &str,
    template_url: &str,
    options: ParseTemplateOptions,
) -> ParsedTemplate {
    let preserve_whitespaces = options.preserve_whitespaces;
    let keep_whitespaces = preserve_whitespaces.unwrap_or(false);
    let enable_i18n_legacy = options.enable_i18n_legacy_message_id_format.unwrap_or(true);
    let always_attempt = options
        .always_attempt_html_to_r3_ast_conversion
        .unwrap_or(false);
    let collect_comments = options.collect_comment_nodes.unwrap_or(false);

    let mut binding_parser = make_binding_parser()
        .with_css_var_namespacing(options.enable_css_var_namespacing.unwrap_or(false));
    let html_parser = HtmlParser::new();
    let tokenize_options = TokenizeOptions {
        tokenize_expansion_forms: Some(true),
        range: options.range,
        source_file: options.source_file.clone(),
        escaped_string: options.escaped_string,
        i18n_normalize_line_endings_in_icus: options.i18n_normalize_line_endings_in_icus,
        leading_trivia_chars: Some(
            options
                .leading_trivia_chars
                .unwrap_or_else(|| LEADING_TRIVIA_CHARS.to_vec()),
        ),
        preserve_line_endings: options.preserve_line_endings,
        tokenize_blocks: Some(options.enable_block_syntax.unwrap_or(true)),
        tokenize_let: Some(options.enable_let_syntax.unwrap_or(true)),
        interpolation_config: None,
    };

    let parse_result = html_parser.parse(template, template_url, &tokenize_options);

    if !always_attempt && !parse_result.errors.is_empty() {
        return ParsedTemplate {
            preserve_whitespaces,
            errors: Some(parse_result.errors),
            nodes: Vec::new(),
            style_urls: Vec::new(),
            styles: Vec::new(),
            ng_content_selectors: Vec::new(),
            comment_nodes: collect_comments.then_some(Vec::new()),
        };
    }

    let mut root_nodes = parse_result.root_nodes;

    // Use the same `retain_empty_tokens` value for both i18n passes so source spans stay aligned.
    let preserve_sig_ws = options.preserve_significant_whitespace.unwrap_or(true);
    let retain_empty_tokens = !preserve_sig_ws;

    // Fast-skip `I18nMetaVisitor` (avoiding a full HTML AST clone) when no `i18n`/`i18n-*`
    // attributes or ICU expansion nodes (`{expr, plural|select|selectordinal, ...}`) exist
    // anywhere in `root_nodes`.
    let needs_i18n_pass = (template.contains("i18n")
        || (template.contains('{') && template.contains(',')))
        && I18nMetaVisitor::contains_i18n_or_expansion(&root_nodes);

    let (mut has_i18n_meta, i18n_errors) = (false, Vec::new());
    let mut i18n_errors = i18n_errors;
    if needs_i18n_pass {
        // Process i18n meta information before whitespace removal so message IDs match raw content.
        let mut i18n_meta_visitor = I18nMetaVisitor::new(
            !keep_whitespaces,
            enable_i18n_legacy,
            preserve_sig_ws,
            Some(retain_empty_tokens),
        );
        let i18n_meta_result = i18n_meta_visitor.visit_all_with_errors(&root_nodes);

        if !always_attempt && !i18n_meta_result.errors.is_empty() {
            return ParsedTemplate {
                preserve_whitespaces,
                errors: Some(i18n_meta_result.errors),
                nodes: Vec::new(),
                style_urls: Vec::new(),
                styles: Vec::new(),
                ng_content_selectors: Vec::new(),
                comment_nodes: collect_comments.then_some(Vec::new()),
            };
        }

        root_nodes = i18n_meta_result.root_nodes;
        has_i18n_meta = i18n_meta_visitor.has_i18n_meta;
        i18n_errors = i18n_meta_result.errors;
    }

    if !keep_whitespaces {
        remove_whitespace_nodes_without_root_context_in_place(&mut root_nodes, true);

        if has_i18n_meta {
            let mut second_i18n_visitor =
                I18nMetaVisitor::new(false, false, true, Some(retain_empty_tokens));
            root_nodes = second_i18n_visitor
                .visit_all_with_errors(&root_nodes)
                .root_nodes;
        }
    }

    let r3_result = html_ast_to_render3_ast(
        &root_nodes,
        &mut binding_parser,
        Render3ParseOptions {
            collect_comment_nodes: collect_comments,
        },
    );

    let mut errors = r3_result.errors;
    errors.extend(parse_result.errors);
    errors.extend(i18n_errors);

    ParsedTemplate {
        preserve_whitespaces,
        errors: (!errors.is_empty()).then_some(errors),
        nodes: r3_result.nodes,
        style_urls: r3_result.style_urls,
        styles: r3_result.styles,
        ng_content_selectors: r3_result.ng_content_selectors,
        comment_nodes: if collect_comments {
            r3_result.comment_nodes
        } else {
            None
        },
    }
}
