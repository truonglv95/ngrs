//! Port of `@angular/compiler/src/render3/view/i18n/icu_serializer.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/view/i18n/icu_serializer.ts`

use crate::i18n::i18n_ast::{self as i18n, Visitor};
use crate::render3::view::i18n::util::format_i18n_placeholder_name;

struct IcuSerializerVisitor;

impl IcuSerializerVisitor {
    fn format_ph(value: &str) -> String {
        format!("{{{}}}", format_i18n_placeholder_name(value, false))
    }
}

impl i18n::Visitor<()> for IcuSerializerVisitor {
    type Result = String;

    fn visit_text(&mut self, text: &i18n::Text, _context: ()) -> String {
        text.value.clone()
    }

    fn visit_container(&mut self, container: &i18n::Container, _context: ()) -> String {
        container
            .children
            .iter()
            .map(|child| child.visit(self, ()))
            .collect()
    }

    fn visit_icu(&mut self, icu: &i18n::Icu, _context: ()) -> String {
        let str_cases: Vec<String> = icu
            .cases
            .iter()
            .map(|(k, v)| format!("{k} {{{}}}", v.visit(self, ())))
            .collect();
        let exp_ph = icu
            .expression_placeholder
            .as_deref()
            .unwrap_or("undefined");
        format!("{{{exp_ph}, {}, {}}}", icu.r#type, str_cases.join(" "))
    }

    fn visit_tag_placeholder(&mut self, ph: &i18n::TagPlaceholder, _context: ()) -> String {
        if ph.is_void {
            Self::format_ph(&ph.start_name)
        } else {
            let children: String = ph
                .children
                .iter()
                .map(|child| child.visit(self, ()))
                .collect();
            format!(
                "{}{children}{}",
                Self::format_ph(&ph.start_name),
                Self::format_ph(&ph.close_name)
            )
        }
    }

    fn visit_placeholder(&mut self, ph: &i18n::Placeholder, _context: ()) -> String {
        Self::format_ph(&ph.name)
    }

    fn visit_block_placeholder(&mut self, ph: &i18n::BlockPlaceholder, _context: ()) -> String {
        let children: String = ph
            .children
            .iter()
            .map(|child| child.visit(self, ()))
            .collect();
        format!(
            "{}{children}{}",
            Self::format_ph(&ph.start_name),
            Self::format_ph(&ph.close_name)
        )
    }

    fn visit_icu_placeholder(&mut self, ph: &i18n::IcuPlaceholder, _context: ()) -> String {
        Self::format_ph(&ph.name)
    }
}

/// Serializes an [`i18n::Icu`] node into its runtime ICU string representation.
pub fn serialize_icu_node(icu: &i18n::Icu) -> String {
    let mut visitor = IcuSerializerVisitor;
    visitor.visit_icu(icu, ())
}
