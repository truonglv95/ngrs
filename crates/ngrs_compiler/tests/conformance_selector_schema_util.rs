//! 1:1 Rust conformance port of `@angular/compiler/test/{selector,schema,style_url_resolver,util}*_spec.ts`:
//! - `_submodules/angular/packages/compiler/test/selector/selector_spec.ts`
//! - `_submodules/angular/packages/compiler/test/schema/dom_element_schema_registry_spec.ts`
//! - `_submodules/angular/packages/compiler/test/schema/trusted_types_sinks_spec.ts`
//! - `_submodules/angular/packages/compiler/test/style_url_resolver_spec.ts`
//! - `_submodules/angular/packages/compiler/test/util_spec.ts`

// ============================================================================
// 1. selector/selector_spec.ts
// ============================================================================
mod selector_spec {
    use ngrs_compiler::directive_matching::{CssSelector, SelectorMatcher};
    use ngrs_compiler::ml_parser::ast::Node;
    use ngrs_compiler::ml_parser::html_parser::HtmlParser;
    use ngrs_compiler::ml_parser::lexer::TokenizeOptions;

    #[derive(Default, Clone, Copy)]
    struct SelectorSpecOpts<'a> {
        tag: &'a str,
        attrs: &'a [(&'a str, &'a str)],
        classes: &'a str,
    }

    /// 1:1 port of `getSelectorFor` in `selector_spec.ts`.
    fn get_selector_for(opts: SelectorSpecOpts<'_>) -> CssSelector {
        let mut selector = CssSelector::new();
        selector.set_element(Some(opts.tag));

        for &(name, val) in opts.attrs {
            selector.add_attribute(name, val);
        }

        let trimmed = opts.classes.trim();
        if trimmed.is_empty() {
            // In JS: `"".trim().split(/\s+/g)` yields `[""]`.
            selector.add_class_name("");
        } else {
            for c_name in trimmed.split_whitespace() {
                selector.add_class_name(c_name);
            }
        }

        selector
    }

    mod selector_matcher {
        use super::*;

        fn match_collect(
            matcher: &SelectorMatcher<i32>,
            target: &CssSelector,
            matched: &mut Vec<(CssSelector, i32)>,
        ) -> bool {
            matcher.match_selector(target, |selector, context| {
                matched.push((selector.clone(), *context));
            })
        }

        #[test]
        fn should_select_by_element_name_case_sensitive() {
            let mut matcher = SelectorMatcher::new();
            let mut matched = Vec::new();
            let s1 = CssSelector::parse("someTag").unwrap();
            matcher.add_selectables(&s1, 1);

            assert!(!match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    tag: "SOMEOTHERTAG",
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![]);

            assert!(!match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    tag: "SOMETAG",
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![]);

            assert!(match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    tag: "someTag",
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![(s1[0].clone(), 1)]);
        }

        #[test]
        fn should_select_by_class_name_case_insensitive() {
            let mut matcher = SelectorMatcher::new();
            let mut matched = Vec::new();
            let s1 = CssSelector::parse(".someClass").unwrap();
            let s2 = CssSelector::parse(".someClass.class2").unwrap();
            matcher.add_selectables(&s1, 1);
            matcher.add_selectables(&s2, 2);

            assert!(!match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    classes: "SOMEOTHERCLASS",
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![]);

            assert!(match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    classes: "SOMECLASS",
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![(s1[0].clone(), 1)]);

            matched.clear();
            assert!(match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    classes: "someClass class2",
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![(s1[0].clone(), 1), (s2[0].clone(), 2)]);
        }

        #[test]
        fn should_not_throw_for_class_name_constructor() {
            let matcher: SelectorMatcher<i32> = SelectorMatcher::new();
            let mut matched = Vec::new();
            assert!(!match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    classes: "constructor",
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![]);
        }

        #[test]
        fn should_select_by_attr_name_case_sensitive_independent_of_the_value() {
            let mut matcher = SelectorMatcher::new();
            let mut matched = Vec::new();
            let s1 = CssSelector::parse("[someAttr]").unwrap();
            let s2 = CssSelector::parse("[someAttr][someAttr2]").unwrap();
            matcher.add_selectables(&s1, 1);
            matcher.add_selectables(&s2, 2);

            assert!(!match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    attrs: &[("SOMEOTHERATTR", "")],
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![]);

            assert!(!match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    attrs: &[("SOMEATTR", "")],
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![]);

            assert!(!match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    attrs: &[("SOMEATTR", "someValue")],
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![]);

            assert!(match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    attrs: &[("someAttr", ""), ("someAttr2", "")],
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![(s1[0].clone(), 1), (s2[0].clone(), 2)]);

            matched.clear();
            assert!(match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    attrs: &[("someAttr", "someValue"), ("someAttr2", "")],
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![(s1[0].clone(), 1), (s2[0].clone(), 2)]);

            matched.clear();
            assert!(match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    attrs: &[("someAttr2", ""), ("someAttr", "someValue")],
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![(s1[0].clone(), 1), (s2[0].clone(), 2)]);

            matched.clear();
            assert!(match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    attrs: &[("someAttr2", "someValue"), ("someAttr", "")],
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![(s1[0].clone(), 1), (s2[0].clone(), 2)]);
        }

        #[test]
        fn should_support_dot_in_attribute_names() {
            let mut matcher = SelectorMatcher::new();
            let mut matched = Vec::new();
            let s1 = CssSelector::parse("[foo.bar]").unwrap();
            matcher.add_selectables(&s1, 1);

            assert!(!match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    attrs: &[("barfoo", "")],
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![]);

            matched.clear();
            assert!(match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    attrs: &[("foo.bar", "")],
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![(s1[0].clone(), 1)]);
        }

        #[test]
        fn should_support_dollar_in_attribute_names() {
            let mut matcher = SelectorMatcher::new();
            let mut matched = Vec::new();

            let mut s1 = CssSelector::parse(r"[someAttr\$]").unwrap();
            matcher.add_selectables(&s1, 1);

            assert!(!match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    attrs: &[("someAttr", "")],
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![]);
            matched.clear();

            assert!(match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    attrs: &[("someAttr$", "")],
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![(s1[0].clone(), 1)]);
            matched.clear();

            s1 = CssSelector::parse(r"[some\$attr]").unwrap();
            matcher.add_selectables(&s1, 1);

            assert!(!match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    attrs: &[("someattr", "")],
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![]);

            assert!(match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    attrs: &[("some$attr", "")],
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![(s1[0].clone(), 1)]);
            matched.clear();

            s1 = CssSelector::parse(r"[\$someAttr]").unwrap();
            matcher.add_selectables(&s1, 1);

            assert!(!match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    attrs: &[("someAttr", "")],
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![]);

            assert!(match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    attrs: &[("$someAttr", "")],
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![(s1[0].clone(), 1)]);
            matched.clear();

            s1 = CssSelector::parse(r"[some-\$Attr]").unwrap();
            let s2 = CssSelector::parse(r"[some-\$Attr][some-\$-attr]").unwrap();
            matcher.add_selectables(&s1, 1);
            matcher.add_selectables(&s2, 2);

            assert!(!match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    attrs: &[(r"some\$Attr", "")],
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![]);

            assert!(match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    attrs: &[("some-$-attr", "someValue"), ("some-$Attr", "")],
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![(s1[0].clone(), 1), (s2[0].clone(), 2)]);
            matched.clear();

            assert!(!match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    attrs: &[("someattr$", "")],
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![]);

            assert!(!match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    attrs: &[("some-simple-attr", "")],
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![]);
            matched.clear();
        }

        #[test]
        fn should_select_by_attr_name_only_once_if_the_value_is_from_the_dom() {
            let mut matcher = SelectorMatcher::new();
            let mut matched = Vec::new();
            let s1 = CssSelector::parse("[some-decor]").unwrap();
            matcher.add_selectables(&s1, 1);

            let mut element_selector = CssSelector::new();
            let parsed =
                HtmlParser::new().parse("<div attr></div>", "test", &TokenizeOptions::default());
            let Node::Element(ref element) = parsed.root_nodes[0] else {
                panic!("expected Element");
            };
            let empty = &element.attrs[0].value;
            element_selector.add_attribute("some-decor", empty);
            match_collect(&matcher, &element_selector, &mut matched);
            assert_eq!(matched, vec![(s1[0].clone(), 1)]);
        }

        #[test]
        fn should_select_by_attr_name_case_sensitive_and_value_case_insensitive() {
            let mut matcher = SelectorMatcher::new();
            let mut matched = Vec::new();
            let s1 = CssSelector::parse("[someAttr=someValue]").unwrap();
            matcher.add_selectables(&s1, 1);

            assert!(!match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    attrs: &[("SOMEATTR", "SOMEOTHERATTR")],
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![]);

            assert!(!match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    attrs: &[("SOMEATTR", "SOMEVALUE")],
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![]);

            assert!(match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    attrs: &[("someAttr", "SOMEVALUE")],
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![(s1[0].clone(), 1)]);
        }

        #[test]
        fn should_select_by_element_name_class_name_and_attribute_name_with_value() {
            let mut matcher = SelectorMatcher::new();
            let mut matched = Vec::new();
            let s1 = CssSelector::parse("someTag.someClass[someAttr=someValue]").unwrap();
            matcher.add_selectables(&s1, 1);

            assert!(!match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    tag: "someOtherTag",
                    classes: "someOtherClass",
                    attrs: &[("someOtherAttr", "")],
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![]);

            assert!(!match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    tag: "someTag",
                    classes: "someOtherClass",
                    attrs: &[("someOtherAttr", "")],
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![]);

            assert!(!match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    tag: "someTag",
                    classes: "someClass",
                    attrs: &[("someOtherAttr", "")],
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![]);

            assert!(!match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    tag: "someTag",
                    classes: "someClass",
                    attrs: &[("someAttr", "")],
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![]);

            assert!(match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    tag: "someTag",
                    classes: "someClass",
                    attrs: &[("someAttr", "someValue")],
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![(s1[0].clone(), 1)]);
        }

        #[test]
        fn should_select_by_many_attributes_and_independent_of_the_value() {
            let mut matcher = SelectorMatcher::new();
            let mut matched = Vec::new();
            let s1 = CssSelector::parse("input[type=text][control]").unwrap();
            matcher.add_selectables(&s1, 1);

            let mut css_selector = CssSelector::new();
            css_selector.set_element(Some("input"));
            css_selector.add_attribute("type", "text");
            css_selector.add_attribute("control", "one");

            assert!(match_collect(&matcher, &css_selector, &mut matched));
            assert_eq!(matched, vec![(s1[0].clone(), 1)]);
        }

        #[test]
        fn should_select_independent_of_the_order_in_the_css_selector() {
            let mut matcher = SelectorMatcher::new();
            let mut matched = Vec::new();
            let s1 = CssSelector::parse("[someAttr].someClass").unwrap();
            let s2 = CssSelector::parse(".someClass[someAttr]").unwrap();
            let s3 = CssSelector::parse(".class1.class2").unwrap();
            let s4 = CssSelector::parse(".class2.class1").unwrap();
            matcher.add_selectables(&s1, 1);
            matcher.add_selectables(&s2, 2);
            matcher.add_selectables(&s3, 3);
            matcher.add_selectables(&s4, 4);

            assert!(match_collect(
                &matcher,
                &CssSelector::parse("[someAttr].someClass").unwrap()[0],
                &mut matched,
            ));
            assert_eq!(matched, vec![(s1[0].clone(), 1), (s2[0].clone(), 2)]);

            matched.clear();
            assert!(match_collect(
                &matcher,
                &CssSelector::parse(".someClass[someAttr]").unwrap()[0],
                &mut matched,
            ));
            assert_eq!(matched, vec![(s1[0].clone(), 1), (s2[0].clone(), 2)]);

            matched.clear();
            assert!(match_collect(
                &matcher,
                &CssSelector::parse(".class1.class2").unwrap()[0],
                &mut matched,
            ));
            assert_eq!(matched, vec![(s3[0].clone(), 3), (s4[0].clone(), 4)]);

            matched.clear();
            assert!(match_collect(
                &matcher,
                &CssSelector::parse(".class2.class1").unwrap()[0],
                &mut matched,
            ));
            assert_eq!(matched, vec![(s4[0].clone(), 4), (s3[0].clone(), 3)]);
        }

        #[test]
        fn should_not_select_with_a_matching_not_selector() {
            let mut matcher = SelectorMatcher::new();
            let mut matched = Vec::new();
            matcher.add_selectables(&CssSelector::parse("p:not(.someClass)").unwrap(), 1);
            matcher.add_selectables(&CssSelector::parse("p:not([someAttr])").unwrap(), 2);
            matcher.add_selectables(&CssSelector::parse(":not(.someClass)").unwrap(), 3);
            matcher.add_selectables(&CssSelector::parse(":not(p)").unwrap(), 4);
            matcher.add_selectables(&CssSelector::parse(":not(p[someAttr])").unwrap(), 5);

            assert!(!match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    tag: "p",
                    classes: "someClass",
                    attrs: &[("someAttr", "")],
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![]);
        }

        #[test]
        fn should_select_with_a_non_matching_not_selector() {
            let mut matcher = SelectorMatcher::new();
            let mut matched = Vec::new();
            let s1 = CssSelector::parse("p:not(.someClass)").unwrap();
            let s2 = CssSelector::parse("p:not(.someOtherClass[someAttr])").unwrap();
            let s3 = CssSelector::parse(":not(.someClass)").unwrap();
            let s4 = CssSelector::parse(":not(.someOtherClass[someAttr])").unwrap();
            matcher.add_selectables(&s1, 1);
            matcher.add_selectables(&s2, 2);
            matcher.add_selectables(&s3, 3);
            matcher.add_selectables(&s4, 4);

            assert!(match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    tag: "p",
                    attrs: &[("someOtherAttr", "")],
                    classes: "someOtherClass",
                }),
                &mut matched,
            ));
            assert_eq!(
                matched,
                vec![
                    (s1[0].clone(), 1),
                    (s2[0].clone(), 2),
                    (s3[0].clone(), 3),
                    (s4[0].clone(), 4),
                ]
            );
        }

        #[test]
        fn should_match_star_with_not_selector() {
            let mut matcher = SelectorMatcher::new();
            matcher.add_selectables(&CssSelector::parse(":not([a])").unwrap(), 1);
            assert!(matcher.match_selector(
                &get_selector_for(SelectorSpecOpts {
                    tag: "div",
                    ..Default::default()
                }),
                |_, _| {},
            ));
        }

        #[test]
        fn should_match_with_multiple_not_selectors() {
            let mut matcher = SelectorMatcher::new();
            let mut matched = Vec::new();
            let s1 = CssSelector::parse("div:not([a]):not([b])").unwrap();
            matcher.add_selectables(&s1, 1);

            assert!(!match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    tag: "div",
                    attrs: &[("a", "")],
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert!(!match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    tag: "div",
                    attrs: &[("b", "")],
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert!(match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    tag: "div",
                    attrs: &[("c", "")],
                    ..Default::default()
                }),
                &mut matched,
            ));
        }

        #[test]
        fn should_select_with_one_match_in_a_list() {
            let mut matcher = SelectorMatcher::new();
            let mut matched = Vec::new();
            let s1 = CssSelector::parse("input[type=text], textbox").unwrap();
            matcher.add_selectables(&s1, 1);

            assert!(match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    tag: "textbox",
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![(s1[1].clone(), 1)]);

            matched.clear();
            assert!(match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    tag: "input",
                    attrs: &[("type", "text")],
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched, vec![(s1[0].clone(), 1)]);
        }

        #[test]
        fn should_not_select_twice_with_two_matches_in_a_list() {
            let mut matcher = SelectorMatcher::new();
            let mut matched = Vec::new();
            let s1 = CssSelector::parse("input, .someClass").unwrap();
            matcher.add_selectables(&s1, 1);

            assert!(match_collect(
                &matcher,
                &get_selector_for(SelectorSpecOpts {
                    tag: "input",
                    classes: "someclass",
                    ..Default::default()
                }),
                &mut matched,
            ));
            assert_eq!(matched.len(), 1);
            assert_eq!(matched, vec![(s1[0].clone(), 1)]);
        }
    }

    mod css_selector_parse {
        use super::*;

        #[test]
        fn should_detect_element_names() {
            let css_selector = &CssSelector::parse("sometag").unwrap()[0];
            assert_eq!(css_selector.element.as_deref(), Some("sometag"));
            assert_eq!(css_selector.to_string(), "sometag");
        }

        #[test]
        fn should_detect_attr_names_with_escaped_dollar() {
            let css_selector = &CssSelector::parse(r"[attrname\$]").unwrap()[0];
            assert_eq!(css_selector.attrs, vec!["attrname$", ""]);
            assert_eq!(css_selector.to_string(), r"[attrname\$]");

            let css_selector = &CssSelector::parse(r"[\$attrname]").unwrap()[0];
            assert_eq!(css_selector.attrs, vec!["$attrname", ""]);
            assert_eq!(css_selector.to_string(), r"[\$attrname]");

            let css_selector = &CssSelector::parse(r"[foo\$bar]").unwrap()[0];
            assert_eq!(css_selector.attrs, vec!["foo$bar", ""]);
            assert_eq!(css_selector.to_string(), r"[foo\$bar]");
        }

        #[test]
        fn should_error_on_attr_names_with_unescaped_dollar() {
            assert_eq!(
                CssSelector::parse("[attrname$]").unwrap_err(),
                r#"Error in attribute selector "attrname$". Unescaped "$" is not supported. Please escape with "\$"."#
            );
            assert_eq!(
                CssSelector::parse("[$attrname]").unwrap_err(),
                r#"Error in attribute selector "$attrname". Unescaped "$" is not supported. Please escape with "\$"."#
            );
            assert_eq!(
                CssSelector::parse("[foo$bar]").unwrap_err(),
                r#"Error in attribute selector "foo$bar". Unescaped "$" is not supported. Please escape with "\$"."#
            );
            assert_eq!(
                CssSelector::parse(r"[foo\$bar$]").unwrap_err(),
                r#"Error in attribute selector "foo\$bar$". Unescaped "$" is not supported. Please escape with "\$"."#
            );
        }

        #[test]
        fn should_detect_class_names() {
            let css_selector = &CssSelector::parse(".someClass").unwrap()[0];
            assert_eq!(css_selector.class_names, vec!["someclass"]);
            assert_eq!(css_selector.to_string(), ".someclass");
        }

        #[test]
        fn should_detect_attr_names() {
            let css_selector = &CssSelector::parse("[attrname]").unwrap()[0];
            assert_eq!(css_selector.attrs, vec!["attrname", ""]);
            assert_eq!(css_selector.to_string(), "[attrname]");
        }

        #[test]
        fn should_detect_attr_values() {
            let css_selector = &CssSelector::parse("[attrname=attrvalue]").unwrap()[0];
            assert_eq!(css_selector.attrs, vec!["attrname", "attrvalue"]);
            assert_eq!(css_selector.to_string(), "[attrname=attrvalue]");
        }

        #[test]
        fn should_detect_attr_values_with_double_quotes() {
            let css_selector = &CssSelector::parse(r#"[attrname="attrvalue"]"#).unwrap()[0];
            assert_eq!(css_selector.attrs, vec!["attrname", "attrvalue"]);
            assert_eq!(css_selector.to_string(), "[attrname=attrvalue]");
        }

        #[test]
        fn should_detect_hash_some_value_syntax_and_treat_as_attribute() {
            let css_selector = &CssSelector::parse("#some-value").unwrap()[0];
            assert_eq!(css_selector.attrs, vec!["id", "some-value"]);
            assert_eq!(css_selector.to_string(), "[id=some-value]");
        }

        #[test]
        fn should_detect_attr_values_with_single_quotes() {
            let css_selector = &CssSelector::parse("[attrname='attrvalue']").unwrap()[0];
            assert_eq!(css_selector.attrs, vec!["attrname", "attrvalue"]);
            assert_eq!(css_selector.to_string(), "[attrname=attrvalue]");
        }

        #[test]
        fn should_detect_multiple_parts() {
            let css_selector =
                &CssSelector::parse("sometag[attrname=attrvalue].someclass").unwrap()[0];
            assert_eq!(css_selector.element.as_deref(), Some("sometag"));
            assert_eq!(css_selector.attrs, vec!["attrname", "attrvalue"]);
            assert_eq!(css_selector.class_names, vec!["someclass"]);
            assert_eq!(
                css_selector.to_string(),
                "sometag.someclass[attrname=attrvalue]"
            );
        }

        #[test]
        fn should_detect_multiple_attributes() {
            let css_selector = &CssSelector::parse("input[type=text][control]").unwrap()[0];
            assert_eq!(css_selector.element.as_deref(), Some("input"));
            assert_eq!(css_selector.attrs, vec!["type", "text", "control", ""]);
            assert_eq!(css_selector.to_string(), "input[type=text][control]");
        }

        #[test]
        fn should_detect_not() {
            let css_selector =
                &CssSelector::parse("sometag:not([attrname=attrvalue].someclass)").unwrap()[0];
            assert_eq!(css_selector.element.as_deref(), Some("sometag"));
            assert_eq!(css_selector.attrs.len(), 0);
            assert_eq!(css_selector.class_names.len(), 0);

            let not_selector = &css_selector.not_selectors[0];
            assert_eq!(not_selector.element, None);
            assert_eq!(not_selector.attrs, vec!["attrname", "attrvalue"]);
            assert_eq!(not_selector.class_names, vec!["someclass"]);

            assert_eq!(
                css_selector.to_string(),
                "sometag:not(.someclass[attrname=attrvalue])"
            );
        }

        #[test]
        fn should_detect_not_without_truthy() {
            let css_selector =
                &CssSelector::parse(":not([attrname=attrvalue].someclass)").unwrap()[0];
            assert_eq!(css_selector.element.as_deref(), Some("*"));

            let not_selector = &css_selector.not_selectors[0];
            assert_eq!(not_selector.attrs, vec!["attrname", "attrvalue"]);
            assert_eq!(not_selector.class_names, vec!["someclass"]);

            assert_eq!(
                css_selector.to_string(),
                "*:not(.someclass[attrname=attrvalue])"
            );
        }

        #[test]
        fn should_throw_when_nested_not() {
            assert_eq!(
                CssSelector::parse("sometag:not(:not([attrname=attrvalue].someclass))")
                    .unwrap_err(),
                "Nesting :not in a selector is not allowed"
            );
        }

        #[test]
        fn should_throw_when_multiple_selectors_in_not() {
            assert_eq!(
                CssSelector::parse("sometag:not(a,b)").unwrap_err(),
                "Multiple selectors in :not are not supported"
            );
        }

        #[test]
        fn should_detect_lists_of_selectors() {
            let css_selectors =
                CssSelector::parse(".someclass,[attrname=attrvalue], sometag").unwrap();
            assert_eq!(css_selectors.len(), 3);

            assert_eq!(css_selectors[0].class_names, vec!["someclass"]);
            assert_eq!(css_selectors[1].attrs, vec!["attrname", "attrvalue"]);
            assert_eq!(css_selectors[2].element.as_deref(), Some("sometag"));
        }

        #[test]
        fn should_detect_lists_of_selectors_with_not() {
            let css_selectors =
                CssSelector::parse("input[type=text], :not(textarea), textbox:not(.special)")
                    .unwrap();
            assert_eq!(css_selectors.len(), 3);

            assert_eq!(css_selectors[0].element.as_deref(), Some("input"));
            assert_eq!(css_selectors[0].attrs, vec!["type", "text"]);

            assert_eq!(css_selectors[1].element.as_deref(), Some("*"));
            assert_eq!(
                css_selectors[1].not_selectors[0].element.as_deref(),
                Some("textarea")
            );

            assert_eq!(css_selectors[2].element.as_deref(), Some("textbox"));
            assert_eq!(
                css_selectors[2].not_selectors[0].class_names,
                vec!["special"]
            );
        }
    }
}

