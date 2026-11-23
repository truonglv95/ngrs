//! Port of `@angular/compiler/src/render3/r3_deferred_triggers.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/r3_deferred_triggers.ts`

use crate::expression_parser::ast::{
    AST, LiteralMap, LiteralMapKey, RecursiveAstVisitor, walk_ast_dispatch,
};
use crate::expression_parser::lexer::{Lexer, Token, TokenType};
use crate::ml_parser::ast as html;
use crate::render3::r3_ast::{
    BoundDeferredTrigger, DeferredBlockPlaceholder, DeferredBlockTriggers, DeferredTriggerKey,
    HoverDeferredTrigger, IdleDeferredTrigger, ImmediateDeferredTrigger,
    InteractionDeferredTrigger, NeverDeferredTrigger, TimerDeferredTrigger,
    ViewportDeferredTrigger,
};
use crate::template_parser::binding_parser::BindingParser;
use crate::util::{ParseError, ParseSourceSpan};

const CHAR_LPAREN: u32 = b'(' as u32;
const CHAR_RPAREN: u32 = b')' as u32;
const CHAR_LBRACE: u32 = b'{' as u32;
const CHAR_RBRACE: u32 = b'}' as u32;
const CHAR_LBRACKET: u32 = b'[' as u32;
const CHAR_RBRACKET: u32 = b']' as u32;
const CHAR_COMMA: u32 = b',' as u32;

#[inline]
fn comma_delimited_closer(code: u32) -> Option<u32> {
    match code {
        CHAR_LBRACE => Some(CHAR_RBRACE),
        CHAR_LBRACKET => Some(CHAR_RBRACKET),
        CHAR_LPAREN => Some(CHAR_RPAREN),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OnTriggerType {
    Idle,
    Timer,
    Interaction,
    Immediate,
    Hover,
    Viewport,
}

impl OnTriggerType {
    fn from_ident(s: &str) -> Option<Self> {
        match s {
            "idle" => Some(Self::Idle),
            "timer" => Some(Self::Timer),
            "interaction" => Some(Self::Interaction),
            "immediate" => Some(Self::Immediate),
            "hover" => Some(Self::Hover),
            "viewport" => Some(Self::Viewport),
            _ => None,
        }
    }

    const fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Timer => "timer",
            Self::Interaction => "interaction",
            Self::Immediate => "immediate",
            Self::Hover => "hover",
            Self::Viewport => "viewport",
        }
    }
}

#[derive(Debug, Clone)]
struct ParsedParameter {
    expression: String,
    start: usize,
}

type ReferenceTriggerValidator = fn(OnTriggerType, &[ParsedParameter]) -> Result<(), String>;

/// Parses a `hydrate never` deferred trigger.
pub fn parse_never_trigger(
    param: &html::BlockParameter,
    triggers: &mut DeferredBlockTriggers,
    errors: &mut Vec<ParseError>,
) {
    let expression = &param.expression;
    let source_span = &param.source_span;
    let prefetch_span = get_prefetch_span(expression, source_span);
    let hydrate_span = get_hydrate_span(expression, source_span);

    let Some(never_index) = expression.find("never") else {
        errors.push(ParseError::new(
            source_span.clone(),
            "Could not find \"never\" keyword in expression",
        ));
        return;
    };

    let never_source_span = ParseSourceSpan::new(
        source_span.start.move_by(never_index as isize),
        source_span
            .start
            .move_by((never_index + "never".len()) as isize),
    );

    if triggers.has(DeferredTriggerKey::Never) {
        errors.push(ParseError::new(
            source_span.clone(),
            "Duplicate \"never\" trigger is not allowed",
        ));
    } else {
        triggers.set_never(NeverDeferredTrigger::new(
            Some(never_source_span),
            source_span.clone(),
            prefetch_span,
            None,
            hydrate_span,
        ));
    }
}

