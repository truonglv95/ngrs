//! 1:1 port of `@angular/compiler/test/expression_parser/ast_spec.ts`

use ngrs_compiler::expression_parser::{
    AST, Lexer, Parser, RecursiveAstVisitor, walk_ast_dispatch,
};

use super::utils::get_fake_span;

struct Visitor {
    path: Vec<AST>,
}

impl RecursiveAstVisitor for Visitor {
    fn visit(&mut self, node: &AST) {
        self.path.push(node.clone());
        walk_ast_dispatch(self, node);
    }
}

mod recursive_ast_visitor {
    use super::*;

    #[test]
    fn should_visit_every_node() {
        let parser = Parser::new(Lexer::new());
        let ast = parser.parse_binding("x.y()", &get_fake_span(), 0 /* absoluteOffset */);
        let mut visitor = Visitor { path: Vec::new() };
        visitor.visit(&ast.ast);
        // If the visitor method of RecursiveAstVisitor is implemented correctly,
        // then we should have collected the full path from root to leaf.
        assert_eq!(visitor.path.len(), 4);
        let call = match &visitor.path[0] {
            AST::Call(c) => c,
            other => panic!("expect {other:?} to be Call"),
        };
        let y_read = match &visitor.path[1] {
            AST::PropertyRead(p) => p,
            other => panic!("expect {other:?} to be PropertyRead"),
        };
        let x_read = match &visitor.path[2] {
            AST::PropertyRead(p) => p,
            other => panic!("expect {other:?} to be PropertyRead"),
        };
        match &visitor.path[3] {
            AST::ImplicitReceiver(_) => {}
            other => panic!("expect {other:?} to be ImplicitReceiver"),
        }
        assert_eq!(x_read.name, "x");
        assert_eq!(y_read.name, "y");
        assert_eq!(call.args, Vec::new());
    }
}
