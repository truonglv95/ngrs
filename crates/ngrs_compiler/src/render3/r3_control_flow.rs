//! Port of `@angular/compiler/src/render3/r3_control_flow.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/r3_control_flow.ts`

use crate::expression_parser::ast::{AST, ASTWithSource, BindingPipe, RecursiveAstVisitor};
use crate::ml_parser::ast as html;
use crate::render3::r3_ast::{
    ForLoopBlock, ForLoopBlockEmpty, HtmlToR3Visitor, IfBlock, IfBlockBranch, SwitchBlock,
    SwitchBlockCase, SwitchBlockCaseGroup, SwitchExhaustiveCheck, UnknownBlock, Variable,
};
use crate::render3::util::{is_valid_identifier, match_let_pattern, parse_let_parameters};
use crate::template_parser::binding_parser::BindingParser;
use crate::util::{ParseError, ParseSourceSpan};

/// Allowed context variable names in `@for` loop `let` parameters, in Angular's canonical order.
const ALLOWED_FOR_LOOP_LET_VARIABLES: &[&str] =
    &["$index", "$first", "$last", "$even", "$odd", "$count"];

/// Result of transforming an `@if` block.
#[derive(Debug)]
pub struct CreateIfBlockResult {
    pub node: Option<IfBlock>,
    pub errors: Vec<ParseError>,
}

/// Result of transforming a `@for` block.
#[derive(Debug)]
pub struct CreateForLoopResult {
    pub node: Option<ForLoopBlock>,
    pub errors: Vec<ParseError>,
}

/// Result of transforming a `@switch` block.
#[derive(Debug)]
pub struct CreateSwitchBlockResult {
    pub node: Option<SwitchBlock>,
    pub errors: Vec<ParseError>,
}

/// Predicate determining whether a block with `name` can connect to a `@for` block.
pub fn is_connected_for_loop_block(name: &str) -> bool {
    name == "empty"
}

/// Predicate determining whether a block with `name` can connect to an `@if` block.
pub fn is_connected_if_loop_block(name: &str) -> bool {
    name == "else" || name == "else if"
}

/// Creates an [`IfBlock`] from an HTML [`html::Block`] and its connected `@else if`/`@else` blocks.
pub fn create_if_block(
    ast: &html::Block,
    connected_blocks: &[html::Block],
    visitor: &mut dyn HtmlToR3Visitor,
    binding_parser: &mut BindingParser<'_>,
) -> CreateIfBlockResult {
    let mut errors = validate_if_connected_blocks(connected_blocks);
    let mut branches: Vec<IfBlockBranch> = Vec::new();

    if let Some(main_params) = parse_conditional_block_parameters(ast, &mut errors, binding_parser)
    {
        branches.push(IfBlockBranch::new(
            Some(main_params.expression),
            visitor.visit_nodes(&ast.children, binding_parser),
            main_params.expression_alias,
            ast.source_span.clone(),
            ast.start_source_span.clone(),
            ast.end_source_span.clone(),
            ast.name_span.clone(),
            ast.i18n.clone(),
        ));
    }

    for block in connected_blocks {
        if block.name == "else if" {
            if let Some(params) =
                parse_conditional_block_parameters(block, &mut errors, binding_parser)
            {
                let children = visitor.visit_nodes(&block.children, binding_parser);
                branches.push(IfBlockBranch::new(
                    Some(params.expression),
                    children,
                    params.expression_alias,
                    block.source_span.clone(),
                    block.start_source_span.clone(),
                    block.end_source_span.clone(),
                    block.name_span.clone(),
                    block.i18n.clone(),
                ));
            }
        } else if block.name == "else" {
            let children = visitor.visit_nodes(&block.children, binding_parser);
            branches.push(IfBlockBranch::new(
                None,
                children,
                None,
                block.source_span.clone(),
                block.start_source_span.clone(),
                block.end_source_span.clone(),
                block.name_span.clone(),
                block.i18n.clone(),
            ));
        }
    }

    let if_block_start_source_span = branches
        .first()
        .map_or(&ast.start_source_span, |b| &b.start_source_span);
    let if_block_end_source_span = branches
        .last()
        .map_or_else(|| ast.end_source_span.clone(), |b| b.end_source_span.clone());

    let whole_source_span = if let Some(last_branch) = branches.last() {
        ParseSourceSpan::new(
            if_block_start_source_span.start.clone(),
            last_branch.source_span.end.clone(),
        )
    } else {
        ast.source_span.clone()
    };

    CreateIfBlockResult {
        node: Some(IfBlock::new(
            branches,
            whole_source_span,
            ast.start_source_span.clone(),
            if_block_end_source_span,
            ast.name_span.clone(),
        )),
        errors,
    }
}

