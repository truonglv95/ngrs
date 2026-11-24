//! Port of `_submodules/angular/packages/compiler/test/i18n/serializers/i18n_ast_spec.ts`.

use std::sync::Arc;

use indexmap::IndexMap;
use ngrs_compiler::i18n::{self, CloneVisitor, RecurseVisitor, Visitor, serialize_nodes};
use ngrs_compiler::util::{ParseLocation, ParseSourceFile, ParseSourceSpan};

use crate::conformance_i18n::i18n_parser_spec::extract_messages_helper;

fn dummy_span() -> ParseSourceSpan {
    let file = Arc::new(ParseSourceFile::new(String::new(), "url".to_string()));
    let loc = ParseLocation::new(file, 0, 0, 0);
    ParseSourceSpan::new(loc.clone(), loc)
}

struct CountingRecurseVisitor {
    texts: usize,
    placeholders: usize,
    icu_placeholders: usize,
}

impl Visitor<()> for CountingRecurseVisitor {
    type Result = ();

    fn visit_text(&mut self, _text: &i18n::Text, (): ()) {
        self.texts += 1;
    }

    fn visit_container(&mut self, container: &i18n::Container, context: ()) {
        RecurseVisitor::visit_container_with(self, container, context);
    }

    fn visit_icu(&mut self, icu: &i18n::Icu, context: ()) {
        RecurseVisitor::visit_icu_with(self, icu, context);
    }

    fn visit_tag_placeholder(&mut self, ph: &i18n::TagPlaceholder, context: ()) {
        RecurseVisitor::visit_tag_placeholder_with(self, ph, context);
    }

    fn visit_placeholder(&mut self, _ph: &i18n::Placeholder, (): ()) {
        self.placeholders += 1;
    }

    fn visit_icu_placeholder(&mut self, _ph: &i18n::IcuPlaceholder, (): ()) {
        self.icu_placeholders += 1;
    }

    fn visit_block_placeholder(&mut self, ph: &i18n::BlockPlaceholder, context: ()) {
        RecurseVisitor::visit_block_placeholder_with(self, ph, context);
    }
}

mod clone_visitor {
    use super::*;

    #[test]
    fn should_clone_an_ast() {
        let messages = extract_messages_helper(
            r#"<div i18n="m|d">b{count, plural, =0 {{sex, select, male {m}}}}a</div>"#,
            &[],
            &[],
            true,
        );
        let nodes = &messages[0].nodes;
        let text = serialize_nodes(nodes).join("");
        assert_eq!(
            text,
            r#"b<ph icu name="ICU">{count, plural, =0 {[{sex, select, male {[m]}}]}}</ph>a"#
        );

        let mut visitor = CloneVisitor::new();
        let clone_nodes: Vec<i18n::Node> =
            nodes.iter().map(|n| n.visit(&mut visitor, ())).collect();
        assert_eq!(serialize_nodes(nodes), serialize_nodes(&clone_nodes));
        for (n, cloned) in nodes.iter().zip(clone_nodes.iter()) {
            assert_eq!(n, cloned);
            assert!(!std::ptr::eq(n, cloned));
        }
    }
}

mod recurse_visitor {
    use super::*;

    #[test]
    fn should_visit_all_nodes() {
        let span = dummy_span();
        let dummy_icu = i18n::Icu::new("", "", IndexMap::new(), span.clone(), None);
        let container = i18n::Node::Container(i18n::Container::new(
            vec![
                i18n::Node::Text(i18n::Text::new("", span.clone())),
                i18n::Node::Placeholder(i18n::Placeholder::new("", "", span.clone())),
                i18n::Node::IcuPlaceholder(i18n::IcuPlaceholder::new(
                    dummy_icu,
                    "",
                    span.clone(),
                )),
            ],
            span.clone(),
        ));
        let tag = i18n::Node::TagPlaceholder(i18n::TagPlaceholder::new(
            "",
            IndexMap::new(),
            "",
            "",
            vec![container],
            false,
            span.clone(),
            None,
            None,
        ));
        let mut cases = IndexMap::new();
        cases.insert("tag".to_string(), tag);
        let icu = i18n::Node::Icu(i18n::Icu::new("", "", cases, span, None));

        let mut base_visitor = RecurseVisitor::new();
        icu.visit(&mut base_visitor, ());

        let mut visitor = CountingRecurseVisitor {
            texts: 0,
            placeholders: 0,
            icu_placeholders: 0,
        };
        icu.visit(&mut visitor, ());
        assert_eq!(visitor.texts, 1);
        assert_eq!(visitor.placeholders, 1);
        assert_eq!(visitor.icu_placeholders, 1);
    }
}
