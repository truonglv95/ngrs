//! 1:1 port of `@angular/compiler/test/shadow_css/shadow_css_spec.ts`

use crate::utils::{expect_equal_css, shim, shim_with_host};
use ngrs_compiler::shadow_css::namespace_css_variables;

mod shadow_css {
    use super::*;

    #[test]
    fn should_handle_empty_string() {
        expect_equal_css(&shim("", "contenta"), "");
    }

    #[test]
    fn should_add_an_attribute_to_every_rule() {
        let css = "one {color: red;}two {color: red;}";
        let expected = "one[contenta] {color:red;}two[contenta] {color:red;}";
        expect_equal_css(&shim(css, "contenta"), expected);
    }

    #[test]
    fn should_handle_invalid_css() {
        let css = "one {color: red;}garbage";
        let expected = "one[contenta] {color:red;}garbage";
        expect_equal_css(&shim(css, "contenta"), expected);
    }

    #[test]
    fn should_add_an_attribute_to_every_selector() {
        let css = "one, two {color: red;}";
        let expected = "one[contenta], two[contenta] {color:red;}";
        expect_equal_css(&shim(css, "contenta"), expected);
    }

    #[test]
    fn should_support_newlines_in_the_selector_and_content() {
        let css = "
      one,
      two {
        color: red;
      }
    ";
        let expected = "
      one[contenta],
      two[contenta] {
        color: red;
      }
    ";
        expect_equal_css(&shim(css, "contenta"), expected);
    }

