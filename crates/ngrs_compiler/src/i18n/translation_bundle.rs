//! Port of `@angular/compiler/src/i18n/translation_bundle.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/i18n/translation_bundle.ts`

use std::sync::Arc;

use indexmap::IndexMap;

use crate::core::MissingTranslationStrategy;
use crate::i18n::i18n_ast as i18n;
use crate::i18n::serializers::serializer::{I18nNodesMap, PlaceholderMapper, Serializer};
use crate::i18n::serializers::xml_helper::escape_xml;
use crate::ml_parser::ast as html;
use crate::ml_parser::html_parser::HtmlParser;
use crate::ml_parser::lexer::TokenizeOptions;
use crate::util::ParseError;

/// Warning sink used by [`TranslationBundle`] and [`crate::i18n::I18NHtmlParser`].
pub trait Console: Send + Sync {
    fn warn(&self, message: &str);
}

/// Function computing a message ID from a [`i18n::Message`].
pub type DigestFn = Box<dyn Fn(&i18n::Message) -> String + Send + Sync>;

/// Factory creating an optional [`PlaceholderMapper`] for a [`i18n::Message`].
pub type MapperFactoryFn =
    Box<dyn Fn(&i18n::Message) -> Option<Box<dyn PlaceholderMapper>> + Send + Sync>;

/// A container for translated messages.
pub struct TranslationBundle {
    i18n_nodes_by_msg_id: I18nNodesMap,
    locale: Option<String>,
    digest_fn: DigestFn,
    mapper_factory: Option<MapperFactoryFn>,
    missing_translation_strategy: MissingTranslationStrategy,
    console: Option<Arc<dyn Console>>,
}

impl TranslationBundle {
    /// Creates a new [`TranslationBundle`].
    pub fn new(
        i18n_nodes_by_msg_id: IndexMap<String, Vec<i18n::Node>>,
        locale: Option<String>,
        digest: impl Fn(&i18n::Message) -> String + Send + Sync + 'static,
        mapper_factory: Option<MapperFactoryFn>,
        missing_translation_strategy: MissingTranslationStrategy,
        console: Option<Arc<dyn Console>>,
    ) -> Self {
        Self::with_nodes_map(
            I18nNodesMap::from_eager(i18n_nodes_by_msg_id),
            locale,
            digest,
            mapper_factory,
            missing_translation_strategy,
            console,
        )
    }

    /// Creates a new [`TranslationBundle`] backed by an [`I18nNodesMap`] (eager or lazy).
    pub fn with_nodes_map(
        i18n_nodes_by_msg_id: I18nNodesMap,
        locale: Option<String>,
        digest: impl Fn(&i18n::Message) -> String + Send + Sync + 'static,
        mapper_factory: Option<MapperFactoryFn>,
        missing_translation_strategy: MissingTranslationStrategy,
        console: Option<Arc<dyn Console>>,
    ) -> Self {
        Self {
            i18n_nodes_by_msg_id,
            locale,
            digest_fn: Box::new(digest),
            mapper_factory,
            missing_translation_strategy,
            console,
        }
    }

    /// Creates a [`TranslationBundle`] by parsing `content` with `serializer`.
    pub fn load(
        content: &str,
        url: &str,
        serializer: &Arc<dyn Serializer>,
        missing_translation_strategy: MissingTranslationStrategy,
        console: Option<Arc<dyn Console>>,
    ) -> Result<Self, String> {
        let loaded = serializer.load(content, url)?;
        let s_digest = Arc::clone(serializer);
        let s_mapper = Arc::clone(serializer);
        Ok(Self::with_nodes_map(
            loaded.i18n_nodes_by_msg_id,
            loaded.locale,
            move |m| s_digest.digest(m),
            Some(Box::new(move |m| s_mapper.create_name_mapper(m))),
            missing_translation_strategy,
            console,
        ))
    }

    /// Computes the message ID for `src_msg` using this bundle's digest function.
    pub fn digest(&self, src_msg: &i18n::Message) -> String {
        (self.digest_fn)(src_msg)
    }

    /// Returns the translation as HTML AST nodes from the given source message.
    pub fn get(&self, src_msg: &i18n::Message) -> Result<Vec<html::Node>, String> {
        let mut visitor = I18nToHtmlVisitor {
            bundle: self,
            errors: Vec::new(),
            extra_error_msgs: Vec::new(),
            context_stack: Vec::new(),
        };
        let (nodes, errors, extra_msgs) = visitor.convert(src_msg);
        if !errors.is_empty() || !extra_msgs.is_empty() {
            let mut lines: Vec<String> = errors.iter().map(ToString::to_string).collect();
            lines.extend(extra_msgs);
            return Err(lines.join("\n"));
        }
        Ok(nodes)
    }

    /// Returns `true` if this bundle has a translation for `src_msg`.
    pub fn has(&self, src_msg: &i18n::Message) -> bool {
        let id = self.digest(src_msg);
        self.i18n_nodes_by_msg_id.contains_key(&id)
    }
}

struct ConversionContext<'a> {
    src_msg: &'a i18n::Message,
    mapper: Option<Box<dyn PlaceholderMapper>>,
    use_mapper: bool,
}

impl ConversionContext<'_> {
    fn map_name(&self, name: &str) -> Option<String> {
        if self.use_mapper
            && let Some(mapper) = &self.mapper
        {
            return mapper.to_internal_name(name);
        }
        Some(name.to_string())
    }
}

struct I18nToHtmlVisitor<'a> {
    bundle: &'a TranslationBundle,
    errors: Vec<ParseError>,
    extra_error_msgs: Vec<String>,
    context_stack: Vec<ConversionContext<'a>>,
}

