//! 1:1 port of `@angular/compiler/test/shadow_css/at_rules_spec.ts`

use crate::utils::{expect_equal_css, shim, shim_with_host};

mod shadow_css_at_rules {
    use super::*;

    mod media {
        use super::*;

        #[test]
        fn should_handle_media_rules_with_simple_rules() {
            let css = "@media screen and (max-width: 800px) {div {font-size: 50px;}} div {}";
            let expected =
                "@media screen and (max-width:800px) {div[contenta] {font-size:50px;}} div[contenta] {}";
            expect_equal_css(&shim(css, "contenta"), expected);
        }

        #[test]
        fn should_handle_media_rules_with_both_width_and_height() {
            let css = "@media screen and (max-width:800px, max-height:100%) {div {font-size:50px;}}";
            let expected =
                "@media screen and (max-width:800px, max-height:100%) {div[contenta] {font-size:50px;}}";
            expect_equal_css(&shim(css, "contenta"), expected);
        }
    }

    mod page {
        use super::*;

        #[test]
        fn should_preserve_page_rules() {
            let content_attr = "contenta";
            let css = r#"
        @page {
          margin-right: 4in;

          @top-left {
            content: "Hamlet";
          }

          @top-right {
            content: "Page " counter(page);
          }
        }

        @page main {
          margin-left: 4in;
        }

        @page :left {
          margin-left: 3cm;
          margin-right: 4cm;
        }

        @page :right {
          margin-left: 4cm;
          margin-right: 3cm;
        }
      "#;
            let result = shim(css, content_attr);
            expect_equal_css(&result, css);
            assert!(!result.contains(content_attr));
        }

        #[test]
        fn should_strip_ng_deep_and_host_from_within_page_rules() {
            expect_equal_css(
                &shim_with_host("@page { margin-right: 4in; }", "contenta", "h"),
                "@page { margin-right:4in;}",
            );
            expect_equal_css(
                &shim_with_host(
                    r#"@page { ::ng-deep @top-left { content: "Hamlet";}}"#,
                    "contenta",
                    "h",
                ),
                r#"@page { @top-left { content:"Hamlet";}}"#,
            );
            expect_equal_css(
                &shim_with_host(
                    r#"@page { :host ::ng-deep @top-left { content:"Hamlet";}}"#,
                    "contenta",
                    "h",
                ),
                r#"@page { @top-left { content:"Hamlet";}}"#,
            );
        }
    }

    mod supports {
        use super::*;

        #[test]
        fn should_handle_support_rules() {
            let css = "@supports (display: flex) {section {display: flex;}}";
            let expected = "@supports (display:flex) {section[contenta] {display:flex;}}";
            expect_equal_css(&shim(css, "contenta"), expected);
        }

        #[test]
        fn should_strip_ng_deep_and_host_from_within_supports() {
            expect_equal_css(
                &shim_with_host(
                    "@supports (display: flex) { @font-face { :host ::ng-deep font-family{} } }",
                    "contenta",
                    "h",
                ),
                "@supports (display:flex) { @font-face { font-family{}}}",
            );
        }
    }

    mod font_face {
        use super::*;

        #[test]
        fn should_strip_ng_deep_and_host_from_within_font_face() {
            expect_equal_css(
                &shim_with_host("@font-face { font-family {} }", "contenta", "h"),
                "@font-face { font-family {}}",
            );
            expect_equal_css(
                &shim_with_host("@font-face { ::ng-deep font-family{} }", "contenta", "h"),
                "@font-face { font-family{}}",
            );
            expect_equal_css(
                &shim_with_host(
                    "@font-face { :host ::ng-deep font-family{} }",
                    "contenta",
                    "h",
                ),
                "@font-face { font-family{}}",
            );
        }
    }

    mod import_rules {
        use super::*;

        #[test]
        fn should_pass_through_import_directives() {
            let style_str = r#"@import url("https://fonts.googleapis.com/css?family=Roboto");"#;
            let css = shim(style_str, "contenta");
            expect_equal_css(&css, style_str);
        }