/// Creates a [`ForLoopBlock`] from an HTML [`html::Block`] and its connected `@empty` block.
pub fn create_for_loop(
    ast: &html::Block,
    connected_blocks: &[html::Block],
    visitor: &mut dyn HtmlToR3Visitor,
    binding_parser: &mut BindingParser<'_>,
) -> CreateForLoopResult {
    let mut errors: Vec<ParseError> = Vec::new();
    let params = parse_for_loop_parameters(ast, &mut errors, binding_parser);
    let mut node: Option<ForLoopBlock> = None;
    let mut empty: Option<ForLoopBlockEmpty> = None;

    for block in connected_blocks {
        if block.name == "empty" {
            if empty.is_some() {
                errors.push(ParseError::new(
                    block.source_span.clone(),
                    "@for loop can only have one @empty block",
                ));
            } else if !block.parameters.is_empty() {
                errors.push(ParseError::new(
                    block.source_span.clone(),
                    "@empty block cannot have parameters",
                ));
            } else {
                empty = Some(ForLoopBlockEmpty::new(
                    visitor.visit_nodes(&block.children, binding_parser),
                    block.source_span.clone(),
                    block.start_source_span.clone(),
                    block.end_source_span.clone(),
                    block.name_span.clone(),
                    block.i18n.clone(),
                ));
            }
        } else {
            errors.push(ParseError::new(
                block.source_span.clone(),
                format!("Unrecognized @for loop block \"{}\"", block.name),
            ));
        }
    }

    if let Some(params) = params {
        let end_span = empty
            .as_ref()
            .and_then(|e| e.end_source_span.clone())
            .or_else(|| ast.end_source_span.clone());
        let source_span = ParseSourceSpan::new(
            ast.source_span.start.clone(),
            end_span
                .as_ref()
                .map_or_else(|| ast.source_span.end.clone(), |s| s.end.clone()),
        );

        let (track_expression, track_keyword_span) = match params.track_by {
            None => {
                errors.push(ParseError::new(
                    ast.start_source_span.clone(),
                    "@for loop must have a \"track\" expression",
                ));
                (None, None)
            }
            Some((expr, keyword_span)) => {
                validate_track_by_expression(&expr, &keyword_span, &mut errors);
                (Some(expr), Some(keyword_span))
            }
        };

        node = Some(ForLoopBlock::new(
            params.item_name,
            params.expression,
            track_expression,
            track_keyword_span,
            params.context,
            visitor.visit_nodes(&ast.children, binding_parser),
            empty,
            source_span,
            ast.source_span.clone(),
            ast.start_source_span.clone(),
            end_span,
            ast.name_span.clone(),
            ast.i18n.clone(),
        ));
    }

    CreateForLoopResult { node, errors }
}

