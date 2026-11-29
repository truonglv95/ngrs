//! Port of `@angular/compiler/src/typecheck/host_bindings.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/host_bindings.ts`

use crate::core::SecurityContext;
use crate::directive_matching::CssSelector;
use crate::expression_parser::ast::{
    AST, ASTWithSource, AbsoluteSourceSpan, BindingPipe, BindingType, Call, ImplicitReceiver,
    KeyedRead, LiteralPrimitive, LiteralPrimitiveValue, ParseSpan, ParsedEvent, ParsedEventType,
    PropertyRead, SafeCall, SafePropertyRead, ThisReceiver,
};
use crate::expression_parser::{Lexer, Parser};
use crate::render3::r3_ast::{BoundAttribute, BoundEvent, HostElement};
use crate::schema::DomElementSchemaRegistry;
use crate::template_parser::binding_parser::BindingParser;
use crate::util::ParseSourceSpan;

/// Comment attached to an AST node that serves as a guard to distinguish nodes used for type
/// checking host bindings from ones used for templates.
pub const HOST_BINDING_GUARD_COMMENT_TEXT: &str = "hostBindingsBlockGuard";

/// Kind of a [`StaticSourceNode`] (`'string' | 'identifier'`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StaticSourceNodeKind {
    String,
    Identifier,
}

/// A [`SourceNode`] representing a static string literal or identifier expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaticSourceNode {
    pub kind: StaticSourceNodeKind,
    /// Raw source code of the node (e.g. strings include the quotes).
    pub source: String,
    /// Actual text of the node (e.g. unescaped value inside quotes for strings).
    pub text: String,
    /// Location information about the node.
    pub source_span: ParseSourceSpan,
}

/// Information extracted from a host decorator or host object literal AST node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceNode {
    Static(StaticSourceNode),
    Unspecified { source_span: ParseSourceSpan },
}

impl SourceNode {
    pub fn source_span(&self) -> &ParseSourceSpan {
        match self {
            Self::Static(s) => &s.source_span,
            Self::Unspecified { source_span } => source_span,
        }
    }

    pub fn as_static_string(&self) -> Option<&StaticSourceNode> {
        match self {
            Self::Static(s) if s.kind == StaticSourceNodeKind::String => Some(s),
            _ => None,
        }
    }
}

/// A single binding inside the `host` object literal of a directive or component.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostObjectLiteralBinding {
    pub key: SourceNode,
    pub value: SourceNode,
    pub source_span: ParseSourceSpan,
}

/// A single binding declared by a `@HostListener` decorator on a class member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostListenerDecorator {
    pub event_name: Option<SourceNode>,
    pub member_name: StaticSourceNode,
    pub member_span: ParseSourceSpan,
    pub arguments: Vec<SourceNode>,
    pub decorator_span: ParseSourceSpan,
}

/// A single binding declared by a `@HostBinding` decorator on a class member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostBindingDecorator {
    pub member_name: StaticSourceNode,
    pub member_span: ParseSourceSpan,
    pub arguments: Vec<SourceNode>,
    pub decorator_span: ParseSourceSpan,
}

/// Kind of owner (`'component' | 'directive'`) passed to [`create_host_element`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HostElementOwnerType {
    Component,
    Directive,
}

impl HostElementOwnerType {
    pub const fn fallback_tag_name(self) -> &'static str {
        match self {
            Self::Component => "ng-component",
            Self::Directive => "ng-directive",
        }
    }
}

