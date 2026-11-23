//! Port of `@angular/compiler/src/render3/r3_boundaries.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/r3_boundaries.ts`

use crate::expression_parser::ast::AST;
use crate::ml_parser::ast as html;
use crate::render3::r3_ast::{BoundaryBlock, BoundaryErrorBlock, HtmlToR3Visitor, Variable};
use crate::render3::util::{is_valid_identifier, match_let_pattern, parse_let_parameters};
use crate::template_parser::binding_parser::BindingParser;
use crate::util::{ParseError, ParseSourceSpan};

/// Result of transforming an `@boundary` block.
#[derive(Debug)]
pub struct CreateBoundaryBlockResult {
    pub node: Option<BoundaryBlock>,
    pub errors: Vec<ParseError>,
}

/// Predicate determining whether `name` is a connected `@error` block for `@boundary`.
pub fn is_connected_boundary_error_block(name: &str) -> bool {
    name == "error"
}

/// Matches `/^(when\s+)(.*)/` (where `.` does not match `\n`/`\r`), returning `(prefix_len, expr)`.
fn match_when_pattern(expr: &str) -> Option<(usize, &str)> {
    let after_when = expr.strip_prefix("when")?;
    let mut ws_len = 0usize;
    for ch in after_when.chars() {
        if ch.is_whitespace() {
            ws_len += ch.len_utf8();
        } else {
            break;
        }
    }
    if ws_len == 0 {
        return None;
    }
    let prefix_len = "when".len() + ws_len;
    let rest = &expr[prefix_len..];
    let line_end = rest.find(['\n', '\r']).unwrap_or(rest.len());
    Some((prefix_len, &rest[..line_end]))
}

/// Checks `/^\s*[$A-Z_][0-9A-Z_$]*\s*=/i`.
fn is_alias_assignment_match(expr: &str) -> bool {
    let trimmed = expr.trim_start();
    let Some((lhs, _)) = trimmed.split_once('=') else {
        return false;
    };
    is_valid_identifier(lhs.trim_end())
}

/// Creates a [`BoundaryBlock`] from an HTML [`html::Block`] and its connected `@error` blocks.
pub fn create_boundary_block(
    ast: &html::Block,
    connected_blocks: &[html::Block],
    visitor: &mut dyn HtmlToR3Visitor,
    binding_parser: &mut BindingParser<'_>,
) -> CreateBoundaryBlockResult {
    let mut errors: Vec<ParseError> = Vec::new();
    let mut error_blocks: Vec<BoundaryErrorBlock> = Vec::new();

    if !ast.parameters.is_empty() {
        errors.push(ParseError::new(
            ast.source_span.clone(),
            "@boundary block cannot have parameters",
        ));
    }

    for block in connected_blocks {
        if block.name != "error" {
            errors.push(ParseError::new(
                block.source_span.clone(),
                format!("Unrecognized @boundary connected block @{}", block.name),
            ));
            continue;
        }

        let empty_span = ParseSourceSpan::new(
            block.start_source_span.end.clone(),
            block.start_source_span.end.clone(),
        );
        let mut context_variables = vec![
            Variable::new(
                "$error",
                "$error",
                empty_span.clone(),
                empty_span.clone(),
                Some(empty_span.clone()),
            ),
            Variable::new(
                "$reset",
                "$reset",
                empty_span.clone(),
                empty_span.clone(),
                Some(empty_span),
            ),
        ];
        let mut expression: Option<AST> = None;

        for param in &block.parameters {
            let let_match = match_let_pattern(&param.expression);
            let is_alias = is_alias_assignment_match(&param.expression);

            if let_match.is_some() || is_alias {
                let (expression_to_parse, variables_span) =
                    if let Some((prefix_len, rest)) = let_match {
                        (
                            rest,
                            ParseSourceSpan::new(
                                param.source_span.start.move_by(prefix_len as isize),
                                param.source_span.end.clone(),
                            ),
                        )
                    } else {
                        (param.expression.as_str(), param.source_span.clone())
                    };

                parse_let_parameters(
                    &param.source_span,
                    expression_to_parse,
                    &variables_span,
                    &mut context_variables,
                    &mut errors,
                    |name, variable_name, source_span, errs, existing_vars| {
                        if variable_name != "$error" && variable_name != "$reset" {
                            errs.push(ParseError::new(
                                source_span.clone(),
                                format!(
                                    "Unknown context variable \"{variable_name}\". Only \"$error\" and \"$reset\" are allowed"
                                ),
                            ));
                        } else if existing_vars.iter().any(|v| v.name == name) {
                            errs.push(ParseError::new(
                                source_span.clone(),
                                format!("Duplicate \"let\" parameter variable \"{name}\""),
                            ));
                        }
                    },
                    "@error block",
                    Some("$error"),
                );
                continue;
            }

            if let Some((_, when_expr)) = match_when_pattern(&param.expression) {
                if expression.is_some() {
                    errors.push(ParseError::new(
                        param.source_span.clone(),
                        "@error block can only have one \"when\" expression",
                    ));
                } else {
                    let start = param.expression.find(when_expr).unwrap_or(0);
                    let end = start + when_expr.len();
                    let expr_ast = binding_parser.parse_binding(
                        &param.expression[start..end],
                        false,
                        &param.source_span,
                        param.source_span.start.offset + start,
                    );
                    expression = Some(expr_ast.ast);
                }
                continue;
            }

            errors.push(ParseError::new(
                param.source_span.clone(),
                format!(
                    "Unrecognized @error block parameter \"{}\"",
                    param.expression
                ),
            ));
        }

        error_blocks.push(BoundaryErrorBlock::new(
            visitor.visit_nodes(&block.children, binding_parser),
            context_variables,
            expression,
            block.name_span.clone(),
            block.source_span.clone(),
            block.start_source_span.clone(),
            block.end_source_span.clone(),
            block.i18n.clone(),
        ));
    }

    let mut has_unconditional_error_block = false;
    for (i, error_block) in error_blocks.iter().enumerate() {
        if error_block.expression.is_none() {
            if has_unconditional_error_block {
                errors.push(ParseError::new(
                    error_block.source_span.clone(),
                    "@boundary block can only have one unconditional @error block",
                ));
            } else if i != error_blocks.len() - 1 {
                errors.push(ParseError::new(
                    error_block.source_span.clone(),
                    "Unconditional @error block must be the last @error block in the boundary chain",
                ));
            }
            has_unconditional_error_block = true;
        }
    }

    let whole_source_span = if let Some(last_error_block) = error_blocks.last() {
        ParseSourceSpan::new(
            ast.start_source_span.start.clone(),
            last_error_block.source_span.end.clone(),
        )
    } else {
        ast.source_span.clone()
    };

    let end_source_span = if let Some(last_error_block) = error_blocks.last() {
        last_error_block.end_source_span.clone()
    } else {
        ast.end_source_span.clone()
    };

    let node = BoundaryBlock::new(
        visitor.visit_nodes(&ast.children, binding_parser),
        error_blocks,
        ast.name_span.clone(),
        whole_source_span,
        ast.source_span.clone(),
        ast.start_source_span.clone(),
        end_source_span,
        ast.i18n.clone(),
    );

    CreateBoundaryBlockResult {
        node: Some(node),
        errors,
    }
}
