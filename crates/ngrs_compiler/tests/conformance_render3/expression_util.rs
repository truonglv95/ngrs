//! 1:1 port of `@angular/compiler/test/render3/util/expression.ts`.

use ngrs_compiler::expression_parser::{
    AST, ASTWithSource, AbsoluteSourceSpan, ArrowFunction, Binary, BindingPipe, Call, Chain,
    Conditional, ImplicitReceiver, Interpolation, KeyedRead, LiteralArray, LiteralMap,
    LiteralPrimitive, NonNullAssert, ParenthesizedExpression, PrefixNot, PropertyRead,
    RecursiveAstVisitor, RegularExpressionLiteral, SafeCall, SafeKeyedRead, SafePropertyRead,
    SpreadElement, TaggedTemplateLiteral, TemplateLiteral, TemplateLiteralElement,
    TypeofExpression, VoidExpression, walk_ast,
};
use ngrs_compiler::render3::r3_ast as t;

use super::util::unparse;

pub type HumanizedExpressionSource = (String, AbsoluteSourceSpan);

#[derive(Default)]
struct ExpressionSourceHumanizer {
    result: Vec<HumanizedExpressionSource>,
}

impl ExpressionSourceHumanizer {
    fn record_ast(&mut self, ast: &AST) {
        self.result.push((unparse(ast), ast.source_span()));
    }

    fn record_ast_with_source(&mut self, ast: &ASTWithSource) {
        self.result
            .push((unparse(&ast.ast), ast.source_span));
        self.visit_all(std::slice::from_ref(&ast.ast));
    }
}

impl RecursiveAstVisitor for ExpressionSourceHumanizer {
    fn visit_binary(&mut self, ast: &Binary) {
        let node = AST::Binary(ast.clone());
        self.record_ast(&node);
        walk_ast(self, &node);
    }

    fn visit_chain(&mut self, ast: &Chain) {
        let node = AST::Chain(ast.clone());
        self.record_ast(&node);
        walk_ast(self, &node);
    }

    fn visit_conditional(&mut self, ast: &Conditional) {
        let node = AST::Conditional(ast.clone());
        self.record_ast(&node);
        walk_ast(self, &node);
    }

    fn visit_implicit_receiver(&mut self, ast: &ImplicitReceiver) {
        let node = AST::ImplicitReceiver(ast.clone());
        self.record_ast(&node);
        walk_ast(self, &node);
    }

    fn visit_interpolation(&mut self, ast: &Interpolation) {
        let node = AST::Interpolation(ast.clone());
        self.record_ast(&node);
        walk_ast(self, &node);
    }

    fn visit_keyed_read(&mut self, ast: &KeyedRead) {
        let node = AST::KeyedRead(ast.clone());
        self.record_ast(&node);
        walk_ast(self, &node);
    }

    fn visit_literal_primitive(&mut self, ast: &LiteralPrimitive) {
        let node = AST::LiteralPrimitive(ast.clone());
        self.record_ast(&node);
        walk_ast(self, &node);
    }

    fn visit_literal_array(&mut self, ast: &LiteralArray) {
        let node = AST::LiteralArray(ast.clone());
        self.record_ast(&node);
        walk_ast(self, &node);
    }

    fn visit_literal_map(&mut self, ast: &LiteralMap) {
        let node = AST::LiteralMap(ast.clone());
        self.record_ast(&node);
        walk_ast(self, &node);
    }

    fn visit_non_null_assert(&mut self, ast: &NonNullAssert) {
        let node = AST::NonNullAssert(ast.clone());
        self.record_ast(&node);
        walk_ast(self, &node);
    }

    fn visit_pipe(&mut self, ast: &BindingPipe) {
        let node = AST::BindingPipe(ast.clone());
        self.record_ast(&node);
        walk_ast(self, &node);
    }

    fn visit_prefix_not(&mut self, ast: &PrefixNot) {
        let node = AST::PrefixNot(ast.clone());
        self.record_ast(&node);
        walk_ast(self, &node);
    }