/// Parses a `when` deferred trigger.
pub fn parse_when_trigger(
    param: &html::BlockParameter,
    binding_parser: &mut BindingParser<'_>,
    triggers: &mut DeferredBlockTriggers,
    errors: &mut Vec<ParseError>,
) {
    let expression = &param.expression;
    let source_span = &param.source_span;
    let prefetch_span = get_prefetch_span(expression, source_span);
    let hydrate_span = get_hydrate_span(expression, source_span);

    let Some(when_index) = expression.find("when") else {
        errors.push(ParseError::new(
            source_span.clone(),
            "Could not find \"when\" keyword in expression",
        ));
        return;
    };

    let when_source_span = ParseSourceSpan::new(
        source_span.start.move_by(when_index as isize),
        source_span
            .start
            .move_by((when_index + "when".len()) as isize),
    );

    let start_opt = get_trigger_parameters_start(expression, when_index + 1);
    let slice = match start_opt {
        Some(start) => (&expression[start..], start),
        None => ("", expression.len()),
    };
    let parsed = binding_parser.parse_binding(
        slice.0,
        false,
        source_span,
        source_span.start.offset + slice.1,
    );

    if triggers.has(DeferredTriggerKey::When) {
        errors.push(ParseError::new(
            source_span.clone(),
            "Duplicate \"when\" trigger is not allowed",
        ));
    } else {
        triggers.set_when(BoundDeferredTrigger::new(
            parsed,
            source_span.clone(),
            prefetch_span,
            when_source_span,
            hydrate_span,
        ));
    }
}

/// Parses an `on` deferred trigger list.
pub fn parse_on_trigger(
    param: &html::BlockParameter,
    binding_parser: &mut BindingParser<'_>,
    triggers: &mut DeferredBlockTriggers,
    errors: &mut Vec<ParseError>,
    _placeholder: Option<&DeferredBlockPlaceholder>,
) {
    let expression = &param.expression;
    let source_span = &param.source_span;
    let prefetch_span = get_prefetch_span(expression, source_span);
    let hydrate_span = get_hydrate_span(expression, source_span);

    let Some(on_index) = expression.find("on") else {
        errors.push(ParseError::new(
            source_span.clone(),
            "Could not find \"on\" keyword in expression",
        ));
        return;
    };

    let on_source_span = ParseSourceSpan::new(
        source_span.start.move_by(on_index as isize),
        source_span.start.move_by((on_index + "on".len()) as isize),
    );

    let start = get_trigger_parameters_start(expression, on_index + 1).unwrap_or(expression.len());
    let is_hydration_trigger = expression.starts_with("hydrate");
    let validator: ReferenceTriggerValidator = if is_hydration_trigger {
        validate_hydrate_reference_based_trigger
    } else {
        validate_plain_reference_based_trigger
    };

    let mut parser = OnTriggerParser::new(
        expression,
        binding_parser,
        start,
        source_span,
        triggers,
        errors,
        validator,
        is_hydration_trigger,
        prefetch_span,
        on_source_span,
        hydrate_span,
    );
    parser.parse();
}

fn get_prefetch_span(expression: &str, source_span: &ParseSourceSpan) -> Option<ParseSourceSpan> {
    if !expression.starts_with("prefetch") {
        return None;
    }
    Some(ParseSourceSpan::new(
        source_span.start.clone(),
        source_span.start.move_by("prefetch".len() as isize),
    ))
}

fn get_hydrate_span(expression: &str, source_span: &ParseSourceSpan) -> Option<ParseSourceSpan> {
    if !expression.starts_with("hydrate") {
        return None;
    }
    Some(ParseSourceSpan::new(
        source_span.start.clone(),
        source_span.start.move_by("hydrate".len() as isize),
    ))
}

struct OnTriggerParser<'a, 'b> {
    index: usize,
    tokens: Vec<Token>,
    expression: &'a str,
    binding_parser: &'a mut BindingParser<'b>,
    start: usize,
    span: &'a ParseSourceSpan,
    triggers: &'a mut DeferredBlockTriggers,
    errors: &'a mut Vec<ParseError>,
    validator: ReferenceTriggerValidator,
    is_hydration_trigger: bool,
    prefetch_span: Option<ParseSourceSpan>,
    on_source_span: ParseSourceSpan,
    hydrate_span: Option<ParseSourceSpan>,
}

impl<'a, 'b> OnTriggerParser<'a, 'b> {
    #[allow(clippy::too_many_arguments)]
    fn new(
        expression: &'a str,
        binding_parser: &'a mut BindingParser<'b>,
        start: usize,
        span: &'a ParseSourceSpan,
        triggers: &'a mut DeferredBlockTriggers,
        errors: &'a mut Vec<ParseError>,
        validator: ReferenceTriggerValidator,
        is_hydration_trigger: bool,
        prefetch_span: Option<ParseSourceSpan>,
        on_source_span: ParseSourceSpan,
        hydrate_span: Option<ParseSourceSpan>,
    ) -> Self {
        let slice = if start <= expression.len() {
            &expression[start..]
        } else {
            ""
        };
        let tokens = Lexer::new().tokenize(slice);
        Self {
            index: 0,
            tokens,
            expression,
            binding_parser,
            start,
            span,
            triggers,
            errors,
            validator,
            is_hydration_trigger,
            prefetch_span,
            on_source_span,
            hydrate_span,
        }
    }

