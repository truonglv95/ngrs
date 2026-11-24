//! 1:1 port of `@angular/compiler/test/shadow_css/host_and_host_context_spec.ts`

use crate::utils::{expect_equal_css, shim_with_host};

mod shadow_css_host_and_host_context {
    use super::*;

    mod host {
        use super::*;

        #[test]
        fn should_handle_no_context() {
            expect_equal_css(&shim_with_host(":host {}", "contenta", "a-host"), "[a-host] {}");
        }

        #[test]
        fn should_handle_tag_selector() {
            expect_equal_css(
                &shim_with_host(":host(ul) {}", "contenta", "a-host"),
                "ul[a-host] {}",
            );
        }

        #[test]
        fn should_handle_class_selector() {
            expect_equal_css(
                &shim_with_host(":host(.x) {}", "contenta", "a-host"),
                ".x[a-host] {}",
            );
        }

        #[test]
        fn should_handle_attribute_selector() {
            expect_equal_css(
                &shim_with_host(r#":host([a="b"]) {}"#, "contenta", "a-host"),
                r#"[a="b"][a-host] {}"#,
            );
            expect_equal_css(
                &shim_with_host(":host([a=b]) {}", "contenta", "a-host"),
                "[a=b][a-host] {}",
            );
        }

        #[test]
        fn should_handle_attribute_and_next_operator_without_spaces() {
            expect_equal_css(
                &shim_with_host(":host[foo]>div {}", "contenta", "a-host"),
                "[foo][a-host] > div[contenta] {}",
            );
        }

        // Upstream `xit('should handle host with escaped class selector')`:
        // Known upstream limitation documented in `host_and_host_context_spec.ts`.

        #[test]
        fn should_handle_compound_class_selectors() {
            expect_equal_css(
                &shim_with_host(":host(.a.b) {}", "contenta", "a-host"),
                ".a.b[a-host] {}",
            );
        }

        #[test]
        fn should_ignore_host_with_a_selector_list_containing_top_level_commas() {
            expect_equal_css(
                &shim_with_host(":host(.a, .b) {}", "contenta", "a-host"),
                "[contenta]:host(.a, .b) {}",
            );
            expect_equal_css(
                &shim_with_host(".outer :host(.a, .b) .inner {}", "contenta", "a-host"),
                ".outer[contenta] [contenta]:host(.a, .b) .inner[contenta] {}",
            );
        }

        #[test]
        fn should_handle_pseudo_selectors() {
            expect_equal_css(
                &shim_with_host(":host(:before) {}", "contenta", "a-host"),
                "[a-host]:before {}",
            );
            expect_equal_css(
                &shim_with_host(":host:before {}", "contenta", "a-host"),
                "[a-host]:before {}",
            );
            expect_equal_css(
                &shim_with_host(":host:nth-child(8n+1) {}", "contenta", "a-host"),
                "[a-host]:nth-child(8n+1) {}",
            );
            expect_equal_css(
                &shim_with_host(":host(:nth-child(3n of :not(p, a))) {}", "contenta", "a-host"),
                "[a-host]:nth-child(3n of :not(p, a)) {}",
            );
            expect_equal_css(
                &shim_with_host(":host:nth-of-type(8n+1) {}", "contenta", "a-host"),
                "[a-host]:nth-of-type(8n+1) {}",
            );
            expect_equal_css(
                &shim_with_host(":host(.class):before {}", "contenta", "a-host"),
                ".class[a-host]:before {}",
            );
            expect_equal_css(
                &shim_with_host(":host.class:before {}", "contenta", "a-host"),
                ".class[a-host]:before {}",
            );
            expect_equal_css(
                &shim_with_host(":host(:not(p)):before {}", "contenta", "a-host"),
                "[a-host]:not(p):before {}",
            );
            expect_equal_css(
                &shim_with_host(":host(:not(:has(p))) {}", "contenta", "a-host"),
                "[a-host]:not(:has(p)) {}",
            );
            expect_equal_css(
                &shim_with_host(":host:not(:host.foo) {}", "contenta", "a-host"),
                "[a-host]:not([a-host].foo) {}",
            );
            expect_equal_css(
                &shim_with_host(":host:not(.foo:host) {}", "contenta", "a-host"),
                "[a-host]:not(.foo[a-host]) {}",
            );
            expect_equal_css(
                &shim_with_host(":host:not(:host.foo, :host.bar) {}", "contenta", "a-host"),
                "[a-host]:not([a-host].foo, .bar[a-host]) {}",
            );
            expect_equal_css(
                &shim_with_host(":host:not(:host.foo, .bar :host) {}", "contenta", "a-host"),
                "[a-host]:not([a-host].foo, .bar [a-host]) {}",
            );
            expect_equal_css(
                &shim_with_host(":host:not(.foo, .bar) {}", "contenta", "a-host"),
                "[a-host]:not(.foo, .bar) {}",
            );
            expect_equal_css(
                &shim_with_host(":host:not(:has(p, a)) {}", "contenta", "a-host"),
                "[a-host]:not(:has(p, a)) {}",
            );
            expect_equal_css(
                &shim_with_host(":host(:not(.foo, .bar)) {}", "contenta", "a-host"),
                "[a-host]:not(.foo, .bar) {}",
            );
            expect_equal_css(
                &shim_with_host(
                    ":host:has(> child-element:not(.foo)) {}",
                    "contenta",
                    "a-host",
                ),
                "[a-host]:has(> child-element:not(.foo)) {}",
            );
        }

        #[test]
        fn should_handle_unexpected_selectors_in_the_most_reasonable_way() {
            expect_equal_css(
                &shim_with_host("cmp:host {}", "contenta", "a-host"),
                "cmp[a-host] {}",
            );
            expect_equal_css(
                &shim_with_host("cmp:host >>> {}", "contenta", "a-host"),
                "cmp[a-host] {}",
            );
            expect_equal_css(
                &shim_with_host("cmp:host child {}", "contenta", "a-host"),
                "cmp[a-host] child[contenta] {}",
            );
            expect_equal_css(
                &shim_with_host("cmp:host >>> child {}", "contenta", "a-host"),
                "cmp[a-host] child {}",
            );
            expect_equal_css(
                &shim_with_host("cmp :host {}", "contenta", "a-host"),
                "cmp [a-host] {}",
            );
            expect_equal_css(
                &shim_with_host("cmp :host >>> {}", "contenta", "a-host"),
                "cmp [a-host] {}",
            );
            expect_equal_css(
                &shim_with_host("cmp :host child {}", "contenta", "a-host"),
                "cmp [a-host] child[contenta] {}",
            );
            expect_equal_css(
                &shim_with_host("cmp :host >>> child {}", "contenta", "a-host"),
                "cmp [a-host] child {}",
            );
        }

        #[test]
        fn should_support_newlines_in_the_same_selector_and_content() {
            let selector = ".foo:not(
        :host) {
          background-color:
            green;
      }";
            expect_equal_css(
                &shim_with_host(selector, "contenta", "a-host"),
                ".foo[contenta]:not( [a-host]) { background-color:green;}",
            );
        }
    }

