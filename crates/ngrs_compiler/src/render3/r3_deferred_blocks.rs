//! Port of `@angular/compiler/src/render3/r3_deferred_blocks.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/r3_deferred_blocks.ts`

use crate::ml_parser::ast as html;
use crate::render3::r3_ast::{
    DeferredBlock, DeferredBlockError, DeferredBlockLoading, DeferredBlockPlaceholder,
    DeferredBlockTriggers, HtmlToR3Visitor,
};
use crate::render3::r3_deferred_triggers::{
    get_trigger_parameters_start, parse_deferred_time, parse_never_trigger, parse_on_trigger,
    parse_when_trigger,
};
use crate::render3::util::is_valid_identifier;
use crate::template_parser::binding_parser::BindingParser;
use crate::util::{ParseError, ParseSourceSpan};

/// Result of transforming a `@defer` block.
#[derive(Debug)]
pub struct CreateDeferredBlockResult {
    pub node: DeferredBlock,
    pub errors: Vec<ParseError>,
}

/// Predicate determining whether `name` can connect to a `@defer` block (`@placeholder`,
/// `@loading`, or `@error`).
pub fn is_connected_defer_loop_block(name: &str) -> bool {
    matches!(name, "placeholder" | "loading" | "error")
}

#[inline]
fn starts_with_keyword_and_space(s: &str, kw: &str) -> bool {
    s.strip_prefix(kw)
        .and_then(|rest| rest.chars().next())
        .is_some_and(char::is_whitespace)
}

#[inline]
fn starts_with_two_keywords_and_space(s: &str, kw1: &str, kw2: &str) -> bool {
    let Some(after_kw1) = s.strip_prefix(kw1) else {
        return false;
    };
    let trimmed = after_kw1.trim_start();
    if trimmed.len() == after_kw1.len() {
        return false;
    }
    starts_with_keyword_and_space(trimmed, kw2)
}

#[inline]
fn matches_hydrate_never(s: &str) -> bool {
    let Some(after_hydrate) = s.strip_prefix("hydrate") else {
        return false;
    };
    let trimmed = after_hydrate.trim_start();
    if trimmed.len() == after_hydrate.len() {
        return false;
    }
    trimmed
        .strip_prefix("never")
        .is_some_and(|rest| rest.chars().all(char::is_whitespace))
}

/// Creates a [`DeferredBlock`] from an HTML [`html::Block`] and its connected blocks.
pub fn create_deferred_block(
    ast: &html::Block,
    connected_blocks: &[html::Block],
    visitor: &mut dyn HtmlToR3Visitor,
    binding_parser: &mut BindingParser<'_>,
) -> CreateDeferredBlockResult {
    let mut errors: Vec<ParseError> = Vec::new();
    let (placeholder, loading, error) =
        parse_connected_blocks(connected_blocks, &mut errors, visitor, binding_parser);
    let (triggers, prefetch_triggers, hydrate_triggers, defined_name) = parse_primary_triggers(
        ast,
        binding_parser,
        &mut errors,
        placeholder.as_ref(),
    );

    let (last_end_source_span, end_of_last_source_span) =
        if let Some(last_connected) = connected_blocks.last() {
            (
                last_connected.end_source_span.clone(),
                last_connected.source_span.end.clone(),
            )
        } else {
            (ast.end_source_span.clone(), ast.source_span.end.clone())
        };

    let source_span_with_connected_blocks =
        ParseSourceSpan::new(ast.source_span.start.clone(), end_of_last_source_span);

    let node = DeferredBlock::new(
        visitor.visit_nodes(&ast.children, binding_parser),
        triggers,
        prefetch_triggers,
        hydrate_triggers,
        placeholder,
        loading,
        error,
        ast.name_span.clone(),
        source_span_with_connected_blocks,
        ast.source_span.clone(),
        ast.start_source_span.clone(),
        last_end_source_span,
        defined_name,
        ast.i18n.clone(),
    );

    CreateDeferredBlockResult { node, errors }
}