    fn parse(&mut self) {
        while !self.tokens.is_empty() && self.index < self.tokens.len() {
            let token = self.token().clone();

            if !token.is_identifier() {
                self.unexpected_token(&token);
                break;
            }

            if self.is_followed_by_or_last(CHAR_COMMA) {
                self.consume_trigger(&token, &[]);
                self.advance();
            } else if self.is_followed_by_or_last(CHAR_LPAREN) {
                self.advance(); // Advance to opening paren
                let prev_errors = self.errors.len();
                let parameters = self.consume_parameters();
                if self.errors.len() != prev_errors {
                    break;
                }
                self.consume_trigger(&token, &parameters);
                self.advance(); // Advance past closing paren
            } else if self.index < self.tokens.len() - 1 {
                let next_tok = self.tokens[self.index + 1].clone();
                self.unexpected_token(&next_tok);
            }

            self.advance();
        }
    }

    fn advance(&mut self) {
        self.index += 1;
    }

    fn is_followed_by_or_last(&self, ch: u32) -> bool {
        if self.index == self.tokens.len() - 1 {
            return true;
        }
        self.tokens[self.index + 1].is_character(ch)
    }

    fn token(&self) -> &Token {
        &self.tokens[self.index.min(self.tokens.len() - 1)]
    }

    fn consume_trigger(&mut self, identifier: &Token, parameters: &[ParsedParameter]) {
        let first_token_idx = self.tokens[0].index;
        let trigger_name_start_span = self.span.start.move_by(
            (self.start + identifier.index).saturating_sub(first_token_idx) as isize,
        );
        let name_span = ParseSourceSpan::new(
            trigger_name_start_span.clone(),
            trigger_name_start_span.move_by(identifier.str_value.len() as isize),
        );
        let end_span = trigger_name_start_span
            .move_by(self.token().end.saturating_sub(identifier.index) as isize);

        let is_first_trigger = identifier.index == 0;
        let on_source_span = is_first_trigger.then(|| self.on_source_span.clone());
        let prefetch_source_span = if is_first_trigger {
            self.prefetch_span.clone()
        } else {
            None
        };
        let hydrate_source_span = if is_first_trigger {
            self.hydrate_span.clone()
        } else {
            None
        };
        let source_span = ParseSourceSpan::new(
            if is_first_trigger {
                self.span.start.clone()
            } else {
                trigger_name_start_span
            },
            end_span,
        );

        let ident_str = identifier.to_string();
        let result: Result<(), String> = match OnTriggerType::from_ident(&ident_str) {
            Some(OnTriggerType::Idle) => create_idle_trigger(
                parameters,
                name_span,
                source_span.clone(),
                prefetch_source_span,
                on_source_span,
                hydrate_source_span,
            )
            .map(|t| {
                if self.triggers.has(DeferredTriggerKey::Idle) {
                    self.errors.push(ParseError::new(
                        source_span,
                        "Duplicate \"idle\" trigger is not allowed",
                    ));
                } else {
                    self.triggers.set_idle(t);
                }
            }),
            Some(OnTriggerType::Timer) => create_timer_trigger(
                parameters,
                name_span,
                source_span.clone(),
                self.prefetch_span.clone(),
                Some(self.on_source_span.clone()),
                self.hydrate_span.clone(),
            )
            .map(|t| {
                if self.triggers.has(DeferredTriggerKey::Timer) {
                    self.errors.push(ParseError::new(
                        source_span,
                        "Duplicate \"timer\" trigger is not allowed",
                    ));
                } else {
                    self.triggers.set_timer(t);
                }
            }),
            Some(OnTriggerType::Interaction) => create_interaction_trigger(
                parameters,
                name_span,
                source_span.clone(),
                self.prefetch_span.clone(),
                Some(self.on_source_span.clone()),
                self.hydrate_span.clone(),
                self.validator,
            )
            .map(|t| {
                if self.triggers.has(DeferredTriggerKey::Interaction) {
                    self.errors.push(ParseError::new(
                        source_span,
                        "Duplicate \"interaction\" trigger is not allowed",
                    ));
                } else {
                    self.triggers.set_interaction(t);
                }
            }),
            Some(OnTriggerType::Immediate) => create_immediate_trigger(
                parameters,
                name_span,
                source_span.clone(),
                self.prefetch_span.clone(),
                Some(self.on_source_span.clone()),
                self.hydrate_span.clone(),
            )
            .map(|t| {
                if self.triggers.has(DeferredTriggerKey::Immediate) {
                    self.errors.push(ParseError::new(
                        source_span,
                        "Duplicate \"immediate\" trigger is not allowed",
                    ));
                } else {
                    self.triggers.set_immediate(t);
                }
            }),
            Some(OnTriggerType::Hover) => create_hover_trigger(
                parameters,
                name_span,
                source_span.clone(),
                self.prefetch_span.clone(),
                Some(self.on_source_span.clone()),
                self.hydrate_span.clone(),
                self.validator,
            )
            .map(|t| {
                if self.triggers.has(DeferredTriggerKey::Hover) {
                    self.errors.push(ParseError::new(
                        source_span,
                        "Duplicate \"hover\" trigger is not allowed",
                    ));
                } else {
                    self.triggers.set_hover(t);
                }
            }),
            Some(OnTriggerType::Viewport) => create_viewport_trigger(
                self.start,
                self.is_hydration_trigger,
                self.binding_parser,
                parameters,
                name_span,
                source_span.clone(),
                self.prefetch_span.clone(),
                Some(self.on_source_span.clone()),
                self.hydrate_span.clone(),
                self.validator,
            )
            .map(|t| {
                if self.triggers.has(DeferredTriggerKey::Viewport) {
                    self.errors.push(ParseError::new(
                        source_span,
                        "Duplicate \"viewport\" trigger is not allowed",
                    ));
                } else {
                    self.triggers.set_viewport(t);
                }
            }),
            None => Err(format!("Unrecognized trigger type \"{identifier}\"")),
        };

        if let Err(msg) = result {
            self.error(identifier, msg);
        }
    }

