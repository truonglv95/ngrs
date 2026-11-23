//! Port of `@angular/compiler/src/render3/view/i18n/`
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/view/i18n/`

pub mod get_msg_utils;
pub mod icu_serializer;
pub mod localize_utils;
pub mod meta;
pub mod util;

pub use get_msg_utils::{create_google_get_msg_statements, serialize_i18n_message_for_get_msg};
pub use icu_serializer::serialize_icu_node;
pub use localize_utils::{
    SerializedLocalizeMessage, create_localize_statements, serialize_i18n_message_for_localize,
};
pub use meta::{I18nMeta, I18nMetaVisitor, i18n_meta_to_js_doc, parse_i18n_meta};
pub use util::{
    I18N_ATTR, I18N_ATTR_PREFIX, I18N_ICU_VAR_PREFIX, format_i18n_placeholder_name,
    format_i18n_placeholder_names_in_map, has_i18n_attrs, icu_from_i18n_message,
    icu_from_i18n_message_mut, is_i18n_attribute, placeholders_to_params,
};
