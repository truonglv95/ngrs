//! Port of `@angular/compiler/src/ml_parser/html_parser.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/ml_parser/html_parser.ts`

use crate::ml_parser::html_tags::get_html_tag_definition;
use crate::ml_parser::lexer::TokenizeOptions;
use crate::ml_parser::parser::{ParseTreeResult, Parser};

/// HTML parser that uses HTML tag definitions.
pub struct HtmlParser {
    parser: Parser,
}

impl HtmlParser {
    /// Creates a new HTML parser.
    pub fn new() -> Self {
        Self {
            parser: Parser::new(|tag_name| get_html_tag_definition(tag_name)),
        }
    }

    /// Parses HTML source text into an AST.
    pub fn parse(&self, source: &str, url: &str, options: &TokenizeOptions) -> ParseTreeResult {
        self.parser.parse(source, url, options)
    }
}

impl Default for HtmlParser {
    fn default() -> Self {
        Self::new()
    }
}