        #[test]
        fn should_shim_rules_after_import() {
            let style_str = r#"@import url("a"); div {}"#;
            let css = shim(style_str, "contenta");
            expect_equal_css(&css, r#"@import url("a"); div[contenta] {}"#);
        }

        #[test]
        fn should_shim_rules_with_quoted_content_after_import() {
            let style_str = r#"@import url("a"); div {background-image: url("a.jpg"); color: red;}"#;
            let css = shim(style_str, "contenta");
            expect_equal_css(
                &css,
                r#"@import url("a"); div[contenta] {background-image:url("a.jpg"); color:red;}"#,
            );
        }

        #[test]
        fn should_pass_through_import_directives_whose_url_contains_colons_and_semicolons() {
            let style_str = r#"@import url("https://fonts.googleapis.com/css2?family=Roboto:wght@400;500&display=swap");"#;
            let css = shim(style_str, "contenta");
            expect_equal_css(&css, style_str);
        }

        #[test]
        fn should_pass_through_import_that_contains_an_unquoted_url_with_colons_and_semicolons() {
            let style_str = "@import url(https://fonts.googleapis.com/css2?family=Google+Sans:wght@400;500;700&display=swap);";
            let css = shim(style_str, "contenta");
            expect_equal_css(&css, style_str);
        }

        #[test]
        fn should_shim_rules_after_import_with_colons_and_semicolons() {
            let style_str = r#"@import url("https://fonts.googleapis.com/css2?family=Roboto:wght@400;500&display=swap"); div {}"#;
            let css = shim(style_str, "contenta");
            expect_equal_css(
                &css,
                r#"@import url("https://fonts.googleapis.com/css2?family=Roboto:wght@400;500&display=swap"); div[contenta] {}"#,
            );
        }
    }

    mod container {
        use super::*;

        #[test]
        fn should_scope_normal_selectors_inside_an_unnamed_container_rules() {
            let css = "@container max(max-width: 500px) {
               .item {
                 color: red;
               }
             }";
            let result = shim(css, "host-a");
            expect_equal_css(
                &result,
                "
        @container max(max-width: 500px) {
           .item[host-a] {
             color: red;
           }
         }",
            );
        }

        #[test]
        fn should_scope_normal_selectors_inside_a_named_container_rules() {
            let css = "
          @container container max(max-width: 500px) {
               .item {
                 color: red;
               }
          }";
            let result = shim(css, "host-a");
            expect_equal_css(
                &result,
                "
        @container container max(max-width: 500px) {
          .item[host-a] {
            color: red;
          }
        }",
            );
        }
    }

    mod scope {
        use super::*;

        #[test]
        fn should_scope_normal_selectors_inside_a_scope_rule_with_scoping_limits() {
            let css = "
          @scope (.media-object) to (.content > *) {
              img { border-radius: 50%; }
              .content { padding: 1em; }
          }";
            let result = shim(css, "host-a");
            expect_equal_css(
                &result,
                "
        @scope (.media-object) to (.content > *) {
          img[host-a] { border-radius: 50%; }
          .content[host-a] { padding: 1em; }
        }",
            );
        }

        #[test]
        fn should_scope_normal_selectors_inside_a_scope_rule() {
            let css = "
          @scope (.light-scheme) {
              a { color: darkmagenta; }
          }";
            let result = shim(css, "host-a");
            expect_equal_css(
                &result,
                "
        @scope (.light-scheme) {
          a[host-a] { color: darkmagenta; }
        }",
            );
        }
    }

    mod document {
        use super::*;

        #[test]
        fn should_handle_document_rules() {
            let css = "@document url(http://www.w3.org/) {div {font-size:50px;}}";
            let expected = "@document url(http://www.w3.org/) {div[contenta] {font-size:50px;}}";
            expect_equal_css(&shim(css, "contenta"), expected);
        }
    }

    mod layer {
        use super::*;

        #[test]
        fn should_handle_layer_rules() {
            let css = "@layer utilities {section {display: flex;}}";
            let expected = "@layer utilities {section[contenta] {display:flex;}}";
            expect_equal_css(&shim(css, "contenta"), expected);
        }
    }

    mod starting_style {
        use super::*;

        #[test]
        fn should_scope_normal_selectors_inside_a_starting_style_rule() {
            let css = "
          @starting-style {
              img { border-radius: 50%; }
              .content { padding: 1em; }
          }";
            let result = shim(css, "host-a");
            expect_equal_css(
                &result,
                "
        @starting-style {
          img[host-a] { border-radius: 50%; }
          .content[host-a] { padding: 1em; }
        }",
            );
        }
    }
}