// ============================================================================
// 2. schema/dom_element_schema_registry_spec.ts
// ============================================================================
mod dom_element_schema_registry_spec {
    use ngrs_compiler::core::{CUSTOM_ELEMENTS_SCHEMA, NO_ERRORS_SCHEMA, SecurityContext};
    use ngrs_compiler::ml_parser::ast::Node;
    use ngrs_compiler::ml_parser::html_parser::HtmlParser;
    use ngrs_compiler::ml_parser::lexer::TokenizeOptions;
    use ngrs_compiler::schema::{
        _ATTR_TO_PROP, DomElementSchemaRegistry, ElementSchemaRegistry, SCHEMA,
    };

    mod dom_element_schema {
        use super::*;

        #[test]
        fn should_detect_elements() {
            let registry = DomElementSchemaRegistry::new();
            assert!(registry.has_element("div", &[]));
            assert!(registry.has_element("b", &[]));
            assert!(registry.has_element("ng-container", &[]));
            assert!(registry.has_element("ng-content", &[]));
            assert!(registry.has_element("ng-template", &[]));

            assert!(!registry.has_element("my-cmp", &[]));
            assert!(!registry.has_element("abc", &[]));
        }

        // https://github.com/angular/angular/issues/11219
        #[test]
        fn should_detect_elements_missing_from_chrome() {
            let registry = DomElementSchemaRegistry::new();
            assert!(registry.has_element("data", &[]));
            assert!(registry.has_element("menuitem", &[]));
            assert!(registry.has_element("summary", &[]));
            assert!(registry.has_element("time", &[]));
        }

