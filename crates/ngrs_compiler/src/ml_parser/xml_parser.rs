//! Port of `@angular/compiler/src/ml_parser/xml_parser.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/ml_parser/xml_parser.ts`

use crate::ml_parser::lexer::TokenizeOptions;
use crate::ml_parser::parser::{ParseTreeResult, Parser};
use crate::ml_parser::xml_tags::get_xml_tag_definition;

/// XML parser that uses XML tag definitions.
///
/// In XML mode, blocks and let declarations are not supported.
pub struct XmlParser {
    parser: Parser,
}

impl XmlParser {
    /// Creates a new XML parser.
    pub fn new() -> Self {
        Self {
            parser: Parser::new(|tag_name| get_xml_tag_definition(tag_name)),
        }
    }

    /// Parses XML source text into an AST.
    ///
    /// Blocks and `@let` declarations are not tokenized in XML mode.
    pub fn parse(&self, source: &str, url: &str, options: &TokenizeOptions) -> ParseTreeResult {
        let mut xml_options = options.clone();
        // Blocks and let declarations aren't supported in an XML context
        xml_options.tokenize_blocks = Some(false);
        xml_options.tokenize_let = Some(false);
        self.parser.parse(source, url, &xml_options)
    }
}

impl Default for XmlParser {
    fn default() -> Self {
        Self::new()
    }
}