    mod host_context {
        use super::*;

        #[test]
        fn should_transform_host_context_with_pseudo_selectors() {
            expect_equal_css(
                &shim_with_host(
                    ":host-context(backdrop:not(.borderless)) .backdrop {}",
                    "contenta",
                    "hosta",
                ),
                "backdrop:not(.borderless)[hosta] .backdrop[contenta], backdrop:not(.borderless) [hosta] .backdrop[contenta] {}",
            );
            expect_equal_css(
                &shim_with_host(":where(:host-context(backdrop)) {}", "contenta", "hosta"),
                ":where(backdrop[hosta]), :where(backdrop [hosta]) {}",
            );
            expect_equal_css(
                &shim_with_host(
                    ":where(:host-context(outer1)) :host(bar) {}",
                    "contenta",
                    "hosta",
                ),
                ":where(outer1) bar[hosta] {}",
            );
            expect_equal_css(
                &shim_with_host(
                    ":where(:host-context(.one)) :where(:host-context(.two)) {}",
                    "contenta",
                    "a-host",
                ),
                concat!(
                    ":where(.one.two[a-host]), ",
                    ":where(.one.two [a-host]), ",
                    ":where(.one .two[a-host]), ",
                    ":where(.one .two [a-host]), ",
                    ":where(.two .one[a-host]), ",
                    ":where(.two .one [a-host])",
                    " {}"
                ),
            );
            expect_equal_css(
                &shim_with_host(
                    ":where(:host-context(backdrop)) .foo ~ .bar {}",
                    "contenta",
                    "hosta",
                ),
                ":where(backdrop[hosta]) .foo[contenta] ~ .bar[contenta], :where(backdrop [hosta]) .foo[contenta] ~ .bar[contenta] {}",
            );
            expect_equal_css(
                &shim_with_host(
                    ":where(:host-context(backdrop)) :host {}",
                    "contenta",
                    "hosta",
                ),
                ":where(backdrop) [hosta] {}",
            );
            expect_equal_css(
                &shim_with_host(
                    "div:where(:host-context(backdrop)) :host {}",
                    "contenta",
                    "hosta",
                ),
                "div:where(backdrop) [hosta] {}",
            );
        }

