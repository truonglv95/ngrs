//! Port of `@angular/compiler/src/i18n/i18n_html_parser.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/i18n/i18n_html_parser.ts`

use std::collections::HashMap;
use std::sync::Arc;

use indexmap::IndexMap;

use crate::core::MissingTranslationStrategy;
use crate::i18n::digest::digest;
use crate::i18n::extractor_merger::merge_translations;
use crate::i18n::serializers::serializer::Serializer;
use crate::i18n::serializers::xliff::Xliff;
use crate::i18n::serializers::xliff2::Xliff2;
use crate::i18n::serializers::xmb::Xmb;
use crate::i18n::serializers::xtb::Xtb;
use crate::i18n::translation_bundle::{Console, TranslationBundle};
use crate::ml_parser::html_parser::HtmlParser;
use crate::ml_parser::lexer::TokenizeOptions;
use crate::ml_parser::parser::ParseTreeResult;

/// HTML parser wrapper that merges pre-loaded translations into parsed templates.
pub struct I18NHtmlParser {
    html_parser: HtmlParser,
    translation_bundle: TranslationBundle,
}

impl I18NHtmlParser {
    /// Creates an [`I18NHtmlParser`] from optional serialized `translations`.
    pub fn new(
        html_parser: HtmlParser,
        translations: Option<&str>,
        translations_format: Option<&str>,
        missing_translation: MissingTranslationStrategy,
        console: Option<Arc<dyn Console>>,
    ) -> Result<Self, String> {
        let serializer = create_serializer(translations_format);
        Self::with_serializer(
            html_parser,
            translations,
            &serializer,
            missing_translation,
            console,
        )
    }

    /// Creates an [`I18NHtmlParser`] using an explicit [`Serializer`] instance.
    pub fn with_serializer(
        html_parser: HtmlParser,
        translations: Option<&str>,
        serializer: &Arc<dyn Serializer>,
        missing_translation: MissingTranslationStrategy,
        console: Option<Arc<dyn Console>>,
    ) -> Result<Self, String> {
        let translation_bundle = match translations.filter(|s| !s.is_empty()) {
            Some(content) => {
                TranslationBundle::load(content, "i18n", serializer, missing_translation, console)?
            }
            None => TranslationBundle::new(
                IndexMap::new(),
                None,
                digest,
                None,
                missing_translation,
                console,
            ),
        };

        Ok(Self {
            html_parser,
            translation_bundle,
        })
    }

    /// Creates an [`I18NHtmlParser`] with a pre-built [`TranslationBundle`].
    pub fn with_translation_bundle(
        html_parser: HtmlParser,
        translation_bundle: TranslationBundle,
    ) -> Self {
        Self {
            html_parser,
            translation_bundle,
        }
    }

    /// Parses `source` HTML and merges translations into the resulting AST.
    pub fn parse(&self, source: &str, url: &str, options: &TokenizeOptions) -> ParseTreeResult {
        let parse_result = self.html_parser.parse(source, url, options);
        if !parse_result.errors.is_empty() {
            return ParseTreeResult::new(parse_result.root_nodes, parse_result.errors);
        }
        merge_translations(
            &parse_result.root_nodes,
            &self.translation_bundle,
            &[],
            &HashMap::new(),
        )
    }
}

/// Creates a [`Serializer`] for the given translation format name (`xlf`, `xliff`, `xlf2`,
/// `xliff2`, `xmb`, `xtb`).
pub fn create_serializer(format: Option<&str>) -> Arc<dyn Serializer> {
    match format.unwrap_or("xlf").to_ascii_lowercase().as_str() {
        "xmb" => Arc::new(Xmb),
        "xtb" => Arc::new(Xtb),
        "xliff2" | "xlf2" => Arc::new(Xliff2),
        _ => Arc::new(Xliff),
    }
}