        #[test]
        fn should_detect_properties_on_regular_elements() {
            let registry = DomElementSchemaRegistry::new();
            assert!(registry.has_property("div", "id", &[]));
            assert!(registry.has_property("div", "title", &[]));
            assert!(registry.has_property("div", "inert", &[]));
            assert!(registry.has_property("div", "popover", &[]));
            assert!(registry.has_property("button", "popoverTargetAction", &[]));
            assert!(registry.has_property("button", "popoverTargetElement", &[]));
            assert!(registry.has_property("input", "popoverTargetAction", &[]));
            assert!(registry.has_property("input", "popoverTargetElement", &[]));
            assert!(registry.has_property("h1", "align", &[]));
            assert!(registry.has_property("h2", "align", &[]));
            assert!(registry.has_property("h3", "align", &[]));
            assert!(registry.has_property("h4", "align", &[]));
            assert!(registry.has_property("h5", "align", &[]));
            assert!(registry.has_property("h6", "align", &[]));
            assert!(!registry.has_property("h7", "align", &[]));
            assert!(registry.has_property("textarea", "disabled", &[]));
            assert!(registry.has_property("input", "disabled", &[]));
            assert!(!registry.has_property("div", "unknown", &[]));
        }

        // https://github.com/angular/angular/issues/11219
        #[test]
        fn should_detect_properties_on_elements_missing_from_chrome() {
            let registry = DomElementSchemaRegistry::new();
            assert!(registry.has_property("data", "value", &[]));

            assert!(registry.has_property("menuitem", "type", &[]));
            assert!(registry.has_property("menuitem", "default", &[]));

            assert!(registry.has_property("time", "dateTime", &[]));
        }