    fn consume_parameters(&mut self) -> Vec<ParsedParameter> {
        let mut parameters: Vec<ParsedParameter> = Vec::new();

        if !self.token().is_character(CHAR_LPAREN) {
            let tok = self.token().clone();
            self.unexpected_token(&tok);
            return parameters;
        }

        self.advance();

        let mut comma_delim_stack: Vec<u32> = Vec::new();
        let mut tokens: Vec<Token> = Vec::new();

        while self.index < self.tokens.len() {
            let token = self.token().clone();

            if token.is_character(CHAR_RPAREN) && comma_delim_stack.is_empty() {
                if !tokens.is_empty() {
                    parameters.push(ParsedParameter {
                        expression: self.token_range_text(&tokens),
                        start: tokens[0].index,
                    });
                }
                break;
            }

            if token.token_type == TokenType::Character
                && let Some(closer) = comma_delimited_closer(token.num_value as u32)
            {
                comma_delim_stack.push(closer);
            }

            if let Some(&expected_closer) = comma_delim_stack.last()
                && token.is_character(expected_closer)
            {
                comma_delim_stack.pop();
            }

            if comma_delim_stack.is_empty() && token.is_character(CHAR_COMMA) && !tokens.is_empty()
            {
                parameters.push(ParsedParameter {
                    expression: self.token_range_text(&tokens),
                    start: tokens[0].index,
                });
                self.advance();
                tokens.clear();
                continue;
            }

            tokens.push(token);
            self.advance();
        }

        if !self.token().is_character(CHAR_RPAREN) || !comma_delim_stack.is_empty() {
            let tok = self.token().clone();
            self.error(&tok, "Unexpected end of expression");
        }

        if self.index < self.tokens.len() - 1
            && !self.tokens[self.index + 1].is_character(CHAR_COMMA)
        {
            let next_tok = self.tokens[self.index + 1].clone();
            self.unexpected_token(&next_tok);
        }

        parameters
    }

    fn token_range_text(&self, tokens: &[Token]) -> String {
        if tokens.is_empty() {
            return String::new();
        }
        let from = self.start + tokens[0].index;
        let to = self.start + tokens[tokens.len() - 1].end;
        self.expression[from..to].to_string()
    }

