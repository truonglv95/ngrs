//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/annotations/common/test/util_spec.ts`.

use ngrs_ngtsc::annotations::common::unwrap_expression;
use pretty_assertions::assert_eq;
use tsrs_ast::{Kind, NodeFactory};

#[test]
fn unwrap_expression_should_pass_through_an_object_literal_expression() {
    let f = NodeFactory::default();
    let obj = f.new_object_literal_expression(f.new_node_list(Vec::new()), false);
    assert_eq!(unwrap_expression(obj), obj);
}

#[test]
fn unwrap_expression_should_unwrap_an_object_literal_expression_in_parentheses() {
    let f = NodeFactory::default();
    let obj = f.new_object_literal_expression(f.new_node_list(Vec::new()), false);
    let wrapped = f.new_parenthesized_expression(obj);
    assert_eq!(unwrap_expression(wrapped), obj);
}

#[test]
fn unwrap_expression_should_unwrap_an_object_literal_expression_with_a_type_cast() {
    let f = NodeFactory::default();
    let obj = f.new_object_literal_expression(f.new_node_list(Vec::new()), false);
    let cast = f.new_as_expression(obj, f.new_keyword_type_node(Kind::AnyKeyword));
    assert_eq!(unwrap_expression(cast), obj);
}

#[test]
fn unwrap_expression_should_unwrap_an_object_literal_expression_with_a_type_cast_in_parentheses() {
    let f = NodeFactory::default();
    let obj = f.new_object_literal_expression(f.new_node_list(Vec::new()), false);
    let cast = f.new_as_expression(obj, f.new_keyword_type_node(Kind::AnyKeyword));
    let wrapped = f.new_parenthesized_expression(cast);
    assert_eq!(unwrap_expression(wrapped), obj);
}