/// Creates a [`SwitchBlock`] from an HTML [`html::Block`] AST node.
pub fn create_switch_block(
    ast: &html::Block,
    visitor: &mut dyn HtmlToR3Visitor,
    binding_parser: &mut BindingParser<'_>,
) -> CreateSwitchBlockResult {
    let mut errors = validate_switch_block(ast);
    let primary_expression = if !ast.parameters.is_empty() {
        parse_block_parameter_to_binding(&ast.parameters[0], binding_parser, None)
    } else {
        binding_parser.parse_binding("", false, &ast.source_span, 0)
    };

    let mut groups: Vec<SwitchBlockCaseGroup> = Vec::new();
    let mut unknown_blocks: Vec<UnknownBlock> = Vec::new();
    let mut collected_cases: Vec<SwitchBlockCase> = Vec::new();
    let mut first_case_start: Option<ParseSourceSpan> = None;
    let mut exhaustive_check: Option<SwitchExhaustiveCheck> = None;

    for child in &ast.children {
        let html::Node::Block(node) = child else {
            continue;
        };

        if (node.name != "case" || node.parameters.is_empty())
            && node.name != "default"
            && node.name != "default never"
        {
            unknown_blocks.push(UnknownBlock::new(
                node.name.clone(),
                node.source_span.clone(),
                node.name_span.clone(),
            ));
            continue;
        }

        if exhaustive_check.is_some() {
            errors.push(ParseError::new(
                node.source_span.clone(),
                "@default block with \"never\" parameter must be the last case in a switch",
            ));
        }

        let is_case = node.name == "case";
        let mut expression: Option<ASTWithSource> = None;

        if is_case {
            expression = Some(parse_block_parameter_to_binding(
                &node.parameters[0],
                binding_parser,
                None,
            ));
        } else if node.name == "default never" {
            if !node.parameters.is_empty() {
                expression = Some(parse_block_parameter_to_binding(
                    &node.parameters[0],
                    binding_parser,
                    None,
                ));
            }

            if !node.children.is_empty()
                || node
                    .end_source_span
                    .as_ref()
                    .is_some_and(|end| end.start.offset != end.end.offset)
            {
                errors.push(ParseError::new(
                    node.source_span.clone(),
                    "@default block with \"never\" parameter cannot have a body",
                ));
            }

            if !collected_cases.is_empty() {
                errors.push(ParseError::new(
                    node.source_span.clone(),
                    "A @case block with no body cannot be followed by a @default block with \"never\" parameter",
                ));
            }

            exhaustive_check = Some(SwitchExhaustiveCheck::new(
                expression,
                node.source_span.clone(),
                node.start_source_span.clone(),
                node.end_source_span.clone(),
                node.name_span.clone(),
            ));
            continue;
        }

        let switch_case = SwitchBlockCase::new(
            expression,
            node.source_span.clone(),
            node.start_source_span.clone(),
            node.end_source_span.clone(),
            node.name_span.clone(),
        );
        collected_cases.push(switch_case);

        let case_without_body = node.children.is_empty()
            && node
                .end_source_span
                .as_ref()
                .is_some_and(|end| end.start.offset == end.end.offset);

        if case_without_body {
            if first_case_start.is_none() {
                first_case_start = Some(node.source_span.clone());
            }
            continue;
        }

        let (source_span, start_source_span) = if let Some(first_start) = first_case_start.take() {
            (
                ParseSourceSpan::new(first_start.start.clone(), node.source_span.end.clone()),
                ParseSourceSpan::new(first_start.start.clone(), node.start_source_span.end.clone()),
            )
        } else {
            (node.source_span.clone(), node.start_source_span.clone())
        };

        let group = SwitchBlockCaseGroup::new(
            std::mem::take(&mut collected_cases),
            visitor.visit_nodes(&node.children, binding_parser),
            source_span,
            start_source_span,
            node.end_source_span.clone(),
            node.name_span.clone(),
            node.i18n.clone(),
        );
        groups.push(group);
    }

    let node = SwitchBlock::new(
        primary_expression,
        groups,
        unknown_blocks,
        exhaustive_check,
        ast.source_span.clone(),
        ast.start_source_span.clone(),
        ast.end_source_span.clone(),
        ast.name_span.clone(),
    );

    CreateSwitchBlockResult {
        node: Some(node),
        errors,
    }
}

struct ParsedForLoopParams {
    item_name: Variable,
    track_by: Option<(ASTWithSource, ParseSourceSpan)>,
    expression: ASTWithSource,
    context: Vec<Variable>,
}

/// Matches `/^\s*([0-9A-Za-z_$]*)\s+of\s+([\S\s]*)/`.
fn match_for_loop_expression(expr: &str) -> Option<(&str, &str)> {
    let trimmed = expr.trim_start();
    let ident_end = trimmed
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '$'))
        .unwrap_or(trimmed.len());
    let item_name = &trimmed[..ident_end];
    let after_ident = &trimmed[ident_end..];

    let mut ws1 = 0usize;
    for ch in after_ident.chars() {
        if ch.is_whitespace() {
            ws1 += ch.len_utf8();
        } else {
            break;
        }
    }
    if ws1 == 0 {
        return None;
    }

    let after_of = after_ident[ws1..].strip_prefix("of")?;
    let mut ws2 = 0usize;
    for ch in after_of.chars() {
        if ch.is_whitespace() {
            ws2 += ch.len_utf8();
        } else {
            break;
        }
    }
    if ws2 == 0 {
        return None;
    }

    Some((item_name, &after_of[ws2..]))
}

