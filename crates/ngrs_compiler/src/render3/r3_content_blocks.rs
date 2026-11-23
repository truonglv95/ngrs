//! Port of `@angular/compiler/src/render3/r3_content_blocks.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/r3_content_blocks.ts`

use crate::ml_parser::ast as html;
use crate::render3::r3_ast::{ContentBlock, HtmlToR3Visitor, Variable};
use crate::render3::util::{is_valid_identifier, match_let_pattern};
use crate::template_parser::binding_parser::BindingParser;
use crate::util::{ParseError, ParseSourceSpan};

/// Result of transforming an `@content` block.
#[derive(Debug)]
pub struct CreateContentBlockResult {
    pub node: Option<ContentBlock>,
    pub errors: Vec<ParseError>,
}

/// Creates a [`ContentBlock`] from an HTML [`html::Block`] AST node.
pub fn create_content_block(
    ast: &html::Block,
    visitor: &mut dyn HtmlToR3Visitor,
    binding_parser: &mut BindingParser<'_>,
) -> CreateContentBlockResult {
    let mut errors: Vec<ParseError> = Vec::new();
    if ast.parameters.is_empty() || ast.parameters.len() > 2 {
        errors.push(ParseError::new(
            ast.start_source_span.clone(),
            "@content block must have one or two parameters, e.g. \"@content(header)\" or \"@content(items; let item, index)\"",
        ));
        return CreateContentBlockResult { node: None, errors };
    }

    let name_param = &ast.parameters[0];
    let name = name_param.expression.trim();
    if name.contains(',') {
        errors.push(ParseError::new(
            ast.start_source_span.clone(),
            "@content block must have exactly one name parameter",
        ));
        return CreateContentBlockResult { node: None, errors };
    }

    if !is_valid_identifier(name) {
        errors.push(ParseError::new(
            name_param.source_span.clone(),
            "@content name must be a valid JavaScript identifier",
        ));
        return CreateContentBlockResult { node: None, errors };
    }

    let Some(variables) = parse_content_block_variables(ast, &mut errors) else {
        return CreateContentBlockResult { node: None, errors };
    };

    let node = ContentBlock::new(
        name,
        variables,
        visitor.visit_nodes(&ast.children, binding_parser),
        ast.name_span.clone(),
        ast.source_span.clone(),
        ast.start_source_span.clone(),
        ast.end_source_span.clone(),
        ast.i18n.clone(),
    );
    CreateContentBlockResult {
        node: Some(node),
        errors,
    }
}

fn parse_content_block_variables(
    ast: &html::Block,
    errors: &mut Vec<ParseError>,
) -> Option<Vec<Variable>> {
    let mut variables: Vec<Variable> = Vec::new();
    if ast.parameters.len() < 2 {
        return Some(variables);
    }

    let vars_param = &ast.parameters[1];
    let vars_expr = vars_param.expression.trim();
    let Some((_, variables_raw_string)) = match_let_pattern(vars_expr) else {
        errors.push(ParseError::new(
            vars_param.source_span.clone(),
            "@content block variables must start with \"let\", e.g. \"let item, index\"",
        ));
        return None;
    };

    let var_names: Vec<&str> = variables_raw_string.split(',').map(str::trim).collect();
    let variables_start_offset = vars_param
        .expression
        .find(variables_raw_string)
        .unwrap_or(0);
    let variables_start_location = vars_param
        .source_span
        .start
        .move_by(variables_start_offset as isize);

    let mut search_index = 0usize;
    for raw_var_name in var_names {
        if raw_var_name.is_empty() {
            errors.push(ParseError::new(
                vars_param.source_span.clone(),
                "Invalid variable name in @content block",
            ));
            continue;
        }

        let rel_idx = variables_raw_string[search_index..]
            .find(raw_var_name)
            .map_or(search_index, |rel| search_index + rel);
        let var_start = variables_start_location.move_by(rel_idx as isize);

        let (var_name, var_span) = if let Some(eq_index) = raw_var_name.find('=') {
            let name_part = raw_var_name[..eq_index].trim();
            let full_var_span = ParseSourceSpan::new(
                var_start.clone(),
                var_start.move_by(raw_var_name.len() as isize),
            );
            errors.push(ParseError::new(
                full_var_span,
                "@content block variables cannot be assigned a value",
            ));
            let name_span = ParseSourceSpan::new(
                var_start.clone(),
                var_start.move_by(name_part.len() as isize),
            );
            (name_part, name_span)
        } else {
            let span = ParseSourceSpan::new(
                var_start.clone(),
                var_start.move_by(raw_var_name.len() as isize),
            );
            (raw_var_name, span)
        };

        if !is_valid_identifier(var_name) {
            errors.push(ParseError::new(
                var_span,
                format!("Variable name \"{var_name}\" must be a valid JavaScript identifier"),
            ));
            search_index = rel_idx + var_name.len();
            continue;
        }

        if variables.iter().any(|v| v.name == var_name) {
            errors.push(ParseError::new(
                var_span,
                format!("Duplicate variable name \"{var_name}\" in @content block"),
            ));
            search_index = rel_idx + var_name.len();
            continue;
        }

        variables.push(Variable::new(
            var_name,
            "",
            var_span.clone(),
            var_span,
            None,
        ));
        search_index = rel_idx + var_name.len();
    }

    Some(variables)
}
