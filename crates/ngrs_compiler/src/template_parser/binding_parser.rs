//! Template and host binding parser.
//!
//! Reference: `_submodules/angular/packages/compiler/src/template_parser/binding_parser.ts`

use indexmap::IndexMap;

use crate::core::SecurityContext;
pub use crate::directive_matching::calc_possible_security_contexts;
use crate::expression_parser::ast::{
    AST, ASTWithSource, AbsoluteSourceSpan, BindingType, BoundElementProperty, ParsedEvent,
    ParsedEventType, ParsedProperty, ParsedPropertyType, ParsedVariable, TemplateBinding,
};
use crate::expression_parser::parser::{InterpolatedToken, Parser};
use crate::ml_parser::lexer::InterpolationConfig;
use crate::ml_parser::tags::{merge_ns_and_name, split_ns_name};
use crate::ml_parser::tokens::{Token as MlToken, TokenType as MlTokenType};
use crate::schema::ElementSchemaRegistry;
use crate::util::{
    ParseError, ParseErrorLevel, ParseSourceSpan, namespace_css_variable, split_at_colon,
    split_at_period,
};

const PROPERTY_PARTS_SEPARATOR: char = '.';
const ATTRIBUTE_PREFIX: &str = "attr";
const ANIMATE_PREFIX: &str = "animate";
const CLASS_PREFIX: &str = "class";
const STYLE_PREFIX: &str = "style";
const TEMPLATE_ATTR_PREFIX: &str = "*";
const LEGACY_ANIMATE_PROP_PREFIX: &str = "animate-";

/// Ordered map of directive/component host property bindings (`{ [key: string]: string }`).
pub type HostProperties = IndexMap<String, String>;

/// Ordered map of directive/component host event listeners (`{ [key: string]: string }`).
pub type HostListeners = IndexMap<String, String>;

/// Two-element `[attribute_name, attribute_value]` pair used for directive selector matching.
pub type MatchableAttr = [String; 2];

/// Parsed target and event name from an event listener key (e.g. `"window:resize"`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedEventListenerName {
    pub event_name: String,
    pub target: Option<String>,
}

/// Parsed trigger name and phase from a legacy animation event key (e.g. `"trigger.done"`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedLegacyAnimationEventName {
    pub event_name: String,
    pub phase: Option<String>,
}

/// Parses bindings in Angular templates and in directive/component host metadata.
pub struct BindingParser<'a> {
    expr_parser: &'a Parser,
    schema_registry: &'a dyn ElementSchemaRegistry,
    enable_css_var_namespacing: bool,
    pub errors: Vec<ParseError>,
}

impl<'a> BindingParser<'a> {
    pub fn new(
        expr_parser: &'a Parser,
        schema_registry: &'a dyn ElementSchemaRegistry,
        errors: Vec<ParseError>,
    ) -> Self {
        Self {
            expr_parser,
            schema_registry,
            enable_css_var_namespacing: false,
            errors,
        }
    }

    /// Configures whether `[style.--*]` bindings inject Angular 22+ `%NS%` namespace placeholders.
    #[must_use]
    pub const fn with_css_var_namespacing(mut self, enable: bool) -> Self {
        self.enable_css_var_namespacing = enable;
        self
    }

    /// Updates whether `[style.--*]` bindings inject Angular 22+ `%NS%` namespace placeholders.
    pub fn set_enable_css_var_namespacing(&mut self, enable: bool) {
        self.enable_css_var_namespacing = enable;
    }

    /// Returns whether `[style.--*]` bindings inject Angular 22+ `%NS%` namespace placeholders.
    pub const fn enable_css_var_namespacing(&self) -> bool {
        self.enable_css_var_namespacing
    }