/// Matches `/^track\s+([\S\s]*)/`.
fn match_track_pattern(expr: &str) -> Option<&str> {
    let after_track = expr.strip_prefix("track")?;
    let mut ws = 0usize;
    for ch in after_track.chars() {
        if ch.is_whitespace() {
            ws += ch.len_utf8();
        } else {
            break;
        }
    }
    if ws == 0 {
        return None;
    }
    Some(&after_track[ws..])
}

fn parse_for_loop_parameters(
    block: &html::Block,
    errors: &mut Vec<ParseError>,
    binding_parser: &mut BindingParser<'_>,
) -> Option<ParsedForLoopParams> {
    let Some((expression_param, secondary_params)) = block.parameters.split_first() else {
        errors.push(ParseError::new(
            block.start_source_span.clone(),
            "@for loop does not have an expression",
        ));
        return None;
    };

    let stripped = strip_optional_parentheses(expression_param, errors);
    let matched = stripped
        .as_deref()
        .and_then(match_for_loop_expression)
        .filter(|(_, raw_expr)| !raw_expr.trim().is_empty());

    let Some((item_name_str, raw_expression)) = matched else {
        errors.push(ParseError::new(
            expression_param.source_span.clone(),
            "Cannot parse expression. @for loop expression must match the pattern \"<identifier> of <expression>\"",
        ));
        return None;
    };
    let item_name = item_name_str.to_string();

    if ALLOWED_FOR_LOOP_LET_VARIABLES.contains(&item_name.as_str()) {
        errors.push(ParseError::new(
            expression_param.source_span.clone(),
            format!(
                "@for loop item name cannot be one of {}.",
                ALLOWED_FOR_LOOP_LET_VARIABLES.join(", ")
            ),
        ));
    }

    let variable_name = expression_param
        .expression
        .split(' ')
        .next()
        .unwrap_or("");
    let variable_span = ParseSourceSpan::new(
        expression_param.source_span.start.clone(),
        expression_param
            .source_span
            .start
            .move_by(variable_name.len() as isize),
    );

    let empty_span_after_for_block_start = ParseSourceSpan::new(
        block.start_source_span.end.clone(),
        block.start_source_span.end.clone(),
    );
    let mut context: Vec<Variable> = ALLOWED_FOR_LOOP_LET_VARIABLES
        .iter()
        .map(|&var_name| {
            Variable::new(
                var_name,
                var_name,
                empty_span_after_for_block_start.clone(),
                empty_span_after_for_block_start.clone(),
                None,
            )
        })
        .collect();

    let expression =
        parse_block_parameter_to_binding(expression_param, binding_parser, Some(raw_expression));
    let mut track_by: Option<(ASTWithSource, ParseSourceSpan)> = None;

    for param in secondary_params {
        if let Some((prefix_len, let_rest)) = match_let_pattern(&param.expression) {
            let variables_span = ParseSourceSpan::new(
                param.source_span.start.move_by(prefix_len as isize),
                param.source_span.end.clone(),
            );
            parse_let_parameters(
                &param.source_span,
                let_rest,
                &variables_span,
                &mut context,
                errors,
                |name, var_name, source_span, errs, existing_vars| {
                    if !ALLOWED_FOR_LOOP_LET_VARIABLES.contains(&var_name) {
                        errs.push(ParseError::new(
                            source_span.clone(),
                            format!(
                                "Unknown \"let\" parameter variable \"{var_name}\". The allowed variables are: {}",
                                ALLOWED_FOR_LOOP_LET_VARIABLES.join(", ")
                            ),
                        ));
                    } else if name == item_name {
                        errs.push(ParseError::new(
                            source_span.clone(),
                            format!(
                                "Invalid @for loop \"let\" parameter. Variable cannot be called \"{item_name}\""
                            ),
                        ));
                    } else if existing_vars.iter().any(|v| v.name == name) {
                        errs.push(ParseError::new(
                            source_span.clone(),
                            format!("Duplicate \"let\" parameter variable \"{var_name}\""),
                        ));
                    }
                },
                "@for loop",
                None,
            );
            continue;
        }

        if let Some(track_rest) = match_track_pattern(&param.expression) {
            if track_by.is_some() {
                errors.push(ParseError::new(
                    param.source_span.clone(),
                    "@for loop can only have one \"track\" expression",
                ));
            } else {
                let expr = parse_block_parameter_to_binding(param, binding_parser, Some(track_rest));
                if matches!(expr.ast, AST::EmptyExpr(_)) {
                    errors.push(ParseError::new(
                        block.start_source_span.clone(),
                        "@for loop must have a \"track\" expression",
                    ));
                }
                let keyword_span = ParseSourceSpan::new(
                    param.source_span.start.clone(),
                    param.source_span.start.move_by("track".len() as isize),
                );
                track_by = Some((expr, keyword_span));
            }
            continue;
        }

        errors.push(ParseError::new(
            param.source_span.clone(),
            format!(
                "Unrecognized @for loop parameter \"{}\"",
                param.expression
            ),
        ));
    }

    Some(ParsedForLoopParams {
        item_name: Variable::new(
            item_name,
            "$implicit",
            variable_span.clone(),
            variable_span,
            None,
        ),
        track_by,
        expression,
        context,
    })
}