impl<'a> I18nToHtmlVisitor<'a> {
    fn convert(
        &mut self,
        src_msg: &'a i18n::Message,
    ) -> (Vec<html::Node>, Vec<ParseError>, Vec<String>) {
        self.context_stack.clear();
        self.errors.clear();
        self.extra_error_msgs.clear();

        let text = self.convert_to_text(src_msg);

        let url = src_msg
            .nodes
            .first()
            .map_or("", |n| n.source_span().start.file.url.as_str());
        let options = TokenizeOptions {
            tokenize_expansion_forms: Some(true),
            ..Default::default()
        };
        let html_res = HtmlParser::new().parse(&text, url, &options);

        let mut all_errors = std::mem::take(&mut self.errors);
        all_errors.extend(html_res.errors);
        (
            html_res.root_nodes,
            all_errors,
            std::mem::take(&mut self.extra_error_msgs),
        )
    }

    fn current_ctx(&self) -> &ConversionContext<'a> {
        self.context_stack
            .last()
            .expect("I18nToHtmlVisitor context_stack must be non-empty")
    }

    fn convert_to_text(&mut self, src_msg: &'a i18n::Message) -> String {
        let id = self.bundle.digest(src_msg);
        let mapper = self
            .bundle
            .mapper_factory
            .as_ref()
            .and_then(|factory| factory(src_msg));

        let (nodes, use_mapper) = match self.bundle.i18n_nodes_by_msg_id.try_get(&id) {
            Some(Ok(translated_nodes)) => (translated_nodes, true),
            Some(Err(lazy_err)) => {
                self.extra_error_msgs.push(lazy_err.to_string());
                (&[][..], true)
            }
            None => {
                let ctx = self
                    .bundle
                    .locale
                    .as_deref()
                    .map_or_else(String::new, |l| format!(" for locale \"{l}\""));
                let msg_text = format!("Missing translation for message \"{id}\"{ctx}");
                match self.bundle.missing_translation_strategy {
                    MissingTranslationStrategy::Error => {
                        if let Some(first) = src_msg.nodes.first() {
                            self.errors
                                .push(ParseError::new(first.source_span().clone(), msg_text));
                        } else {
                            self.extra_error_msgs.push(msg_text);
                        }
                    }
                    MissingTranslationStrategy::Warning => {
                        if let Some(console) = &self.bundle.console {
                            console.warn(&msg_text);
                        }
                    }
                    MissingTranslationStrategy::Ignore => {}
                }
                (src_msg.nodes.as_slice(), false)
            }
        };

        self.context_stack.push(ConversionContext {
            src_msg,
            mapper,
            use_mapper,
        });

        let text: String = nodes.iter().map(|node| node.visit(self, ())).collect();
        self.context_stack.pop();
        text
    }
}

impl i18n::Visitor<()> for I18nToHtmlVisitor<'_> {
    type Result = String;

    fn visit_text(&mut self, text: &i18n::Text, _context: ()) -> String {
        escape_xml(&text.value)
    }

    fn visit_container(&mut self, container: &i18n::Container, _context: ()) -> String {
        container
            .children
            .iter()
            .map(|n| n.visit(self, ()))
            .collect()
    }

    fn visit_icu(&mut self, icu: &i18n::Icu, _context: ()) -> String {
        let cases: Vec<String> = icu
            .cases
            .iter()
            .map(|(k, v)| format!("{k} {{{}}}", v.visit(self, ())))
            .collect();

        let exp = self
            .current_ctx()
            .src_msg
            .placeholders
            .get(&icu.expression)
            .map_or_else(|| icu.expression.clone(), |ph| ph.text.clone());

        format!("{{{exp}, {}, {}}}", icu.r#type, cases.join(" "))
    }

    fn visit_placeholder(&mut self, ph: &i18n::Placeholder, _context: ()) -> String {
        if let Some(ph_name) = self.current_ctx().map_name(&ph.name) {
            let src_msg = self.current_ctx().src_msg;

            if let Some(found) = src_msg.placeholders.get(&ph_name) {
                return found.text.clone();
            }

            if let Some(sub_msg) = src_msg.placeholder_to_message.get(&ph_name) {
                return self.convert_to_text(sub_msg);
            }
        }

        self.errors.push(ParseError::new(
            ph.source_span.clone(),
            format!("Unknown placeholder \"{}\"", ph.name),
        ));
        String::new()
    }

    fn visit_tag_placeholder(&mut self, ph: &i18n::TagPlaceholder, _context: ()) -> String {
        let tag = &ph.tag;
        let attrs = ph
            .attrs
            .iter()
            .map(|(name, val)| format!("{name}=\"{val}\""))
            .collect::<Vec<_>>()
            .join(" ");
        if ph.is_void {
            return format!("<{tag} {attrs}/>");
        }
        let children: String = ph.children.iter().map(|c| c.visit(self, ())).collect();
        format!("<{tag} {attrs}>{children}</{tag}>")
    }

    fn visit_icu_placeholder(&mut self, ph: &i18n::IcuPlaceholder, _context: ()) -> String {
        let src_msg = self.current_ctx().src_msg;
        if let Some(sub_msg) = src_msg.placeholder_to_message.get(&ph.name) {
            self.convert_to_text(sub_msg)
        } else {
            String::new()
        }
    }

    fn visit_block_placeholder(&mut self, ph: &i18n::BlockPlaceholder, _context: ()) -> String {
        let params = if ph.parameters.is_empty() {
            String::new()
        } else {
            format!(" ({})", ph.parameters.join("; "))
        };
        let children: String = ph.children.iter().map(|c| c.visit(self, ())).collect();
        format!("@{}{params} {{{children}}}", ph.name)
    }
}