    fn visit_typeof_expression(&mut self, ast: &TypeofExpression) {
        let node = AST::TypeofExpression(ast.clone());
        self.record_ast(&node);
        walk_ast(self, &node);
    }

    fn visit_void_expression(&mut self, ast: &VoidExpression) {
        let node = AST::VoidExpression(ast.clone());
        self.record_ast(&node);
        walk_ast(self, &node);
    }

    fn visit_property_read(&mut self, ast: &PropertyRead) {
        let node = AST::PropertyRead(ast.clone());
        self.record_ast(&node);
        walk_ast(self, &node);
    }

    fn visit_safe_property_read(&mut self, ast: &SafePropertyRead) {
        let node = AST::SafePropertyRead(ast.clone());
        self.record_ast(&node);
        walk_ast(self, &node);
    }

    fn visit_safe_keyed_read(&mut self, ast: &SafeKeyedRead) {
        let node = AST::SafeKeyedRead(ast.clone());
        self.record_ast(&node);
        walk_ast(self, &node);
    }

    fn visit_call(&mut self, ast: &Call) {
        let node = AST::Call(ast.clone());
        self.record_ast(&node);
        walk_ast(self, &node);
    }

    fn visit_safe_call(&mut self, ast: &SafeCall) {
        let node = AST::SafeCall(ast.clone());
        self.record_ast(&node);
        walk_ast(self, &node);
    }

    fn visit_template_literal(&mut self, ast: &TemplateLiteral) {
        let node = AST::TemplateLiteral(ast.clone());
        self.record_ast(&node);
        walk_ast(self, &node);
    }

    fn visit_template_literal_element(&mut self, ast: &TemplateLiteralElement) {
        let node = AST::TemplateLiteralElement(ast.clone());
        self.record_ast(&node);
        walk_ast(self, &node);
    }

    fn visit_tagged_template_literal(&mut self, ast: &TaggedTemplateLiteral) {
        let node = AST::TaggedTemplateLiteral(ast.clone());
        self.record_ast(&node);
        walk_ast(self, &node);
    }

    fn visit_parenthesized_expression(&mut self, ast: &ParenthesizedExpression) {
        let node = AST::ParenthesizedExpression(ast.clone());
        self.record_ast(&node);
        walk_ast(self, &node);
    }

    fn visit_regular_expression_literal(&mut self, ast: &RegularExpressionLiteral) {
        let node = AST::RegularExpressionLiteral(ast.clone());
        self.record_ast(&node);
        walk_ast(self, &node);
    }

    fn visit_spread_element(&mut self, ast: &SpreadElement) {
        let node = AST::SpreadElement(ast.clone());
        self.record_ast(&node);
        walk_ast(self, &node);
    }

    fn visit_arrow_function(&mut self, ast: &ArrowFunction) {
        let node = AST::ArrowFunction(ast.clone());
        self.record_ast(&node);
        walk_ast(self, &node);
    }
}

impl t::Visitor for ExpressionSourceHumanizer {
    type Result = ();

    fn visit_template(&mut self, ast: &t::Template) {
        t::visit_all(self, &ast.children);
        for attr in &ast.template_attrs {
            attr.visit(self);
        }
    }

    fn visit_element(&mut self, ast: &t::Element) {
        t::visit_all(self, &ast.children);
        for input in &ast.inputs {
            input.visit(self);
        }
        for output in &ast.outputs {
            output.visit(self);
        }
    }

    fn visit_reference(&mut self, _ast: &t::Reference) {}
    fn visit_variable(&mut self, _ast: &t::Variable) {}
    fn visit_text_attribute(&mut self, _ast: &t::TextAttribute) {}

    fn visit_bound_attribute(&mut self, ast: &t::BoundAttribute) {
        self.record_ast_with_source(&ast.value);
    }

    fn visit_bound_event(&mut self, ast: &t::BoundEvent) {
        self.record_ast_with_source(&ast.handler);
    }

    fn visit_bound_text(&mut self, ast: &t::BoundText) {
        self.record_ast_with_source(&ast.value);
    }

    fn visit_content(&mut self, ast: &t::Content) {
        t::visit_all(self, &ast.children);
    }