        #[test]
        fn should_detect_different_kinds_of_types() {
            let registry = DomElementSchemaRegistry::new();
            // inheritance: video => media => [HTMLElement] => [Element]
            assert!(registry.has_property("video", "className", &[])); // from [Element]
            assert!(registry.has_property("video", "id", &[])); // string
            assert!(registry.has_property("video", "scrollLeft", &[])); // number
            assert!(registry.has_property("video", "height", &[])); // number
            assert!(registry.has_property("video", "autoplay", &[])); // boolean
            assert!(registry.has_property("video", "classList", &[])); // object
            // from *; but events are not properties
            assert!(!registry.has_property("video", "click", &[]));
        }

        #[test]
        fn should_treat_custom_elements_as_an_unknown_element_by_default() {
            let registry = DomElementSchemaRegistry::new();
            assert!(!registry.has_property("custom-like", "unknown", &[]));
            assert!(registry.has_property("custom-like", "className", &[]));
            assert!(registry.has_property("custom-like", "style", &[]));
            assert!(registry.has_property("custom-like", "id", &[]));
        }

        #[test]
        fn should_return_true_for_custom_like_elements_if_the_custom_elements_schema_was_used() {
            let registry = DomElementSchemaRegistry::new();
            assert!(registry.has_property("custom-like", "unknown", &[CUSTOM_ELEMENTS_SCHEMA]));
            assert!(registry.has_element("custom-like", &[CUSTOM_ELEMENTS_SCHEMA]));
        }