fn parse_connected_blocks(
    connected_blocks: &[html::Block],
    errors: &mut Vec<ParseError>,
    visitor: &mut dyn HtmlToR3Visitor,
    binding_parser: &mut BindingParser<'_>,
) -> (
    Option<DeferredBlockPlaceholder>,
    Option<DeferredBlockLoading>,
    Option<DeferredBlockError>,
) {
    let mut placeholder: Option<DeferredBlockPlaceholder> = None;
    let mut loading: Option<DeferredBlockLoading> = None;
    let mut error: Option<DeferredBlockError> = None;

    for block in connected_blocks {
        if !is_connected_defer_loop_block(&block.name) {
            errors.push(ParseError::new(
                block.start_source_span.clone(),
                format!("Unrecognized block \"@{}\"", block.name),
            ));
            break;
        }

        let res: Result<(), String> = match block.name.as_str() {
            "placeholder" => {
                if placeholder.is_some() {
                    errors.push(ParseError::new(
                        block.start_source_span.clone(),
                        "@defer block can only have one @placeholder block",
                    ));
                    Ok(())
                } else {
                    parse_placeholder_block(block, visitor, binding_parser)
                        .map(|p| placeholder = Some(p))
                }
            }
            "loading" => {
                if loading.is_some() {
                    errors.push(ParseError::new(
                        block.start_source_span.clone(),
                        "@defer block can only have one @loading block",
                    ));
                    Ok(())
                } else {
                    parse_loading_block(block, visitor, binding_parser).map(|l| loading = Some(l))
                }
            }
            "error" => {
                if error.is_some() {
                    errors.push(ParseError::new(
                        block.start_source_span.clone(),
                        "@defer block can only have one @error block",
                    ));
                    Ok(())
                } else {
                    parse_error_block(block, visitor, binding_parser).map(|e| error = Some(e))
                }
            }
            _ => Ok(()),
        };

        if let Err(msg) = res {
            errors.push(ParseError::new(block.start_source_span.clone(), msg));
        }
    }

    (placeholder, loading, error)
}

fn parse_placeholder_block(
    ast: &html::Block,
    visitor: &mut dyn HtmlToR3Visitor,
    binding_parser: &mut BindingParser<'_>,
) -> Result<DeferredBlockPlaceholder, String> {
    let mut minimum_time: Option<f64> = None;

    for param in &ast.parameters {
        if starts_with_keyword_and_space(&param.expression, "minimum") {
            if minimum_time.is_some() {
                return Err("@placeholder block can only have one \"minimum\" parameter".to_string());
            }

            let time_slice = get_trigger_parameters_start(&param.expression, 0)
                .map_or("", |idx| &param.expression[idx..]);
            let Some(parsed_time) = parse_deferred_time(time_slice) else {
                return Err("Could not parse time value of parameter \"minimum\"".to_string());
            };
            minimum_time = Some(parsed_time);
        } else {
            return Err(format!(
                "Unrecognized parameter in @placeholder block: \"{}\"",
                param.expression
            ));
        }
    }

    Ok(DeferredBlockPlaceholder::new(
        visitor.visit_nodes(&ast.children, binding_parser),
        minimum_time,
        ast.name_span.clone(),
        ast.source_span.clone(),
        ast.start_source_span.clone(),
        ast.end_source_span.clone(),
        ast.i18n.clone(),
    ))
}

fn parse_loading_block(
    ast: &html::Block,
    visitor: &mut dyn HtmlToR3Visitor,
    binding_parser: &mut BindingParser<'_>,
) -> Result<DeferredBlockLoading, String> {
    let mut after_time: Option<f64> = None;
    let mut minimum_time: Option<f64> = None;

    for param in &ast.parameters {
        if starts_with_keyword_and_space(&param.expression, "after") {
            if after_time.is_some() {
                return Err("@loading block can only have one \"after\" parameter".to_string());
            }

            let time_slice = get_trigger_parameters_start(&param.expression, 0)
                .map_or("", |idx| &param.expression[idx..]);
            let Some(parsed_time) = parse_deferred_time(time_slice) else {
                return Err("Could not parse time value of parameter \"after\"".to_string());
            };
            after_time = Some(parsed_time);
        } else if starts_with_keyword_and_space(&param.expression, "minimum") {
            if minimum_time.is_some() {
                return Err("@loading block can only have one \"minimum\" parameter".to_string());
            }

            let time_slice = get_trigger_parameters_start(&param.expression, 0)
                .map_or("", |idx| &param.expression[idx..]);
            let Some(parsed_time) = parse_deferred_time(time_slice) else {
                return Err("Could not parse time value of parameter \"minimum\"".to_string());
            };
            minimum_time = Some(parsed_time);
        } else {
            return Err(format!(
                "Unrecognized parameter in @loading block: \"{}\"",
                param.expression
            ));
        }
    }

    Ok(DeferredBlockLoading::new(
        visitor.visit_nodes(&ast.children, binding_parser),
        after_time,
        minimum_time,
        ast.name_span.clone(),
        ast.source_span.clone(),
        ast.start_source_span.clone(),
        ast.end_source_span.clone(),
        ast.i18n.clone(),
    ))
}

