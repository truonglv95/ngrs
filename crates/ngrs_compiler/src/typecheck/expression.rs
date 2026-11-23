//! Port of `@angular/compiler/src/typecheck/expression.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/expression.ts`

use crate::expression_parser::ast::{
    AST, ArrowFunction, AstVisitor, Binary, BindingPipe, Call, Chain, Conditional, EmptyExpr,
    ImplicitReceiver, Interpolation, KeyedRead, LiteralArray, LiteralMap, LiteralMapKey,
    LiteralPrimitive, LiteralPrimitiveValue, NonNullAssert, ParenthesizedExpression, PrefixNot,
    PropertyRead, RegularExpressionLiteral, SafeCall, SafeKeyedRead, SafePropertyRead,
    SpreadElement, TaggedTemplateLiteral, TemplateLiteral, TemplateLiteralElement, ThisReceiver,
    TypeofExpression, Unary, VoidExpression, format_js_number,
};

use crate::typecheck::api::TypeCheckingConfig;
use crate::typecheck::ops::codegen::TcbExpr;

/// Converts an Angular [`AST`] (or [`ASTWithSource`](crate::expression_parser::ast::ASTWithSource))
/// directly to a [`TcbExpr`], consulting `maybe_resolve` before visiting each node.
pub fn ast_to_tcb_expr<F>(
    ast: impl AsRef<AST>,
    mut maybe_resolve: F,
    config: &TypeCheckingConfig,
) -> TcbExpr
where
    F: FnMut(&AST) -> Option<TcbExpr>,
{
    let mut translator = TcbExprTranslator {
        maybe_resolve: &mut maybe_resolve,
        config,
    };
    translator.translate(ast.as_ref())
}

struct TcbExprTranslator<'a> {
    maybe_resolve: &'a mut dyn FnMut(&AST) -> Option<TcbExpr>,
    config: &'a TypeCheckingConfig,
}

impl TcbExprTranslator<'_> {
    fn translate(&mut self, ast: &AST) -> TcbExpr {
        if let Some(resolved) = (self.maybe_resolve)(ast) {
            return resolved;
        }
        ast.visit(self)
    }

    fn convert_to_safe_call(
        &self,
        is_ve_any: bool,
        expr_node: &TcbExpr,
        arg_nodes: &[TcbExpr],
    ) -> TcbExpr {
        let expr = expr_node.print();
        let args = arg_nodes
            .iter()
            .map(TcbExpr::print)
            .collect::<Vec<_>>()
            .join(", ");

        if self.config.strict_safe_navigation_types {
            return TcbExpr::new(format!("{expr}?.({args})"));
        }

        if is_ve_any {
            return TcbExpr::new(format!("({expr} as any)({args})"));
        }

        TcbExpr::new(format!("({expr}!({args}) as any)"))
    }

    fn escape_template_literal(value: &str) -> String {
        value
            .replace('\\', "\\\\")
            .replace('`', "\\`")
            .replace("${", "$\\{")
    }

    fn is_strict_safe_navigation_chain(&self, ast: &AST) -> bool {
        if !self.config.strict_safe_navigation_types {
            return false;
        }
        let mut current = Some(ast);
        while let Some(node) = current {
            match node {
                AST::SafePropertyRead(_) | AST::SafeKeyedRead(_) | AST::SafeCall(_) => return true,
                AST::PropertyRead(pr) => current = Some(&pr.receiver),
                AST::KeyedRead(kr) => current = Some(&kr.receiver),
                AST::Call(c) => current = Some(&c.receiver),
                AST::NonNullAssert(nna) => current = Some(&nna.expression),
                _ => break,
            }
        }
        false
    }
}