/// Creates a [`HostElement`] AST node representing the host element of a component or directive,
/// returning `None` if there are no valid bindings or listeners to check.
#[allow(clippy::needless_pass_by_value)]
pub fn create_host_element(
    r#type: HostElementOwnerType,
    selector: Option<&str>,
    name_span: ParseSourceSpan,
    host_object_literal_bindings: &[HostObjectLiteralBinding],
    host_binding_decorators: &[HostBindingDecorator],
    host_listener_decorators: &[HostListenerDecorator],
) -> Option<HostElement> {
    let mut bindings: Vec<BoundAttribute> = Vec::new();
    let mut listeners: Vec<BoundEvent> = Vec::new();

    let expr_parser = Parser::new(Lexer::new());
    let schema = DomElementSchemaRegistry;
    let mut parser: Option<BindingParser<'_>> = None;

    for binding in host_object_literal_bindings {
        let bp = parser.get_or_insert_with(|| BindingParser::new(&expr_parser, &schema, Vec::new()));
        let norm_binding = normalize_host_literal_binding(binding);
        create_node_from_host_literal_property(&norm_binding, bp, &mut bindings, &mut listeners);
    }

    for decorator in host_binding_decorators {
        let norm_dec = normalize_host_binding_decorator(decorator);
        create_node_from_binding_decorator(&norm_dec, &mut bindings);
    }

    for decorator in host_listener_decorators {
        let bp = parser.get_or_insert_with(|| BindingParser::new(&expr_parser, &schema, Vec::new()));
        let norm_dec = normalize_host_listener_decorator(decorator);
        create_node_from_listener_decorator(&norm_dec, bp, &mut listeners);
    }

    if bindings.is_empty() && listeners.is_empty() {
        return None;
    }

    let mut tag_names: Vec<String> = Vec::new();
    if let Some(sel_str) = selector
        && let Ok(parts) = CssSelector::parse(sel_str)
    {
        for part in parts {
            if let Some(el) = part.element {
                tag_names.push(el);
            }
        }
    }

    if tag_names.is_empty() {
        tag_names.push(r#type.fallback_tag_name().to_string());
    }

    let norm_name_span = trim_leading_ts_trivia_span(&name_span);
    Some(HostElement::new(
        tag_names,
        bindings,
        listeners,
        norm_name_span,
    ))
}

/// Creates a guard expression string used in `if` statements to distinguish TCB statements
/// checking host bindings from those checking templates (`"(true /*hostBindingsBlockGuard*/)"`).
pub fn create_host_bindings_block_guard() -> String {
    format!("(true /*{HOST_BINDING_GUARD_COMMENT_TEXT}*/)")
}

fn create_node_from_host_literal_property(
    binding: &HostObjectLiteralBinding,
    parser: &mut BindingParser<'_>,
    bindings: &mut Vec<BoundAttribute>,
    listeners: &mut Vec<BoundEvent>,
) {
    let (Some(key), Some(value)) = (binding.key.as_static_string(), binding.value.as_static_string())
    else {
        return;
    };

    if key.text.starts_with('[') && key.text.ends_with(']') && key.text.len() >= 2 {
        let inner = &key.text[1..key.text.len() - 1];
        let (attr_name, r#type) = infer_bound_attribute(inner);
        let mut ast = parser.parse_binding(
            &value.text,
            true,
            &value.source_span,
            value.source_span.start.offset,
        );
        if !ast.errors.is_empty() {
            return;
        }
        fixup_spans(&mut ast, value);
        bindings.push(BoundAttribute::new(
            attr_name,
            r#type,
            SecurityContext::None,
            ast,
            None,
            binding.source_span.clone(),
            key.source_span.clone(),
            Some(value.source_span.clone()),
            None,
        ));
    } else if key.text.starts_with('(') && key.text.ends_with(')') && key.text.len() >= 2 {
        let inner = &key.text[1..key.text.len() - 1];
        let mut events: Vec<ParsedEvent> = Vec::new();
        let mut matchable = Vec::new();
        parser.parse_event(
            inner,
            &value.text,
            false,
            &binding.source_span,
            &value.source_span,
            &mut matchable,
            &mut events,
            &key.source_span,
        );
        if events.is_empty() || !events[0].handler.errors.is_empty() {
            return;
        }
        let mut first = events.swap_remove(0);
        fixup_spans(&mut first.handler, value);
        listeners.push(BoundEvent::from_parsed_event(first));
    }
}

fn create_node_from_binding_decorator(
    decorator: &HostBindingDecorator,
    bindings: &mut Vec<BoundAttribute>,
) {
    let name_node: &StaticSourceNode = if decorator.arguments.is_empty() {
        &decorator.member_name
    } else if let Some(s) = decorator.arguments[0].as_static_string() {
        s
    } else {
        return;
    };

    let dummy_span = ParseSpan::new(0, 0);
    let property_start = decorator.member_span.start.offset;
    let receiver = AST::ThisReceiver(ThisReceiver::new(
        dummy_span,
        AbsoluteSourceSpan::new(property_start, property_start),
    ));
    let name_span = AbsoluteSourceSpan::new(
        name_node.source_span.start.offset,
        name_node.source_span.end.offset,
    );
    let read = match decorator.member_name.kind {
        StaticSourceNodeKind::String => AST::KeyedRead(KeyedRead::new(
            dummy_span,
            name_span,
            receiver,
            AST::LiteralPrimitive(LiteralPrimitive::new(
                dummy_span,
                name_span,
                LiteralPrimitiveValue::String(decorator.member_name.text.clone()),
            )),
        )),
        StaticSourceNodeKind::Identifier => AST::PropertyRead(PropertyRead::new(
            dummy_span,
            name_span,
            name_span,
            receiver,
            decorator.member_name.text.clone(),
        )),
    };

    let (attr_name, r#type) = infer_bound_attribute(&name_node.text);
    let wrapped = ASTWithSource {
        span: dummy_span,
        source_span: name_span,
        ast: read,
        source: None,
        location: crate::expression_parser::ast::AstLocation::Empty,
        errors: Vec::new(),
    };

    bindings.push(BoundAttribute::new(
        attr_name,
        r#type,
        SecurityContext::None,
        wrapped,
        None,
        decorator.decorator_span.clone(),
        name_node.source_span.clone(),
        Some(decorator.decorator_span.clone()),
        None,
    ));
}

fn create_node_from_listener_decorator(
    decorator: &HostListenerDecorator,
    parser: &mut BindingParser<'_>,
    listeners: &mut Vec<BoundEvent>,
) {
    let Some(event_name_node) = decorator
        .event_name
        .as_ref()
        .and_then(SourceNode::as_static_string)
    else {
        return;
    };

    let dummy_span = ParseSpan::new(0, 0);
    let mut arg_nodes: Vec<AST> = Vec::new();
    let method_start = decorator.member_span.start.offset;
    let method_receiver = AST::ThisReceiver(ThisReceiver::new(
        dummy_span,
        AbsoluteSourceSpan::new(method_start, method_start),
    ));
    let name_span = AbsoluteSourceSpan::new(
        decorator.member_name.source_span.start.offset,
        decorator.member_name.source_span.end.offset,
    );
    let receiver = match decorator.member_name.kind {
        StaticSourceNodeKind::String => AST::KeyedRead(KeyedRead::new(
            dummy_span,
            name_span,
            method_receiver,
            AST::LiteralPrimitive(LiteralPrimitive::new(
                dummy_span,
                name_span,
                LiteralPrimitiveValue::String(decorator.member_name.text.clone()),
            )),
        )),
        StaticSourceNodeKind::Identifier => AST::PropertyRead(PropertyRead::new(
            dummy_span,
            name_span,
            name_span,
            method_receiver,
            decorator.member_name.text.clone(),
        )),
    };

    for arg in &decorator.arguments {
        if let Some(static_str) = arg.as_static_string() {
            let span = &static_str.source_span;
            let mut parsed = parser.parse_binding(&static_str.text, true, span, span.start.offset);
            fixup_spans(&mut parsed, static_str);
            arg_nodes.push(parsed.ast);
        } else {
            let span = arg.source_span();
            let expression_span = AbsoluteSourceSpan::new(span.start.offset, span.end.offset);
            let any_read = AST::PropertyRead(PropertyRead::new(
                dummy_span,
                expression_span,
                expression_span,
                AST::ImplicitReceiver(ImplicitReceiver::new(dummy_span, expression_span)),
                "$any",
            ));
            let any_call = AST::Call(Call::new(
                dummy_span,
                expression_span,
                any_read,
                vec![AST::LiteralPrimitive(LiteralPrimitive::new(
                    dummy_span,
                    expression_span,
                    LiteralPrimitiveValue::Number(0.0),
                ))],
                expression_span,
            ));
            arg_nodes.push(any_call);
        }
    }

    let call_node = AST::Call(Call::new(
        dummy_span,
        name_span,
        receiver,
        arg_nodes,
        AbsoluteSourceSpan::new(0, 0),
    ));
    let wrapped_call = ASTWithSource {
        span: dummy_span,
        source_span: name_span,
        ast: call_node,
        source: None,
        location: crate::expression_parser::ast::AstLocation::Empty,
        errors: Vec::new(),
    };

    let (r#type, event_name, target, phase) =
        if event_name_node.text.starts_with('@') {
            let parsed_name = parser.parse_legacy_animation_event_name(&event_name_node.text);
            (
                ParsedEventType::LegacyAnimation,
                parsed_name.event_name,
                None,
                parsed_name.phase,
            )
        } else {
            let parsed_name = parser.parse_event_listener_name(&event_name_node.text);
            let ev_type = if parsed_name.event_name.starts_with("animate.") {
                ParsedEventType::Animation
            } else {
                ParsedEventType::Regular
            };
            (ev_type, parsed_name.event_name, parsed_name.target, None)
        };

    listeners.push(BoundEvent::new(
        event_name,
        r#type,
        wrapped_call,
        target,
        phase,
        decorator.decorator_span.clone(),
        decorator.decorator_span.clone(),
        event_name_node.source_span.clone(),
    ));
}

fn infer_bound_attribute(name: &str) -> (String, BindingType) {
    if let Some(rest) = name.strip_prefix("attr.") {
        (rest.to_string(), BindingType::Attribute)
    } else if let Some(rest) = name.strip_prefix("class.") {
        (rest.to_string(), BindingType::Class)
    } else if let Some(rest) = name.strip_prefix("style.") {
        (rest.to_string(), BindingType::Style)
    } else if name.starts_with("animate.") {
        (name.to_string(), BindingType::Animation)
    } else if let Some(rest) = name.strip_prefix('@') {
        (rest.to_string(), BindingType::LegacyAnimation)
    } else {
        (name.to_string(), BindingType::Property)
    }
}

fn fixup_spans(ast: &mut ASTWithSource, node: &StaticSourceNode) {
    let escape_index = if node.source.len() > 1 {
        node.source[1..].find('\\').map(|idx| idx + 1)
    } else {
        None
    };

    if let Some(after_index) = escape_index {
        let start = node.source_span.start.offset;
        let end = node.source_span.end.offset;
        let new_span = ParseSpan::new(0, end.saturating_sub(start));
        let new_source_span = AbsoluteSourceSpan::new(start, end);
        replace_span_after(&mut ast.ast, after_index, new_span, new_source_span);
    }
}

fn replace_span_after(
    ast: &mut AST,
    after_index: usize,
    override_span: ParseSpan,
    override_source_span: AbsoluteSourceSpan,
) {
    let should_override = ast.span().start >= after_index || ast.span().end >= after_index;

    match ast {
        AST::EmptyExpr(n) => {
            if should_override {
                n.span = override_span;
                n.source_span = override_source_span;
            }
        }
        AST::ImplicitReceiver(n) => {
            if should_override {
                n.span = override_span;
                n.source_span = override_source_span;
            }
        }
        AST::ThisReceiver(n) => {
            if should_override {
                n.span = override_span;
                n.source_span = override_source_span;
            }
        }
        AST::Chain(n) => {
            if should_override {
                n.span = override_span;
                n.source_span = override_source_span;
            }
            for child in &mut n.expressions {
                replace_span_after(child, after_index, override_span, override_source_span);
            }
        }
        AST::Conditional(n) => {
            if should_override {
                n.span = override_span;
                n.source_span = override_source_span;
            }
            replace_span_after(&mut n.condition, after_index, override_span, override_source_span);
            replace_span_after(&mut n.true_exp, after_index, override_span, override_source_span);
            replace_span_after(&mut n.false_exp, after_index, override_span, override_source_span);
        }
        AST::PropertyRead(PropertyRead {
            span,
            source_span,
            name_span,
            receiver,
            ..
        })
        | AST::SafePropertyRead(SafePropertyRead {
            span,
            source_span,
            name_span,
            receiver,
            ..
        }) => {
            if should_override {
                *span = override_span;
                *source_span = override_source_span;
                *name_span = override_source_span;
            }
            replace_span_after(receiver, after_index, override_span, override_source_span);
        }
        AST::KeyedRead(n) => {
            if should_override {
                n.span = override_span;
                n.source_span = override_source_span;
            }
            replace_span_after(&mut n.receiver, after_index, override_span, override_source_span);
            replace_span_after(&mut n.key, after_index, override_span, override_source_span);
        }
        AST::SafeKeyedRead(n) => {
            if should_override {
                n.span = override_span;
                n.source_span = override_source_span;
            }
            replace_span_after(&mut n.receiver, after_index, override_span, override_source_span);
            replace_span_after(&mut n.key, after_index, override_span, override_source_span);
        }
        AST::BindingPipe(BindingPipe {
            span,
            source_span,
            name_span,
            exp,
            args,
            ..
        }) => {
            if should_override {
                *span = override_span;
                *source_span = override_source_span;
                *name_span = override_source_span;
            }
            replace_span_after(exp, after_index, override_span, override_source_span);
            for arg in args {
                replace_span_after(arg, after_index, override_span, override_source_span);
            }
        }
        AST::LiteralPrimitive(n) => {
            if should_override {
                n.span = override_span;
                n.source_span = override_source_span;
            }
        }
        AST::LiteralArray(n) => {
            if should_override {
                n.span = override_span;
                n.source_span = override_source_span;
            }
            for child in &mut n.expressions {
                replace_span_after(child, after_index, override_span, override_source_span);
            }
        }
        AST::SpreadElement(n) => {
            if should_override {
                n.span = override_span;
                n.source_span = override_source_span;
            }
            replace_span_after(&mut n.expression, after_index, override_span, override_source_span);
        }
        AST::LiteralMap(n) => {
            if should_override {
                n.span = override_span;
                n.source_span = override_source_span;
            }
            for child in &mut n.values {
                replace_span_after(child, after_index, override_span, override_source_span);
            }
        }
        AST::Interpolation(n) => {
            if should_override {
                n.span = override_span;
                n.source_span = override_source_span;
            }
            for child in &mut n.expressions {
                replace_span_after(child, after_index, override_span, override_source_span);
            }
        }
        AST::Binary(n) => {
            if should_override {
                n.span = override_span;
                n.source_span = override_source_span;
            }
            replace_span_after(&mut n.left, after_index, override_span, override_source_span);
            replace_span_after(&mut n.right, after_index, override_span, override_source_span);
        }
        AST::Unary(n) => {
            if should_override {
                n.span = override_span;
                n.source_span = override_source_span;
            }
            replace_span_after(&mut n.expr, after_index, override_span, override_source_span);
        }
        AST::PrefixNot(n) => {
            if should_override {
                n.span = override_span;
                n.source_span = override_source_span;
            }
            replace_span_after(&mut n.expression, after_index, override_span, override_source_span);
        }
        AST::TypeofExpression(n) => {
            if should_override {
                n.span = override_span;
                n.source_span = override_source_span;
            }
            replace_span_after(&mut n.expression, after_index, override_span, override_source_span);
        }
        AST::VoidExpression(n) => {
            if should_override {
                n.span = override_span;
                n.source_span = override_source_span;
            }
            replace_span_after(&mut n.expression, after_index, override_span, override_source_span);
        }
        AST::NonNullAssert(n) => {
            if should_override {
                n.span = override_span;
                n.source_span = override_source_span;
            }
            replace_span_after(&mut n.expression, after_index, override_span, override_source_span);
        }
        AST::Call(Call {
            span,
            source_span,
            receiver,
            args,
            argument_span,
        })
        | AST::SafeCall(SafeCall {
            span,
            source_span,
            receiver,
            args,
            argument_span,
        }) => {
            if should_override {
                *span = override_span;
                *source_span = override_source_span;
                *argument_span = override_source_span;
            }
            replace_span_after(receiver, after_index, override_span, override_source_span);
            for arg in args {
                replace_span_after(arg, after_index, override_span, override_source_span);
            }
        }
        AST::TaggedTemplateLiteral(n) => {
            if should_override {
                n.span = override_span;
                n.source_span = override_source_span;
                n.template.span = override_span;
                n.template.source_span = override_source_span;
            }
            replace_span_after(&mut n.tag, after_index, override_span, override_source_span);
            for elem in &mut n.template.elements {
                if elem.span.start >= after_index || elem.span.end >= after_index {
                    elem.span = override_span;
                    elem.source_span = override_source_span;
                }
            }
            for child in &mut n.template.expressions {
                replace_span_after(child, after_index, override_span, override_source_span);
            }
        }
        AST::TemplateLiteral(n) => {
            if should_override {
                n.span = override_span;
                n.source_span = override_source_span;
            }
            for elem in &mut n.elements {
                if elem.span.start >= after_index || elem.span.end >= after_index {
                    elem.span = override_span;
                    elem.source_span = override_source_span;
                }
            }
            for child in &mut n.expressions {
                replace_span_after(child, after_index, override_span, override_source_span);
            }
        }
        AST::TemplateLiteralElement(n) => {
            if should_override {
                n.span = override_span;
                n.source_span = override_source_span;
            }
        }
        AST::ParenthesizedExpression(n) => {
            if should_override {
                n.span = override_span;
                n.source_span = override_source_span;
            }
            replace_span_after(&mut n.expression, after_index, override_span, override_source_span);
        }
        AST::ArrowFunction(n) => {
            if should_override {
                n.span = override_span;
                n.source_span = override_source_span;
            }
            replace_span_after(&mut n.body, after_index, override_span, override_source_span);
        }
        AST::RegularExpressionLiteral(n) => {
            if should_override {
                n.span = override_span;
                n.source_span = override_source_span;
            }
        }
    }
}

/// Normalizes a [`HostObjectLiteralBinding`] so spans extracted from `@Component` (`node.pos()..node.end()`
/// including leading trivia and outer string quotes) match `@Directive` (`getStart()+1 .. getEnd()-1`).
fn normalize_host_literal_binding(binding: &HostObjectLiteralBinding) -> HostObjectLiteralBinding {
    HostObjectLiteralBinding {
        key: normalize_source_node(&binding.key),
        value: normalize_source_node(&binding.value),
        source_span: trim_leading_ts_trivia_span(&binding.source_span),
    }
}

/// Normalizes a [`HostBindingDecorator`] for consistent unquoted string spans and trivia-trimmed spans.
fn normalize_host_binding_decorator(decorator: &HostBindingDecorator) -> HostBindingDecorator {
    HostBindingDecorator {
        member_name: normalize_static_source_node(&decorator.member_name),
        member_span: trim_leading_ts_trivia_span(&decorator.member_span),
        arguments: decorator
            .arguments
            .iter()
            .map(normalize_source_node)
            .collect(),
        decorator_span: trim_leading_ts_trivia_span(&decorator.decorator_span),
    }
}

/// Normalizes a [`HostListenerDecorator`], including unpacking `@Component`'s array literal
/// second argument (`['$event', ...]`) when passed as a single `SourceNode::Unspecified`.
fn normalize_host_listener_decorator(decorator: &HostListenerDecorator) -> HostListenerDecorator {
    let arguments = if decorator.arguments.len() == 1
        && let SourceNode::Unspecified { source_span } = &decorator.arguments[0]
        && let Some(unpacked) = try_unpack_array_literal_span(source_span)
    {
        unpacked
    } else {
        decorator
            .arguments
            .iter()
            .map(normalize_source_node)
            .collect()
    };

    HostListenerDecorator {
        event_name: decorator.event_name.as_ref().map(normalize_source_node),
        member_name: normalize_static_source_node(&decorator.member_name),
        member_span: trim_leading_ts_trivia_span(&decorator.member_span),
        arguments,
        decorator_span: trim_leading_ts_trivia_span(&decorator.decorator_span),
    }
}

fn normalize_source_node(node: &SourceNode) -> SourceNode {
    match node {
        SourceNode::Static(s) => SourceNode::Static(normalize_static_source_node(s)),
        SourceNode::Unspecified { source_span } => SourceNode::Unspecified {
            source_span: trim_leading_ts_trivia_span(source_span),
        },
    }
}

fn normalize_static_source_node(node: &StaticSourceNode) -> StaticSourceNode {
    let file_content = &node.source_span.start.file.content;
    let raw_start = node.source_span.start.offset;
    let raw_end = node.source_span.end.offset;

    if raw_end > file_content.len() || raw_start >= raw_end {
        return node.clone();
    }

    match node.kind {
        StaticSourceNodeKind::Identifier => StaticSourceNode {
            kind: node.kind,
            source: node.source.clone(),
            text: node.text.clone(),
            source_span: trim_leading_ts_trivia_span(&node.source_span),
        },
        StaticSourceNodeKind::String => {
            // `DirectiveDecoratorHandler` already strips outer quotes (`source.len() == span_len + 2`).
            if node.source.len() == (raw_end - raw_start) + 2 {
                return node.clone();
            }
            let slice = &file_content[raw_start..raw_end];
            let trivia_len = leading_ts_trivia_len(slice);
            let trimmed = &slice[trivia_len..];
            let bytes = trimmed.as_bytes();
            if bytes.len() >= 2 {
                let first = bytes[0];
                let last = bytes[bytes.len() - 1];
                if matches!(first, b'\'' | b'"' | b'`') && first == last {
                    let inner_start = node.source_span.start.move_by((trivia_len + 1) as isize);
                    let inner_end = node.source_span.end.move_by(-1);
                    let inner_full_start = inner_start.clone();
                    return StaticSourceNode {
                        kind: StaticSourceNodeKind::String,
                        source: trimmed.to_owned(),
                        text: node.text.clone(),
                        source_span: ParseSourceSpan::with_full_start(
                            inner_start,
                            inner_end,
                            inner_full_start,
                            node.source_span.details.clone(),
                        ),
                    };
                }
            }
            node.clone()
        }
    }
}

fn trim_leading_ts_trivia_span(span: &ParseSourceSpan) -> ParseSourceSpan {
    let file_content = &span.start.file.content;
    let raw_start = span.start.offset;
    let raw_end = span.end.offset;
    if raw_end > file_content.len() || raw_start >= raw_end {
        return span.clone();
    }
    let trivia = leading_ts_trivia_len(&file_content[raw_start..raw_end]);
    if trivia == 0 {
        return span.clone();
    }
    let new_start = span.start.move_by(trivia as isize);
    let new_full_start = new_start.clone();
    ParseSourceSpan::with_full_start(
        new_start,
        span.end.clone(),
        new_full_start,
        span.details.clone(),
    )
}

fn leading_ts_trivia_len(s: &str) -> usize {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b' ' | b'\t' | b'\r' | b'\n' | 0x0B | 0x0C => {
                i += 1;
            }
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'/' => {
                i += 2;
                while i < bytes.len() && bytes[i] != b'\n' && bytes[i] != b'\r' {
                    i += 1;
                }
            }
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'*' => {
                i += 2;
                while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                if i + 1 < bytes.len() {
                    i += 2;
                } else {
                    i = bytes.len();
                }
            }
            _ => break,
        }
    }
    i
}

fn try_unpack_array_literal_span(span: &ParseSourceSpan) -> Option<Vec<SourceNode>> {
    let trimmed_span = trim_leading_ts_trivia_span(span);
    let file_content = &trimmed_span.start.file.content;
    let raw_start = trimmed_span.start.offset;
    let raw_end = trimmed_span.end.offset;
    if raw_end > file_content.len() || raw_start >= raw_end {
        return None;
    }
    let slice = &file_content[raw_start..raw_end];
    let trimmed_end_slice = slice.trim_end();
    if !trimmed_end_slice.starts_with('[') || !trimmed_end_slice.ends_with(']') {
        return None;
    }

    let inner = &trimmed_end_slice[1..trimmed_end_slice.len() - 1];
    let inner_base_offset = 1usize;
    let bytes = inner.as_bytes();
    let mut elements: Vec<(usize, usize)> = Vec::new();
    let mut elem_start = 0usize;
    let mut depth = 0i32;
    let mut in_quote: Option<u8> = None;
    let mut i = 0usize;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = in_quote {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == q {
                in_quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'\'' | b'"' | b'`' => {
                in_quote = Some(b);
            }
            b'(' | b'[' | b'{' => {
                depth += 1;
            }
            b')' | b']' | b'}' => {
                depth -= 1;
            }
            b',' if depth == 0 => {
                elements.push((elem_start, i));
                elem_start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    elements.push((elem_start, bytes.len()));

    let mut out = Vec::new();
    for (rel_s, rel_e) in elements {
        let raw_elem = &inner[rel_s..rel_e];
        let lead = leading_ts_trivia_len(raw_elem);
        let after_lead = &raw_elem[lead..];
        let trimmed_elem = after_lead.trim_end();
        if trimmed_elem.is_empty() {
            continue;
        }
        let elem_rel_start = inner_base_offset + rel_s + lead;
        let elem_rel_end = elem_rel_start + trimmed_elem.len();
        let eb = trimmed_elem.as_bytes();
        if eb.len() >= 2
            && matches!(eb[0], b'\'' | b'"' | b'`')
            && eb[0] == eb[eb.len() - 1]
            && !trimmed_elem.contains("${")
        {
            let inner_s = trimmed_span.start.move_by((elem_rel_start + 1) as isize);
            let inner_e = trimmed_span.start.move_by((elem_rel_end - 1) as isize);
            out.push(SourceNode::Static(StaticSourceNode {
                kind: StaticSourceNodeKind::String,
                source: trimmed_elem.to_owned(),
                text: unescape_js_string_literal(&trimmed_elem[1..trimmed_elem.len() - 1]),
                source_span: ParseSourceSpan::new(inner_s, inner_e),
            }));
        } else {
            let s_loc = trimmed_span.start.move_by(elem_rel_start as isize);
            let e_loc = trimmed_span.start.move_by(elem_rel_end as isize);
            out.push(SourceNode::Unspecified {
                source_span: ParseSourceSpan::new(s_loc, e_loc),
            });
        }
    }
    Some(out)
}

fn unescape_js_string_literal(inner: &str) -> String {
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(next) = chars.next() {
                match next {
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    '0' => out.push('\0'),
                    other => out.push(other),
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}
