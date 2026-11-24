//! 1:1 port of `@angular/compiler/test/render3/style_parser_spec.ts`.

use pretty_assertions::assert_eq;

use ngrs_compiler::template::pipeline::src::phases::parse_extracted_styles::{
    hyphenate, parse as parse_style,
};

#[test]
fn should_parse_empty_or_blank_strings() {
    let result1 = parse_style("");
    assert!(result1.is_empty());

    let result2 = parse_style("    ");
    assert!(result2.is_empty());
}

#[test]
fn should_parse_a_string_into_a_key_value_map() {
    let result = parse_style("width:100px;height:200px;opacity:0");
    assert_eq!(
        result,
        vec!["width", "100px", "height", "200px", "opacity", "0"]
    );
}

#[test]
fn should_allow_empty_values() {
    let result = parse_style("width:;height:   ;");
    assert_eq!(result, vec!["width", "", "height", ""]);
}

#[test]
fn should_trim_values_and_properties() {
    let result = parse_style("width :333px ; height:666px    ; opacity: 0.5;");
    assert_eq!(
        result,
        vec!["width", "333px", "height", "666px", "opacity", "0.5"]
    );
}

#[test]
fn should_not_mess_up_with_quoted_strings_that_contain_colon_or_semicolon_values() {
    let result = parse_style(r#"content: "foo; man: guy"; width: 100px"#);
    assert_eq!(result, vec!["content", r#""foo; man: guy""#, "width", "100px"]);
}

#[test]
fn should_not_mess_up_with_quoted_strings_that_contain_inner_quote_values() {
    let quote_str = r#""one 'two' three "four" five""#;
    let result = parse_style(&format!("content: {quote_str}; width: 123px"));
    assert_eq!(result, vec!["content", quote_str, "width", "123px"]);
}

#[test]
fn should_respect_parenthesis_that_are_placed_within_a_style() {
    let result = parse_style(r#"background-image: url("foo.jpg")"#);
    assert_eq!(result, vec!["background-image", r#"url("foo.jpg")"#]);
}

#[test]
fn should_respect_multi_level_parenthesis_that_contain_special_characters() {
    let result = parse_style("color: rgba(calc(50 * 4), var(--cool), :5;); height: 100px;");
    assert_eq!(
        result,
        vec!["color", "rgba(calc(50 * 4), var(--cool), :5;)", "height", "100px"]
    );
}

#[test]
fn should_hyphenate_style_properties_from_camel_case() {
    let result = parse_style("borderWidth: 200px");
    assert_eq!(result, vec!["border-width", "200px"]);
}

// describe('should not remove quotes')
#[test]
fn should_not_remove_quotes_from_string_data_types() {
    let result = parse_style(r#"content: "foo""#);
    assert_eq!(result, vec!["content", r#""foo""#]);
}

#[test]
fn should_not_remove_quotes_that_changes_the_value_context_from_invalid_to_valid() {
    let result = parse_style(r#"width: "1px""#);
    assert_eq!(result, vec!["width", r#""1px""#]);
}

// describe('camelCasing => hyphenation')
#[test]
fn should_convert_a_camel_cased_value_to_a_hyphenated_value() {
    assert_eq!(hyphenate("fooBar"), "foo-bar");
    assert_eq!(hyphenate("fooBarMan"), "foo-bar-man");
    assert_eq!(hyphenate("-fooBar-man"), "-foo-bar-man");
}

#[test]
fn should_make_everything_lowercase() {
    assert_eq!(hyphenate("-WebkitAnimation"), "-webkit-animation");
}