        #[test]
        fn should_return_true_for_all_elements_if_the_no_errors_schema_was_used() {
            let registry = DomElementSchemaRegistry::new();
            assert!(registry.has_property("custom-like", "unknown", &[NO_ERRORS_SCHEMA]));
            assert!(registry.has_property("a", "unknown", &[NO_ERRORS_SCHEMA]));

            assert!(registry.has_element("custom-like", &[NO_ERRORS_SCHEMA]));
            assert!(registry.has_element("unknown", &[NO_ERRORS_SCHEMA]));
        }

        #[test]
        fn should_re_map_property_names_that_are_specified_in_dom_facade() {
            let registry = DomElementSchemaRegistry::new();
            assert_eq!(registry.get_mapped_prop_name("readonly"), "readOnly");
        }

        #[test]
        fn should_not_re_map_property_names_that_are_not_specified_in_dom_facade() {
            let registry = DomElementSchemaRegistry::new();
            assert_eq!(registry.get_mapped_prop_name("title"), "title");
            assert_eq!(
                registry.get_mapped_prop_name("exotic-unknown"),
                "exotic-unknown"
            );
        }

        #[test]
        fn should_return_an_error_message_when_asserting_event_properties() {
            let registry = DomElementSchemaRegistry::new();

            let report = registry.validate_property("onClick");
            assert!(report.error);
            assert_eq!(
                report.msg.as_deref(),
                Some(
                    "Binding to event property 'onClick' is disallowed for security reasons, please use (Click)=...\n\
                     If 'onClick' is a directive input, make sure the directive is imported by the current module."
                )
            );

            let report = registry.validate_property("onAnything");
            assert!(report.error);
            assert_eq!(
                report.msg.as_deref(),
                Some(
                    "Binding to event property 'onAnything' is disallowed for security reasons, please use (Anything)=...\n\
                     If 'onAnything' is a directive input, make sure the directive is imported by the current module."
                )
            );

            let report = registry.validate_property(":onClick");
            assert!(report.error);
            assert_eq!(
                report.msg.as_deref(),
                Some("Invalid property name ':onClick'. Property names cannot start with a colon.")
            );

            let report = registry.validate_property("svg:onclick");
            assert!(report.error);
            assert_eq!(
                report.msg.as_deref(),
                Some(
                    "Binding to event property 'svg:onclick' is disallowed for security reasons, please use (click)=...\n\
                     If 'svg:onclick' is a directive input, make sure the directive is imported by the current module."
                )
            );
        }

        #[test]
        fn should_return_an_error_message_when_asserting_event_attributes() {
            let registry = DomElementSchemaRegistry::new();

            let report = registry.validate_attribute("onClick");
            assert!(report.error);
            assert_eq!(
                report.msg.as_deref(),
                Some(
                    "Binding to event attribute 'onClick' is disallowed for security reasons, please use (Click)=..."
                )
            );

            let report = registry.validate_attribute("onAnything");
            assert!(report.error);
            assert_eq!(
                report.msg.as_deref(),
                Some(
                    "Binding to event attribute 'onAnything' is disallowed for security reasons, please use (Anything)=..."
                )
            );

            let report = registry.validate_attribute(":onclick");
            assert!(report.error);
            assert_eq!(
                report.msg.as_deref(),
                Some(
                    "Invalid attribute name ':onclick'. Attribute names cannot start with a colon."
                )
            );

            let report = registry.validate_attribute(":onClick");
            assert!(report.error);
            assert_eq!(
                report.msg.as_deref(),
                Some(
                    "Invalid attribute name ':onClick'. Attribute names cannot start with a colon."
                )
            );

            let report = registry.validate_attribute("svg:onclick");
            assert!(report.error);
            assert_eq!(
                report.msg.as_deref(),
                Some(
                    "Binding to event attribute 'svg:onclick' is disallowed for security reasons, please use (click)=..."
                )
            );

            let report = registry.validate_attribute(":svg:onclick");
            assert!(report.error);
            assert_eq!(
                report.msg.as_deref(),
                Some(
                    "Invalid attribute name ':svg:onclick'. Attribute names cannot start with a colon."
                )
            );
        }

        #[test]
        fn should_return_an_error_message_when_property_or_attribute_names_start_with_a_colon() {
            let registry = DomElementSchemaRegistry::new();

            let report = registry.validate_property(":title");
            assert!(report.error);
            assert_eq!(
                report.msg.as_deref(),
                Some("Invalid property name ':title'. Property names cannot start with a colon.")
            );

            let report = registry.validate_attribute(":title");
            assert!(report.error);
            assert_eq!(
                report.msg.as_deref(),
                Some("Invalid attribute name ':title'. Attribute names cannot start with a colon.")
            );
        }

        #[test]
        fn should_not_return_an_error_message_when_asserting_non_event_properties_or_attributes() {
            let registry = DomElementSchemaRegistry::new();

            let report = registry.validate_property("title");
            assert!(!report.error);
            assert!(report.msg.is_none());

            let report = registry.validate_property("exotic-unknown");
            assert!(!report.error);
            assert!(report.msg.is_none());
        }