#[derive(Default)]
struct PipeVisitor {
    has_pipe: bool,
}

impl RecursiveAstVisitor for PipeVisitor {
    fn visit_pipe(&mut self, _ast: &BindingPipe) {
        self.has_pipe = true;
    }
}

fn validate_track_by_expression(
    expression: &ASTWithSource,
    parse_source_span: &ParseSourceSpan,
    errors: &mut Vec<ParseError>,
) {
    let mut visitor = PipeVisitor::default();
    visitor.visit(&expression.ast);
    if visitor.has_pipe {
        errors.push(ParseError::new(
            parse_source_span.clone(),
            "Cannot use pipes in track expressions",
        ));
    }
}

fn validate_if_connected_blocks(connected_blocks: &[html::Block]) -> Vec<ParseError> {
    let mut errors: Vec<ParseError> = Vec::new();
    let mut has_else = false;

    for (i, block) in connected_blocks.iter().enumerate() {
        if block.name == "else" {
            if has_else {
                errors.push(ParseError::new(
                    block.start_source_span.clone(),
                    "Conditional can only have one @else block",
                ));
            } else if connected_blocks.len() > 1 && i < connected_blocks.len() - 1 {
                errors.push(ParseError::new(
                    block.start_source_span.clone(),
                    "@else block must be last inside the conditional",
                ));
            } else if !block.parameters.is_empty() {
                errors.push(ParseError::new(
                    block.start_source_span.clone(),
                    "@else block cannot have parameters",
                ));
            }
            has_else = true;
        } else if block.name != "else if" {
            errors.push(ParseError::new(
                block.start_source_span.clone(),
                format!("Unrecognized conditional block @{}", block.name),
            ));
        }
    }

    errors
}

fn validate_switch_block(ast: &html::Block) -> Vec<ParseError> {
    let mut errors: Vec<ParseError> = Vec::new();
    let mut has_default = false;

    if ast.parameters.len() != 1 {
        errors.push(ParseError::new(
            ast.start_source_span.clone(),
            "@switch block must have exactly one parameter",
        ));
        return errors;
    }

    for child in &ast.children {
        match child {
            html::Node::Comment(_) => {}
            html::Node::Text(t) if t.value.trim().is_empty() => {}
            html::Node::Block(node)
                if node.name == "case"
                    || node.name == "default"
                    || node.name == "default never" =>
            {
                if node.name == "default never" {
                    if has_default {
                        errors.push(ParseError::new(
                            node.start_source_span.clone(),
                            "@switch block can only have one @default block",
                        ));
                    }
                    has_default = true;
                } else if node.name == "default" {
                    if has_default {
                        errors.push(ParseError::new(
                            node.start_source_span.clone(),
                            "@switch block can only have one @default block",
                        ));
                    } else if !node.parameters.is_empty() {
                        errors.push(ParseError::new(
                            node.start_source_span.clone(),
                            "@default block cannot have parameters",
                        ));
                    }
                    has_default = true;
                } else if node.name == "case" && node.parameters.len() != 1 {
                    errors.push(ParseError::new(
                        node.start_source_span.clone(),
                        "@case block must have exactly one parameter",
                    ));
                }
            }
            other => {
                errors.push(ParseError::new(
                    other.source_span().clone(),
                    "@switch block can only contain @case and @default blocks",
                ));
            }
        }
    }

    errors
}

