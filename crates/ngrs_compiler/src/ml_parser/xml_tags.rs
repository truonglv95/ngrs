//! Port of `@angular/compiler/src/ml_parser/xml_tags.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/ml_parser/xml_tags.ts`

use crate::ml_parser::tags::{TagContentType, TagDefinition};

/// Tag definition for XML elements.
///
/// In XML, all tags behave the same: no implicit closing, no void elements,
/// but they can self-close.
#[derive(Debug, Clone)]
pub struct XmlTagDefinition;

impl TagDefinition for XmlTagDefinition {
    fn closed_by_parent(&self) -> bool {
        false
    }

    fn implicit_namespace_prefix(&self) -> Option<&str> {
        None
    }

    fn is_void(&self) -> bool {
        false
    }

    fn ignore_first_lf(&self) -> bool {
        false
    }

    fn can_self_close(&self) -> bool {
        true
    }

    fn prevent_namespace_inheritance(&self) -> bool {
        false
    }

    fn is_closed_by_child(&self, _name: &str) -> bool {
        false
    }

    fn get_content_type(&self, _prefix: Option<&str>) -> TagContentType {
        TagContentType::ParsableData
    }
}

/// A singleton XML tag definition (all XML tags share the same behavior).
static XML_TAG_DEFINITION: XmlTagDefinition = XmlTagDefinition;

/// Returns the [`XmlTagDefinition`] for any XML tag name.
///
/// In XML, all tags have the same definition.
pub fn get_xml_tag_definition(_tag_name: &str) -> &'static XmlTagDefinition {
    &XML_TAG_DEFINITION
}