impl AstVisitor for TcbExprTranslator<'_> {
    type Result = TcbExpr;

    fn visit_unary(&mut self, ast: &Unary) -> TcbExpr {
        let expr = self.translate(&ast.expr).print();
        let source = if ast.is_prefix {
            format!("{}{expr}", ast.operator)
        } else {
            format!("{expr}{}", ast.operator)
        };
        let mut node = TcbExpr::new(source);
        node.wrap_for_type_checker()
            .add_parse_span_info(ast.source_span);
        node
    }

    fn visit_binary(&mut self, ast: &Binary) -> TcbExpr {
        let mut lhs = self.translate(&ast.left);
        let mut rhs = self.translate(&ast.right);
        lhs.wrap_for_type_checker();
        rhs.wrap_for_type_checker();
        let expression = format!("{} {} {}", lhs.print(), ast.operation, rhs.print());
        let wrapped = if ast.operation == "??" || ast.operation == "**" {
            format!("({expression})")
        } else {
            expression
        };
        TcbExpr::new(wrapped).with_parse_span_info(ast.source_span)
    }

    fn visit_chain(&mut self, ast: &Chain) -> TcbExpr {
        let elements = ast
            .expressions
            .iter()
            .map(|expr| self.translate(expr).print())
            .collect::<Vec<_>>();
        let mut node = TcbExpr::new(elements.join(", "));
        node.wrap_for_type_checker();
        node.add_parse_span_info(ast.source_span);
        node
    }

    fn visit_conditional(&mut self, ast: &Conditional) -> TcbExpr {
        let cond_expr = self.translate(&ast.condition);
        let true_expr = self.translate(&ast.true_exp);
        let false_expr = self.translate(&ast.false_exp).wrapped_for_type_checker();
        TcbExpr::new(format!(
            "({} ? {} : {})",
            cond_expr.print(),
            true_expr.print(),
            false_expr.print()
        ))
        .with_parse_span_info(ast.source_span)
    }

    fn visit_implicit_receiver(&mut self, _ast: &ImplicitReceiver) -> TcbExpr {
        panic!("Method not implemented: ImplicitReceiver must be resolved by maybe_resolve.")
    }

    fn visit_this_receiver(&mut self, _ast: &ThisReceiver) -> TcbExpr {
        panic!("Method not implemented: ThisReceiver must be resolved by maybe_resolve.")
    }

    fn visit_regular_expression_literal(&mut self, ast: &RegularExpressionLiteral) -> TcbExpr {
        let flags = ast.flags.as_deref().unwrap_or("");
        let mut node = TcbExpr::new(format!("/{}/{flags}", ast.body));
        node.wrap_for_type_checker();
        node
    }

    fn visit_interpolation(&mut self, ast: &Interpolation) -> TcbExpr {
        let exprs = ast
            .expressions
            .iter()
            .map(|e| {
                let mut node = self.translate(e);
                node.wrap_for_type_checker();
                node.print()
            })
            .collect::<Vec<_>>();
        TcbExpr::new(format!("\"\" + {}", exprs.join(" + ")))
    }

    fn visit_keyed_read(&mut self, ast: &KeyedRead) -> TcbExpr {
        let mut receiver = self.translate(&ast.receiver);
        if !self.is_strict_safe_navigation_chain(&ast.receiver) {
            receiver.wrap_for_type_checker();
        }
        let key = self.translate(&ast.key);
        TcbExpr::new(format!("{}[{}]", receiver.print(), key.print()))
            .with_parse_span_info(ast.source_span)
    }

    fn visit_literal_array(&mut self, ast: &LiteralArray) -> TcbExpr {
        let elements = ast
            .expressions
            .iter()
            .map(|expr| self.translate(expr).print())
            .collect::<Vec<_>>();
        let mut literal = format!("[{}]", elements.join(", "));
        if !self.config.strict_literal_types {
            literal = format!("({literal} as any)");
        }
        TcbExpr::new(literal).with_parse_span_info(ast.source_span)
    }

    fn visit_literal_map(&mut self, ast: &LiteralMap) -> TcbExpr {
        let properties = ast
            .keys
            .iter()
            .enumerate()
            .map(|(idx, key)| {
                let value = self.translate(&ast.values[idx]);
                match key {
                    LiteralMapKey::Property(prop) => {
                        let key_node = TcbExpr::new(TcbExpr::quote_and_escape(&prop.key))
                            .with_parse_span_info(prop.source_span);
                        format!("{}: {}", key_node.print(), value.print())
                    }
                    LiteralMapKey::Spread(_) => format!("...{}", value.print()),
                }
            })
            .collect::<Vec<_>>();

        let mut literal = format!("{{ {} }}", properties.join(", "));
        if !self.config.strict_literal_types {
            literal = format!("{literal} as any");
        }
        let mut expression = TcbExpr::new(literal).with_parse_span_info(ast.source_span);
        expression.wrap_for_type_checker();
        expression
    }

    fn visit_literal_primitive(&mut self, ast: &LiteralPrimitive) -> TcbExpr {
        let src = match &ast.value {
            LiteralPrimitiveValue::Undefined => "undefined".to_string(),
            LiteralPrimitiveValue::Null => "null".to_string(),
            LiteralPrimitiveValue::String(s) => TcbExpr::quote_and_escape(s),
            LiteralPrimitiveValue::Number(n) => format_js_number(*n),
            LiteralPrimitiveValue::Boolean(b) => b.to_string(),
        };
        TcbExpr::new(src).with_parse_span_info(ast.source_span)
    }

    fn visit_non_null_assert(&mut self, ast: &NonNullAssert) -> TcbExpr {
        let expr = self.translate(&ast.expression).wrapped_for_type_checker();
        TcbExpr::new(format!("{}!", expr.print())).with_parse_span_info(ast.source_span)
    }

    fn visit_pipe(&mut self, _ast: &BindingPipe) -> TcbExpr {
        panic!("Method not implemented: BindingPipe must be resolved by maybe_resolve.")
    }

    fn visit_prefix_not(&mut self, ast: &PrefixNot) -> TcbExpr {
        let expression = self.translate(&ast.expression).wrapped_for_type_checker();
        TcbExpr::new(format!("!{}", expression.print())).with_parse_span_info(ast.source_span)
    }

    fn visit_typeof_expression(&mut self, ast: &TypeofExpression) -> TcbExpr {
        let expression = self.translate(&ast.expression).wrapped_for_type_checker();
        TcbExpr::new(format!("typeof {}", expression.print()))
            .with_parse_span_info(ast.source_span)
    }

    fn visit_void_expression(&mut self, ast: &VoidExpression) -> TcbExpr {
        let expression = self.translate(&ast.expression).wrapped_for_type_checker();
        TcbExpr::new(format!("void {}", expression.print())).with_parse_span_info(ast.source_span)
    }

    fn visit_property_read(&mut self, ast: &PropertyRead) -> TcbExpr {
        let mut receiver = self.translate(&ast.receiver);
        let is_safe_chain = self.is_strict_safe_navigation_chain(&ast.receiver);
        if !is_safe_chain {
            receiver.wrap_for_type_checker();
        }

        let mut node = TcbExpr::new(format!("{}.{}", receiver.print(), ast.name))
            .with_parse_span_info(ast.name_span);

        let mut result = if is_safe_chain {
            TcbExpr::new(node.print())
        } else {
            node.wrap_for_type_checker();
            node
        };
        result.add_parse_span_info(ast.source_span);
        result
    }

    fn visit_safe_property_read(&mut self, ast: &SafePropertyRead) -> TcbExpr {
        let receiver = self.translate(&ast.receiver).wrapped_for_type_checker();
        let name = TcbExpr::new(&ast.name).with_parse_span_info(ast.name_span);

        let node = if self.config.strict_safe_navigation_types {
            TcbExpr::new(format!("{}?.{}", receiver.print(), name.print()))
        } else if ve_will_infer_any_for_receiver(&ast.receiver) {
            TcbExpr::new(format!("({} as any).{}", receiver.print(), name.print()))
        } else {
            TcbExpr::new(format!("({}!.{} as any)", receiver.print(), name.print()))
        };
        node.with_parse_span_info(ast.source_span)
    }

    fn visit_safe_keyed_read(&mut self, ast: &SafeKeyedRead) -> TcbExpr {
        let receiver = self.translate(&ast.receiver).wrapped_for_type_checker();
        let key = self.translate(&ast.key);

        let node = if self.config.strict_safe_navigation_types {
            TcbExpr::new(format!("{}?.[{}]", receiver.print(), key.print()))
        } else if ve_will_infer_any_for_receiver(&ast.receiver) {
            TcbExpr::new(format!("({} as any)[{}]", receiver.print(), key.print()))
        } else {
            let element_access = TcbExpr::new(format!("{}![{}]", receiver.print(), key.print()))
                .with_parse_span_info(ast.source_span);
            TcbExpr::new(format!("({} as any)", element_access.print()))
        };
        node.with_parse_span_info(ast.source_span)
    }

    fn visit_call(&mut self, ast: &Call) -> TcbExpr {
        let args = ast
            .args
            .iter()
            .map(|expr| self.translate(expr))
            .collect::<Vec<_>>();

        let expr = if let AST::PropertyRead(pr) = ast.receiver.as_ref() {
            if let Some(resolved) = (self.maybe_resolve)(&ast.receiver) {
                resolved
            } else {
                let mut property_receiver = self.translate(&pr.receiver);
                if !self.is_strict_safe_navigation_chain(&pr.receiver) {
                    property_receiver.wrap_for_type_checker();
                }
                TcbExpr::new(format!("{}.{}", property_receiver.print(), pr.name))
                    .with_parse_span_info(pr.name_span)
            }
        } else {
            self.translate(&ast.receiver)
        };

        let node = if matches!(
            ast.receiver.as_ref(),
            AST::SafePropertyRead(_) | AST::SafeKeyedRead(_)
        ) {
            // Matches `ast instanceof Call ? ast.visit(visitor) : ast.receiver.visit(visitor)`
            // where `VeSafeLhsInferenceBugDetector.visitCall()` always returns `true`.
            self.convert_to_safe_call(true, &expr, &args)
        } else {
            let args_str = args
                .iter()
                .map(TcbExpr::print)
                .collect::<Vec<_>>()
                .join(", ");
            TcbExpr::new(format!("{}({args_str})", expr.print()))
        };

        node.with_parse_span_info(ast.source_span)
    }

    fn visit_safe_call(&mut self, ast: &SafeCall) -> TcbExpr {
        let args = ast
            .args
            .iter()
            .map(|expr| self.translate(expr))
            .collect::<Vec<_>>();
        let expr = self.translate(&ast.receiver).wrapped_for_type_checker();
        let is_ve_any = ve_will_infer_any_for_receiver(&ast.receiver);
        self.convert_to_safe_call(is_ve_any, &expr, &args)
            .with_parse_span_info(ast.source_span)
    }

    fn visit_template_literal(&mut self, ast: &TemplateLiteral) -> TcbExpr {
        let length = ast.elements.len();
        let head = &ast.elements[0];
        let result = if length == 1 {
            format!("`{}`", Self::escape_template_literal(&head.text))
        } else {
            let mut parts = vec![format!("`{}", Self::escape_template_literal(&head.text))];
            let tail_index = length - 1;
            for i in 1..tail_index {
                let expr = self.translate(&ast.expressions[i - 1]);
                parts.push(format!(
                    "${{{}}}{}",
                    expr.print(),
                    Self::escape_template_literal(&ast.elements[i].text)
                ));
            }
            let resolved_expr = self.translate(&ast.expressions[tail_index - 1]);
            parts.push(format!(
                "${{{}}}{}`",
                resolved_expr.print(),
                Self::escape_template_literal(&ast.elements[tail_index].text)
            ));
            parts.concat()
        };
        TcbExpr::new(result)
    }

    fn visit_template_literal_element(&mut self, _ast: &TemplateLiteralElement) -> TcbExpr {
        panic!("Method not implemented")
    }

    fn visit_tagged_template_literal(&mut self, ast: &TaggedTemplateLiteral) -> TcbExpr {
        let tag = self.translate(&ast.tag);
        let template = self.visit_template_literal(&ast.template);
        TcbExpr::new(format!("{}{}", tag.print(), template.print()))
    }

    fn visit_parenthesized_expression(&mut self, ast: &ParenthesizedExpression) -> TcbExpr {
        let expr = self.translate(&ast.expression);
        TcbExpr::new(format!("({})", expr.print()))
    }

    fn visit_spread_element(&mut self, ast: &SpreadElement) -> TcbExpr {
        let mut expression = self.translate(&ast.expression);
        expression.wrap_for_type_checker();
        TcbExpr::new(format!("...{}", expression.print())).with_parse_span_info(ast.source_span)
    }

    fn visit_empty_expr(&mut self, ast: &EmptyExpr) -> TcbExpr {
        TcbExpr::new("undefined").with_parse_span_info(ast.source_span)
    }

    fn visit_arrow_function(&mut self, ast: &ArrowFunction) -> TcbExpr {
        let params = ast
            .parameters
            .iter()
            .map(|param| {
                TcbExpr::new(&param.name)
                    .with_parse_span_info(param.source_span)
                    .print()
            })
            .collect::<Vec<_>>()
            .join(", ");

        let config = self.config;
        let outer_resolve = &mut *self.maybe_resolve;
        let body = ast_to_tcb_expr(
            &*ast.body,
            |inner_ast| {
                if let AST::PropertyRead(pr) = inner_ast
                    && matches!(pr.receiver.as_ref(), AST::ImplicitReceiver(_))
                    && ast.parameters.iter().any(|arg| arg.name == pr.name)
                {
                    return Some(TcbExpr::new(&pr.name).with_parse_span_info(pr.source_span));
                }
                outer_resolve(inner_ast)
            },
            config,
        );

        let params_str = if ast.parameters.len() == 1 {
            params
        } else {
            format!("({params})")
        };
        TcbExpr::new(format!("{params_str} => {}", body.print()))
    }
}

