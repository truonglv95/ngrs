//! Port of `@angular/compiler/src/expression_parser/serializer.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/expression_parser/serializer.ts`

use crate::expression_parser::ast::{
    AST, ASTWithSource, ArrowFunction, AstVisitor, Binary, BindingPipe, Call, Chain, Conditional,
    EmptyExpr, ImplicitReceiver, Interpolation, KeyedRead, LiteralArray, LiteralMap, LiteralMapKey,
    LiteralPrimitive, LiteralPrimitiveValue, NonNullAssert, ParenthesizedExpression, PrefixNot,
    PropertyRead, RegularExpressionLiteral, SafeCall, SafeKeyedRead, SafePropertyRead,
    SpreadElement, TaggedTemplateLiteral, TemplateLiteral, TemplateLiteralElement, ThisReceiver,
    TypeofExpression, Unary, VoidExpression, format_js_number,
};

/// Serializes the given [`AST`] (or [`ASTWithSource`]) into a normalized string format.
pub fn serialize<T: AsRef<AST> + ?Sized>(expression: &T) -> String {
    let mut visitor = SerializeExpressionVisitor;
    expression.as_ref().visit(&mut visitor)
}

struct SerializeExpressionVisitor;

impl AstVisitor for SerializeExpressionVisitor {
    type Result = String;

    fn visit_empty_expr(&mut self, _ast: &EmptyExpr) -> String {
        String::new()
    }

    fn visit_unary(&mut self, ast: &Unary) -> String {
        let inner = ast.expr.visit(self);
        if ast.is_prefix {
            let op_first = ast.operator.chars().next().unwrap_or_default();
            let space = if inner.starts_with(op_first) { " " } else { "" };
            format!("{}{}{}", ast.operator, space, inner)
        } else {
            format!("{}{}", inner, ast.operator)
        }
    }

    fn visit_binary(&mut self, ast: &Binary) -> String {
        format!(
            "{} {} {}",
            ast.left.visit(self),
            ast.operation,
            ast.right.visit(self)
        )
    }

    fn visit_chain(&mut self, ast: &Chain) -> String {
        ast.expressions
            .iter()
            .map(|e| e.visit(self))
            .collect::<Vec<_>>()
            .join("; ")
    }

    fn visit_conditional(&mut self, ast: &Conditional) -> String {
        format!(
            "{} ? {} : {}",
            ast.condition.visit(self),
            ast.true_exp.visit(self),
            ast.false_exp.visit(self)
        )
    }

    fn visit_this_receiver(&mut self, _ast: &ThisReceiver) -> String {
        "this".to_string()
    }

    fn visit_implicit_receiver(&mut self, _ast: &ImplicitReceiver) -> String {
        String::new()
    }

    fn visit_interpolation(&mut self, ast: &Interpolation) -> String {
        let exprs: Vec<String> = ast.expressions.iter().map(|e| e.visit(self)).collect();
        interleave(&ast.strings, &exprs)
    }

    fn visit_keyed_read(&mut self, ast: &KeyedRead) -> String {
        format!("{}[{}]", ast.receiver.visit(self), ast.key.visit(self))
    }

    fn visit_literal_array(&mut self, ast: &LiteralArray) -> String {
        let items = ast
            .expressions
            .iter()
            .map(|e| e.visit(self))
            .collect::<Vec<_>>()
            .join(", ");
        format!("[{items}]")
    }

    fn visit_literal_map(&mut self, ast: &LiteralMap) -> String {
        assert_eq!(
            ast.keys.len(),
            ast.values.len(),
            "Array lengths must match"
        );
        let pairs = ast
            .keys
            .iter()
            .zip(ast.values.iter())
            .map(|(literal, value)| {
                let key_str = match literal {
                    LiteralMapKey::Spread(_) => "...".to_string(),
                    LiteralMapKey::Property(p) => {
                        if p.quoted {
                            format!("'{}'", p.key)
                        } else {
                            p.key.clone()
                        }
                    }
                };
                format!("{key_str}: {}", value.visit(self))
            })
            .collect::<Vec<_>>()
            .join(", ");
        format!("{{{pairs}}}")
    }