    fn error(&mut self, token: &Token, message: impl Into<String>) {
        let new_start = self.span.start.move_by((self.start + token.index) as isize);
        let new_end = new_start.move_by((token.end.saturating_sub(token.index)) as isize);
        self.errors
            .push(ParseError::new(ParseSourceSpan::new(new_start, new_end), message));
    }

    fn unexpected_token(&mut self, token: &Token) {
        self.error(token, format!("Unexpected token \"{token}\""));
    }
}

fn create_idle_trigger(
    parameters: &[ParsedParameter],
    name_span: ParseSourceSpan,
    source_span: ParseSourceSpan,
    prefetch_span: Option<ParseSourceSpan>,
    on_source_span: Option<ParseSourceSpan>,
    hydrate_span: Option<ParseSourceSpan>,
) -> Result<IdleDeferredTrigger, String> {
    if parameters.len() > 1 {
        return Err(format!(
            "\"{}\" trigger can only have zero or one parameters",
            OnTriggerType::Idle.as_str()
        ));
    }

    let timeout = if let Some(first) = parameters.first() {
        let Some(parsed) = parse_deferred_time(&first.expression) else {
            return Err(format!(
                "Could not parse time value of trigger \"{}\"",
                OnTriggerType::Idle.as_str()
            ));
        };
        Some(parsed)
    } else {
        None
    };

    Ok(IdleDeferredTrigger::new(
        name_span,
        source_span,
        prefetch_span,
        on_source_span,
        hydrate_span,
        timeout,
    ))
}

fn create_timer_trigger(
    parameters: &[ParsedParameter],
    name_span: ParseSourceSpan,
    source_span: ParseSourceSpan,
    prefetch_span: Option<ParseSourceSpan>,
    on_source_span: Option<ParseSourceSpan>,
    hydrate_span: Option<ParseSourceSpan>,
) -> Result<TimerDeferredTrigger, String> {
    if parameters.len() != 1 {
        return Err(format!(
            "\"{}\" trigger must have exactly one parameter",
            OnTriggerType::Timer.as_str()
        ));
    }

    let Some(delay) = parse_deferred_time(&parameters[0].expression) else {
        return Err(format!(
            "Could not parse time value of trigger \"{}\"",
            OnTriggerType::Timer.as_str()
        ));
    };

    Ok(TimerDeferredTrigger::new(
        delay,
        name_span,
        source_span,
        prefetch_span,
        on_source_span,
        hydrate_span,
    ))
}

fn create_immediate_trigger(
    parameters: &[ParsedParameter],
    name_span: ParseSourceSpan,
    source_span: ParseSourceSpan,
    prefetch_span: Option<ParseSourceSpan>,
    on_source_span: Option<ParseSourceSpan>,
    hydrate_span: Option<ParseSourceSpan>,
) -> Result<ImmediateDeferredTrigger, String> {
    if !parameters.is_empty() {
        return Err(format!(
            "\"{}\" trigger cannot have parameters",
            OnTriggerType::Immediate.as_str()
        ));
    }

    Ok(ImmediateDeferredTrigger::new(
        Some(name_span),
        source_span,
        prefetch_span,
        on_source_span,
        hydrate_span,
    ))
}

fn create_hover_trigger(
    parameters: &[ParsedParameter],
    name_span: ParseSourceSpan,
    source_span: ParseSourceSpan,
    prefetch_span: Option<ParseSourceSpan>,
    on_source_span: Option<ParseSourceSpan>,
    hydrate_span: Option<ParseSourceSpan>,
    validator: ReferenceTriggerValidator,
) -> Result<HoverDeferredTrigger, String> {
    validator(OnTriggerType::Hover, parameters)?;
    Ok(HoverDeferredTrigger::new(
        parameters.first().map(|p| p.expression.clone()),
        name_span,
        source_span,
        prefetch_span,
        on_source_span,
        hydrate_span,
    ))
}

fn create_interaction_trigger(
    parameters: &[ParsedParameter],
    name_span: ParseSourceSpan,
    source_span: ParseSourceSpan,
    prefetch_span: Option<ParseSourceSpan>,
    on_source_span: Option<ParseSourceSpan>,
    hydrate_span: Option<ParseSourceSpan>,
    validator: ReferenceTriggerValidator,
) -> Result<InteractionDeferredTrigger, String> {
    validator(OnTriggerType::Interaction, parameters)?;
    Ok(InteractionDeferredTrigger::new(
        parameters.first().map(|p| p.expression.clone()),
        name_span,
        source_span,
        prefetch_span,
        on_source_span,
        hydrate_span,
    ))
}