struct VeSafeLhsInferenceBugDetector;

fn ve_will_infer_any_for_receiver(receiver: &AST) -> bool {
    let mut detector = VeSafeLhsInferenceBugDetector;
    receiver.visit(&mut detector)
}

impl AstVisitor for VeSafeLhsInferenceBugDetector {
    type Result = bool;

    fn visit_unary(&mut self, ast: &Unary) -> bool {
        ast.expr.visit(self)
    }
    fn visit_binary(&mut self, ast: &Binary) -> bool {
        ast.left.visit(self) || ast.right.visit(self)
    }
    fn visit_chain(&mut self, _ast: &Chain) -> bool {
        false
    }
    fn visit_conditional(&mut self, ast: &Conditional) -> bool {
        ast.condition.visit(self) || ast.true_exp.visit(self) || ast.false_exp.visit(self)
    }
    fn visit_call(&mut self, _ast: &Call) -> bool {
        true
    }
    fn visit_safe_call(&mut self, _ast: &SafeCall) -> bool {
        false
    }
    fn visit_implicit_receiver(&mut self, _ast: &ImplicitReceiver) -> bool {
        false
    }
    fn visit_this_receiver(&mut self, _ast: &ThisReceiver) -> bool {
        false
    }
    fn visit_interpolation(&mut self, ast: &Interpolation) -> bool {
        ast.expressions.iter().any(|exp| exp.visit(self))
    }
    fn visit_keyed_read(&mut self, _ast: &KeyedRead) -> bool {
        false
    }
    fn visit_literal_array(&mut self, _ast: &LiteralArray) -> bool {
        true
    }
    fn visit_literal_map(&mut self, _ast: &LiteralMap) -> bool {
        true
    }
    fn visit_literal_primitive(&mut self, _ast: &LiteralPrimitive) -> bool {
        false
    }
    fn visit_pipe(&mut self, _ast: &BindingPipe) -> bool {
        true
    }
    fn visit_prefix_not(&mut self, ast: &PrefixNot) -> bool {
        ast.expression.visit(self)
    }
    fn visit_typeof_expression(&mut self, ast: &TypeofExpression) -> bool {
        ast.expression.visit(self)
    }
    fn visit_void_expression(&mut self, ast: &VoidExpression) -> bool {
        ast.expression.visit(self)
    }
    fn visit_non_null_assert(&mut self, ast: &NonNullAssert) -> bool {
        ast.expression.visit(self)
    }
    fn visit_property_read(&mut self, _ast: &PropertyRead) -> bool {
        false
    }
    fn visit_safe_property_read(&mut self, _ast: &SafePropertyRead) -> bool {
        false
    }
    fn visit_safe_keyed_read(&mut self, _ast: &SafeKeyedRead) -> bool {
        false
    }
    fn visit_template_literal(&mut self, _ast: &TemplateLiteral) -> bool {
        false
    }
    fn visit_template_literal_element(&mut self, _ast: &TemplateLiteralElement) -> bool {
        false
    }
    fn visit_tagged_template_literal(&mut self, _ast: &TaggedTemplateLiteral) -> bool {
        false
    }
    fn visit_parenthesized_expression(&mut self, ast: &ParenthesizedExpression) -> bool {
        ast.expression.visit(self)
    }
    fn visit_regular_expression_literal(&mut self, _ast: &RegularExpressionLiteral) -> bool {
        false
    }
    fn visit_spread_element(&mut self, ast: &SpreadElement) -> bool {
        ast.expression.visit(self)
    }
    fn visit_arrow_function(&mut self, _ast: &ArrowFunction) -> bool {
        false
    }
    fn visit_empty_expr(&mut self, _ast: &EmptyExpr) -> bool {
        false
    }
}
