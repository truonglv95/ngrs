//! 1:1 port of `@angular/compiler/test/shadow_css/nesting_spec.ts`

use crate::utils::{expect_equal_css, shim, shim_with_host};

mod shadow_css_nesting {
    use super::*;

    #[test]
    fn should_shim_simple_nested_selector() {
        let css = "
      .parent {
        color: blue;
        background: red;

        .child {
          color: red;
          background: blue;
        }
      }
    ";

        let expected = "
      .parent[contenta] {
        color: blue;
        background: red;

        .child[contenta] {
          color: red;
          background: blue;
        }
      }
    ";

        let result = shim(css, "contenta");
        expect_equal_css(&result, expected);
    }

    #[test]
    fn should_shim_nested_selector_with_ampersand() {
        let css = "
      .parent {
        color: blue;
        background: red;

        & .child {
          color: red;
          background: blue;
        }
      }
    ";

        let expected = "
      .parent[contenta] {
        color: blue;
        background: red;

        & .child[contenta] {
          color: red;
          background: blue;
        }
      }
    ";

        let result = shim(css, "contenta");
        expect_equal_css(&result, expected);
    }

    #[test]
    fn should_shim_selector_with_modifier_applying_to_ampersand() {
        let css = "
      .parent {
        color: blue;

        &.modifier {
          color: red;
        }
      }
    ";

        let expected = "
      .parent[contenta] {
        color: blue;

        &.modifier[contenta] {
          color: red;
        }
      }
    ";

        let result = shim(css, "contenta");
        expect_equal_css(&result, expected);
    }

    #[test]
    fn should_shim_selector_with_multiple_ampersands() {
        let css = "
      .parent {
        color: blue;

        & ~ & {
          color: red;
        }
      }
    ";

        let expected = "
      .parent[contenta] {
        color: blue;

        & ~ & {
          color: red;
        }
      }
    ";

        let result = shim(css, "contenta");
        expect_equal_css(&result, expected);
    }

    #[test]
    fn should_shim_nested_selector_with_multiple_child_selectors() {
        let css = "
      .parent {
        color: blue;
        background: red;

        .child {
          color: red;
          background: blue;
        }

        .other-child {
          color: green;
          background: yellow;
        }
      }
    ";

        let expected = "
      .parent[contenta] {
        color: blue;
        background: red;

        .child[contenta] {
          color: red;
          background: blue;
        }

        .other-child[contenta] {
          color: green;
          background: yellow;
        }
      }
    ";

        let result = shim(css, "contenta");
        expect_equal_css(&result, expected);
    }

    #[test]
    fn should_shim_nested_selector_followed_by_declarations() {
        let css = "
      .parent {
        color: blue;

        .child {
          color: red;
          background: blue;
        }

        background: red;

        .other-child {
          color: green;
          background: yellow;
        }

        font-family: sans-serif;
      }
    ";

        let expected = "
      .parent[contenta] {
        color: blue;

        .child[contenta] {
          color: red;
          background: blue;
        }

        background: red;

        .other-child[contenta] {
          color: green;
          background: yellow;
        }

        font-family: sans-serif;
      }
    ";

        let result = shim(css, "contenta");
        expect_equal_css(&result, expected);
    }

    #[test]
    fn should_shim_nested_selector_with_comma_separated_child_selectors() {
        let css = "
      .parent {
        color: blue;
        background: red;

        .child, .other-child {
          color: red;
          background: blue;
        }
      }
    ";

        let expected = "
      .parent[contenta] {
        color: blue;
        background: red;

        .child[contenta], .other-child[contenta] {
          color: red;
          background: blue;
        }
      }
    ";

        let result = shim(css, "contenta");
        expect_equal_css(&result, expected);
    }

    #[test]
    fn should_shim_nested_selector_targeting_a_direct_descendant() {
        let css = "
      .parent {
        color: blue;
        background: red;

        > .child {
          color: red;
          background: blue;
        }
      }
    ";

        let expected = "
      .parent[contenta] {
        color: blue;
        background: red;

        > .child[contenta] {
          color: red;
          background: blue;
        }
      }
    ";

        let result = shim(css, "contenta");
        expect_equal_css(&result, expected);
    }

