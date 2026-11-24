//! Port of `@angular/compiler/src/i18n/serializers/`
//!
//! Reference: `_submodules/angular/packages/compiler/src/i18n/serializers/`

pub mod placeholder;
pub mod serializer;
pub mod xliff;
pub mod xliff2;
pub mod xmb;
pub mod xml_helper;
pub mod xtb;

pub use placeholder::PlaceholderRegistry;
pub use serializer::{
    I18nNodesMap, PlaceholderMapper, Serializer, SerializerLoadResult, SimplePlaceholderMapper,
};
pub use xliff::Xliff;
pub use xliff2::Xliff2;
pub use xmb::Xmb;
pub use xtb::{RawXtbBundle, Xtb};