    /// Returns the underlying expression [`Parser`].
    pub const fn expr_parser(&self) -> &'a Parser {
        self.expr_parser
    }

    /// Returns the [`ElementSchemaRegistry`] used for property validation and security contexts.
    pub fn schema_registry(&self) -> &'a dyn ElementSchemaRegistry {
        self.schema_registry
    }

    /// Returns the active [`InterpolationConfig`] (`{{` / `}}`).
    pub fn get_interpolation_config(&self) -> InterpolationConfig {
        InterpolationConfig::default()
    }

    /// Parses directive/component host property bindings into [`ParsedProperty`] nodes.
    pub fn create_bound_host_properties<I, K, V>(
        &mut self,
        properties: I,
        source_span: &ParseSourceSpan,
    ) -> Option<Vec<ParsedProperty>>
    where
        I: IntoIterator<Item = (K, V)>,
        K: AsRef<str>,
        V: AsRef<str>,
    {
        let mut bound_props = Vec::new();
        let mut matchable_attrs = Vec::new();
        for (prop_name, expression) in properties {
            self.parse_property_binding(
                prop_name.as_ref(),
                expression.as_ref(),
                true,
                false,
                source_span,
                source_span.start.offset,
                None,
                &mut matchable_attrs,
                &mut bound_props,
                source_span,
            );
        }
        Some(bound_props)
    }

    /// Parses directive/component host property bindings and converts them to
    /// [`BoundElementProperty`] ASTs with resolved binding types and security contexts.
    pub fn create_directive_host_property_asts<I, K, V>(
        &mut self,
        properties: I,
        element_selector: Option<&str>,
        source_span: &ParseSourceSpan,
    ) -> Option<Vec<BoundElementProperty>>
    where
        I: IntoIterator<Item = (K, V)>,
        K: AsRef<str>,
        V: AsRef<str>,
    {
        let bound_props = self.create_bound_host_properties(properties, source_span)?;
        Some(
            bound_props
                .iter()
                .map(|prop| self.create_bound_element_property(element_selector, prop, false, true))
                .collect(),
        )
    }

    /// Parses directive/component host event listeners into [`ParsedEvent`] ASTs.
    pub fn create_directive_host_event_asts<I, K, V>(
        &mut self,
        host_listeners: I,
        source_span: &ParseSourceSpan,
    ) -> Option<Vec<ParsedEvent>>
    where
        I: IntoIterator<Item = (K, V)>,
        K: AsRef<str>,
        V: AsRef<str>,
    {
        let mut target_events = Vec::new();
        let mut matchable_attrs = Vec::new();
        for (prop_name, expression) in host_listeners {
            self.parse_event(
                prop_name.as_ref(),
                expression.as_ref(),
                false,
                source_span,
                source_span,
                &mut matchable_attrs,
                &mut target_events,
                source_span,
            );
        }
        Some(target_events)
    }

    /// Parses an interpolated string (e.g. `"Hello {{name}}"`), returning `None` if no
    /// interpolation delimiters (`{{` ... `}}`) are present.
    pub fn parse_interpolation(
        &mut self,
        value: &str,
        source_span: &ParseSourceSpan,
        interpolated_tokens: Option<&[MlToken]>,
    ) -> Option<ASTWithSource> {
        if !value.contains("{{") {
            return None;
        }
        let absolute_offset = source_span.full_start.offset;
        let converted = interpolated_tokens.map(convert_interpolated_tokens);
        let ast = self.expr_parser.parse_interpolation(
            value,
            source_span,
            absolute_offset,
            converted.as_deref(),
        )?;
        self.errors.extend(ast.errors.iter().cloned());
        Some(ast)
    }

    /// Similar to [`Self::parse_interpolation`], but treats `expression` as a single expression
    /// inside `{{` and `}}` (used for parsing ICU switch expressions).
    pub fn parse_interpolation_expression(
        &mut self,
        expression: &str,
        source_span: &ParseSourceSpan,
    ) -> ASTWithSource {
        let absolute_offset = source_span.start.offset;
        let ast =
            self.expr_parser
                .parse_interpolation_expression(expression, source_span, absolute_offset);
        self.errors.extend(ast.errors.iter().cloned());
        ast
    }

    /// Parses the bindings in a structural directive microsyntax expression (e.g. `*ngIf`,
    /// `*ngFor="let item of items; index as i"`), populating `target_matchable_attrs`,
    /// `target_props`, and `target_vars`.
    #[allow(clippy::too_many_arguments)]
    pub fn parse_inline_template_binding(
        &mut self,
        tpl_key: &str,
        tpl_value: &str,
        source_span: &ParseSourceSpan,
        absolute_value_offset: usize,
        target_matchable_attrs: &mut Vec<MatchableAttr>,
        target_props: &mut Vec<ParsedProperty>,
        target_vars: &mut Vec<ParsedVariable>,
        is_ivy_ast: bool,
    ) {
        let absolute_key_offset = source_span.start.offset + TEMPLATE_ATTR_PREFIX.len();
        let bindings = self.parse_template_bindings(
            tpl_key,
            tpl_value,
            source_span,
            absolute_key_offset,
            absolute_value_offset,
        );

        for binding in bindings {
            let binding_span = move_parse_source_span(source_span, binding.source_span());
            let key = binding.key().source.clone();
            let key_span = move_parse_source_span(source_span, binding.key().span);

            match binding {
                TemplateBinding::Variable(var_binding) => {
                    let value = var_binding
                        .value
                        .as_ref()
                        .map_or_else(|| "$implicit".to_string(), |v| v.source.clone());
                    let value_span = var_binding
                        .value
                        .as_ref()
                        .map(|v| move_parse_source_span(source_span, v.span));
                    target_vars.push(ParsedVariable::new(
                        key,
                        value,
                        binding_span,
                        key_span,
                        value_span,
                    ));
                }
                TemplateBinding::Expression(expr_binding) => {
                    if let Some(value_ast) = expr_binding.value {
                        let src_span = if is_ivy_ast {
                            &binding_span
                        } else {
                            source_span
                        };
                        let value_span =
                            move_parse_source_span(source_span, value_ast.ast.source_span());
                        self.parse_property_ast(
                            &key,
                            value_ast,
                            false,
                            src_span,
                            &key_span,
                            Some(&value_span),
                            target_matchable_attrs,
                            target_props,
                        );
                    } else {
                        target_matchable_attrs.push([key.clone(), String::new()]);
                        self.parse_literal_attr(
                            &key,
                            None,
                            &key_span,
                            absolute_value_offset,
                            None,
                            target_matchable_attrs,
                            target_props,
                            &key_span,
                        );
                    }
                }
            }
        }
    }

    fn parse_template_bindings(
        &mut self,
        tpl_key: &str,
        tpl_value: &str,
        source_span: &ParseSourceSpan,
        absolute_key_offset: usize,
        absolute_value_offset: usize,
    ) -> Vec<TemplateBinding> {
        let bindings_result = self.expr_parser.parse_template_bindings(
            tpl_key,
            tpl_value,
            source_span,
            absolute_key_offset,
            absolute_value_offset,
        );
        self.errors.extend(bindings_result.errors);
        for warning in bindings_result.warnings {
            self.report_error(warning, source_span, ParseErrorLevel::Warning);
        }
        bindings_result.template_bindings
    }

    /// Parses a literal attribute (or `@trigger` legacy animation attribute).
    #[allow(clippy::too_many_arguments)]
    pub fn parse_literal_attr(
        &mut self,
        name: &str,
        value: Option<&str>,
        source_span: &ParseSourceSpan,
        absolute_offset: usize,
        value_span: Option<&ParseSourceSpan>,
        target_matchable_attrs: &mut Vec<MatchableAttr>,
        target_props: &mut Vec<ParsedProperty>,
        key_span: &ParseSourceSpan,
    ) {
        if is_legacy_animation_label(name) {
            let stripped_name = &name[1..];
            let shifted_key_span = move_parse_source_span(
                key_span,
                AbsoluteSourceSpan::new(key_span.start.offset + 1, key_span.end.offset),
            );
            if value.is_some_and(|v| !v.is_empty()) {
                self.report_error(
                    "Assigning animation triggers via @prop=\"exp\" attributes with an expression is invalid. Use property bindings (e.g. [@prop]=\"exp\") or use an attribute without a value (e.g. @prop) instead.",
                    source_span,
                    ParseErrorLevel::ERROR_LEVEL,
                );
            }
            self.parse_legacy_animation(
                stripped_name,
                value,
                source_span,
                absolute_offset,
                &shifted_key_span,
                value_span,
                target_matchable_attrs,
                target_props,
            );
        } else {
            target_props.push(ParsedProperty::new(
                name,
                self.expr_parser
                    .wrap_literal_primitive(value, "", absolute_offset),
                ParsedPropertyType::LiteralAttr,
                source_span.clone(),
                key_span.clone(),
                value_span.cloned(),
            ));
        }
    }

    /// Parses a bound property (`[prop]="expr"`, `bind-prop="expr"`, `[(prop)]="expr"`,
    /// `[@trigger]="expr"`, `animate-trigger="expr"`, `[animate.enter]="expr"`).
    #[allow(clippy::too_many_arguments)]
    pub fn parse_property_binding(
        &mut self,
        name: &str,
        expression: &str,
        is_host: bool,
        is_part_of_assignment_binding: bool,
        source_span: &ParseSourceSpan,
        absolute_offset: usize,
        value_span: Option<&ParseSourceSpan>,
        target_matchable_attrs: &mut Vec<MatchableAttr>,
        target_props: &mut Vec<ParsedProperty>,
        key_span: &ParseSourceSpan,
    ) {
        if name.is_empty() {
            self.report_error(
                "Property name is missing in binding",
                source_span,
                ParseErrorLevel::Error,
            );
        }

        let mut is_legacy_animation_prop = false;
        let mut effective_name = name;
        let mut effective_key_span = key_span.clone();

        if let Some(stripped) = name.strip_prefix(LEGACY_ANIMATE_PROP_PREFIX) {
            is_legacy_animation_prop = true;
            effective_name = stripped;
            effective_key_span = move_parse_source_span(
                key_span,
                AbsoluteSourceSpan::new(
                    key_span.start.offset + LEGACY_ANIMATE_PROP_PREFIX.len(),
                    key_span.end.offset,
                ),
            );
        } else if is_legacy_animation_label(name) {
            is_legacy_animation_prop = true;
            effective_name = &name[1..];
            effective_key_span = move_parse_source_span(
                key_span,
                AbsoluteSourceSpan::new(key_span.start.offset + 1, key_span.end.offset),
            );
        }

        if is_legacy_animation_prop {
            self.parse_legacy_animation(
                effective_name,
                Some(expression),
                source_span,
                absolute_offset,
                &effective_key_span,
                value_span,
                target_matchable_attrs,
                target_props,
            );
        } else if effective_name
            .strip_prefix(ANIMATE_PREFIX)
            .is_some_and(|rest| rest.starts_with(PROPERTY_PARTS_SEPARATOR))
        {
            let ast = self.parse_binding(
                expression,
                is_host,
                value_span.unwrap_or(source_span),
                absolute_offset,
            );
            self.parse_animation(
                effective_name,
                ast,
                source_span,
                &effective_key_span,
                value_span,
                target_matchable_attrs,
                target_props,
            );
        } else {
            let ast = self.parse_binding(
                expression,
                is_host,
                value_span.unwrap_or(source_span),
                absolute_offset,
            );
            self.parse_property_ast(
                effective_name,
                ast,
                is_part_of_assignment_binding,
                source_span,
                &effective_key_span,
                value_span,
                target_matchable_attrs,
                target_props,
            );
        }
    }

    /// Parses an interpolated attribute value (e.g. `title="Hello {{name}}"`).
    /// Returns `true` if the value contained interpolation and was added to `target_props`.
    #[allow(clippy::too_many_arguments)]
    pub fn parse_property_interpolation(
        &mut self,
        name: &str,
        value: &str,
        source_span: &ParseSourceSpan,
        value_span: Option<&ParseSourceSpan>,
        target_matchable_attrs: &mut Vec<MatchableAttr>,
        target_props: &mut Vec<ParsedProperty>,
        key_span: &ParseSourceSpan,
        interpolated_tokens: Option<&[MlToken]>,
    ) -> bool {
        if let Some(expr) =
            self.parse_interpolation(value, value_span.unwrap_or(source_span), interpolated_tokens)
        {
            self.parse_property_ast(
                name,
                expr,
                false,
                source_span,
                key_span,
                value_span,
                target_matchable_attrs,
                target_props,
            );
            true
        } else {
            false
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn parse_property_ast(
        &mut self,
        name: &str,
        ast: ASTWithSource,
        is_part_of_assignment_binding: bool,
        source_span: &ParseSourceSpan,
        key_span: &ParseSourceSpan,
        value_span: Option<&ParseSourceSpan>,
        target_matchable_attrs: &mut Vec<MatchableAttr>,
        target_props: &mut Vec<ParsedProperty>,
    ) {
        target_matchable_attrs.push([
            name.to_string(),
            ast.source.clone().unwrap_or_default(),
        ]);
        let prop_type = if is_part_of_assignment_binding {
            ParsedPropertyType::TwoWay
        } else {
            ParsedPropertyType::Default
        };
        target_props.push(ParsedProperty::new(
            name,
            ast,
            prop_type,
            source_span.clone(),
            key_span.clone(),
            value_span.cloned(),
        ));
    }

    #[allow(clippy::too_many_arguments)]
    fn parse_animation(
        &mut self,
        name: &str,
        ast: ASTWithSource,
        source_span: &ParseSourceSpan,
        key_span: &ParseSourceSpan,
        value_span: Option<&ParseSourceSpan>,
        target_matchable_attrs: &mut Vec<MatchableAttr>,
        target_props: &mut Vec<ParsedProperty>,
    ) {
        target_matchable_attrs.push([
            name.to_string(),
            ast.source.clone().unwrap_or_default(),
        ]);
        target_props.push(ParsedProperty::new(
            name,
            ast,
            ParsedPropertyType::Animation,
            source_span.clone(),
            key_span.clone(),
            value_span.cloned(),
        ));
    }

    #[allow(clippy::too_many_arguments)]
    fn parse_legacy_animation(
        &mut self,
        name: &str,
        expression: Option<&str>,
        source_span: &ParseSourceSpan,
        absolute_offset: usize,
        key_span: &ParseSourceSpan,
        value_span: Option<&ParseSourceSpan>,
        target_matchable_attrs: &mut Vec<MatchableAttr>,
        target_props: &mut Vec<ParsedProperty>,
    ) {
        if name.is_empty() {
            self.report_error(
                "Animation trigger is missing",
                source_span,
                ParseErrorLevel::Error,
            );
        }

        // When a `@trigger` is not paired with a non-empty expression, default to `'undefined'`.
        let expr_str = match expression {
            Some(s) if !s.is_empty() => s,
            _ => "undefined",
        };
        let ast = self.parse_binding(
            expr_str,
            false,
            value_span.unwrap_or(source_span),
            absolute_offset,
        );
        target_matchable_attrs.push([
            name.to_string(),
            ast.source.clone().unwrap_or_default(),
        ]);
        target_props.push(ParsedProperty::new(
            name,
            ast,
            ParsedPropertyType::LegacyAnimation,
            source_span.clone(),
            key_span.clone(),
            value_span.cloned(),
        ));
    }

    /// Parses a binding expression (using `parse_simple_binding` for host bindings or
    /// `parse_binding` for template bindings).
    pub fn parse_binding(
        &mut self,
        value: &str,
        is_host_binding: bool,
        source_span: &ParseSourceSpan,
        absolute_offset: usize,
    ) -> ASTWithSource {
        let ast = if is_host_binding {
            self.expr_parser
                .parse_simple_binding(value, source_span, absolute_offset)
        } else {
            self.expr_parser
                .parse_binding(value, source_span, absolute_offset)
        };
        self.errors.extend(ast.errors.iter().cloned());
        ast
    }

    /// Converts a [`ParsedProperty`] into a [`BoundElementProperty`], resolving `[attr.*]`,
    /// `[class.*]`, `[style.*]`, `[style.prop.unit]`, `--css-var` namespacing, `[animate.*]`,
    /// legacy `[@trigger]`, DOM property mapping, schema validation, and [`SecurityContext`].
    pub fn create_bound_element_property(
        &mut self,
        element_selector: Option<&str>,
        bound_prop: &ParsedProperty,
        skip_validation: bool,
        map_property_name: bool,
    ) -> BoundElementProperty {
        if bound_prop.is_legacy_animation {
            return BoundElementProperty::new(
                bound_prop.name.clone(),
                BindingType::LegacyAnimation,
                SecurityContext::None,
                bound_prop.expression.clone(),
                None,
                bound_prop.source_span.clone(),
                Some(bound_prop.key_span.clone()),
                bound_prop.value_span.clone(),
            );
        }

        let mut unit: Option<String> = None;
        let mut binding_type = BindingType::Property;
        let mut bound_property_name: Option<String> = None;
        let parts: Vec<&str> = bound_prop.name.split(PROPERTY_PARTS_SEPARATOR).collect();
        let mut security_contexts: Vec<SecurityContext> = Vec::new();

        // Check for special cases (prefix attr, class, style, animate).
        if parts.len() > 1 {
            if parts[0] == ATTRIBUTE_PREFIX {
                let mut attr_name = parts[1..].join(".");
                if !skip_validation || attr_name.starts_with(':') {
                    self.validate_property_or_attribute_name(
                        &attr_name,
                        &bound_prop.source_span,
                        true,
                    );
                }
                security_contexts = calc_possible_security_contexts(
                    self.schema_registry,
                    element_selector,
                    &attr_name,
                    true,
                );

                if let Some(ns_separator_idx) = attr_name.find(':') {
                    let ns = &attr_name[..ns_separator_idx];
                    let name = &attr_name[ns_separator_idx + 1..];
                    attr_name = merge_ns_and_name(ns, name);
                }

                bound_property_name = Some(attr_name);
                binding_type = BindingType::Attribute;
            } else if parts[0] == CLASS_PREFIX {
                // Class names can contain dots (e.g. `px-3.5`), so everything after the prefix is the name.
                bound_property_name = Some(parts[1..].join("."));
                binding_type = BindingType::Class;
                security_contexts = vec![SecurityContext::None];
            } else if parts[0] == STYLE_PREFIX {
                unit = if parts.len() > 2 {
                    Some(parts[2].to_string())
                } else {
                    None
                };
                let bound_name = parts[1];
                if !bound_name.starts_with("--") || !self.enable_css_var_namespacing {
                    bound_property_name = Some(bound_name.to_string());
                } else {
                    bound_property_name = Some(namespace_css_variable(bound_name));
                }
                binding_type = BindingType::Style;
                security_contexts = vec![SecurityContext::Style];
            } else if parts[0] == ANIMATE_PREFIX {
                bound_property_name = Some(bound_prop.name.clone());
                binding_type = BindingType::Animation;
                security_contexts = vec![SecurityContext::None];
            }
        }

        // If not a special prefix case, use the full property name.
        if bound_property_name.is_none() {
            let mapped_prop_name = self.schema_registry.get_mapped_prop_name(&bound_prop.name);
            let prop_name = if map_property_name {
                mapped_prop_name.to_string()
            } else {
                bound_prop.name.clone()
            };
            let (ns, name) = split_ns_name(&prop_name, false);
            if ns.is_some() {
                binding_type = BindingType::Attribute;
            } else {
                binding_type = if bound_prop.property_type == ParsedPropertyType::TwoWay {
                    BindingType::TwoWay
                } else {
                    BindingType::Property
                };
            }
            security_contexts = calc_possible_security_contexts(
                self.schema_registry,
                element_selector,
                mapped_prop_name,
                binding_type == BindingType::Attribute,
            );
            if let Some(ns) = ns {
                if !skip_validation || name.to_lowercase().starts_with("on") {
                    self.validate_property_or_attribute_name(
                        &format!("{ns}:{name}"),
                        &bound_prop.source_span,
                        true,
                    );
                }
            } else if !skip_validation || prop_name.starts_with(':') {
                self.validate_property_or_attribute_name(
                    mapped_prop_name,
                    &bound_prop.source_span,
                    false,
                );
            }
            bound_property_name = Some(prop_name);
        }

        BoundElementProperty::new(
            bound_property_name.unwrap_or_default(),
            binding_type,
            security_contexts
                .first()
                .copied()
                .unwrap_or(SecurityContext::None),
            bound_prop.expression.clone(),
            unit,
            bound_prop.source_span.clone(),
            Some(bound_prop.key_span.clone()),
            bound_prop.value_span.clone(),
        )
    }

    /// Parses an event binding (`(click)="..."`, `(window:resize)="..."`, `(keydown.enter)="..."`,
    /// `(@trigger.done)="..."`, `(animate.enter)="..."`, or the event side of `[(prop)]="..."`).
    #[allow(clippy::too_many_arguments)]
    pub fn parse_event(
        &mut self,
        name: &str,
        expression: &str,
        is_assignment_event: bool,
        source_span: &ParseSourceSpan,
        handler_span: &ParseSourceSpan,
        target_matchable_attrs: &mut Vec<MatchableAttr>,
        target_events: &mut Vec<ParsedEvent>,
        key_span: &ParseSourceSpan,
    ) {
        if name.is_empty() {
            self.report_error(
                "Event name is missing in binding",
                source_span,
                ParseErrorLevel::Error,
            );
        }

        if is_legacy_animation_label(name) {
            let stripped_name = &name[1..];
            let shifted_key_span = move_parse_source_span(
                key_span,
                AbsoluteSourceSpan::new(key_span.start.offset + 1, key_span.end.offset),
            );
            self.parse_legacy_animation_event(
                stripped_name,
                expression,
                source_span,
                handler_span,
                target_events,
                &shifted_key_span,
            );
        } else {
            self.parse_regular_event(
                name,
                expression,
                is_assignment_event,
                source_span,
                handler_span,
                target_matchable_attrs,
                target_events,
                key_span,
            );
        }
    }

    /// Calculates possible [`SecurityContext`] values for `prop_name` on elements matching `selector`.
    pub fn calc_possible_security_contexts(
        &self,
        selector: &str,
        prop_name: &str,
        is_attribute: bool,
    ) -> Vec<SecurityContext> {
        let prop = self.schema_registry.get_mapped_prop_name(prop_name);
        calc_possible_security_contexts(self.schema_registry, Some(selector), prop, is_attribute)
    }

    /// Splits `"target:eventName"` into `(target, eventName)` (or `(None, raw_name)` if no `:`).
    pub fn parse_event_listener_name(&self, raw_name: &str) -> ParsedEventListenerName {
        let [target, event_name] = split_at_colon(raw_name, [None, Some(raw_name)]);
        ParsedEventListenerName {
            event_name: event_name.unwrap_or(raw_name).to_string(),
            target: target.map(str::to_string),
        }
    }

    /// Splits `"triggerName.phase"` into `(event_name, lowercased_phase)`.
    pub fn parse_legacy_animation_event_name(
        &self,
        raw_name: &str,
    ) -> ParsedLegacyAnimationEventName {
        let matches = split_at_period(raw_name, [Some(raw_name), None]);
        ParsedLegacyAnimationEventName {
            event_name: matches[0].unwrap_or(raw_name).to_string(),
            phase: matches[1].map(str::to_lowercase),
        }
    }

    fn parse_legacy_animation_event(
        &mut self,
        name: &str,
        expression: &str,
        source_span: &ParseSourceSpan,
        handler_span: &ParseSourceSpan,
        target_events: &mut Vec<ParsedEvent>,
        key_span: &ParseSourceSpan,
    ) {
        let ParsedLegacyAnimationEventName { event_name, phase } =
            self.parse_legacy_animation_event_name(name);
        let ast = self.parse_action(expression, handler_span);
        target_events.push(ParsedEvent::new(
            event_name.clone(),
            phase.clone(),
            ParsedEventType::LegacyAnimation,
            ast,
            source_span.clone(),
            handler_span.clone(),
            key_span.clone(),
        ));

        if event_name.is_empty() {
            self.report_error(
                "Animation event name is missing in binding",
                source_span,
                ParseErrorLevel::Error,
            );
        }
        match phase.as_deref() {
            Some(p) if !p.is_empty() => {
                if p != "start" && p != "done" {
                    self.report_error(
                        format!(
                            "The provided animation output phase value \"{p}\" for \"@{event_name}\" is not supported (use start or done)"
                        ),
                        source_span,
                        ParseErrorLevel::Error,
                    );
                }
            }
            _ => {
                self.report_error(
                    format!(
                        "The animation trigger output event (@{event_name}) is missing its phase value name (start or done are currently supported)"
                    ),
                    source_span,
                    ParseErrorLevel::Error,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn parse_regular_event(
        &mut self,
        name: &str,
        expression: &str,
        is_assignment_event: bool,
        source_span: &ParseSourceSpan,
        handler_span: &ParseSourceSpan,
        target_matchable_attrs: &mut Vec<MatchableAttr>,
        target_events: &mut Vec<ParsedEvent>,
        key_span: &ParseSourceSpan,
    ) {
        let ParsedEventListenerName { event_name, target } = self.parse_event_listener_name(name);
        let prev_error_count = self.errors.len();
        let ast = self.parse_action(expression, handler_span);
        let is_valid = self.errors.len() == prev_error_count;
        target_matchable_attrs.push([
            name.to_string(),
            ast.source.clone().unwrap_or_default(),
        ]);

        // Don't validate assignment events if there were already parsing errors.
        if is_assignment_event && is_valid && !Self::is_allowed_assignment_event(&ast.ast) {
            self.report_error(
                "Unsupported expression in a two-way binding",
                source_span,
                ParseErrorLevel::Error,
            );
        }

        let mut event_type = if is_assignment_event {
            ParsedEventType::TwoWay
        } else {
            ParsedEventType::Regular
        };
        if name
            .strip_prefix(ANIMATE_PREFIX)
            .is_some_and(|rest| rest.starts_with(PROPERTY_PARTS_SEPARATOR))
        {
            event_type = ParsedEventType::Animation;
        }

        target_events.push(ParsedEvent::new(
            event_name,
            target,
            event_type,
            ast,
            source_span.clone(),
            handler_span.clone(),
            key_span.clone(),
        ));
    }

    fn parse_action(&mut self, value: &str, source_span: &ParseSourceSpan) -> ASTWithSource {
        let absolute_offset = source_span.start.offset;
        let ast = self
            .expr_parser
            .parse_action(value, source_span, absolute_offset);
        self.errors.extend(ast.errors.iter().cloned());
        if matches!(ast.ast, AST::EmptyExpr(_)) {
            self.report_error(
                "Empty expressions are not allowed",
                source_span,
                ParseErrorLevel::Error,
            );
            return self
                .expr_parser
                .wrap_literal_primitive(Some("ERROR"), source_span, absolute_offset);
        }
        ast
    }

    fn report_error(
        &mut self,
        message: impl Into<String>,
        source_span: &ParseSourceSpan,
        level: ParseErrorLevel,
    ) {
        self.errors
            .push(ParseError::with_level(source_span.clone(), message, level));
    }

    fn validate_property_or_attribute_name(
        &mut self,
        prop_name: &str,
        source_span: &ParseSourceSpan,
        is_attr: bool,
    ) {
        let report = if is_attr {
            self.schema_registry.validate_attribute(prop_name)
        } else {
            self.schema_registry.validate_property(prop_name)
        };
        if report.error
            && let Some(msg) = report.msg
        {
            self.report_error(msg, source_span, ParseErrorLevel::Error);
        }
    }

    fn is_allowed_assignment_event(ast: &AST) -> bool {
        match ast {
            AST::NonNullAssert(n) => Self::is_allowed_assignment_event(&n.expression),
            AST::Call(c)
                if c.args.len() == 1
                    && matches!(
                        c.receiver.as_ref(),
                        AST::PropertyRead(pr)
                            if pr.name == "$any"
                                && matches!(pr.receiver.as_ref(), AST::ImplicitReceiver(_))
                    ) =>
            {
                Self::is_allowed_assignment_event(&c.args[0])
            }
            AST::PropertyRead(_) | AST::KeyedRead(_) => !has_recursive_safe_receiver(ast),
            _ => false,
        }
    }
}

impl ParseErrorLevel {
    const ERROR_LEVEL: Self = Self::Error;
}

fn has_recursive_safe_receiver(ast: &AST) -> bool {
    match ast {
        AST::SafePropertyRead(_) | AST::SafeKeyedRead(_) => true,
        AST::ParenthesizedExpression(p) => has_recursive_safe_receiver(&p.expression),
        AST::PropertyRead(p) => has_recursive_safe_receiver(&p.receiver),
        AST::KeyedRead(k) => has_recursive_safe_receiver(&k.receiver),
        AST::Call(c) => has_recursive_safe_receiver(&c.receiver),
        _ => false,
    }
}

fn is_legacy_animation_label(name: &str) -> bool {
    name.starts_with('@')
}

fn convert_interpolated_tokens(tokens: &[MlToken]) -> Vec<InterpolatedToken> {
    tokens
        .iter()
        .map(|t| InterpolatedToken {
            is_encoded_entity: t.token_type == MlTokenType::EncodedEntity,
            parts: t.parts.clone(),
            source_span: t.source_span.clone(),
        })
        .collect()
}

/// Computes a new [`ParseSourceSpan`] relative to `source_span` using byte offsets from `absolute_span`.
fn move_parse_source_span(
    source_span: &ParseSourceSpan,
    absolute_span: AbsoluteSourceSpan,
) -> ParseSourceSpan {
    let start_diff = absolute_span.start as isize - source_span.start.offset as isize;
    let end_diff = absolute_span.end as isize - source_span.end.offset as isize;
    ParseSourceSpan::with_full_start(
        source_span.start.move_by(start_diff),
        source_span.end.move_by(end_diff),
        source_span.full_start.move_by(start_diff),
        source_span.details.clone(),
    )
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::expression_parser::lexer::Lexer;
    use crate::schema::DomElementSchemaRegistry;
    use crate::util::{ParseLocation, ParseSourceFile};

    fn make_span(content: &str, start: usize, end: usize) -> ParseSourceSpan {
        let file = Arc::new(ParseSourceFile::new(content, "test.html"));
        ParseSourceSpan::new(
            ParseLocation::new(Arc::clone(&file), start, 0, start),
            ParseLocation::new(file, end, 0, end),
        )
    }

    fn with_parser<F, R>(f: F) -> R
    where
        F: FnOnce(&mut BindingParser<'_>) -> R,
    {
        let expr_parser = Parser::new(Lexer);
        let registry = DomElementSchemaRegistry;
        let mut binding_parser = BindingParser::new(&expr_parser, &registry, Vec::new());
        f(&mut binding_parser)
    }

    #[test]
    fn parses_regular_and_mapped_property_bindings() {
        with_parser(|bp| {
            let span = make_span(r#"<div [tabindex]="tabIdx"></div>"#, 5, 24);
            let key_span = make_span(r#"<div [tabindex]="tabIdx"></div>"#, 6, 14);
            let val_span = make_span(r#"<div [tabindex]="tabIdx"></div>"#, 17, 23);

            let mut matchable = Vec::new();
            let mut props = Vec::new();
            bp.parse_property_binding(
                "tabindex",
                "tabIdx",
                false,
                false,
                &span,
                17,
                Some(&val_span),
                &mut matchable,
                &mut props,
                &key_span,
            );

            assert!(bp.errors.is_empty());
            assert_eq!(matchable, vec![["tabindex".to_string(), "tabIdx".to_string()]]);
            assert_eq!(props.len(), 1);
            assert_eq!(props[0].property_type, ParsedPropertyType::Default);

            let bep = bp.create_bound_element_property(Some("div"), &props[0], false, true);
            assert_eq!(bep.name, "tabIndex");
            assert_eq!(bep.binding_type, BindingType::Property);
            assert_eq!(bep.security_context, SecurityContext::None);
            assert_eq!(bep.unit, None);

            let unmapped_bep =
                bp.create_bound_element_property(Some("div"), &props[0], false, false);
            assert_eq!(unmapped_bep.name, "tabindex");
        });
    }

    #[test]
    fn parses_attr_class_style_and_css_variable_bindings() {
        with_parser(|bp| {
            let span = make_span("<div></div>", 0, 11);
            let mut matchable = Vec::new();
            let mut props = Vec::new();

            // [attr.aria-label]="label"
            bp.parse_property_binding(
                "attr.aria-label",
                "label",
                false,
                false,
                &span,
                0,
                None,
                &mut matchable,
                &mut props,
                &span,
            );
            // [attr.xlink:href]="iconUrl"
            bp.parse_property_binding(
                "attr.xlink:href",
                "iconUrl",
                false,
                false,
                &span,
                0,
                None,
                &mut matchable,
                &mut props,
                &span,
            );
            // [class.px-3.5]="isPadded"
            bp.parse_property_binding(
                "class.px-3.5",
                "isPadded",
                false,
                false,
                &span,
                0,
                None,
                &mut matchable,
                &mut props,
                &span,
            );
            // [style.width.px]="w"
            bp.parse_property_binding(
                "style.width.px",
                "w",
                false,
                false,
                &span,
                0,
                None,
                &mut matchable,
                &mut props,
                &span,
            );
            // [style.--accent]="color"
            bp.parse_property_binding(
                "style.--accent",
                "color",
                false,
                false,
                &span,
                0,
                None,
                &mut matchable,
                &mut props,
                &span,
            );
            // [style.--global--theme]="theme"
            bp.parse_property_binding(
                "style.--global--theme",
                "theme",
                false,
                false,
                &span,
                0,
                None,
                &mut matchable,
                &mut props,
                &span,
            );

            assert!(bp.errors.is_empty());

            let attr_bep = bp.create_bound_element_property(Some("div"), &props[0], false, true);
            assert_eq!(attr_bep.binding_type, BindingType::Attribute);
            assert_eq!(attr_bep.name, "aria-label");
            assert_eq!(attr_bep.security_context, SecurityContext::None);

            let ns_attr_bep =
                bp.create_bound_element_property(Some(":svg:a"), &props[1], false, true);
            assert_eq!(ns_attr_bep.binding_type, BindingType::Attribute);
            assert_eq!(ns_attr_bep.name, ":xlink:href");
            assert_eq!(ns_attr_bep.security_context, SecurityContext::Url);

            let class_bep = bp.create_bound_element_property(Some("div"), &props[2], false, true);
            assert_eq!(class_bep.binding_type, BindingType::Class);
            assert_eq!(class_bep.name, "px-3.5");
            assert_eq!(class_bep.security_context, SecurityContext::None);

            let style_bep = bp.create_bound_element_property(Some("div"), &props[3], false, true);
            assert_eq!(style_bep.binding_type, BindingType::Style);
            assert_eq!(style_bep.name, "width");
            assert_eq!(style_bep.unit.as_deref(), Some("px"));
            assert_eq!(style_bep.security_context, SecurityContext::Style);

            let css_var_bep = bp.create_bound_element_property(Some("div"), &props[4], false, true);
            assert_eq!(css_var_bep.binding_type, BindingType::Style);
            assert_eq!(css_var_bep.name, "--accent");
            assert_eq!(css_var_bep.security_context, SecurityContext::Style);

            let global_var_bep =
                bp.create_bound_element_property(Some("div"), &props[5], false, true);
            assert_eq!(global_var_bep.binding_type, BindingType::Style);
            assert_eq!(global_var_bep.name, "--global--theme");

            bp.set_enable_css_var_namespacing(true);
            let ns_css_var_bep =
                bp.create_bound_element_property(Some("div"), &props[4], false, true);
            assert_eq!(ns_css_var_bep.name, "--%NS%accent");
            let ns_global_var_bep =
                bp.create_bound_element_property(Some("div"), &props[5], false, true);
            assert_eq!(ns_global_var_bep.name, "--theme");
        });
    }

    #[test]
    fn parses_animations_and_legacy_animations() {
        with_parser(|bp| {
            let span = make_span("<div></div>", 0, 11);
            let mut matchable = Vec::new();
            let mut props = Vec::new();

            bp.parse_property_binding(
                "animate.enter",
                "'fade-in'",
                false,
                false,
                &span,
                0,
                None,
                &mut matchable,
                &mut props,
                &span,
            );
            bp.parse_property_binding(
                "@fade",
                "state",
                false,
                false,
                &span,
                0,
                None,
                &mut matchable,
                &mut props,
                &span,
            );
            bp.parse_literal_attr(
                "@slide",
                Some(""),
                &span,
                0,
                None,
                &mut matchable,
                &mut props,
                &span,
            );

            assert!(bp.errors.is_empty());
            assert_eq!(props[0].property_type, ParsedPropertyType::Animation);
            assert!(props[0].is_animation);
            let anim_bep = bp.create_bound_element_property(Some("div"), &props[0], false, true);
            assert_eq!(anim_bep.binding_type, BindingType::Animation);
            assert_eq!(anim_bep.name, "animate.enter");

            assert_eq!(props[1].property_type, ParsedPropertyType::LegacyAnimation);
            assert!(props[1].is_legacy_animation);
            assert_eq!(props[1].name, "fade");
            let legacy_bep = bp.create_bound_element_property(Some("div"), &props[1], false, true);
            assert_eq!(legacy_bep.binding_type, BindingType::LegacyAnimation);
            assert_eq!(legacy_bep.name, "fade");

            assert_eq!(props[2].property_type, ParsedPropertyType::LegacyAnimation);
            assert_eq!(props[2].name, "slide");
            assert_eq!(props[2].expression.source.as_deref(), Some("undefined"));

            // Literal @trigger="exp" with non-empty value reports an error.
            bp.parse_literal_attr(
                "@bad",
                Some("expr"),
                &span,
                0,
                None,
                &mut matchable,
                &mut props,
                &span,
            );
            assert_eq!(bp.errors.len(), 1);
            assert!(bp.errors[0].msg.contains("Assigning animation triggers via @prop=\"exp\""));
        });
    }

    #[test]
    fn parses_interpolations_and_property_interpolations() {
        with_parser(|bp| {
            let span = make_span("Hello {{ user.name }}!", 0, 22);
            let ast = bp
                .parse_interpolation("Hello {{ user.name }}!", &span, None)
                .expect("expected interpolation AST");
            assert!(bp.errors.is_empty());
            let AST::Interpolation(interp) = &ast.ast else {
                panic!("expected AST::Interpolation");
            };
            assert_eq!(interp.strings, vec!["Hello ", "!"]);
            assert_eq!(interp.expressions.len(), 1);

            // Plain text returns None / false
            assert!(bp.parse_interpolation("plain text", &span, None).is_none());

            let mut matchable = Vec::new();
            let mut props = Vec::new();
            assert!(!bp.parse_property_interpolation(
                "title",
                "plain",
                &span,
                None,
                &mut matchable,
                &mut props,
                &span,
                None,
            ));
            assert!(props.is_empty());

            assert!(bp.parse_property_interpolation(
                "title",
                "Hi {{ name }}",
                &span,
                None,
                &mut matchable,
                &mut props,
                &span,
                None,
            ));
            assert_eq!(props.len(), 1);
            assert_eq!(props[0].name, "title");

            // ICU switch expression
            let icu_ast = bp.parse_interpolation_expression("count", &span);
            assert!(matches!(icu_ast.ast, AST::Interpolation(_)));
        });
    }

    #[test]
    fn parses_events_animation_events_and_two_way_validation() {
        with_parser(|bp| {
            let span = make_span("<div></div>", 0, 11);
            let mut matchable = Vec::new();
            let mut events = Vec::new();

            // Regular event and key event
            bp.parse_event(
                "click",
                "onClick($event)",
                false,
                &span,
                &span,
                &mut matchable,
                &mut events,
                &span,
            );
            bp.parse_event(
                "window:keydown.enter",
                "onEnter()",
                false,
                &span,
                &span,
                &mut matchable,
                &mut events,
                &span,
            );
            // Modern animation event
            bp.parse_event(
                "animate.leave",
                "onLeave($event)",
                false,
                &span,
                &span,
                &mut matchable,
                &mut events,
                &span,
            );
            // Legacy animation event
            bp.parse_event(
                "@fade.done",
                "onDone($event)",
                false,
                &span,
                &span,
                &mut matchable,
                &mut events,
                &span,
            );
            // Valid two-way assignment targets: property read, non-null assert, $any(...)
            bp.parse_event(
                "ngModelChange",
                "user.name!",
                true,
                &span,
                &span,
                &mut matchable,
                &mut events,
                &span,
            );
            bp.parse_event(
                "ngModelChange",
                "$any(user).name",
                true,
                &span,
                &span,
                &mut matchable,
                &mut events,
                &span,
            );

            assert!(bp.errors.is_empty(), "unexpected errors: {:?}", bp.errors);
            assert_eq!(events[0].name, "click");
            assert_eq!(events[0].target_or_phase, None);
            assert_eq!(events[0].event_type, ParsedEventType::Regular);

            assert_eq!(events[1].name, "keydown.enter");
            assert_eq!(events[1].target_or_phase.as_deref(), Some("window"));

            assert_eq!(events[2].name, "animate.leave");
            assert_eq!(events[2].event_type, ParsedEventType::Animation);

            assert_eq!(events[3].name, "fade");
            assert_eq!(events[3].target_or_phase.as_deref(), Some("done"));
            assert_eq!(events[3].event_type, ParsedEventType::LegacyAnimation);

            assert_eq!(events[4].event_type, ParsedEventType::TwoWay);
            assert_eq!(events[5].event_type, ParsedEventType::TwoWay);

            // Invalid two-way binding with safe navigation reports error
            bp.parse_event(
                "ngModelChange",
                "user?.name",
                true,
                &span,
                &span,
                &mut matchable,
                &mut events,
                &span,
            );
            assert_eq!(bp.errors.len(), 1);
            assert_eq!(bp.errors[0].msg, "Unsupported expression in a two-way binding");

            // Invalid legacy animation phase reports error
            bp.parse_event(
                "@fade.invalid",
                "onDone()",
                false,
                &span,
                &span,
                &mut matchable,
                &mut events,
                &span,
            );
            assert_eq!(bp.errors.len(), 2);
            assert!(bp.errors[1].msg.contains("is not supported (use start or done)"));
        });
    }

    #[test]
    fn parses_inline_template_microsyntax_bindings() {
        with_parser(|bp| {
            let tpl = r#"<div *ngFor="let item of items; index as i; trackBy: trackFn"></div>"#;
            // `*ngFor="..."` starts at offset 5, value starts at offset 13
            let span = make_span(tpl, 5, 61);
            let mut matchable = Vec::new();
            let mut props = Vec::new();
            let mut vars = Vec::new();

            bp.parse_inline_template_binding(
                "ngFor",
                "let item of items; index as i; trackBy: trackFn",
                &span,
                13,
                &mut matchable,
                &mut props,
                &mut vars,
                true,
            );

            assert!(bp.errors.is_empty(), "unexpected errors: {:?}", bp.errors);
            // Variables: `item` ($implicit) and `i` (index)
            assert_eq!(vars.len(), 2);
            assert_eq!(vars[0].name, "item");
            assert_eq!(vars[0].value, "$implicit");
            assert_eq!(vars[1].name, "i");
            assert_eq!(vars[1].value, "index");

            // Properties: `ngFor` (literal attr), `ngForOf` (`items`), `ngForTrackBy` (`trackFn`)
            assert_eq!(props.len(), 3);
            assert_eq!(props[0].name, "ngFor");
            assert!(props[0].is_literal);
            assert_eq!(props[1].name, "ngForOf");
            assert_eq!(props[1].expression.source.as_deref(), Some("items"));
            assert_eq!(props[2].name, "ngForTrackBy");
            assert_eq!(props[2].expression.source.as_deref(), Some("trackFn"));
        });
    }

    #[test]
    fn parses_host_bindings_and_rejects_pipes_in_host_properties() {
        with_parser(|bp| {
            let span = make_span("", 0, 0);
            let mut host_props = HostProperties::new();
            host_props.insert("class.active".to_string(), "isActive".to_string());
            host_props.insert("attr.role".to_string(), "'button'".to_string());

            let prop_asts = bp
                .create_directive_host_property_asts(&host_props, Some("div"), &span)
                .unwrap();
            assert!(bp.errors.is_empty());
            assert_eq!(prop_asts.len(), 2);
            assert_eq!(prop_asts[0].binding_type, BindingType::Class);
            assert_eq!(prop_asts[0].name, "active");
            assert_eq!(prop_asts[1].binding_type, BindingType::Attribute);
            assert_eq!(prop_asts[1].name, "role");

            let mut host_listeners = HostListeners::new();
            host_listeners.insert("click".to_string(), "handleClick($event)".to_string());
            let event_asts = bp
                .create_directive_host_event_asts(&host_listeners, &span)
                .unwrap();
            assert!(bp.errors.is_empty());
            assert_eq!(event_asts.len(), 1);
            assert_eq!(event_asts[0].name, "click");

            // Host property bindings use `parse_simple_binding` and disallow pipes
            let mut bad_host_props = HostProperties::new();
            bad_host_props.insert("title".to_string(), "name | uppercase".to_string());
            let _ = bp.create_bound_host_properties(&bad_host_props, &span);
            assert!(!bp.errors.is_empty());
            assert!(bp.errors[0].msg.contains("Host binding expression cannot contain pipes"));
        });
    }

    #[test]
    fn validates_security_contexts_and_event_attributes() {
        with_parser(|bp| {
            assert_eq!(
                bp.calc_possible_security_contexts("iframe", "src", false),
                vec![SecurityContext::ResourceUrl]
            );
            assert_eq!(
                bp.calc_possible_security_contexts("a", "href", false),
                vec![SecurityContext::Url]
            );
            assert_eq!(
                bp.calc_possible_security_contexts("div", "innerHTML", false),
                vec![SecurityContext::Html]
            );

            // Binding to `[onclick]` or `[attr.onclick]` triggers schema validation error
            let span = make_span(r#"<div [attr.onclick]="evil"></div>"#, 5, 26);
            let mut matchable = Vec::new();
            let mut props = Vec::new();
            bp.parse_property_binding(
                "attr.onclick",
                "evil",
                false,
                false,
                &span,
                0,
                None,
                &mut matchable,
                &mut props,
                &span,
            );
            let _ = bp.create_bound_element_property(Some("div"), &props[0], false, true);
            assert_eq!(bp.errors.len(), 1);
            assert!(bp.errors[0].msg.contains("Binding to event attribute 'onclick' is disallowed"));
        });
    }
}
