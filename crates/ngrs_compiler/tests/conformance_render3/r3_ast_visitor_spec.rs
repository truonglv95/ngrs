//! 1:1 port of `@angular/compiler/test/render3/r3_ast_visitor_spec.ts`.

use ngrs_compiler::render3::r3_ast::{self as t, RecursiveVisitor};

use super::util::parse_r3 as parse;

#[derive(Default)]
struct DefaultRecursiveVisitor {
    visited_elements: Vec<String>,
    visited_variables: Vec<String>,
}

impl RecursiveVisitor for DefaultRecursiveVisitor {
    fn visit_element(&mut self, element: &t::Element) {
        self.visited_elements.push(element.name.clone());
        t::walk_element(self, element);
    }

    fn visit_variable(&mut self, variable: &t::Variable) {
        self.visited_variables.push(variable.name.clone());
    }
}

#[test]
fn should_not_mutate_if_block_branch_children_when_visiting() {
    let template = "@if (val; as alias) { <div></div> }";
    let result = parse(template);

    let t::Node::IfBlock(if_block) = &result.nodes[0] else {
        panic!("expected IfBlock");
    };
    let branch = &if_block.branches[0];

    // Verify initial state: children should contain only the Element (<div></div>)
    assert_eq!(branch.children.len(), 1);
    let t::Node::Element(element) = &branch.children[0] else {
        panic!("expected Element");
    };
    assert_eq!(element.name, "div");

    // Alias should exist
    let alias = branch
        .expression_alias
        .as_ref()
        .expect("expected expressionAlias");
    assert_eq!(alias.name, "alias");

    let mut visitor = DefaultRecursiveVisitor::default();
    visitor.visit_if_block_branch(branch);

    // Verify both the child element and the alias variable were visited, and branch.children
    // still contains only the Element (and not the alias variable).
    assert_eq!(visitor.visited_elements, vec!["div"]);
    assert_eq!(visitor.visited_variables, vec!["alias"]);
    assert_eq!(branch.children.len(), 1);
    assert_eq!(branch.children[0], t::Node::Element(element.clone()));
    assert!(!branch.children.contains(&t::Node::Variable(alias.clone())));
}
