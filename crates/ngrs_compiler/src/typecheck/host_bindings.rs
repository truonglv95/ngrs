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
        create_node_from_host_literal_property(binding, bp, &mut bindings, &mut listeners);
    }

    for decorator in host_binding_decorators {
        create_node_from_binding_decorator(decorator, &mut bindings);
    }

    for decorator in host_listener_decorators {
        let bp = parser.get_or_insert_with(|| BindingParser::new(&expr_parser, &schema, Vec::new()));
        create_node_from_listener_decorator(decorator, bp, &mut listeners);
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

    Some(HostElement::new(tag_names, bindings, listeners, name_span))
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
        location: String::new(),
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
        location: String::new(),
        errors: Vec::new(),
    };

    let (r#type, event_name, target, phase) =
        if let Some(stripped) = event_name_node.text.strip_prefix('@') {
            let parsed_name = parser.parse_legacy_animation_event_name(stripped);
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