    fn visit_literal_primitive(&mut self, ast: &LiteralPrimitive) -> String {
        match &ast.value {
            LiteralPrimitiveValue::Null => "null".to_string(),
            LiteralPrimitiveValue::Undefined => "undefined".to_string(),
            LiteralPrimitiveValue::Number(n) => format_js_number(*n),
            LiteralPrimitiveValue::Boolean(b) => b.to_string(),
            LiteralPrimitiveValue::String(s) => format!("'{}'", s.replace('\'', "\\'")),
        }
    }

    fn visit_pipe(&mut self, ast: &BindingPipe) -> String {
        format!("{} | {}", ast.exp.visit(self), ast.name)
    }

    fn visit_prefix_not(&mut self, ast: &PrefixNot) -> String {
        format!("!{}", ast.expression.visit(self))
    }

    fn visit_non_null_assert(&mut self, ast: &NonNullAssert) -> String {
        format!("{}!", ast.expression.visit(self))
    }

    fn visit_property_read(&mut self, ast: &PropertyRead) -> String {
        if matches!(
            *ast.receiver,
            AST::ImplicitReceiver(_) | AST::ThisReceiver(_)
        ) {
            ast.name.clone()
        } else {
            format!("{}.{}", ast.receiver.visit(self), ast.name)
        }
    }

    fn visit_safe_property_read(&mut self, ast: &SafePropertyRead) -> String {
        format!("{}?.{}", ast.receiver.visit(self), ast.name)
    }

    fn visit_safe_keyed_read(&mut self, ast: &SafeKeyedRead) -> String {
        format!("{}?.[{}]", ast.receiver.visit(self), ast.key.visit(self))
    }

    fn visit_call(&mut self, ast: &Call) -> String {
        let args = ast
            .args
            .iter()
            .map(|e| e.visit(self))
            .collect::<Vec<_>>()
            .join(", ");
        format!("{}({args})", ast.receiver.visit(self))
    }

    fn visit_safe_call(&mut self, ast: &SafeCall) -> String {
        let args = ast
            .args
            .iter()
            .map(|e| e.visit(self))
            .collect::<Vec<_>>()
            .join(", ");
        format!("{}?.({args})", ast.receiver.visit(self))
    }

    fn visit_typeof_expression(&mut self, ast: &TypeofExpression) -> String {
        format!("typeof {}", ast.expression.visit(self))
    }

    fn visit_void_expression(&mut self, ast: &VoidExpression) -> String {
        format!("void {}", ast.expression.visit(self))
    }

    fn visit_regular_expression_literal(&mut self, ast: &RegularExpressionLiteral) -> String {
        format!("/{}/{}", ast.body, ast.flags.as_deref().unwrap_or(""))
    }

    fn visit_arrow_function(&mut self, ast: &ArrowFunction) -> String {
        let params = if ast.parameters.len() == 1 {
            ast.parameters[0].name.clone()
        } else {
            let joined = ast
                .parameters
                .iter()
                .map(|e| e.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            format!("({joined})")
        };
        format!("{params} => {}", ast.body.visit(self))
    }

    fn visit_ast_with_source(&mut self, ast: &ASTWithSource) -> String {
        ast.ast.visit(self)
    }

    fn visit_template_literal(&mut self, ast: &TemplateLiteral) -> String {
        let mut result = String::from("`");
        for (i, elem) in ast.elements.iter().enumerate() {
            result.push_str(&self.visit_template_literal_element(elem));
            if let Some(expr) = ast.expressions.get(i) {
                result.push_str("${");
                result.push_str(&expr.visit(self));
                result.push('}');
            }
        }
        result.push('`');
        result
    }

    fn visit_template_literal_element(&mut self, ast: &TemplateLiteralElement) -> String {
        ast.text.clone()
    }

    fn visit_tagged_template_literal(&mut self, ast: &TaggedTemplateLiteral) -> String {
        format!(
            "{}{}",
            ast.tag.visit(self),
            self.visit_template_literal(&ast.template)
        )
    }

    fn visit_spread_element(&mut self, ast: &SpreadElement) -> String {
        format!("...{}", ast.expression.visit(self))
    }

    fn visit_parenthesized_expression(&mut self, ast: &ParenthesizedExpression) -> String {
        format!("({})", ast.expression.visit(self))
    }
}

fn interleave(left: &[String], right: &[String]) -> String {
    let mut result = String::new();
    let max_len = left.len().max(right.len());
    for i in 0..max_len {
        if let Some(l) = left.get(i) {
            result.push_str(l);
        }
        if let Some(r) = right.get(i) {
            result.push_str(r);
        }
    }
    result
}