fn parse_block_parameter_to_binding(
    ast: &html::BlockParameter,
    binding_parser: &mut BindingParser<'_>,
    part: Option<&str>,
) -> ASTWithSource {
    let (start, end) = if let Some(part) = part {
        let start = ast.expression.rfind(part).unwrap_or(0);
        (start, start + part.len())
    } else {
        (0, ast.expression.len())
    };

    binding_parser.parse_binding(
        &ast.expression[start..end],
        false,
        &ast.source_span,
        ast.source_span.start.offset + start,
    )
}

struct ConditionalBlockParams {
    expression: ASTWithSource,
    expression_alias: Option<Variable>,
}

/// Matches `/^(as\s+)(.*)/`.
fn match_conditional_alias(expr: &str) -> Option<(usize, &str)> {
    let after_as = expr.strip_prefix("as")?;
    let mut ws = 0usize;
    for ch in after_as.chars() {
        if ch.is_whitespace() {
            ws += ch.len_utf8();
        } else {
            break;
        }
    }
    if ws == 0 {
        return None;
    }
    let prefix_len = "as".len() + ws;
    let rest = &expr[prefix_len..];
    let line_end = rest.find(['\n', '\r']).unwrap_or(rest.len());
    Some((prefix_len, &rest[..line_end]))
}

fn parse_conditional_block_parameters(
    block: &html::Block,
    errors: &mut Vec<ParseError>,
    binding_parser: &mut BindingParser<'_>,
) -> Option<ConditionalBlockParams> {
    if block.parameters.is_empty() {
        errors.push(ParseError::new(
            block.start_source_span.clone(),
            "Conditional block does not have an expression",
        ));
        return None;
    }

    let expression = parse_block_parameter_to_binding(&block.parameters[0], binding_parser, None);
    let mut expression_alias: Option<Variable> = None;

    for param in &block.parameters[1..] {
        let alias_match = match_conditional_alias(&param.expression);
        let Some((prefix_len, raw_alias)) = alias_match else {
            errors.push(ParseError::new(
                param.source_span.clone(),
                format!(
                    "Unrecognized conditional parameter \"{}\"",
                    param.expression
                ),
            ));
            continue;
        };

        if block.name != "if" && block.name != "else if" {
            errors.push(ParseError::new(
                param.source_span.clone(),
                "\"as\" expression is only allowed on `@if` and `@else if` blocks",
            ));
        } else if expression_alias.is_some() {
            errors.push(ParseError::new(
                param.source_span.clone(),
                "Conditional can only have one \"as\" expression",
            ));
        } else {
            let name = raw_alias.trim();
            if is_valid_identifier(name) {
                let variable_start = param.source_span.start.move_by(prefix_len as isize);
                let variable_span = ParseSourceSpan::new(
                    variable_start.clone(),
                    variable_start.move_by(name.len() as isize),
                );
                expression_alias = Some(Variable::new(
                    name,
                    name,
                    variable_span.clone(),
                    variable_span,
                    None,
                ));
            } else {
                errors.push(ParseError::new(
                    param.source_span.clone(),
                    "\"as\" expression must be a valid JavaScript identifier",
                ));
            }
        }
    }

    Some(ConditionalBlockParams {
        expression,
        expression_alias,
    })
}

fn strip_optional_parentheses(
    param: &html::BlockParameter,
    errors: &mut Vec<ParseError>,
) -> Option<String> {
    let expression = &param.expression;
    let mut open_parens = 0usize;
    let mut start = 0usize;
    let mut end = expression.len();

    for (idx, ch) in expression.char_indices() {
        if ch == '(' {
            start = idx + 1;
            open_parens += 1;
        } else if !ch.is_whitespace() {
            break;
        }
    }

    if open_parens == 0 {
        return Some(expression.clone());
    }

    for (idx, ch) in expression.char_indices().rev() {
        if ch == ')' {
            end = idx;
            open_parens -= 1;
            if open_parens == 0 {
                break;
            }
        } else if !ch.is_whitespace() {
            break;
        }
    }

    if open_parens != 0 || start > end {
        errors.push(ParseError::new(
            param.source_span.clone(),
            "Unclosed parentheses in expression",
        ));
        return None;
    }

    Some(expression[start..end].to_string())
}