        #[test]
        fn should_return_security_contexts_for_elements() {
            let registry = DomElementSchemaRegistry::new();

            assert_eq!(
                registry.security_context("iframe", "srcdoc", false),
                SecurityContext::HTML
            );
            assert_eq!(
                registry.security_context("p", "innerHTML", false),
                SecurityContext::HTML
            );
            assert_eq!(
                registry.security_context("a", "href", false),
                SecurityContext::URL
            );
            assert_eq!(
                registry.security_context("a", "style", false),
                SecurityContext::STYLE
            );
            assert_eq!(
                registry.security_context("base", "href", false),
                SecurityContext::RESOURCE_URL
            );
            assert_eq!(
                registry.security_context("iframe", "credentialless", false),
                SecurityContext::ATTRIBUTE_NO_BINDING
            );

            // SVG animate and set attributes
            assert_eq!(
                registry.security_context(":svg:animate", "to", false),
                SecurityContext::ATTRIBUTE_NO_BINDING
            );
            assert_eq!(
                registry.security_context(":svg:animate", "from", false),
                SecurityContext::ATTRIBUTE_NO_BINDING
            );
            assert_eq!(
                registry.security_context(":svg:animate", "values", false),
                SecurityContext::ATTRIBUTE_NO_BINDING
            );
            assert_eq!(
                registry.security_context(":svg:set", "to", false),
                SecurityContext::ATTRIBUTE_NO_BINDING
            );

            // SVG animation elements are sensitive when their namespace is omitted at compile time.
            assert_eq!(
                registry.security_context("set", "to", true),
                SecurityContext::ATTRIBUTE_NO_BINDING
            );
            assert_eq!(
                registry.security_context("set", "attributeName", true),
                SecurityContext::ATTRIBUTE_NO_BINDING
            );
            assert_eq!(
                registry.security_context("animate", "to", true),
                SecurityContext::ATTRIBUTE_NO_BINDING
            );
            assert_eq!(
                registry.security_context("animate", "from", true),
                SecurityContext::ATTRIBUTE_NO_BINDING
            );
            assert_eq!(
                registry.security_context("animate", "values", true),
                SecurityContext::ATTRIBUTE_NO_BINDING
            );
            assert_eq!(
                registry.security_context("animate", "attributeName", true),
                SecurityContext::ATTRIBUTE_NO_BINDING
            );
            assert_eq!(
                registry.security_context("animateMotion", "attributeName", true),
                SecurityContext::ATTRIBUTE_NO_BINDING
            );
            assert_eq!(
                registry.security_context("animateTransform", "attributeName", true),
                SecurityContext::ATTRIBUTE_NO_BINDING
            );

            // The defensive SVG lookup must not apply to elements in an explicit foreign namespace.
            assert_eq!(
                registry.security_context(":math:set", "to", true),
                SecurityContext::NONE
            );

            // SVG link attributes
            assert_eq!(
                registry.security_context(":svg:a", "href", false),
                SecurityContext::URL
            );
            assert_eq!(
                registry.security_context(":svg:a", "xlink:href", false),
                SecurityContext::URL
            );
            assert_eq!(
                registry.security_context(":svg:a", "href", true),
                SecurityContext::URL
            );
            assert_eq!(
                registry.security_context(":svg:a", "xlink:href", true),
                SecurityContext::URL
            );

            // MathML link attributes
            assert_eq!(
                registry.security_context(":math:math", "href", false),
                SecurityContext::URL
            );
            assert_eq!(
                registry.security_context(":math:math", "xlink:href", false),
                SecurityContext::URL
            );
            assert_eq!(
                registry.security_context(":math:math", "href", true),
                SecurityContext::URL
            );
            assert_eq!(
                registry.security_context(":math:math", "xlink:href", true),
                SecurityContext::URL
            );
            // Making sure we have a wildcard match for MathML elements with the correct security context
            assert_eq!(
                registry.security_context(":math:foobar", "href", true),
                SecurityContext::URL
            );
            assert_eq!(
                registry.security_context(":math:foobar", "xlink:href", true),
                SecurityContext::URL
            );
            assert_eq!(
                registry.security_context(":math:foobar", "href", false),
                SecurityContext::URL
            );
            assert_eq!(
                registry.security_context(":math:foobar", "xlink:href", false),
                SecurityContext::URL
            );
            // Ensure MathML wildcard does not apply outside of the MathML namespace.
            assert_eq!(
                registry.security_context(":svg:foobar", "href", false),
                SecurityContext::NONE
            );
            assert_eq!(
                registry.security_context(":svg:foobar", "xlink:href", false),
                SecurityContext::NONE
            );

            assert_eq!(
                registry.security_context("p", "href", false),
                SecurityContext::NONE
            );
        }

        #[test]
        fn should_detect_properties_on_namespaced_elements() {
            let registry = DomElementSchemaRegistry::new();
            let html_ast =
                HtmlParser::new().parse("<svg:style>", "TestComp", &TokenizeOptions::default());
            let Node::Element(ref element) = html_ast.root_nodes[0] else {
                panic!("expected Element");
            };
            assert!(registry.has_property(&element.name, "type", &[]));
        }

        #[test]
        fn should_check_security_contexts_case_insensitive() {
            let registry = DomElementSchemaRegistry::new();
            assert_eq!(
                registry.security_context("p", "iNnErHtMl", false),
                SecurityContext::HTML
            );
            assert_eq!(
                registry.security_context("p", "formaction", false),
                SecurityContext::URL
            );
            assert_eq!(
                registry.security_context("p", "formAction", false),
                SecurityContext::URL
            );
        }

        #[test]
        fn should_check_security_contexts_for_attributes() {
            let registry = DomElementSchemaRegistry::new();
            assert_eq!(
                registry.security_context("p", "innerHtml", true),
                SecurityContext::HTML
            );
            assert_eq!(
                registry.security_context("p", "formaction", true),
                SecurityContext::URL
            );
            assert_eq!(
                registry.security_context("a", ":href", true),
                SecurityContext::URL
            );
            assert_eq!(
                registry.security_context("a", "::href", true),
                SecurityContext::URL
            );
            assert_eq!(
                registry.security_context("iframe", "::srcdoc", true),
                SecurityContext::HTML
            );
            assert_eq!(
                registry.security_context(":svg:a", ":xlink:href", true),
                SecurityContext::URL
            );
        }

        mod angular_custom_elements {
            use super::*;

            #[test]
            fn should_support_ng_container() {
                let registry = DomElementSchemaRegistry::new();
                assert!(!registry.has_property("ng-container", "id", &[]));
            }

            #[test]
            fn should_support_ng_content() {
                let registry = DomElementSchemaRegistry::new();
                assert!(!registry.has_property("ng-content", "id", &[]));
                assert!(!registry.has_property("ng-content", "select", &[]));
            }

            #[test]
            fn should_support_ng_template() {
                let registry = DomElementSchemaRegistry::new();
                assert!(!registry.has_property("ng-template", "id", &[]));
                assert!(!registry.has_property("ng-template", "id", &[CUSTOM_ELEMENTS_SCHEMA]));
                assert!(!registry.has_property(":svg:ng-template", "id", &[]));
                assert!(
                    !registry.has_property(":svg:ng-template", "id", &[CUSTOM_ELEMENTS_SCHEMA])
                );
            }
        }

        mod custom_xml_xhtml_namespaces {
            use super::*;

            #[test]
            fn should_support_elements_with_custom_namespaces() {
                let registry = DomElementSchemaRegistry::new();
                assert!(registry.has_element(":xhtml:a", &[]));
                assert!(registry.has_element(":foo:div", &[]));
            }

            #[test]
            fn should_support_properties_on_custom_namespaced_elements() {
                let registry = DomElementSchemaRegistry::new();
                assert!(registry.has_property(":xhtml:a", "href", &[]));
                assert!(registry.has_property(":foo:div", "id", &[]));
            }

            #[test]
            fn should_return_correct_security_contexts_for_custom_namespaced_elements() {
                let registry = DomElementSchemaRegistry::new();
                assert_eq!(
                    registry.security_context(":xhtml:a", "href", false),
                    SecurityContext::URL
                );
                assert_eq!(
                    registry.security_context(":foo:div", "innerHTML", false),
                    SecurityContext::HTML
                );
            }
        }

        mod normalize_animation_style_property {
            use super::*;