#[allow(clippy::too_many_arguments)]
fn create_viewport_trigger(
    start: usize,
    is_hydration_trigger: bool,
    binding_parser: &mut BindingParser<'_>,
    parameters: &[ParsedParameter],
    name_span: ParseSourceSpan,
    source_span: ParseSourceSpan,
    prefetch_span: Option<ParseSourceSpan>,
    on_source_span: Option<ParseSourceSpan>,
    hydrate_span: Option<ParseSourceSpan>,
    validator: ReferenceTriggerValidator,
) -> Result<ViewportDeferredTrigger, String> {
    validator(OnTriggerType::Viewport, parameters)?;

    let (reference, options) = if parameters.is_empty() {
        (None, None)
    } else if !parameters[0].expression.starts_with('{') {
        (Some(parameters[0].expression.clone()), None)
    } else {
        let parsed = binding_parser.parse_binding(
            &parameters[0].expression,
            false,
            &source_span,
            source_span.start.offset + start + parameters[0].start,
        );

        let AST::LiteralMap(map) = parsed.ast else {
            return Err(
                "Options parameter of the \"viewport\" trigger must be an object literal"
                    .to_string(),
            );
        };

        if map
            .keys
            .iter()
            .any(|k| matches!(k, LiteralMapKey::Spread(_)))
        {
            return Err("Spread operator are not allowed in this context".to_string());
        }

        if map
            .keys
            .iter()
            .any(|k| matches!(k, LiteralMapKey::Property(p) if p.key == "root"))
        {
            return Err(
                "The \"root\" option is not supported in the options parameter of the \"viewport\" trigger"
                    .to_string(),
            );
        }

        let trigger_index = map
            .keys
            .iter()
            .position(|k| matches!(k, LiteralMapKey::Property(p) if p.key == "trigger"));

        if let Some(idx) = trigger_index {
            let value = &map.values[idx];
            let AST::PropertyRead(prop_read) = value else {
                return Err(
                    "\"trigger\" option of the \"viewport\" trigger must be an identifier"
                        .to_string(),
                );
            };
            if !matches!(*prop_read.receiver, AST::ImplicitReceiver(_)) {
                return Err(
                    "\"trigger\" option of the \"viewport\" trigger must be an identifier"
                        .to_string(),
                );
            }

            let reference_name = prop_read.name.clone();
            let filtered_keys = map
                .keys
                .into_iter()
                .enumerate()
                .filter_map(|(i, k)| (i != idx).then_some(k))
                .collect();
            let filtered_values = map
                .values
                .into_iter()
                .enumerate()
                .filter_map(|(i, v)| (i != idx).then_some(v))
                .collect();
            (
                Some(reference_name),
                Some(LiteralMap::new(
                    map.span,
                    map.source_span,
                    filtered_keys,
                    filtered_values,
                )),
            )
        } else {
            (None, Some(map))
        }
    };

    if is_hydration_trigger && reference.is_some() {
        return Err("\"viewport\" hydration trigger cannot have a \"trigger\"".to_string());
    }
    if let Some(opts) = &options
        && let Some(dynamic_node) = DynamicAstValidator::find_dynamic_node(opts)
    {
        return Err(format!(
            "Options of the \"viewport\" trigger must be an object literal containing only literal values, but \"{}\" was found",
            ast_constructor_name(&dynamic_node)
        ));
    }

    Ok(ViewportDeferredTrigger::new(
        reference,
        options,
        name_span,
        source_span,
        prefetch_span,
        on_source_span,
        hydrate_span,
    ))
}

fn validate_plain_reference_based_trigger(
    trigger_type: OnTriggerType,
    parameters: &[ParsedParameter],
) -> Result<(), String> {
    if parameters.len() > 1 {
        return Err(format!(
            "\"{}\" trigger can only have zero or one parameters",
            trigger_type.as_str()
        ));
    }
    Ok(())
}

fn validate_hydrate_reference_based_trigger(
    trigger_type: OnTriggerType,
    parameters: &[ParsedParameter],
) -> Result<(), String> {
    if trigger_type == OnTriggerType::Viewport {
        if parameters.len() > 1 {
            return Err(format!(
                "Hydration trigger \"{}\" cannot have more than one parameter",
                trigger_type.as_str()
            ));
        }
        return Ok(());
    }

    if !parameters.is_empty() {
        return Err(format!(
            "Hydration trigger \"{}\" cannot have parameters",
            trigger_type.as_str()
        ));
    }
    Ok(())
}