        #[test]
        fn should_transform_host_context_with_nested_pseudo_selectors() {
            expect_equal_css(
                &shim_with_host(
                    ":host-context(:where(.foo:not(.bar))) {}",
                    "contenta",
                    "hosta",
                ),
                ":where(.foo:not(.bar))[hosta], :where(.foo:not(.bar)) [hosta] {}",
            );
            expect_equal_css(
                &shim_with_host(
                    ":host-context(:is(.foo:not(.bar))) {}",
                    "contenta",
                    "hosta",
                ),
                ":is(.foo:not(.bar))[hosta], :is(.foo:not(.bar)) [hosta] {}",
            );
            expect_equal_css(
                &shim_with_host(
                    ":host-context(:where(.foo:not(.bar, .baz))) .inner {}",
                    "contenta",
                    "hosta",
                ),
                ":where(.foo:not(.bar, .baz))[hosta] .inner[contenta], :where(.foo:not(.bar, .baz)) [hosta] .inner[contenta] {}",
            );
        }

        #[test]
        fn should_handle_tag_selector() {
            expect_equal_css(
                &shim_with_host(":host-context(div) {}", "contenta", "a-host"),
                "div[a-host], div [a-host] {}",
            );
            expect_equal_css(
                &shim_with_host(":host-context(ul) > .y {}", "contenta", "a-host"),
                "ul[a-host] > .y[contenta], ul [a-host] > .y[contenta] {}",
            );
        }

        #[test]
        fn should_handle_class_selector() {
            expect_equal_css(
                &shim_with_host(":host-context(.x) {}", "contenta", "a-host"),
                ".x[a-host], .x [a-host] {}",
            );

            expect_equal_css(
                &shim_with_host(":host-context(.x) > .y {}", "contenta", "a-host"),
                ".x[a-host] > .y[contenta], .x [a-host] > .y[contenta] {}",
            );
        }