            #[test]
            fn should_normalize_the_given_css_property_to_camel_case() {
                let registry = DomElementSchemaRegistry::new();
                assert_eq!(
                    registry.normalize_animation_style_property("border-radius"),
                    "borderRadius"
                );
                assert_eq!(
                    registry.normalize_animation_style_property("zIndex"),
                    "zIndex"
                );
                assert_eq!(
                    registry.normalize_animation_style_property("-webkit-animation"),
                    "WebkitAnimation"
                );
            }
        }

        mod normalize_animation_style_value {
            use super::*;

            #[test]
            fn should_normalize_the_given_dimensional_css_style_value_to_contain_a_px_value_when_numeric()
             {
                let registry = DomElementSchemaRegistry::new();
                assert_eq!(
                    registry
                        .normalize_animation_style_value("borderRadius", "border-radius", 10.into())
                        .value,
                    "10px"
                );
            }

            #[test]
            fn should_not_normalize_any_values_that_are_of_zero() {
                let registry = DomElementSchemaRegistry::new();
                assert_eq!(
                    registry
                        .normalize_animation_style_value("opacity", "opacity", 0.into())
                        .value,
                    "0"
                );
                assert_eq!(
                    registry
                        .normalize_animation_style_value("width", "width", 0.into())
                        .value,
                    "0"
                );
            }

            #[test]
            fn should_retain_the_given_dimensional_css_style_values_unit_if_it_already_exists() {
                let registry = DomElementSchemaRegistry::new();
                assert_eq!(
                    registry
                        .normalize_animation_style_value(
                            "borderRadius",
                            "border-radius",
                            "10em".into()
                        )
                        .value,
                    "10em"
                );
            }

            #[test]
            fn should_trim_the_provided_css_style_value() {
                let registry = DomElementSchemaRegistry::new();
                assert_eq!(
                    registry
                        .normalize_animation_style_value("color", "color", "   red ".into())
                        .value,
                    "red"
                );
            }

            #[test]
            fn should_stringify_all_non_dimensional_numeric_style_values() {
                let registry = DomElementSchemaRegistry::new();
                assert_eq!(
                    registry
                        .normalize_animation_style_value("zIndex", "zIndex", 10.into())
                        .value,
                    "10"
                );
                assert_eq!(
                    registry
                        .normalize_animation_style_value("opacity", "opacity", 0.5.into())
                        .value,
                    "0.5"
                );
            }
        }

        #[test]
        fn should_support_aria_property_if_attribute_is_also_supported() {
            let element_schema = SCHEMA[0];

            for (&_attr, &prop) in _ATTR_TO_PROP() {
                if prop.starts_with("aria") {
                    assert!(
                        element_schema.contains(prop),
                        "expected SCHEMA[0] to contain aria property {prop}"
                    );
                }
            }
        }
    }
}

// ============================================================================
// 3. schema/trusted_types_sinks_spec.ts
// ============================================================================
mod trusted_types_sinks_spec {
    use ngrs_compiler::schema::is_trusted_types_sink;

    mod is_trusted_types_sink_tests {
        use super::*;

        #[test]
        fn should_classify_trusted_types_sinks() {
            assert!(is_trusted_types_sink("iframe", "srcdoc"));
            assert!(is_trusted_types_sink("p", "innerHTML"));
            assert!(is_trusted_types_sink("embed", "src"));
            assert!(is_trusted_types_sink("iframe", "src"));
            assert!(!is_trusted_types_sink("a", "href"));
            assert!(!is_trusted_types_sink("base", "href"));
            assert!(!is_trusted_types_sink("div", "style"));
        }

        #[test]
        fn should_classify_trusted_types_sinks_case_insensitive() {
            assert!(is_trusted_types_sink("p", "iNnErHtMl"));
            assert!(!is_trusted_types_sink("p", "formaction"));
            assert!(!is_trusted_types_sink("p", "formAction"));
        }

        #[test]
        fn should_classify_attributes_as_trusted_types_sinks() {
            assert!(is_trusted_types_sink("p", "innerHtml"));
            assert!(!is_trusted_types_sink("p", "formaction"));
        }
    }
}

// ============================================================================
// 4. style_url_resolver_spec.ts
// ============================================================================
mod style_url_resolver_spec {
    use ngrs_compiler::style_url_resolver::is_style_url_resolvable;

    mod is_style_url_resolvable_tests {
        use super::*;

        #[test]
        fn should_resolve_relative_urls() {
            assert!(is_style_url_resolvable(Some("someUrl.css")));
        }

        #[test]
        fn should_resolve_package_urls() {
            assert!(is_style_url_resolvable(Some("package:someUrl.css")));
        }

        #[test]
        fn should_not_resolve_empty_urls() {
            assert!(!is_style_url_resolvable(None));
            assert!(!is_style_url_resolvable(Some("")));
        }

        #[test]
        fn should_not_resolve_urls_with_other_schema() {
            assert!(!is_style_url_resolvable(Some("http://otherurl")));
        }

        #[test]
        fn should_not_resolve_urls_with_absolute_paths() {
            assert!(!is_style_url_resolvable(Some("/otherurl")));
            assert!(!is_style_url_resolvable(Some("//otherurl")));
        }
    }
}

// ============================================================================
// 5. util_spec.ts
// ============================================================================
mod util_spec {
    use ngrs_compiler::util::{
        ChangeDetectionStrategy, escape_reg_exp, get_jit_change_detection_default_for_version,
        get_jit_standalone_default_for_version, split_at_colon, utf8_encode, utf8_encode_utf16,
    };

    mod split_at_colon_tests {
        use super::*;

        #[test]
        fn should_split_when_a_single_colon_is_present() {
            assert_eq!(split_at_colon("a:b", [None, None]), [Some("a"), Some("b")]);
        }

        #[test]
        fn should_trim_parts() {
            assert_eq!(
                split_at_colon(" a : b ", [None, None]),
                [Some("a"), Some("b")]
            );
        }

        #[test]
        fn should_support_multiple_colons() {
            assert_eq!(
                split_at_colon("a:b:c", [None, None]),
                [Some("a"), Some("b:c")]
            );
        }

        #[test]
        fn should_use_the_default_value_when_no_colon_is_present() {
            assert_eq!(
                split_at_colon("ab", [Some("c"), Some("d")]),
                [Some("c"), Some("d")]
            );
        }
    }

    mod reg_exp {
        use super::*;

        /// Minimal regex search (`exec`) supporting `.` wildcard and `\x` escapes to verify
        /// `escape_reg_exp` semantics identically to `new RegExp(escapeRegExp(...)).exec(...)`.
        fn simple_regexp_exec(pattern: &str, text: &str) -> bool {
            #[derive(Clone, Copy)]
            enum Atom {
                Any,
                Literal(char),
            }

            let mut atoms = Vec::new();
            let mut chars = pattern.chars();
            while let Some(c) = chars.next() {
                if c == '\\' {
                    let next = chars.next().expect("dangling escape in pattern");
                    atoms.push(Atom::Literal(next));
                } else if c == '.' {
                    atoms.push(Atom::Any);
                } else {
                    atoms.push(Atom::Literal(c));
                }
            }

            let text_chars: Vec<char> = text.chars().collect();
            if atoms.is_empty() {
                return true;
            }
            if text_chars.len() < atoms.len() {
                return false;
            }
            text_chars.windows(atoms.len()).any(|window| {
                window.iter().zip(&atoms).all(|(&tc, &atom)| match atom {
                    Atom::Any => tc != '\n',
                    Atom::Literal(lc) => tc == lc,
                })
            })
        }

