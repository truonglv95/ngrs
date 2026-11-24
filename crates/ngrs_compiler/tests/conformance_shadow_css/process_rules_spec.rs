//! 1:1 port of `@angular/compiler/test/shadow_css/process_rules_spec.ts`

use ngrs_compiler::shadow_css::{CssRule, process_rules};

mod shadow_css_process_rules {
    use super::*;

    mod parse_rules {
        use super::*;

        fn capture_rules(input: &str) -> Vec<CssRule> {
            let mut result = Vec::new();
            process_rules(input, |css_rule| {
                result.push(css_rule.clone());
                css_rule
            });
            result
        }

        #[test]
        fn should_work_with_empty_css() {
            assert_eq!(capture_rules(""), vec![]);
        }

        #[test]
        fn should_capture_a_rule_without_body() {
            assert_eq!(capture_rules("a;"), vec![CssRule::new("a", "", false)]);
        }

        #[test]
        fn should_capture_css_rules_with_body() {
            assert_eq!(capture_rules("a {b}"), vec![CssRule::new("a", "b", true)]);
        }

        #[test]
        fn should_capture_css_rules_with_nested_rules() {
            assert_eq!(
                capture_rules("a {b {c}} d {e}"),
                vec![
                    CssRule::new("a", "b {c}", true),
                    CssRule::new("d", "e", true),
                ]
            );
        }

        #[test]
        fn should_capture_multiple_rules_where_some_have_no_body() {
            assert_eq!(
                capture_rules("@import a ; b {c}"),
                vec![
                    CssRule::new("@import a", "", false),
                    CssRule::new("b", "c", true),
                ]
            );
        }
    }

    mod modify_rules {
        use super::*;

        #[test]
        fn should_allow_to_change_the_selector_while_preserving_whitespaces() {
            assert_eq!(
                process_rules("@import a; b {c {d}} e {f}", |css_rule| {
                    CssRule::new(format!("{}2", css_rule.selector), css_rule.content, false)
                }),
                "@import a2; b2 {c {d}} e2 {f}"
            );
        }

        #[test]
        fn should_allow_to_change_the_content() {
            assert_eq!(
                process_rules("a {b}", |css_rule| {
                    CssRule::new(css_rule.selector, format!("{}2", css_rule.content), false)
                }),
                "a {b2}"
            );
        }
    }
}
