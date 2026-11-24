//! Port of `@angular/compiler/src/i18n/`
//!
//! Reference: `_submodules/angular/packages/compiler/src/i18n/`

pub mod digest;
pub mod extractor_merger;
pub mod i18n_ast;
pub mod i18n_html_parser;
pub mod i18n_parser;
pub mod message_bundle;
pub mod serializers;
pub mod translation_bundle;

#[cfg(test)]
mod tests;

pub use digest::{
    compute_decimal_digest, compute_digest, compute_msg_id, decimal_digest, digest, fingerprint,
    serialize_nodes, sha1,
};
pub use extractor_merger::{ExtractionResult, extract_messages, merge_translations};
pub use i18n_ast::{
    BlockPlaceholder, CloneVisitor, Container, I18nMeta, Icu, IcuPlaceholder, Message,
    MessagePlaceholder, MessageSpan, Node, Placeholder, RecurseVisitor, TagPlaceholder, Text,
    Visitor,
};
pub use i18n_html_parser::{I18NHtmlParser, create_serializer};
pub use i18n_parser::{I18nMessageFactory, VisitNodeFn, create_i18n_message_factory};
pub use message_bundle::MessageBundle;
pub use serializers::{
    I18nNodesMap, PlaceholderMapper, PlaceholderRegistry, RawXtbBundle, Serializer,
    SerializerLoadResult, SimplePlaceholderMapper, Xliff, Xliff2, Xmb, Xtb,
};
pub use translation_bundle::{Console, DigestFn, MapperFactoryFn, TranslationBundle};