    #[test]
    fn should_shim_multiple_levels_of_nested_selectors() {
        let css = "
      .parent {
        color: blue;
        background: red;

        > .child {
          color: red;
          background: blue;

          > .grand-child {
            color: green;
            background: orange;

            .great-grand-child {
              color: orange;
              background: green;
            }
          }
        }
      }
    ";

        let expected = "
      .parent[contenta] {
        color: blue;
        background: red;

        > .child[contenta] {
          color: red;
          background: blue;

          > .grand-child[contenta] {
            color: green;
            background: orange;

            .great-grand-child[contenta] {
              color: orange;
              background: green;
            }
          }
        }
      }
    ";

        let result = shim(css, "contenta");
        expect_equal_css(&result, expected);
    }

    #[test]
    fn should_shim_selectors_nested_in_host() {
        let css = "
      :host(.foo) {
        color: blue;
        background: red;

        .child {
          color: red;
          background: blue;
        }
      }
    ";

        let expected = "
      .foo[a-host] {
        color: blue;
        background: red;

        .child[contenta] {
          color: red;
          background: blue;
        }
      }
    ";

        let result = shim_with_host(css, "contenta", "a-host");
        expect_equal_css(&result, expected);
    }

    #[test]
    fn should_shim_selectors_nested_in_host_context() {
        let css = "
      :host-context(.foo) {
        color: blue;
        background: red;

        .child {
          color: red;
          background: blue;
        }
      }
    ";

        let expected = "
      .foo[a-host], .foo [a-host] {
        color: blue;
        background: red;

        .child[contenta] {
          color: red;
          background: blue;
        }
      }
    ";

        let result = shim_with_host(css, "contenta", "a-host");
        expect_equal_css(&result, expected);
    }

    #[test]
    fn should_shim_a_selector_with_a_nested_media_query() {
        let css = "
      .parent {
        color: red;

        @media (width >= 1024px) {
          color: blue;
        }
      }
    ";

        let expected = "
      .parent[contenta] {
        color: red;

        @media (width >= 1024px) {
          color: blue;
        }
      }
    ";

        let result = shim(css, "contenta");
        expect_equal_css(&result, expected);
    }

    #[test]
    fn should_shim_a_selector_with_a_nested_media_query_and_an_ampersand() {
        let css = "
      .parent {
        color: red;

        @media (width >= 1024px) {
          &.modifier {
            color: blue;
          }
        }
      }
    ";

        let expected = "
      .parent[contenta] {
        color: red;

        @media (width >= 1024px) {
          &.modifier[contenta] {
            color: blue;
          }
        }
      }
    ";

        let result = shim(css, "contenta");
        expect_equal_css(&result, expected);
    }

    #[test]
    fn should_disable_encapsulation_of_nested_selectors_if_the_parent_selector_ends_with_ng_deep() {
        expect_equal_css(
            &shim(".foo ::ng-deep { .bar { color: red; } }", "contenta"),
            ".foo[contenta] { .bar { color: red; } }",
        );

        expect_equal_css(
            &shim(
                ".foo ::ng-deep { .bar { .baz { color: red; } } }",
                "contenta",
            ),
            ".foo[contenta] { .bar { .baz { color: red; } } }",
        );

        expect_equal_css(
            &shim(
                ".foo { .bar ::ng-deep { .baz { color: red; } } }",
                "contenta",
            ),
            ".foo[contenta] { .bar[contenta] { .baz { color: red; } } }",
        );
    }

    #[test]
    fn should_disable_encapsulation_of_nested_selectors_if_the_parent_selector_starts_with_ng_deep()
    {
        expect_equal_css(
            &shim("::ng-deep .foo { .bar { color: red; } }", "contenta"),
            ".foo { .bar { color: red; } }",
        );

        expect_equal_css(
            &shim(
                "::ng-deep .foo { .bar { .baz { color: red; } } }",
                "contenta",
            ),
            ".foo { .bar { .baz { color: red; } } }",
        );

        expect_equal_css(
            &shim(
                ".foo { ::ng-deep .bar { .baz { color: red; } } }",
                "contenta",
            ),
            ".foo[contenta] { .bar { .baz { color: red; } } }",
        );
    }

    #[test]
    fn should_disable_encapsulation_of_nested_selectors_if_the_parent_selector_contains_ng_deep_in_the_middle_of_the_selector()
     {
        expect_equal_css(
            &shim(".foo ::ng-deep .bar { .baz { color: red; } }", "contenta"),
            ".foo[contenta] .bar { .baz { color: red; } }",
        );
    }

    #[test]
    fn should_not_let_a_previous_ng_deep_rule_affect_the_next_one() {
        expect_equal_css(
            &shim(
                ".foo ::ng-deep .bar {}\n::ng-deep .baz { .qux { color: red; } }",
                "contenta",
            ),
            ".foo[contenta] .bar {} .baz { .qux { color: red; } }",
        );
    }
}