    #[test]
    fn should_support_newlines_in_the_same_selector_and_content() {
        let selector = ".foo:not(
      .bar) {
        background-color:
          green;
    }";
        expect_equal_css(
            &shim_with_host(selector, "contenta", "a-host"),
            ".foo[contenta]:not( .bar) { background-color:green;}",
        );
    }

    #[test]
    fn should_handle_complicated_selectors() {
        expect_equal_css(&shim("one::before {}", "contenta"), "one[contenta]::before {}");
        expect_equal_css(&shim("one two {}", "contenta"), "one[contenta] two[contenta] {}");
        expect_equal_css(
            &shim("one > two {}", "contenta"),
            "one[contenta] > two[contenta] {}",
        );
        expect_equal_css(
            &shim("one + two {}", "contenta"),
            "one[contenta] + two[contenta] {}",
        );
        expect_equal_css(
            &shim("one ~ two {}", "contenta"),
            "one[contenta] ~ two[contenta] {}",
        );
        expect_equal_css(
            &shim(".one.two > three {}", "contenta"),
            ".one.two[contenta] > three[contenta] {}",
        );
        expect_equal_css(
            &shim(r#"one[attr="value"] {}"#, "contenta"),
            r#"one[attr="value"][contenta] {}"#,
        );
        expect_equal_css(
            &shim("one[attr=value] {}", "contenta"),
            "one[attr=value][contenta] {}",
        );
        expect_equal_css(
            &shim(r#"one[attr^="value"] {}"#, "contenta"),
            r#"one[attr^="value"][contenta] {}"#,
        );
        expect_equal_css(
            &shim(r#"one[attr$="value"] {}"#, "contenta"),
            r#"one[attr$="value"][contenta] {}"#,
        );
        expect_equal_css(
            &shim(r#"one[attr*="value"] {}"#, "contenta"),
            r#"one[attr*="value"][contenta] {}"#,
        );
        expect_equal_css(
            &shim(r#"one[attr|="value"] {}"#, "contenta"),
            r#"one[attr|="value"][contenta] {}"#,
        );
        expect_equal_css(
            &shim(r#"one[attr~="value"] {}"#, "contenta"),
            r#"one[attr~="value"][contenta] {}"#,
        );
        expect_equal_css(
            &shim(r#"one[attr="va lue"] {}"#, "contenta"),
            r#"one[attr="va lue"][contenta] {}"#,
        );
        expect_equal_css(&shim("one[attr] {}", "contenta"), "one[attr][contenta] {}");
        expect_equal_css(
            &shim(r#"[is="one"] {}"#, "contenta"),
            r#"[is="one"][contenta] {}"#,
        );
        expect_equal_css(&shim("[attr] {}", "contenta"), "[attr][contenta] {}");
    }

    #[test]
    fn should_transform_host_with_attributes() {
        expect_equal_css(
            &shim_with_host(":host [attr] {}", "contenta", "hosta"),
            "[hosta] [attr][contenta] {}",
        );
        expect_equal_css(
            &shim_with_host(":host(create-first-project) {}", "contenta", "hosta"),
            "create-first-project[hosta] {}",
        );
        expect_equal_css(
            &shim_with_host(":host[attr] {}", "contenta", "hosta"),
            "[attr][hosta] {}",
        );
        expect_equal_css(
            &shim_with_host(":host[attr]:where(:not(.cm-button)) {}", "contenta", "hosta"),
            "[attr][hosta]:where(:not(.cm-button)) {}",
        );
    }

    #[test]
    fn should_handle_escaped_sequences_in_selectors() {
        expect_equal_css(&shim(r"one\/two {}", "contenta"), r"one\/two[contenta] {}");
        expect_equal_css(&shim(r"one\:two {}", "contenta"), r"one\:two[contenta] {}");
        expect_equal_css(
            &shim(r"one\\:two {}", "contenta"),
            r"one\\[contenta]:two {}",
        );
        expect_equal_css(&shim(r".one\:two {}", "contenta"), r".one\:two[contenta] {}");
        expect_equal_css(
            &shim(r".one\:\fc ber {}", "contenta"),
            r".one\:\fc ber[contenta] {}",
        );
        expect_equal_css(
            &shim(r".one\:two .three\:four {}", "contenta"),
            r".one\:two[contenta] .three\:four[contenta] {}",
        );
        expect_equal_css(
            &shim_with_host("div:where(.one) {}", "contenta", "hosta"),
            "div[contenta]:where(.one) {}",
        );
        expect_equal_css(
            &shim_with_host("div:where() {}", "contenta", "hosta"),
            "div[contenta]:where() {}",
        );
        expect_equal_css(
            &shim_with_host(":where(a):where(b) {}", "contenta", "hosta"),
            ":where(a[contenta]):where(b[contenta]) {}",
        );
        expect_equal_css(
            &shim_with_host("*:where(.one) {}", "contenta", "hosta"),
            "*[contenta]:where(.one) {}",
        );
        expect_equal_css(
            &shim_with_host("*:where(.one) ::ng-deep .foo {}", "contenta", "hosta"),
            "*[contenta]:where(.one) .foo {}",
        );
    }

    #[test]
    fn should_handle_pseudo_functions_correctly() {
        // :where()
        expect_equal_css(
            &shim_with_host(":where(.one) {}", "contenta", "hosta"),
            ":where(.one[contenta]) {}",
        );
        expect_equal_css(
            &shim_with_host(":where(div.one span.two) {}", "contenta", "hosta"),
            ":where(div.one[contenta] span.two[contenta]) {}",
        );
        expect_equal_css(
            &shim_with_host(":where(.one) .two {}", "contenta", "hosta"),
            ":where(.one[contenta]) .two[contenta] {}",
        );
        expect_equal_css(
            &shim_with_host(":where(:host) {}", "contenta", "hosta"),
            ":where([hosta]) {}",
        );
        expect_equal_css(
            &shim_with_host(":where(:host) .one {}", "contenta", "hosta"),
            ":where([hosta]) .one[contenta] {}",
        );
        expect_equal_css(
            &shim_with_host(":where(.one) :where(:host) {}", "contenta", "hosta"),
            ":where(.one) :where([hosta]) {}",
        );
        expect_equal_css(
            &shim_with_host(":where(.one :host) {}", "contenta", "hosta"),
            ":where(.one [hosta]) {}",
        );
        expect_equal_css(
            &shim_with_host("div :where(.one) {}", "contenta", "hosta"),
            "div[contenta] :where(.one[contenta]) {}",
        );
        expect_equal_css(
            &shim_with_host(":host :where(.one .two) {}", "contenta", "hosta"),
            "[hosta] :where(.one[contenta] .two[contenta]) {}",
        );
        expect_equal_css(
            &shim_with_host(":where(.one, .two) {}", "contenta", "hosta"),
            ":where(.one[contenta], .two[contenta]) {}",
        );
        expect_equal_css(
            &shim_with_host(":where(.one > .two) {}", "contenta", "hosta"),
            ":where(.one[contenta] > .two[contenta]) {}",
        );
        expect_equal_css(
            &shim_with_host(":where(> .one) {}", "contenta", "hosta"),
            ":where( > .one[contenta]) {}",
        );
        expect_equal_css(
            &shim_with_host(":where(:not(.one) ~ .two) {}", "contenta", "hosta"),
            ":where([contenta]:not(.one) ~ .two[contenta]) {}",
        );
        expect_equal_css(
            &shim_with_host(":where([foo]) {}", "contenta", "hosta"),
            ":where([foo][contenta]) {}",
        );

        // :is()
        expect_equal_css(
            &shim_with_host("div:is(.foo) {}", "contenta", "a-host"),
            "div[contenta]:is(.foo) {}",
        );
        expect_equal_css(
            &shim_with_host(":is(.dark :host) {}", "contenta", "a-host"),
            ":is(.dark [a-host]) {}",
        );
        expect_equal_css(
            &shim_with_host(":is(.dark) :is(:host) {}", "contenta", "a-host"),
            ":is(.dark) :is([a-host]) {}",
        );
        expect_equal_css(
            &shim_with_host(":host:is(.foo) {}", "contenta", "a-host"),
            "[a-host]:is(.foo) {}",
        );
        expect_equal_css(
            &shim_with_host(":is(.foo) {}", "contenta", "a-host"),
            ":is(.foo[contenta]) {}",
        );
        expect_equal_css(
            &shim_with_host(":is(.foo, .bar, .baz) {}", "contenta", "a-host"),
            ":is(.foo[contenta], .bar[contenta], .baz[contenta]) {}",
        );
        expect_equal_css(
            &shim_with_host(":is(.foo, .bar) :host {}", "contenta", "a-host"),
            ":is(.foo, .bar) [a-host] {}",
        );

        // :is() and :where()
        expect_equal_css(
            &shim_with_host(
                ":is(.foo, .bar) :is(.baz) :where(.one, .two) :host :where(.three:first-child) {}",
                "contenta",
                "a-host",
            ),
            ":is(.foo, .bar) :is(.baz) :where(.one, .two) [a-host] :where(.three[contenta]:first-child) {}",
        );
        expect_equal_css(
            &shim_with_host(":where(:is(a)) {}", "contenta", "hosta"),
            ":where(:is(a[contenta])) {}",
        );
        expect_equal_css(
            &shim_with_host(":where(:is(a, b)) {}", "contenta", "hosta"),
            ":where(:is(a[contenta], b[contenta])) {}",
        );
        expect_equal_css(
            &shim_with_host(":where(:host:is(.one, .two)) {}", "contenta", "hosta"),
            ":where([hosta]:is(.one, .two)) {}",
        );
        expect_equal_css(
            &shim_with_host(":where(:host :is(.one, .two)) {}", "contenta", "hosta"),
            ":where([hosta] :is(.one[contenta], .two[contenta])) {}",
        );
        expect_equal_css(
            &shim_with_host(":where(:is(a, b) :is(.one, .two)) {}", "contenta", "hosta"),
            ":where(:is(a[contenta], b[contenta]) :is(.one[contenta], .two[contenta])) {}",
        );
        expect_equal_css(
            &shim_with_host(
                ":where(:where(a:has(.foo), b) :is(.one, .two:where(.foo > .bar))) {}",
                "contenta",
                "hosta",
            ),
            ":where(:where(a[contenta]:has(.foo), b[contenta]) :is(.one[contenta], .two[contenta]:where(.foo > .bar))) {}",
        );
        expect_equal_css(
            &shim_with_host(":where(.two):first-child {}", "contenta", "hosta"),
            "[contenta]:where(.two):first-child {}",
        );
        expect_equal_css(
            &shim_with_host(":first-child:where(.two) {}", "contenta", "hosta"),
            "[contenta]:first-child:where(.two) {}",
        );
        expect_equal_css(
            &shim_with_host(":where(.two):nth-child(3) {}", "contenta", "hosta"),
            "[contenta]:where(.two):nth-child(3) {}",
        );
        expect_equal_css(
            &shim_with_host(
                "table :where(td, th):hover { color: lime; }",
                "contenta",
                "hosta",
            ),
            "table[contenta] [contenta]:where(td, th):hover { color:lime;}",
        );

        // :nth
        expect_equal_css(
            &shim_with_host(
                ":nth-child(3n of :not(p, a), :is(.foo)) {}",
                "contenta",
                "hosta",
            ),
            "[contenta]:nth-child(3n of :not(p, a), :is(.foo)) {}",
        );
        expect_equal_css(
            &shim_with_host("li:nth-last-child(-n + 3) {}", "contenta", "a-host"),
            "li[contenta]:nth-last-child(-n + 3) {}",
        );
        expect_equal_css(
            &shim_with_host("dd:nth-last-of-type(3n) {}", "contenta", "a-host"),
            "dd[contenta]:nth-last-of-type(3n) {}",
        );
        expect_equal_css(
            &shim_with_host("dd:nth-of-type(even) {}", "contenta", "a-host"),
            "dd[contenta]:nth-of-type(even) {}",
        );

        // complex selectors
        expect_equal_css(
            &shim_with_host(
                ":host:is([foo],[foo-2])>div.example-2 {}",
                "contenta",
                "a-host",
            ),
            "[a-host]:is([foo],[foo-2]) > div.example-2[contenta] {}",
        );
        expect_equal_css(
            &shim_with_host(
                ":host:is([foo], [foo-2]) > div.example-2 {}",
                "contenta",
                "a-host",
            ),
            "[a-host]:is([foo], [foo-2]) > div.example-2[contenta] {}",
        );
        expect_equal_css(
            &shim_with_host(
                ":host:has([foo],[foo-2])>div.example-2 {}",
                "contenta",
                "a-host",
            ),
            "[a-host]:has([foo],[foo-2]) > div.example-2[contenta] {}",
        );

        // :has()
        expect_equal_css(
            &shim_with_host("div:has(a) {}", "contenta", "hosta"),
            "div[contenta]:has(a) {}",
        );
        expect_equal_css(
            &shim_with_host("div:has(a) :host {}", "contenta", "hosta"),
            "div:has(a) [hosta] {}",
        );
        expect_equal_css(
            &shim_with_host(":has(a) :host :has(b) {}", "contenta", "hosta"),
            ":has(a) [hosta] [contenta]:has(b) {}",
        );
        expect_equal_css(
            &shim_with_host("div:has(~ .one) {}", "contenta", "hosta"),
            "div[contenta]:has(~ .one) {}",
        );
        expect_equal_css(
            &shim_with_host(":has(a) :has(b) {}", "contenta", "hosta"),
            "[contenta]:has(a) [contenta]:has(b) {}",
        );
        expect_equal_css(
            &shim_with_host(":has(a, b) {}", "contenta", "hosta"),
            "[contenta]:has(a, b) {}",
        );
        expect_equal_css(
            &shim_with_host(":has(a, b:where(.foo), :is(.bar)) {}", "contenta", "hosta"),
            "[contenta]:has(a, b:where(.foo), :is(.bar)) {}",
        );
        expect_equal_css(
            &shim_with_host(
                ":has(a, b:where(.foo), :is(.bar):first-child):first-letter {}",
                "contenta",
                "hosta",
            ),
            "[contenta]:has(a, b:where(.foo), :is(.bar):first-child):first-letter {}",
        );
        expect_equal_css(
            &shim_with_host(
                ":where(a, b:where(.foo), :has(.bar):first-child) {}",
                "contenta",
                "hosta",
            ),
            ":where(a[contenta], b[contenta]:where(.foo), [contenta]:has(.bar):first-child) {}",
        );
        expect_equal_css(
            &shim_with_host(":has(.one :host, .two) {}", "contenta", "hosta"),
            "[contenta]:has(.one [hosta], .two) {}",
        );
        expect_equal_css(
            &shim_with_host(":has(.one, :host) {}", "contenta", "hosta"),
            "[contenta]:has(.one, [hosta]) {}",
        );
    }

    #[test]
    fn should_handle_host_inclusions_inside_pseudo_selectors_selectors() {
        expect_equal_css(
            &shim_with_host(".header:not(.admin) {}", "contenta", "hosta"),
            ".header[contenta]:not(.admin) {}",
        );
        expect_equal_css(
            &shim_with_host(
                ".header:is(:host > .toolbar, :host ~ .panel) {}",
                "contenta",
                "hosta",
            ),
            ".header[contenta]:is([hosta] > .toolbar, [hosta] ~ .panel) {}",
        );
        expect_equal_css(
            &shim_with_host(
                ".header:where(:host > .toolbar, :host ~ .panel) {}",
                "contenta",
                "hosta",
            ),
            ".header[contenta]:where([hosta] > .toolbar, [hosta] ~ .panel) {}",
        );
        expect_equal_css(
            &shim_with_host(
                ".header:not(.admin, :host.super .header) {}",
                "contenta",
                "hosta",
            ),
            ".header[contenta]:not(.admin, .super[hosta] .header) {}",
        );
        expect_equal_css(
            &shim_with_host(
                ".header:not(.admin, :host.super .header, :host.mega .header) {}",
                "contenta",
                "hosta",
            ),
            ".header[contenta]:not(.admin, .super[hosta] .header, .mega[hosta] .header) {}",
        );

        expect_equal_css(
            &shim_with_host(".one :where(.two, :host) {}", "contenta", "hosta"),
            ".one :where(.two[contenta], [hosta]) {}",
        );
        expect_equal_css(
            &shim_with_host(".one :where(:host, .two) {}", "contenta", "hosta"),
            ".one :where([hosta], .two[contenta]) {}",
        );
        expect_equal_css(
            &shim_with_host(":is(.foo):is(:host):is(.two) {}", "contenta", "hosta"),
            ":is(.foo):is([hosta]):is(.two[contenta]) {}",
        );
        expect_equal_css(
            &shim_with_host(
                ":where(.one, :host .two):first-letter {}",
                "contenta",
                "hosta",
            ),
            "[contenta]:where(.one, [hosta] .two):first-letter {}",
        );
        expect_equal_css(
            &shim_with_host(
                ":first-child:where(.one, :host .two) {}",
                "contenta",
                "hosta",
            ),
            "[contenta]:first-child:where(.one, [hosta] .two) {}",
        );
        expect_equal_css(
            &shim_with_host(
                ":where(.one, :host .two):nth-child(3):is(.foo, a:where(.bar)) {}",
                "contenta",
                "hosta",
            ),
            "[contenta]:where(.one, [hosta] .two):nth-child(3):is(.foo, a:where(.bar)) {}",
        );
    }

    #[test]
    fn should_handle_escaped_selector_with_space_if_followed_by_a_hex_char() {
        assert_eq!(shim(r".\fc ber {}", "contenta"), r".\fc ber[contenta] {}");
        assert_eq!(
            shim(r".\fc ker {}", "contenta"),
            r".\fc[contenta]   ker[contenta] {}"
        );
        assert_eq!(
            shim(r".pr\fc fung {}", "contenta"),
            r".pr\fc fung[contenta] {}"
        );
    }

    #[test]
    fn should_leave_calc_unchanged() {
        let style_str = "div {height:calc(100% - 55px);}";
        let css = shim(style_str, "contenta");
        expect_equal_css(&css, "div[contenta] {height:calc(100% - 55px);}");
    }

    #[test]
    fn should_shim_rules_with_quoted_content() {
        let style_str = r#"div {background-image: url("a.jpg"); color: red;}"#;
        let css = shim(style_str, "contenta");
        expect_equal_css(&css, r#"div[contenta] {background-image:url("a.jpg"); color:red;}"#);
    }

    #[test]
    fn should_handle_when_quoted_content_contains_a_closing_parenthesis() {
        expect_equal_css(
            &shim(
                r#"p { background-image: url(")") } p { color: red }"#,
                "contenta",
            ),
            r#"p[contenta] { background-image: url(")") } p[contenta] { color: red }"#,
        );
    }

    #[test]
    fn should_shim_rules_with_an_escaped_quote_inside_quoted_content() {
        let style_str = r#"div::after { content: "\"" }"#;
        let css = shim(style_str, "contenta");
        expect_equal_css(&css, r#"div[contenta]::after { content:"\""}"#);
    }

    #[test]
    fn should_shim_rules_with_curly_braces_inside_quoted_content() {
        let style_str = r#"div::after { content: "{}" }"#;
        let css = shim(style_str, "contenta");
        expect_equal_css(&css, r#"div[contenta]::after { content:"{}"}"#);
    }

    #[test]
    fn should_keep_retain_multiline_selectors() {
        let style_str = ".foo,\n.bar { color: red;}";
        let css = shim(style_str, "contenta");
        assert_eq!(css, ".foo[contenta], \n.bar[contenta] { color: red;}");
    }

    mod comments {
        use super::*;

        #[test]
        fn should_remove_inline_comments_without_adding_extra_lines() {
            assert_eq!(shim("/* b {} */ b {}", "contenta"), " b[contenta] {}");
        }

        #[test]
        fn should_preserve_internal_newlines_from_multiline_comments() {
            assert_eq!(shim("/* b {}\n */ b {}", "contenta"), "\n b[contenta] {}");
        }

        #[test]
        fn should_remove_multiple_inline_comments_without_adding_extra_lines() {
            assert_eq!(
                shim("/* b {} */ b {} /* a {} */ a {}", "contenta"),
                " b[contenta] {}  a[contenta] {}"
            );
        }

        #[test]
        fn should_keep_source_mapping_url_comments() {
            assert_eq!(
                shim("b {} /*# sourceMappingURL=data:x */", "contenta"),
                "b[contenta] {} /*# sourceMappingURL=data:x */"
            );
            assert_eq!(
                shim("b {}/* #sourceMappingURL=data:x */", "contenta"),
                "b[contenta] {}/* #sourceMappingURL=data:x */"
            );
        }

        #[test]
        fn should_handle_adjacent_comments() {
            assert_eq!(
                shim("/* comment 1 */ /* comment 2 */ b {}", "contenta"),
                "  b[contenta] {}"
            );
        }

        #[test]
        fn should_not_scope_comments_that_are_placed_between_a_selector_and_its_block() {
            assert_eq!(shim(".a /* comment */ {}", "contenta"), ".a[contenta]    {}");
        }

        #[test]
        fn should_not_scope_comments_that_are_placed_between_selectors_of_a_list() {
            assert_eq!(
                shim(".a, /* comment */ .b {}", "contenta"),
                ".a[contenta],    .b[contenta] {}"
            );
            assert_eq!(
                shim(".a /* comment */, .b {}", "contenta"),
                ".a[contenta]   , .b[contenta] {}"
            );
        }

        #[test]
        fn should_not_scope_comments_that_are_placed_between_compound_selectors() {
            assert_eq!(
                shim(".a /* comment */ .b {}", "contenta"),
                ".a[contenta]      .b[contenta] {}"
            );
            assert_eq!(
                shim(".a > /* comment */ .b {}", "contenta"),
                ".a[contenta]    >    .b[contenta] {}"
            );
            assert_eq!(
                shim(".a /* c1 */ /* c2 */ .b {}", "contenta"),
                ".a[contenta]         .b[contenta] {}"
            );
        }

        #[test]
        fn should_not_scope_comments_inside_of_host_and_pseudo_selector_functions() {
            assert_eq!(
                shim_with_host(":host /* comment */ .b {}", "contenta", "a-host"),
                "[a-host]      .b[contenta] {}"
            );
            assert_eq!(
                shim(":is(.a, /* comment */ .b) {}", "contenta"),
                ":is(.a[contenta],    .b[contenta]) {}"
            );
        }

        #[test]
        fn should_scope_compound_selectors_that_contain_a_comment() {
            assert_eq!(shim(".a/* comment */.b {}", "contenta"), ".a.b[contenta] {}");
            assert_eq!(
                shim(".a/* comment */:hover {}", "contenta"),
                ".a[contenta]:hover {}"
            );
        }
    }

    mod css_variable_namespacing {
        use super::*;

        #[test]
        fn should_inject_ns_placeholder_into_css_variable_declarations_and_usages() {
            let input = "
.foo {
  --my-color: red;
  color: var(--my-color, blue);
}
      "
            .trim();

            let expected = "
.foo {
  --%NS%my-color: red;
  color: var(--%NS%my-color, blue);
}
      "
            .trim();

            expect_equal_css(&namespace_css_variables(input), expected);
        }

        #[test]
        fn should_not_inject_ns_when_global_prefix_is_present() {
            let input = "
.foo {
  --global--my-color: green;
  background: var(--global--my-color);
}
      "
            .trim();

            let expected = "
.foo {
  --my-color: green;
  background: var(--my-color);
}
      "
            .trim();

            expect_equal_css(&namespace_css_variables(input), expected);
        }

        #[test]
        fn should_handle_multiple_variables_with_mixed_namespacing() {
            let input = "
.foo {
  border: var(--global--border-size) solid var(--border-color);
  box-shadow:
    var(--shadow-1),
    var(--global--shadow-2),
    var(--shadow-3);
}
      "
            .trim();

            let expected = "
.foo {
  border: var(--border-size) solid var(--%NS%border-color);
  box-shadow:
    var(--%NS%shadow-1),
    var(--shadow-2),
    var(--%NS%shadow-3);
}
      "
            .trim();

            expect_equal_css(&namespace_css_variables(input), expected);
        }

        #[test]
        fn should_not_namespace_or_modify_double_dash_in_comments() {
            assert_eq!(namespace_css_variables("/* --bar */"), "/* --bar */");
            assert_eq!(
                namespace_css_variables("/* --global--bar */"),
                "/* --global--bar */"
            );
        }

        #[test]
        fn should_not_namespace_or_modify_double_dash_in_strings() {
            assert_eq!(
                namespace_css_variables(r#"div { content: "--bar"; }"#),
                r#"div { content: "--bar"; }"#
            );
            assert_eq!(
                namespace_css_variables(r#"div { content: "--global--bar"; }"#),
                r#"div { content: "--global--bar"; }"#
            );
        }

        #[test]
        fn should_not_namespace_or_modify_double_dash_in_the_middle_of_identifiers() {
            assert_eq!(
                namespace_css_variables(".foo--bar { color: red; }"),
                ".foo--bar { color: red; }"
            );
            assert_eq!(
                namespace_css_variables(".foo--global--bar { color: red; }"),
                ".foo--global--bar { color: red; }"
            );
        }

        #[test]
        fn should_not_namespace_or_modify_double_dash_in_attribute_names() {
            assert_eq!(
                namespace_css_variables("[data---bar] { color: red; }"),
                "[data---bar] { color: red; }"
            );
            assert_eq!(
                namespace_css_variables("[data---global--bar] { color: red; }"),
                "[data---global--bar] { color: red; }"
            );
        }

        #[test]
        fn should_not_namespace_or_modify_double_dash_in_unquoted_attribute_values() {
            assert_eq!(
                namespace_css_variables("[data-status=foo--bar] { color: red; }"),
                "[data-status=foo--bar] { color: red; }"
            );
            assert_eq!(
                namespace_css_variables("[data-status=foo--global--bar] { color: red; }"),
                "[data-status=foo--global--bar] { color: red; }"
            );
        }

        #[test]
        fn should_not_namespace_or_modify_cdo_and_cdc_tokens() {
            assert_eq!(namespace_css_variables("<!--foo"), "<!--foo");
            assert_eq!(namespace_css_variables("--global-->"), "--global-->");
        }

        #[test]
        fn should_not_namespace_or_modify_double_dash_in_urls() {
            assert_eq!(
                namespace_css_variables("div { background: url(--bar); }"),
                "div { background: url(--bar); }"
            );
            assert_eq!(
                namespace_css_variables("div { background: url(--global--bar); }"),
                "div { background: url(--global--bar); }"
            );
        }

        #[test]
        fn should_not_namespace_or_modify_double_dash_in_custom_media_queries() {
            assert_eq!(
                namespace_css_variables("@custom-media --bar (max-width: 30em);"),
                "@custom-media --bar (max-width: 30em);"
            );
            assert_eq!(
                namespace_css_variables("@custom-media --global--bar (max-width: 30em);"),
                "@custom-media --global--bar (max-width: 30em);"
            );
        }

        #[test]
        fn should_handle_whitespace_in_variable_declarations_and_usages() {
            assert_eq!(
                namespace_css_variables(
                    "
p {
  color: var(
    --bgc
  );
  --bgc
  : red;
}
      "
                ),
                "
p {
  color: var(
    --%NS%bgc
  );
  --%NS%bgc
  : red;
}
      "
            );

            assert_eq!(
                namespace_css_variables(
                    "
p {
  color: var(
    --global--bgc
  );
  --global--bgc
  : red;
}
      "
                ),
                "
p {
  color: var(
    --bgc
  );
  --bgc
  : red;
}
      "
            );
        }

        #[test]
        fn should_handle_non_ascii_characters() {
            expect_equal_css(
                &namespace_css_variables(
                    "
p {
  --🅰️ngular: red;
  color: var(--🅰️ngular);
}
        ",
                ),
                "
p {
  --%NS%🅰️ngular: red;
  color: var(--%NS%🅰️ngular);
}
      ",
            );

            expect_equal_css(
                &namespace_css_variables(
                    "
p {
  --global--🅰️ngular: red;
  color: var(--global--🅰️ngular);
}
        ",
                ),
                "
p {
  --🅰️ngular: red;
  color: var(--🅰️ngular);
}
      ",
            );
        }

        // Upstream `xit('should throw an error when a CSS variable has a single hyphen after --global')`:
        // Disabled in upstream Angular until v23 (`g3-only` in `packages/compiler/src/util.ts`).

        #[test]
        fn should_namespace_property_declarations() {
            let input = r#"
  @property --myColor {
    syntax: "<color>";
    inherits: true;
    initial-value: rebeccapurple;
  }

  @property --myWidth {
    syntax: "<length> | <percentage>";
    inherits: true;
    initial-value: 200px;
  }

  p {
    background-color: var(--myColor);
    width: var(--myWidth);
    color: white;
  }
"#
            .trim();

            let expected = r#"
  @property --%NS%myColor {
    syntax: "<color>";
    inherits: true;
    initial-value: rebeccapurple;
  }

  @property --%NS%myWidth {
    syntax: "<length> | <percentage>";
    inherits: true;
    initial-value: 200px;
  }

  p {
    background-color: var(--%NS%myColor);
    width: var(--%NS%myWidth);
    color: white;
  }
"#
            .trim();

            assert_eq!(namespace_css_variables(input), expected);
        }

        #[test]
        fn should_not_namespace_property_if_global_is_present() {
            let input = r#"
  @property --global--my-color {
    syntax: "<color>";
    inherits: true;
    initial-value: rebeccapurple;
  }

  @property --global--my-width {
    syntax: "<length> | <percentage>";
    inherits: true;
    initial-value: 200px;
  }

  p {
    background-color: var(--global--my-color);
    width: var(--global--my-width);
    color: white;
  }
"#
            .trim();

            let expected = r#"
  @property --my-color {
    syntax: "<color>";
    inherits: true;
    initial-value: rebeccapurple;
  }

  @property --my-width {
    syntax: "<length> | <percentage>";
    inherits: true;
    initial-value: 200px;
  }

  p {
    background-color: var(--my-color);
    width: var(--my-width);
    color: white;
  }
"#
            .trim();

            assert_eq!(namespace_css_variables(input), expected);
        }
    }
}