        #[test]
        fn should_handle_attribute_selector() {
            expect_equal_css(
                &shim_with_host(r#":host-context([a="b"]) {}"#, "contenta", "a-host"),
                r#"[a="b"][a-host], [a="b"] [a-host] {}"#,
            );
            expect_equal_css(
                &shim_with_host(":host-context([a=b]) {}", "contenta", "a-host"),
                "[a=b][a-host], [a=b] [a-host] {}",
            );
        }

        #[test]
        fn should_handle_multiple_host_context_selectors() {
            expect_equal_css(
                &shim_with_host(
                    ":host-context(.one):host-context(.two) {}",
                    "contenta",
                    "a-host",
                ),
                concat!(
                    ".one.two[a-host], ",
                    ".one.two [a-host], ",
                    ".one .two[a-host], ",
                    ".one .two [a-host], ",
                    ".two .one[a-host], ",
                    ".two .one [a-host]",
                    " {}"
                ),
            );

            expect_equal_css(
                &shim_with_host(
                    ":host-context(.X):host-context(.Y):host-context(.Z) {}",
                    "contenta",
                    "a-host",
                ),
                concat!(
                    ".X.Y.Z[a-host], ",
                    ".X.Y.Z [a-host], ",
                    ".X.Y .Z[a-host], ",
                    ".X.Y .Z [a-host], ",
                    ".X.Z .Y[a-host], ",
                    ".X.Z .Y [a-host], ",
                    ".X .Y.Z[a-host], ",
                    ".X .Y.Z [a-host], ",
                    ".X .Y .Z[a-host], ",
                    ".X .Y .Z [a-host], ",
                    ".X .Z .Y[a-host], ",
                    ".X .Z .Y [a-host], ",
                    ".Y.Z .X[a-host], ",
                    ".Y.Z .X [a-host], ",
                    ".Y .Z .X[a-host], ",
                    ".Y .Z .X [a-host], ",
                    ".Z .Y .X[a-host], ",
                    ".Z .Y .X [a-host] ",
                    "{}"
                ),
            );
        }

        #[test]
        fn should_handle_host_context_with_no_ancestor_selectors() {
            expect_equal_css(
                &shim_with_host(":host-context .inner {}", "contenta", "a-host"),
                "[contenta]:host-context .inner[contenta] {}",
            );
            expect_equal_css(
                &shim_with_host(":host-context() .inner {}", "contenta", "a-host"),
                "[contenta]:host-context() .inner[contenta] {}",
            );
            expect_equal_css(
                &shim_with_host(":host-context :host-context(.a) {}", "contenta", "host-a"),
                ":host-context .a[host-a], .a [host-a] {}",
            );
        }

        #[test]
        fn should_handle_selectors() {
            expect_equal_css(
                &shim_with_host(":host-context(.one,.two) .inner {}", "contenta", "a-host"),
                concat!(
                    ".one[a-host] .inner[contenta], ",
                    ".one [a-host] .inner[contenta], ",
                    ".two[a-host] .inner[contenta], ",
                    ".two [a-host] .inner[contenta] ",
                    "{}"
                ),
            );
        }

        #[test]
        fn should_handle_host_context_with_comma_separated_child_selector() {
            expect_equal_css(
                &shim_with_host(":host-context(.foo) a:not(.a, .b) {}", "contenta", "a-host"),
                ".foo[a-host] a[contenta]:not(.a, .b), .foo [a-host] a[contenta]:not(.a, .b) {}",
            );
            expect_equal_css(
                &shim_with_host(
                    ":host-context(.foo) a:not([a], .b), .bar, :host-context(.baz) a:not([c], .d) {}",
                    "contenta",
                    "a-host",
                ),
                concat!(
                    ".foo[a-host] a[contenta]:not([a], .b), .foo [a-host] a[contenta]:not([a], .b), ",
                    ".bar[contenta], .baz[a-host] a[contenta]:not([c], .d), ",
                    ".baz [a-host] a[contenta]:not([c], .d) {}"
                ),
            );
        }
    }

    mod host_context_and_host_combination_selector {
        use super::*;

        #[test]
        fn should_handle_selectors_on_the_same_element() {
            expect_equal_css(
                &shim_with_host(":host-context(div):host(.x) > .y {}", "contenta", "a-host"),
                "div.x[a-host] > .y[contenta] {}",
            );
        }

        #[test]
        fn should_handle_no_selector_host() {
            expect_equal_css(
                &shim_with_host(":host:host-context(.one) {}", "contenta", "a-host"),
                ".one[a-host][a-host], .one [a-host] {}",
            );
            expect_equal_css(
                &shim_with_host(":host-context(.one) :host {}", "contenta", "a-host"),
                ".one [a-host] {}",
            );
        }

        #[test]
        fn should_handle_selectors_on_different_elements() {
            expect_equal_css(
                &shim_with_host(":host-context(div) :host(.x) > .y {}", "contenta", "a-host"),
                "div .x[a-host] > .y[contenta] {}",
            );

            expect_equal_css(
                &shim_with_host(":host-context(div) > :host(.x) > .y {}", "contenta", "a-host"),
                "div > .x[a-host] > .y[contenta] {}",
            );
        }

        #[test]
        fn should_parse_multiple_rules_containing_host_context_and_host() {
            let input = "
            :host-context(outer1) :host(bar) {}
            :host-context(outer2) :host(foo) {}
        ";
            expect_equal_css(
                &shim_with_host(input, "contenta", "a-host"),
                "outer1 bar[a-host] {} outer2 foo[a-host] {}",
            );
        }
    }
}