fn parse_error_block(
    ast: &html::Block,
    visitor: &mut dyn HtmlToR3Visitor,
    binding_parser: &mut BindingParser<'_>,
) -> Result<DeferredBlockError, String> {
    if !ast.parameters.is_empty() {
        return Err("@error block cannot have parameters".to_string());
    }

    Ok(DeferredBlockError::new(
        visitor.visit_nodes(&ast.children, binding_parser),
        ast.name_span.clone(),
        ast.source_span.clone(),
        ast.start_source_span.clone(),
        ast.end_source_span.clone(),
        ast.i18n.clone(),
    ))
}

fn parse_primary_triggers(
    ast: &html::Block,
    binding_parser: &mut BindingParser<'_>,
    errors: &mut Vec<ParseError>,
    placeholder: Option<&DeferredBlockPlaceholder>,
) -> (
    DeferredBlockTriggers,
    DeferredBlockTriggers,
    DeferredBlockTriggers,
    Option<String>,
) {
    let mut triggers = DeferredBlockTriggers::new();
    let mut prefetch_triggers = DeferredBlockTriggers::new();
    let mut hydrate_triggers = DeferredBlockTriggers::new();
    let mut defined_name: Option<String> = None;

    for param in &ast.parameters {
        let expr = param.expression.as_str();
        if starts_with_keyword_and_space(expr, "when") {
            parse_when_trigger(param, binding_parser, &mut triggers, errors);
        } else if starts_with_keyword_and_space(expr, "on") {
            parse_on_trigger(param, binding_parser, &mut triggers, errors, placeholder);
        } else if starts_with_two_keywords_and_space(expr, "prefetch", "when") {
            parse_when_trigger(param, binding_parser, &mut prefetch_triggers, errors);
        } else if starts_with_two_keywords_and_space(expr, "prefetch", "on") {
            parse_on_trigger(
                param,
                binding_parser,
                &mut prefetch_triggers,
                errors,
                placeholder,
            );
        } else if starts_with_two_keywords_and_space(expr, "hydrate", "when") {
            parse_when_trigger(param, binding_parser, &mut hydrate_triggers, errors);
        } else if starts_with_two_keywords_and_space(expr, "hydrate", "on") {
            parse_on_trigger(
                param,
                binding_parser,
                &mut hydrate_triggers,
                errors,
                placeholder,
            );
        } else if matches_hydrate_never(expr) {
            parse_never_trigger(param, &mut hydrate_triggers, errors);
        } else if starts_with_keyword_and_space(expr, "name") {
            if defined_name.is_some() {
                errors.push(ParseError::new(
                    param.source_span.clone(),
                    "Cannot specify multiple name parameters",
                ));
            } else {
                let name = expr[5..].trim();
                if name.starts_with('\'')
                    || name.starts_with('"')
                    || name.ends_with('\'')
                    || name.ends_with('"')
                {
                    errors.push(ParseError::new(
                        param.source_span.clone(),
                        "Block names cannot be quoted in @defer blocks",
                    ));
                } else if !is_valid_identifier(name) {
                    errors.push(ParseError::new(
                        param.source_span.clone(),
                        format!("Invalid block name \"{name}\""),
                    ));
                } else {
                    defined_name = Some(name.to_string());
                }
            }
        } else {
            errors.push(ParseError::new(
                param.source_span.clone(),
                "Unrecognized trigger",
            ));
        }
    }

    if hydrate_triggers.never.is_some() && hydrate_triggers.len() > 1 {
        errors.push(ParseError::new(
            ast.start_source_span.clone(),
            "Cannot specify additional `hydrate` triggers if `hydrate never` is present",
        ));
    }

    (
        triggers,
        prefetch_triggers,
        hydrate_triggers,
        defined_name,
    )
}