    fn visit_text(&mut self, _ast: &t::Text) {}
    fn visit_unknown_block(&mut self, _block: &t::UnknownBlock) {}

    fn visit_icu(&mut self, ast: &t::Icu) {
        for var in ast.vars.values() {
            var.visit(self);
        }
        for ph in ast.placeholders.values() {
            ph.visit(self);
        }
    }

    fn visit_deferred_block(&mut self, deferred: &t::DeferredBlock) {
        deferred.visit_all(self);
    }

    fn visit_deferred_trigger(&mut self, trigger: &t::DeferredTrigger) {
        match trigger {
            t::DeferredTrigger::Bound(bound) => {
                self.result
                    .push((unparse(&bound.value.ast), bound.value.source_span));
            }
            t::DeferredTrigger::Viewport(vp) => {
                if let Some(opts) = &vp.options {
                    let node = AST::LiteralMap(opts.clone());
                    self.record_ast(&node);
                }
            }
            _ => {}
        }
    }

    fn visit_deferred_block_placeholder(&mut self, block: &t::DeferredBlockPlaceholder) {
        t::visit_all(self, &block.children);
    }

    fn visit_deferred_block_error(&mut self, block: &t::DeferredBlockError) {
        t::visit_all(self, &block.children);
    }

    fn visit_deferred_block_loading(&mut self, block: &t::DeferredBlockLoading) {
        t::visit_all(self, &block.children);
    }

    fn visit_switch_block(&mut self, block: &t::SwitchBlock) {
        self.record_ast_with_source(&block.expression);
        for g in &block.groups {
            g.visit(self);
        }
    }

    fn visit_switch_block_case(&mut self, block: &t::SwitchBlockCase) {
        if let Some(expr) = &block.expression {
            self.record_ast_with_source(expr);
        }
    }

    fn visit_switch_block_case_group(&mut self, block: &t::SwitchBlockCaseGroup) {
        for c in &block.cases {
            c.visit(self);
        }
        t::visit_all(self, &block.children);
    }

    fn visit_switch_exhaustive_check(&mut self, _block: &t::SwitchExhaustiveCheck) {}

    fn visit_for_loop_block(&mut self, block: &t::ForLoopBlock) {
        block.item.visit(self);
        for v in &block.context_variables {
            v.visit(self);
        }
        self.record_ast_with_source(&block.expression);
        t::visit_all(self, &block.children);
        if let Some(empty) = &block.empty {
            empty.visit(self);
        }
    }

    fn visit_for_loop_block_empty(&mut self, block: &t::ForLoopBlockEmpty) {
        t::visit_all(self, &block.children);
    }

    fn visit_if_block(&mut self, block: &t::IfBlock) {
        for b in &block.branches {
            b.visit(self);
        }
    }

    fn visit_if_block_branch(&mut self, block: &t::IfBlockBranch) {
        if let Some(expr) = &block.expression {
            self.record_ast_with_source(expr);
        }
        if let Some(alias) = &block.expression_alias {
            alias.visit(self);
        }
        t::visit_all(self, &block.children);
    }

    fn visit_boundary_block(&mut self, block: &t::BoundaryBlock) {
        t::visit_all(self, &block.children);
        for err in &block.error_blocks {
            err.visit(self);
        }
    }

    fn visit_boundary_error_block(&mut self, block: &t::BoundaryErrorBlock) {
        if let Some(expr) = &block.expression {
            self.visit(expr);
        }
        t::visit_all(self, &block.children);
    }

    fn visit_let_declaration(&mut self, decl: &t::LetDeclaration) {
        self.record_ast_with_source(&decl.value);
    }

    fn visit_content_block(&mut self, block: &t::ContentBlock) {
        t::visit_all(self, &block.children);
    }
}

pub fn humanize_expression_source(template_asts: &[t::Node]) -> Vec<HumanizedExpressionSource> {
    let mut humanizer = ExpressionSourceHumanizer::default();
    t::visit_all(&mut humanizer, template_asts);
    humanizer.result
}