/// Returns the byte index within `value` (at or after `start_position`) at which trigger parameters
/// start, or `None` if no separator followed by non-whitespace is found.
pub fn get_trigger_parameters_start(value: &str, start_position: usize) -> Option<usize> {
    if start_position >= value.len() {
        return None;
    }
    let mut has_found_separator = false;
    for (rel_idx, ch) in value[start_position..].char_indices() {
        if ch.is_whitespace() {
            has_found_separator = true;
        } else if has_found_separator {
            return Some(start_position + rel_idx);
        }
    }
    None
}

/// Parses a deferred trigger time expression (`^\d+\.?\d*(ms|s)?$`) into milliseconds.
pub fn parse_deferred_time(value: &str) -> Option<f64> {
    let (num_part, multiplier) = if let Some(stripped) = value.strip_suffix("ms") {
        (stripped, 1.0)
    } else if let Some(stripped) = value.strip_suffix('s') {
        (stripped, 1000.0)
    } else {
        (value, 1.0)
    };

    let bytes = num_part.as_bytes();
    let &first = bytes.first()?;
    if !first.is_ascii_digit() {
        return None;
    }

    let mut seen_dot = false;
    for &b in &bytes[1..] {
        if b == b'.' {
            if seen_dot {
                return None;
            }
            seen_dot = true;
        } else if !b.is_ascii_digit() {
            return None;
        }
    }

    let parsed = num_part.parse::<f64>().ok()?;
    Some(parsed * multiplier)
}

#[derive(Default)]
struct DynamicAstValidator {
    dynamic_node: Option<AST>,
}

impl DynamicAstValidator {
    fn find_dynamic_node(map: &LiteralMap) -> Option<AST> {
        let mut validator = Self::default();
        let ast = AST::LiteralMap(map.clone());
        validator.visit(&ast);
        validator.dynamic_node
    }
}

impl RecursiveAstVisitor for DynamicAstValidator {
    fn visit(&mut self, ast: &AST) {
        if !matches!(
            ast,
            AST::LiteralPrimitive(_) | AST::LiteralArray(_) | AST::LiteralMap(_)
        ) {
            self.dynamic_node = Some(ast.clone());
        } else {
            walk_ast_dispatch(self, ast);
        }
    }
}

fn ast_constructor_name(ast: &AST) -> &'static str {
    match ast {
        AST::EmptyExpr(_) => "EmptyExpr",
        AST::ImplicitReceiver(_) => "ImplicitReceiver",
        AST::ThisReceiver(_) => "ThisReceiver",
        AST::Chain(_) => "Chain",
        AST::Conditional(_) => "Conditional",
        AST::PropertyRead(_) => "PropertyRead",
        AST::SafePropertyRead(_) => "SafePropertyRead",
        AST::KeyedRead(_) => "KeyedRead",
        AST::SafeKeyedRead(_) => "SafeKeyedRead",
        AST::BindingPipe(_) => "BindingPipe",
        AST::LiteralPrimitive(_) => "LiteralPrimitive",
        AST::LiteralArray(_) => "LiteralArray",
        AST::SpreadElement(_) => "SpreadElement",
        AST::LiteralMap(_) => "LiteralMap",
        AST::Interpolation(_) => "Interpolation",
        AST::Binary(_) => "Binary",
        AST::Unary(_) => "Unary",
        AST::PrefixNot(_) => "PrefixNot",
        AST::TypeofExpression(_) => "TypeofExpression",
        AST::VoidExpression(_) => "VoidExpression",
        AST::NonNullAssert(_) => "NonNullAssert",
        AST::Call(_) => "Call",
        AST::SafeCall(_) => "SafeCall",
        AST::TaggedTemplateLiteral(_) => "TaggedTemplateLiteral",
        AST::TemplateLiteral(_) => "TemplateLiteral",
        AST::TemplateLiteralElement(_) => "TemplateLiteralElement",
        AST::ParenthesizedExpression(_) => "ParenthesizedExpression",
        AST::ArrowFunction(_) => "ArrowFunction",
        AST::RegularExpressionLiteral(_) => "RegularExpressionLiteral",
    }
}