        #[test]
        fn should_escape_regexp() {
            assert!(simple_regexp_exec(&escape_reg_exp("b"), "abc"));
            assert!(!simple_regexp_exec(&escape_reg_exp("b"), "adc"));
            assert!(simple_regexp_exec(&escape_reg_exp("a.b"), "a.b"));
            assert!(!simple_regexp_exec(&escape_reg_exp("a.b"), "axb"));
        }
    }

    mod utf8encode {
        use super::*;

        // tests from https://github.com/mathiasbynens/wtf-8
        #[test]
        fn should_encode_to_utf8() {
            // Valid Unicode scalar test cases tested via both `utf8_encode(&str)` and `utf8_encode_utf16(&[u16])`
            let valid_str_tests: &[(&str, &[u8])] = &[
                ("abc", b"abc"),
                // 1-byte
                ("\0", b"\0"),
                // 2-byte
                ("\u{0080}", b"\xc2\x80"),
                ("\u{05ca}", b"\xd7\x8a"),
                ("\u{07ff}", b"\xdf\xbf"),
                // 3-byte
                ("\u{0800}", b"\xe0\xa0\x80"),
                ("\u{2c3c}", b"\xe2\xb0\xbc"),
                ("\u{ffff}", b"\xef\xbf\xbf"),
                // 4-byte (surrogate pairs \uD800\uDC00, \uD834\uDF06, \uDBFF\uDFFF)
                ("\u{10000}", b"\xF0\x90\x80\x80"),
                ("\u{1D306}", b"\xF0\x9D\x8C\x86"),
                ("\u{10FFFF}", b"\xF4\x8F\xBF\xBF"),
            ];

            for &(input, expected) in valid_str_tests {
                assert_eq!(utf8_encode(input), expected);
            }

            // Full 23 WTF-8 UTF-16 test cases from `util_spec.ts` (including unmatched surrogate halves)
            let utf16_tests: &[(&[u16], &[u8])] = &[
                (&[b'a' as u16, b'b' as u16, b'c' as u16], b"abc"),
                // 1-byte
                (&[0x0000], b"\0"),
                // 2-byte
                (&[0x0080], b"\xc2\x80"),
                (&[0x05ca], b"\xd7\x8a"),
                (&[0x07ff], b"\xdf\xbf"),
                // 3-byte
                (&[0x0800], b"\xe0\xa0\x80"),
                (&[0x2c3c], b"\xe2\xb0\xbc"),
                (&[0xffff], b"\xef\xbf\xbf"),
                // 4-byte
                (&[0xD800, 0xDC00], b"\xF0\x90\x80\x80"),
                (&[0xD834, 0xDF06], b"\xF0\x9D\x8C\x86"),
                (&[0xDBFF, 0xDFFF], b"\xF4\x8F\xBF\xBF"),
                // unmatched surrogate halves
                // high surrogates: 0xD800 to 0xDBFF
                (&[0xD800], b"\xED\xA0\x80"),
                (&[0xD800, 0xD800], b"\xED\xA0\x80\xED\xA0\x80"),
                (&[0xD800, b'A' as u16], b"\xED\xA0\x80A"),
                (
                    &[0xD800, 0xD834, 0xDF06, 0xD800],
                    b"\xED\xA0\x80\xF0\x9D\x8C\x86\xED\xA0\x80",
                ),
                (&[0xD9AF], b"\xED\xA6\xAF"),
                (&[0xDBFF], b"\xED\xAF\xBF"),
                // low surrogates: 0xDC00 to 0xDFFF
                (&[0xDC00], b"\xED\xB0\x80"),
                (&[0xDC00, 0xDC00], b"\xED\xB0\x80\xED\xB0\x80"),
                (&[0xDC00, b'A' as u16], b"\xED\xB0\x80A"),
                (
                    &[0xDC00, 0xD834, 0xDF06, 0xDC00],
                    b"\xED\xB0\x80\xF0\x9D\x8C\x86\xED\xB0\x80",
                ),
                (&[0xDEEE], b"\xED\xBB\xAE"),
                (&[0xDFFF], b"\xED\xBF\xBF"),
            ];

            for &(input, expected) in utf16_tests {
                assert_eq!(utf8_encode_utf16(input), expected);
            }
        }
    }

    // Note: `describe('stringify()', () => { it('should handle objects with no prototype.', ...) })`
    // in `util_spec.ts` tests `stringify(Object.create(null))`, a purely JS-runtime prototype-less
    // object trick that does not exist in Rust's static trait system (`Display`).

    mod get_jit_standalone_default_for_version_tests {
        use super::*;

        #[test]
        fn should_return_true_for_0_0_0_placeholder() {
            assert!(get_jit_standalone_default_for_version("0.0.0-PLACEHOLDER"));
        }

        #[test]
        fn should_return_false_for_versions_1_through_18() {
            assert!(!get_jit_standalone_default_for_version("14.2.0"));
            assert!(!get_jit_standalone_default_for_version("18.0.0"));
            assert!(!get_jit_standalone_default_for_version("18.2.0"));
        }

        #[test]
        fn should_return_true_for_versions_19_and_above() {
            assert!(get_jit_standalone_default_for_version("19.0.0"));
            assert!(get_jit_standalone_default_for_version("20.0.0"));
        }
    }

    mod get_jit_change_detection_default_for_version_tests {
        use super::*;

        #[test]
        fn should_return_on_push_for_0_0_0_placeholder() {
            assert_eq!(
                get_jit_change_detection_default_for_version("0.0.0-PLACEHOLDER"),
                ChangeDetectionStrategy::OnPush
            );
        }

        #[test]
        fn should_return_eager_for_versions_1_through_21() {
            assert_eq!(
                get_jit_change_detection_default_for_version("14.2.0"),
                ChangeDetectionStrategy::Eager
            );
            assert_eq!(
                get_jit_change_detection_default_for_version("20.0.0"),
                ChangeDetectionStrategy::Eager
            );
            assert_eq!(
                get_jit_change_detection_default_for_version("21.0.0"),
                ChangeDetectionStrategy::Eager
            );
            assert_eq!(
                get_jit_change_detection_default_for_version("21.2.0"),
                ChangeDetectionStrategy::Eager
            );
        }

        #[test]
        fn should_return_on_push_for_versions_22_and_above() {
            assert_eq!(
                get_jit_change_detection_default_for_version("22.0.0"),
                ChangeDetectionStrategy::OnPush
            );
            assert_eq!(
                get_jit_change_detection_default_for_version("23.0.0"),
                ChangeDetectionStrategy::OnPush
            );
        }
    }
}
