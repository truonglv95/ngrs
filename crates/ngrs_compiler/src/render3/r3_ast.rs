//! Port of `@angular/compiler/src/render3/r3_ast.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/r3_ast.ts`

use std::fmt;
use std::hash::{Hash, Hasher};
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

use indexmap::IndexMap;

use crate::core::SecurityContext;
use crate::expression_parser::ast::{
    AST, ASTWithSource, BindingType, BoundElementProperty, LiteralMap, ParsedEvent, ParsedEventType,
};
use crate::i18n::i18n_ast::I18nMeta;
use crate::ml_parser::ast as html;
use crate::template_parser::binding_parser::BindingParser;
use crate::util::ParseSourceSpan;

macro_rules! arc_ast_struct {
    (
        $(#[$meta:meta])*
        pub struct $name:ident ($inner:ident) {
            $(pub $field:ident : $fty:ty,)*
        }
    ) => {
        #[derive(Debug, Clone, PartialEq)]
        pub struct $inner {
            $(pub $field : $fty,)*
        }

        $(#[$meta])*
        #[derive(Clone)]
        pub struct $name(Arc<$inner>);

        impl $name {
            #[inline]
            fn from_inner(inner: $inner) -> Self {
                Self(Arc::new(inner))
            }
        }

        impl Deref for $name {
            type Target = $inner;

            #[inline]
            fn deref(&self) -> &Self::Target {
                &self.0
            }
        }

        impl DerefMut for $name {
            #[inline]
            fn deref_mut(&mut self) -> &mut Self::Target {
                Arc::make_mut(&mut self.0)
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Debug::fmt(&*self.0, f)
            }
        }

        impl PartialEq for $name {
            #[inline]
            fn eq(&self, other: &Self) -> bool {
                Arc::ptr_eq(&self.0, &other.0) || *self.0 == *other.0
            }
        }
    };
    (
        @eq_hash
        $(#[$meta:meta])*
        pub struct $name:ident ($inner:ident) {
            $(pub $field:ident : $fty:ty,)*
        }
    ) => {
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub struct $inner {
            $(pub $field : $fty,)*
        }

        $(#[$meta])*
        #[derive(Clone)]
        pub struct $name(Arc<$inner>);

        impl $name {
            #[inline]
            fn from_inner(inner: $inner) -> Self {
                Self(Arc::new(inner))
            }
        }

        impl Deref for $name {
            type Target = $inner;

            #[inline]
            fn deref(&self) -> &Self::Target {
                &self.0
            }
        }

        impl DerefMut for $name {
            #[inline]
            fn deref_mut(&mut self) -> &mut Self::Target {
                Arc::make_mut(&mut self.0)
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Debug::fmt(&*self.0, f)
            }
        }

        impl PartialEq for $name {
            #[inline]
            fn eq(&self, other: &Self) -> bool {
                Arc::ptr_eq(&self.0, &other.0) || *self.0 == *other.0
            }
        }

        impl Eq for $name {}

        impl Hash for $name {
            #[inline]
            fn hash<H: Hasher>(&self, state: &mut H) {
                (*self.0).hash(state);
            }
        }
    };
    (
        @eq
        $(#[$meta:meta])*
        pub struct $name:ident ($inner:ident) {
            $(pub $field:ident : $fty:ty,)*
        }
    ) => {
        #[derive(Debug, Clone, PartialEq, Eq)]
        pub struct $inner {
            $(pub $field : $fty,)*
        }

        $(#[$meta])*
        #[derive(Clone)]
        pub struct $name(Arc<$inner>);

        impl $name {
            #[inline]
            fn from_inner(inner: $inner) -> Self {
                Self(Arc::new(inner))
            }
        }

        impl Deref for $name {
            type Target = $inner;

            #[inline]
            fn deref(&self) -> &Self::Target {
                &self.0
            }
        }

        impl DerefMut for $name {
            #[inline]
            fn deref_mut(&mut self) -> &mut Self::Target {
                Arc::make_mut(&mut self.0)
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Debug::fmt(&*self.0, f)
            }
        }

        impl PartialEq for $name {
            #[inline]
            fn eq(&self, other: &Self) -> bool {
                Arc::ptr_eq(&self.0, &other.0) || *self.0 == *other.0
            }
        }

        impl Eq for $name {}
    };
}

/// Visitor interface used by control-flow, defer, content, and boundary block transformers
/// to transform child HTML AST nodes into Render3 [`Node`]s.
pub trait HtmlToR3Visitor {
    fn visit_nodes(
        &mut self,
        nodes: &[html::Node],
        binding_parser: &mut BindingParser<'_>,
    ) -> Vec<Node>;
}

/// Render3 template AST node.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Comment(Comment),
    Text(Text),
    BoundText(BoundText),
    TextAttribute(TextAttribute),
    BoundAttribute(BoundAttribute),
    BoundEvent(BoundEvent),
    Element(Element),
    Template(Template),
    Content(Content),
    Variable(Variable),
    Reference(Reference),
    Icu(Icu),
    DeferredBlock(DeferredBlock),
    DeferredBlockPlaceholder(DeferredBlockPlaceholder),
    DeferredBlockLoading(DeferredBlockLoading),
    DeferredBlockError(DeferredBlockError),
    DeferredTrigger(DeferredTrigger),
    SwitchBlock(SwitchBlock),
    SwitchBlockCase(SwitchBlockCase),
    SwitchBlockCaseGroup(SwitchBlockCaseGroup),
    SwitchExhaustiveCheck(SwitchExhaustiveCheck),
    ForLoopBlock(ForLoopBlock),
    ForLoopBlockEmpty(ForLoopBlockEmpty),
    IfBlock(IfBlock),
    IfBlockBranch(IfBlockBranch),
    UnknownBlock(UnknownBlock),
    LetDeclaration(LetDeclaration),
    ContentBlock(ContentBlock),
    BoundaryBlock(BoundaryBlock),
    BoundaryErrorBlock(BoundaryErrorBlock),
    HostElement(HostElement),
}

impl Node {
    /// Source span of this node.
    pub fn source_span(&self) -> &ParseSourceSpan {
        match self {
            Self::Comment(n) => &n.source_span,
            Self::Text(n) => &n.source_span,
            Self::BoundText(n) => &n.source_span,
            Self::TextAttribute(n) => &n.source_span,
            Self::BoundAttribute(n) => &n.source_span,
            Self::BoundEvent(n) => &n.source_span,
            Self::Element(n) => &n.source_span,
            Self::Template(n) => &n.source_span,
            Self::Content(n) => &n.source_span,
            Self::Variable(n) => &n.source_span,
            Self::Reference(n) => &n.source_span,
            Self::Icu(n) => &n.source_span,
            Self::DeferredBlock(n) => &n.source_span,
            Self::DeferredBlockPlaceholder(n) => &n.source_span,
            Self::DeferredBlockLoading(n) => &n.source_span,
            Self::DeferredBlockError(n) => &n.source_span,
            Self::DeferredTrigger(n) => n.source_span(),
            Self::SwitchBlock(n) => &n.source_span,
            Self::SwitchBlockCase(n) => &n.source_span,
            Self::SwitchBlockCaseGroup(n) => &n.source_span,
            Self::SwitchExhaustiveCheck(n) => &n.source_span,
            Self::ForLoopBlock(n) => &n.source_span,
            Self::ForLoopBlockEmpty(n) => &n.source_span,
            Self::IfBlock(n) => &n.source_span,
            Self::IfBlockBranch(n) => &n.source_span,
            Self::UnknownBlock(n) => &n.source_span,
            Self::LetDeclaration(n) => &n.source_span,
            Self::ContentBlock(n) => &n.source_span,
            Self::BoundaryBlock(n) => &n.source_span,
            Self::BoundaryErrorBlock(n) => &n.source_span,
            Self::HostElement(n) => &n.source_span,
        }
    }

    /// Dispatches this node to the corresponding typed method on `visitor`.
    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        match self {
            Self::Comment(n) => n.visit(visitor),
            Self::Text(n) => n.visit(visitor),
            Self::BoundText(n) => n.visit(visitor),
            Self::TextAttribute(n) => n.visit(visitor),
            Self::BoundAttribute(n) => n.visit(visitor),
            Self::BoundEvent(n) => n.visit(visitor),
            Self::Element(n) => n.visit(visitor),
            Self::Template(n) => n.visit(visitor),
            Self::Content(n) => n.visit(visitor),
            Self::Variable(n) => n.visit(visitor),
            Self::Reference(n) => n.visit(visitor),
            Self::Icu(n) => n.visit(visitor),
            Self::DeferredBlock(n) => n.visit(visitor),
            Self::DeferredBlockPlaceholder(n) => n.visit(visitor),
            Self::DeferredBlockLoading(n) => n.visit(visitor),
            Self::DeferredBlockError(n) => n.visit(visitor),
            Self::DeferredTrigger(n) => n.visit(visitor),
            Self::SwitchBlock(n) => n.visit(visitor),
            Self::SwitchBlockCase(n) => n.visit(visitor),
            Self::SwitchBlockCaseGroup(n) => n.visit(visitor),
            Self::SwitchExhaustiveCheck(n) => n.visit(visitor),
            Self::ForLoopBlock(n) => n.visit(visitor),
            Self::ForLoopBlockEmpty(n) => n.visit(visitor),
            Self::IfBlock(n) => n.visit(visitor),
            Self::IfBlockBranch(n) => n.visit(visitor),
            Self::UnknownBlock(n) => n.visit(visitor),
            Self::LetDeclaration(n) => n.visit(visitor),
            Self::ContentBlock(n) => n.visit(visitor),
            Self::BoundaryBlock(n) => n.visit(visitor),
            Self::BoundaryErrorBlock(n) => n.visit(visitor),
            Self::HostElement(n) => n.visit(visitor),
        }
    }
}

arc_ast_struct! {
    @eq
    /// R3 `Node`-like wrapper for a raw `html.Comment` node, collected when `collect_comment_nodes`
    /// is enabled.
    pub struct Comment(CommentInner) {
        pub value: String,
        pub source_span: ParseSourceSpan,
    }
}

impl Comment {
    pub fn new(value: impl Into<String>, source_span: ParseSourceSpan) -> Self {
        Self::from_inner(CommentInner {
            value: value.into(),
            source_span,
        })
    }

    pub fn visit<V: Visitor + ?Sized>(&self, _visitor: &mut V) -> V::Result {
        panic!("visit() not implemented for Comment");
    }
}

arc_ast_struct! {
    @eq
    /// Static text node.
    pub struct Text(TextInner) {
        pub value: String,
        pub source_span: ParseSourceSpan,
    }
}

impl Text {
    pub fn new(value: impl Into<String>, source_span: ParseSourceSpan) -> Self {
        Self::from_inner(TextInner {
            value: value.into(),
            source_span,
        })
    }

    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        visitor.visit_text(self)
    }
}

arc_ast_struct! {
    /// Interpolated text node (`{{ expr }}`).
    pub struct BoundText(BoundTextInner) {
        pub value: ASTWithSource,
        pub source_span: ParseSourceSpan,
        pub i18n: Option<I18nMeta>,
    }
}

impl BoundText {
    pub fn new(value: ASTWithSource, source_span: ParseSourceSpan, i18n: Option<I18nMeta>) -> Self {
        Self::from_inner(BoundTextInner {
            value,
            source_span,
            i18n,
        })
    }

    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        visitor.visit_bound_text(self)
    }
}

arc_ast_struct! {
    @eq
    /// Static text attribute on an element, `<ng-template>`, or `<ng-content>`.
    pub struct TextAttribute(TextAttributeInner) {
        pub name: String,
        pub value: String,
        pub source_span: ParseSourceSpan,
        pub key_span: Option<ParseSourceSpan>,
        pub value_span: Option<ParseSourceSpan>,
        pub i18n: Option<I18nMeta>,
    }
}

impl TextAttribute {
    pub fn new(
        name: impl Into<String>,
        value: impl Into<String>,
        source_span: ParseSourceSpan,
        key_span: Option<ParseSourceSpan>,
        value_span: Option<ParseSourceSpan>,
        i18n: Option<I18nMeta>,
    ) -> Self {
        Self::from_inner(TextAttributeInner {
            name: name.into(),
            value: value.into(),
            source_span,
            key_span,
            value_span,
            i18n,
        })
    }

    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        visitor.visit_text_attribute(self)
    }
}

arc_ast_struct! {
    /// Bound property/attribute/class/style/animation input (`[prop]="expr"`).
    pub struct BoundAttribute(BoundAttributeInner) {
        pub name: String,
        pub r#type: BindingType,
        pub security_context: SecurityContext,
        pub value: ASTWithSource,
        pub unit: Option<String>,
        pub source_span: ParseSourceSpan,
        pub key_span: ParseSourceSpan,
        pub value_span: Option<ParseSourceSpan>,
        pub i18n: Option<I18nMeta>,
    }
}

impl BoundAttribute {
    pub fn new(
        name: impl Into<String>,
        r#type: BindingType,
        security_context: SecurityContext,
        value: ASTWithSource,
        unit: Option<String>,
        source_span: ParseSourceSpan,
        key_span: ParseSourceSpan,
        value_span: Option<ParseSourceSpan>,
        i18n: Option<I18nMeta>,
    ) -> Self {
        Self::from_inner(BoundAttributeInner {
            name: name.into(),
            r#type,
            security_context,
            value,
            unit,
            source_span,
            key_span,
            value_span,
            i18n,
        })
    }

    pub fn from_bound_element_property(
        prop: BoundElementProperty,
        i18n: Option<I18nMeta>,
    ) -> Self {
        let key_span = prop.key_span.unwrap_or_else(|| {
            panic!(
                "Unexpected state: keySpan must be defined for bound attributes but was not for {}: {}",
                prop.name, prop.source_span
            )
        });
        Self::from_inner(BoundAttributeInner {
            name: prop.name,
            r#type: prop.binding_type,
            security_context: prop.security_context,
            value: prop.value,
            unit: prop.unit,
            source_span: prop.source_span,
            key_span,
            value_span: prop.value_span,
            i18n,
        })
    }

    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        visitor.visit_bound_attribute(self)
    }
}

arc_ast_struct! {
    /// Bound event listener (`(click)="handler()"`).
    pub struct BoundEvent(BoundEventInner) {
        pub name: String,
        pub r#type: ParsedEventType,
        pub handler: ASTWithSource,
        pub target: Option<String>,
        pub phase: Option<String>,
        pub source_span: ParseSourceSpan,
        pub handler_span: ParseSourceSpan,
        pub key_span: ParseSourceSpan,
    }
}

impl BoundEvent {
    pub fn new(
        name: impl Into<String>,
        r#type: ParsedEventType,
        handler: ASTWithSource,
        target: Option<String>,
        phase: Option<String>,
        source_span: ParseSourceSpan,
        handler_span: ParseSourceSpan,
        key_span: ParseSourceSpan,
    ) -> Self {
        Self::from_inner(BoundEventInner {
            name: name.into(),
            r#type,
            handler,
            target,
            phase,
            source_span,
            handler_span,
            key_span,
        })
    }

    pub fn from_parsed_event(event: ParsedEvent) -> Self {
        let target = if event.event_type == ParsedEventType::Regular {
            event.target_or_phase.clone()
        } else {
            None
        };
        let phase = if event.event_type == ParsedEventType::LegacyAnimation {
            event.target_or_phase
        } else {
            None
        };
        Self::from_inner(BoundEventInner {
            name: event.name,
            r#type: event.event_type,
            handler: event.handler,
            target,
            phase,
            source_span: event.source_span,
            handler_span: event.handler_span,
            key_span: event.key_span,
        })
    }

    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        visitor.visit_bound_event(self)
    }
}

arc_ast_struct! {
    /// DOM or component element node in a template.
    pub struct Element(ElementInner) {
        pub name: String,
        pub attributes: Vec<TextAttribute>,
        pub inputs: Vec<BoundAttribute>,
        pub outputs: Vec<BoundEvent>,
        pub children: Vec<Node>,
        pub references: Vec<Reference>,
        pub is_self_closing: bool,
        pub source_span: ParseSourceSpan,
        pub start_source_span: ParseSourceSpan,
        pub end_source_span: Option<ParseSourceSpan>,
        pub is_void: bool,
        pub i18n: Option<I18nMeta>,
    }
}

impl Element {
    pub fn new(
        name: impl Into<String>,
        attributes: Vec<TextAttribute>,
        inputs: Vec<BoundAttribute>,
        outputs: Vec<BoundEvent>,
        children: Vec<Node>,
        references: Vec<Reference>,
        is_self_closing: bool,
        source_span: ParseSourceSpan,
        start_source_span: ParseSourceSpan,
        end_source_span: Option<ParseSourceSpan>,
        is_void: bool,
        i18n: Option<I18nMeta>,
    ) -> Self {
        Self::from_inner(ElementInner {
            name: name.into(),
            attributes,
            inputs,
            outputs,
            children,
            references,
            is_self_closing,
            source_span,
            start_source_span,
            end_source_span,
            is_void,
            i18n,
        })
    }

    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        visitor.visit_element(self)
    }
}

arc_ast_struct! {
    /// `when` deferred trigger (`BoundDeferredTrigger`).
    pub struct BoundDeferredTrigger(BoundDeferredTriggerInner) {
        pub value: ASTWithSource,
        pub name_span: Option<ParseSourceSpan>,
        pub source_span: ParseSourceSpan,
        pub prefetch_span: Option<ParseSourceSpan>,
        pub when_or_on_source_span: Option<ParseSourceSpan>,
        pub hydrate_span: Option<ParseSourceSpan>,
    }
}

impl BoundDeferredTrigger {
    pub fn new(
        value: ASTWithSource,
        source_span: ParseSourceSpan,
        prefetch_span: Option<ParseSourceSpan>,
        when_source_span: ParseSourceSpan,
        hydrate_span: Option<ParseSourceSpan>,
    ) -> Self {
        Self::from_inner(BoundDeferredTriggerInner {
            value,
            name_span: None,
            source_span,
            prefetch_span,
            when_or_on_source_span: Some(when_source_span),
            hydrate_span,
        })
    }
}

arc_ast_struct! {
    @eq
    /// `hydrate never` deferred trigger (`NeverDeferredTrigger`).
    pub struct NeverDeferredTrigger(NeverDeferredTriggerInner) {
        pub name_span: Option<ParseSourceSpan>,
        pub source_span: ParseSourceSpan,
        pub prefetch_span: Option<ParseSourceSpan>,
        pub when_or_on_source_span: Option<ParseSourceSpan>,
        pub hydrate_span: Option<ParseSourceSpan>,
    }
}

impl NeverDeferredTrigger {
    pub fn new(
        name_span: Option<ParseSourceSpan>,
        source_span: ParseSourceSpan,
        prefetch_span: Option<ParseSourceSpan>,
        when_or_on_source_span: Option<ParseSourceSpan>,
        hydrate_span: Option<ParseSourceSpan>,
    ) -> Self {
        Self::from_inner(NeverDeferredTriggerInner {
            name_span,
            source_span,
            prefetch_span,
            when_or_on_source_span,
            hydrate_span,
        })
    }
}

arc_ast_struct! {
    /// `on idle` deferred trigger (`IdleDeferredTrigger`).
    pub struct IdleDeferredTrigger(IdleDeferredTriggerInner) {
        pub name_span: Option<ParseSourceSpan>,
        pub source_span: ParseSourceSpan,
        pub prefetch_span: Option<ParseSourceSpan>,
        pub when_or_on_source_span: Option<ParseSourceSpan>,
        pub hydrate_span: Option<ParseSourceSpan>,
        pub timeout: Option<f64>,
    }
}

impl IdleDeferredTrigger {
    pub fn new(
        name_span: ParseSourceSpan,
        source_span: ParseSourceSpan,
        prefetch_span: Option<ParseSourceSpan>,
        on_source_span: Option<ParseSourceSpan>,
        hydrate_span: Option<ParseSourceSpan>,
        timeout: Option<f64>,
    ) -> Self {
        Self::from_inner(IdleDeferredTriggerInner {
            name_span: Some(name_span),
            source_span,
            prefetch_span,
            when_or_on_source_span: on_source_span,
            hydrate_span,
            timeout,
        })
    }
}

arc_ast_struct! {
    @eq
    /// `on immediate` deferred trigger (`ImmediateDeferredTrigger`).
    pub struct ImmediateDeferredTrigger(ImmediateDeferredTriggerInner) {
        pub name_span: Option<ParseSourceSpan>,
        pub source_span: ParseSourceSpan,
        pub prefetch_span: Option<ParseSourceSpan>,
        pub when_or_on_source_span: Option<ParseSourceSpan>,
        pub hydrate_span: Option<ParseSourceSpan>,
    }
}

impl ImmediateDeferredTrigger {
    pub fn new(
        name_span: Option<ParseSourceSpan>,
        source_span: ParseSourceSpan,
        prefetch_span: Option<ParseSourceSpan>,
        on_source_span: Option<ParseSourceSpan>,
        hydrate_span: Option<ParseSourceSpan>,
    ) -> Self {
        Self::from_inner(ImmediateDeferredTriggerInner {
            name_span,
            source_span,
            prefetch_span,
            when_or_on_source_span: on_source_span,
            hydrate_span,
        })
    }
}

arc_ast_struct! {
    @eq
    /// `on hover` deferred trigger (`HoverDeferredTrigger`).
    pub struct HoverDeferredTrigger(HoverDeferredTriggerInner) {
        pub reference: Option<String>,
        pub name_span: Option<ParseSourceSpan>,
        pub source_span: ParseSourceSpan,
        pub prefetch_span: Option<ParseSourceSpan>,
        pub when_or_on_source_span: Option<ParseSourceSpan>,
        pub hydrate_span: Option<ParseSourceSpan>,
    }
}

impl HoverDeferredTrigger {
    pub fn new(
        reference: Option<String>,
        name_span: ParseSourceSpan,
        source_span: ParseSourceSpan,
        prefetch_span: Option<ParseSourceSpan>,
        on_source_span: Option<ParseSourceSpan>,
        hydrate_span: Option<ParseSourceSpan>,
    ) -> Self {
        Self::from_inner(HoverDeferredTriggerInner {
            reference,
            name_span: Some(name_span),
            source_span,
            prefetch_span,
            when_or_on_source_span: on_source_span,
            hydrate_span,
        })
    }
}

arc_ast_struct! {
    /// `on timer(...)` deferred trigger (`TimerDeferredTrigger`).
    pub struct TimerDeferredTrigger(TimerDeferredTriggerInner) {
        pub delay: f64,
        pub name_span: Option<ParseSourceSpan>,
        pub source_span: ParseSourceSpan,
        pub prefetch_span: Option<ParseSourceSpan>,
        pub when_or_on_source_span: Option<ParseSourceSpan>,
        pub hydrate_span: Option<ParseSourceSpan>,
    }
}

impl TimerDeferredTrigger {
    pub fn new(
        delay: f64,
        name_span: ParseSourceSpan,
        source_span: ParseSourceSpan,
        prefetch_span: Option<ParseSourceSpan>,
        on_source_span: Option<ParseSourceSpan>,
        hydrate_span: Option<ParseSourceSpan>,
    ) -> Self {
        Self::from_inner(TimerDeferredTriggerInner {
            delay,
            name_span: Some(name_span),
            source_span,
            prefetch_span,
            when_or_on_source_span: on_source_span,
            hydrate_span,
        })
    }
}

arc_ast_struct! {
    @eq
    /// `on interaction` deferred trigger (`InteractionDeferredTrigger`).
    pub struct InteractionDeferredTrigger(InteractionDeferredTriggerInner) {
        pub reference: Option<String>,
        pub name_span: Option<ParseSourceSpan>,
        pub source_span: ParseSourceSpan,
        pub prefetch_span: Option<ParseSourceSpan>,
        pub when_or_on_source_span: Option<ParseSourceSpan>,
        pub hydrate_span: Option<ParseSourceSpan>,
    }
}

impl InteractionDeferredTrigger {
    pub fn new(
        reference: Option<String>,
        name_span: ParseSourceSpan,
        source_span: ParseSourceSpan,
        prefetch_span: Option<ParseSourceSpan>,
        on_source_span: Option<ParseSourceSpan>,
        hydrate_span: Option<ParseSourceSpan>,
    ) -> Self {
        Self::from_inner(InteractionDeferredTriggerInner {
            reference,
            name_span: Some(name_span),
            source_span,
            prefetch_span,
            when_or_on_source_span: on_source_span,
            hydrate_span,
        })
    }
}

arc_ast_struct! {
    /// `on viewport` deferred trigger (`ViewportDeferredTrigger`).
    pub struct ViewportDeferredTrigger(ViewportDeferredTriggerInner) {
        pub reference: Option<String>,
        pub options: Option<LiteralMap>,
        pub name_span: Option<ParseSourceSpan>,
        pub source_span: ParseSourceSpan,
        pub prefetch_span: Option<ParseSourceSpan>,
        pub when_or_on_source_span: Option<ParseSourceSpan>,
        pub hydrate_span: Option<ParseSourceSpan>,
    }
}

impl ViewportDeferredTrigger {
    pub fn new(
        reference: Option<String>,
        options: Option<LiteralMap>,
        name_span: ParseSourceSpan,
        source_span: ParseSourceSpan,
        prefetch_span: Option<ParseSourceSpan>,
        on_source_span: Option<ParseSourceSpan>,
        hydrate_span: Option<ParseSourceSpan>,
    ) -> Self {
        Self::from_inner(ViewportDeferredTriggerInner {
            reference,
            options,
            name_span: Some(name_span),
            source_span,
            prefetch_span,
            when_or_on_source_span: on_source_span,
            hydrate_span,
        })
    }
}

/// Polymorphic deferred trigger node (`DeferredTrigger` hierarchy in TypeScript).
#[derive(Debug, Clone, PartialEq)]
pub enum DeferredTrigger {
    Bound(BoundDeferredTrigger),
    Never(NeverDeferredTrigger),
    Idle(IdleDeferredTrigger),
    Immediate(ImmediateDeferredTrigger),
    Hover(HoverDeferredTrigger),
    Timer(TimerDeferredTrigger),
    Interaction(InteractionDeferredTrigger),
    Viewport(ViewportDeferredTrigger),
}

impl DeferredTrigger {
    pub fn source_span(&self) -> &ParseSourceSpan {
        match self {
            Self::Bound(t) => &t.source_span,
            Self::Never(t) => &t.source_span,
            Self::Idle(t) => &t.source_span,
            Self::Immediate(t) => &t.source_span,
            Self::Hover(t) => &t.source_span,
            Self::Timer(t) => &t.source_span,
            Self::Interaction(t) => &t.source_span,
            Self::Viewport(t) => &t.source_span,
        }
    }

    pub fn name_span(&self) -> Option<&ParseSourceSpan> {
        match self {
            Self::Bound(t) => t.name_span.as_ref(),
            Self::Never(t) => t.name_span.as_ref(),
            Self::Idle(t) => t.name_span.as_ref(),
            Self::Immediate(t) => t.name_span.as_ref(),
            Self::Hover(t) => t.name_span.as_ref(),
            Self::Timer(t) => t.name_span.as_ref(),
            Self::Interaction(t) => t.name_span.as_ref(),
            Self::Viewport(t) => t.name_span.as_ref(),
        }
    }

    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        visitor.visit_deferred_trigger(self)
    }
}

/// Key names for [`DeferredBlockTriggers`], tracked in insertion order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeferredTriggerKey {
    When,
    Idle,
    Immediate,
    Hover,
    Timer,
    Interaction,
    Viewport,
    Never,
}

impl DeferredTriggerKey {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::When => "when",
            Self::Idle => "idle",
            Self::Immediate => "immediate",
            Self::Hover => "hover",
            Self::Timer => "timer",
            Self::Interaction => "interaction",
            Self::Viewport => "viewport",
            Self::Never => "never",
        }
    }
}

/// Collection of triggers configured on a [`DeferredBlock`] (`triggers`, `prefetchTriggers`, or
/// `hydrateTriggers`), preserving insertion order (`Object.keys` in TypeScript).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DeferredBlockTriggers {
    pub when: Option<BoundDeferredTrigger>,
    pub idle: Option<IdleDeferredTrigger>,
    pub immediate: Option<ImmediateDeferredTrigger>,
    pub hover: Option<HoverDeferredTrigger>,
    pub timer: Option<TimerDeferredTrigger>,
    pub interaction: Option<InteractionDeferredTrigger>,
    pub viewport: Option<ViewportDeferredTrigger>,
    pub never: Option<NeverDeferredTrigger>,
    defined_order: Vec<DeferredTriggerKey>,
}

impl DeferredBlockTriggers {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.defined_order.is_empty()
    }

    pub fn len(&self) -> usize {
        self.defined_order.len()
    }

    pub fn defined_keys(&self) -> &[DeferredTriggerKey] {
        &self.defined_order
    }

    pub fn has(&self, key: DeferredTriggerKey) -> bool {
        match key {
            DeferredTriggerKey::When => self.when.is_some(),
            DeferredTriggerKey::Idle => self.idle.is_some(),
            DeferredTriggerKey::Immediate => self.immediate.is_some(),
            DeferredTriggerKey::Hover => self.hover.is_some(),
            DeferredTriggerKey::Timer => self.timer.is_some(),
            DeferredTriggerKey::Interaction => self.interaction.is_some(),
            DeferredTriggerKey::Viewport => self.viewport.is_some(),
            DeferredTriggerKey::Never => self.never.is_some(),
        }
    }

    fn record_key(&mut self, key: DeferredTriggerKey) {
        if !self.defined_order.contains(&key) {
            self.defined_order.push(key);
        }
    }

    pub fn set_when(&mut self, trigger: BoundDeferredTrigger) {
        self.when = Some(trigger);
        self.record_key(DeferredTriggerKey::When);
    }

    pub fn set_idle(&mut self, trigger: IdleDeferredTrigger) {
        self.idle = Some(trigger);
        self.record_key(DeferredTriggerKey::Idle);
    }

    pub fn set_immediate(&mut self, trigger: ImmediateDeferredTrigger) {
        self.immediate = Some(trigger);
        self.record_key(DeferredTriggerKey::Immediate);
    }

    pub fn set_hover(&mut self, trigger: HoverDeferredTrigger) {
        self.hover = Some(trigger);
        self.record_key(DeferredTriggerKey::Hover);
    }

    pub fn set_timer(&mut self, trigger: TimerDeferredTrigger) {
        self.timer = Some(trigger);
        self.record_key(DeferredTriggerKey::Timer);
    }

    pub fn set_interaction(&mut self, trigger: InteractionDeferredTrigger) {
        self.interaction = Some(trigger);
        self.record_key(DeferredTriggerKey::Interaction);
    }

    pub fn set_viewport(&mut self, trigger: ViewportDeferredTrigger) {
        self.viewport = Some(trigger);
        self.record_key(DeferredTriggerKey::Viewport);
    }

    pub fn set_never(&mut self, trigger: NeverDeferredTrigger) {
        self.never = Some(trigger);
        self.record_key(DeferredTriggerKey::Never);
    }

    /// Returns triggers as [`DeferredTrigger`] values in insertion order.
    pub fn ordered_triggers(&self) -> Vec<DeferredTrigger> {
        let mut out = Vec::with_capacity(self.defined_order.len());
        for &key in &self.defined_order {
            match key {
                DeferredTriggerKey::When => {
                    if let Some(t) = &self.when {
                        out.push(DeferredTrigger::Bound(t.clone()));
                    }
                }
                DeferredTriggerKey::Idle => {
                    if let Some(t) = &self.idle {
                        out.push(DeferredTrigger::Idle(t.clone()));
                    }
                }
                DeferredTriggerKey::Immediate => {
                    if let Some(t) = &self.immediate {
                        out.push(DeferredTrigger::Immediate(t.clone()));
                    }
                }
                DeferredTriggerKey::Hover => {
                    if let Some(t) = &self.hover {
                        out.push(DeferredTrigger::Hover(t.clone()));
                    }
                }
                DeferredTriggerKey::Timer => {
                    if let Some(t) = &self.timer {
                        out.push(DeferredTrigger::Timer(t.clone()));
                    }
                }
                DeferredTriggerKey::Interaction => {
                    if let Some(t) = &self.interaction {
                        out.push(DeferredTrigger::Interaction(t.clone()));
                    }
                }
                DeferredTriggerKey::Viewport => {
                    if let Some(t) = &self.viewport {
                        out.push(DeferredTrigger::Viewport(t.clone()));
                    }
                }
                DeferredTriggerKey::Never => {
                    if let Some(t) = &self.never {
                        out.push(DeferredTrigger::Never(t.clone()));
                    }
                }
            }
        }
        out
    }
}

arc_ast_struct! {
    /// `@placeholder` block connected to a [`DeferredBlock`].
    pub struct DeferredBlockPlaceholder(DeferredBlockPlaceholderInner) {
        pub children: Vec<Node>,
        pub minimum_time: Option<f64>,
        pub name_span: ParseSourceSpan,
        pub source_span: ParseSourceSpan,
        pub start_source_span: ParseSourceSpan,
        pub end_source_span: Option<ParseSourceSpan>,
        pub i18n: Option<I18nMeta>,
    }
}

impl DeferredBlockPlaceholder {
    pub fn new(
        children: Vec<Node>,
        minimum_time: Option<f64>,
        name_span: ParseSourceSpan,
        source_span: ParseSourceSpan,
        start_source_span: ParseSourceSpan,
        end_source_span: Option<ParseSourceSpan>,
        i18n: Option<I18nMeta>,
    ) -> Self {
        Self::from_inner(DeferredBlockPlaceholderInner {
            children,
            minimum_time,
            name_span,
            source_span,
            start_source_span,
            end_source_span,
            i18n,
        })
    }

    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        visitor.visit_deferred_block_placeholder(self)
    }
}

arc_ast_struct! {
    /// `@loading` block connected to a [`DeferredBlock`].
    pub struct DeferredBlockLoading(DeferredBlockLoadingInner) {
        pub children: Vec<Node>,
        pub after_time: Option<f64>,
        pub minimum_time: Option<f64>,
        pub name_span: ParseSourceSpan,
        pub source_span: ParseSourceSpan,
        pub start_source_span: ParseSourceSpan,
        pub end_source_span: Option<ParseSourceSpan>,
        pub i18n: Option<I18nMeta>,
    }
}

impl DeferredBlockLoading {
    pub fn new(
        children: Vec<Node>,
        after_time: Option<f64>,
        minimum_time: Option<f64>,
        name_span: ParseSourceSpan,
        source_span: ParseSourceSpan,
        start_source_span: ParseSourceSpan,
        end_source_span: Option<ParseSourceSpan>,
        i18n: Option<I18nMeta>,
    ) -> Self {
        Self::from_inner(DeferredBlockLoadingInner {
            children,
            after_time,
            minimum_time,
            name_span,
            source_span,
            start_source_span,
            end_source_span,
            i18n,
        })
    }

    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        visitor.visit_deferred_block_loading(self)
    }
}

arc_ast_struct! {
    /// `@error` block connected to a [`DeferredBlock`].
    pub struct DeferredBlockError(DeferredBlockErrorInner) {
        pub children: Vec<Node>,
        pub name_span: ParseSourceSpan,
        pub source_span: ParseSourceSpan,
        pub start_source_span: ParseSourceSpan,
        pub end_source_span: Option<ParseSourceSpan>,
        pub i18n: Option<I18nMeta>,
    }
}

impl DeferredBlockError {
    pub fn new(
        children: Vec<Node>,
        name_span: ParseSourceSpan,
        source_span: ParseSourceSpan,
        start_source_span: ParseSourceSpan,
        end_source_span: Option<ParseSourceSpan>,
        i18n: Option<I18nMeta>,
    ) -> Self {
        Self::from_inner(DeferredBlockErrorInner {
            children,
            name_span,
            source_span,
            start_source_span,
            end_source_span,
            i18n,
        })
    }

    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        visitor.visit_deferred_block_error(self)
    }
}

arc_ast_struct! {
    /// `@content` block node.
    pub struct ContentBlock(ContentBlockInner) {
        pub name: String,
        pub variables: Vec<Variable>,
        pub children: Vec<Node>,
        pub name_span: ParseSourceSpan,
        pub source_span: ParseSourceSpan,
        pub start_source_span: ParseSourceSpan,
        pub end_source_span: Option<ParseSourceSpan>,
        pub i18n: Option<I18nMeta>,
    }
}

impl ContentBlock {
    pub fn new(
        name: impl Into<String>,
        variables: Vec<Variable>,
        children: Vec<Node>,
        name_span: ParseSourceSpan,
        source_span: ParseSourceSpan,
        start_source_span: ParseSourceSpan,
        end_source_span: Option<ParseSourceSpan>,
        i18n: Option<I18nMeta>,
    ) -> Self {
        Self::from_inner(ContentBlockInner {
            name: name.into(),
            variables,
            children,
            name_span,
            source_span,
            start_source_span,
            end_source_span,
            i18n,
        })
    }

    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        visitor.visit_content_block(self)
    }
}

arc_ast_struct! {
    /// `@boundary` block node.
    pub struct BoundaryBlock(BoundaryBlockInner) {
        pub children: Vec<Node>,
        pub error_blocks: Vec<BoundaryErrorBlock>,
        pub name_span: ParseSourceSpan,
        pub source_span: ParseSourceSpan,
        pub main_block_span: ParseSourceSpan,
        pub start_source_span: ParseSourceSpan,
        pub end_source_span: Option<ParseSourceSpan>,
        pub i18n: Option<I18nMeta>,
    }
}

impl BoundaryBlock {
    pub fn new(
        children: Vec<Node>,
        error_blocks: Vec<BoundaryErrorBlock>,
        name_span: ParseSourceSpan,
        source_span: ParseSourceSpan,
        main_block_span: ParseSourceSpan,
        start_source_span: ParseSourceSpan,
        end_source_span: Option<ParseSourceSpan>,
        i18n: Option<I18nMeta>,
    ) -> Self {
        Self::from_inner(BoundaryBlockInner {
            children,
            error_blocks,
            name_span,
            source_span,
            main_block_span,
            start_source_span,
            end_source_span,
            i18n,
        })
    }

    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        visitor.visit_boundary_block(self)
    }
}

arc_ast_struct! {
    /// `@error` block connected to a [`BoundaryBlock`].
    pub struct BoundaryErrorBlock(BoundaryErrorBlockInner) {
        pub children: Vec<Node>,
        pub context_variables: Vec<Variable>,
        pub expression: Option<AST>,
        pub name_span: ParseSourceSpan,
        pub source_span: ParseSourceSpan,
        pub start_source_span: ParseSourceSpan,
        pub end_source_span: Option<ParseSourceSpan>,
        pub i18n: Option<I18nMeta>,
    }
}

impl BoundaryErrorBlock {
    pub fn new(
        children: Vec<Node>,
        context_variables: Vec<Variable>,
        expression: Option<AST>,
        name_span: ParseSourceSpan,
        source_span: ParseSourceSpan,
        start_source_span: ParseSourceSpan,
        end_source_span: Option<ParseSourceSpan>,
        i18n: Option<I18nMeta>,
    ) -> Self {
        Self::from_inner(BoundaryErrorBlockInner {
            children,
            context_variables,
            expression,
            name_span,
            source_span,
            start_source_span,
            end_source_span,
            i18n,
        })
    }

    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        visitor.visit_boundary_error_block(self)
    }
}

arc_ast_struct! {
    /// `@defer` block node.
    pub struct DeferredBlock(DeferredBlockInner) {
        pub children: Vec<Node>,
        pub triggers: DeferredBlockTriggers,
        pub prefetch_triggers: DeferredBlockTriggers,
        pub hydrate_triggers: DeferredBlockTriggers,
        pub placeholder: Option<DeferredBlockPlaceholder>,
        pub loading: Option<DeferredBlockLoading>,
        pub error: Option<DeferredBlockError>,
        pub name_span: ParseSourceSpan,
        pub source_span: ParseSourceSpan,
        pub main_block_span: ParseSourceSpan,
        pub start_source_span: ParseSourceSpan,
        pub end_source_span: Option<ParseSourceSpan>,
        pub defined_name: Option<String>,
        pub i18n: Option<I18nMeta>,
    }
}

impl DeferredBlock {
    pub fn new(
        children: Vec<Node>,
        triggers: DeferredBlockTriggers,
        prefetch_triggers: DeferredBlockTriggers,
        hydrate_triggers: DeferredBlockTriggers,
        placeholder: Option<DeferredBlockPlaceholder>,
        loading: Option<DeferredBlockLoading>,
        error: Option<DeferredBlockError>,
        name_span: ParseSourceSpan,
        source_span: ParseSourceSpan,
        main_block_span: ParseSourceSpan,
        start_source_span: ParseSourceSpan,
        end_source_span: Option<ParseSourceSpan>,
        defined_name: Option<String>,
        i18n: Option<I18nMeta>,
    ) -> Self {
        Self::from_inner(DeferredBlockInner {
            children,
            triggers,
            prefetch_triggers,
            hydrate_triggers,
            placeholder,
            loading,
            error,
            name_span,
            source_span,
            main_block_span,
            start_source_span,
            end_source_span,
            defined_name,
            i18n,
        })
    }

    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        visitor.visit_deferred_block(self)
    }

    /// Visits hydrate triggers, triggers, prefetch triggers, children, and connected blocks
    /// (`placeholder`, `loading`, `error`) in Angular's exact `DeferredBlock.visitAll` order.
    pub fn visit_all<V: Visitor + ?Sized>(&self, visitor: &mut V) {
        let hydrate_nodes: Vec<Node> = self
            .hydrate_triggers
            .ordered_triggers()
            .into_iter()
            .map(Node::DeferredTrigger)
            .collect();
        visit_all(visitor, &hydrate_nodes);

        let trigger_nodes: Vec<Node> = self
            .triggers
            .ordered_triggers()
            .into_iter()
            .map(Node::DeferredTrigger)
            .collect();
        visit_all(visitor, &trigger_nodes);

        let prefetch_nodes: Vec<Node> = self
            .prefetch_triggers
            .ordered_triggers()
            .into_iter()
            .map(Node::DeferredTrigger)
            .collect();
        visit_all(visitor, &prefetch_nodes);

        visit_all(visitor, &self.children);

        let mut remaining = Vec::new();
        if let Some(p) = &self.placeholder {
            remaining.push(Node::DeferredBlockPlaceholder(p.clone()));
        }
        if let Some(l) = &self.loading {
            remaining.push(Node::DeferredBlockLoading(l.clone()));
        }
        if let Some(e) = &self.error {
            remaining.push(Node::DeferredBlockError(e.clone()));
        }
        visit_all(visitor, &remaining);
    }
}

arc_ast_struct! {
    /// `@switch` block node.
    pub struct SwitchBlock(SwitchBlockInner) {
        pub expression: ASTWithSource,
        pub groups: Vec<SwitchBlockCaseGroup>,
        pub unknown_blocks: Vec<UnknownBlock>,
        pub exhaustive_check: Option<SwitchExhaustiveCheck>,
        pub source_span: ParseSourceSpan,
        pub start_source_span: ParseSourceSpan,
        pub end_source_span: Option<ParseSourceSpan>,
        pub name_span: ParseSourceSpan,
    }
}

impl SwitchBlock {
    pub fn new(
        expression: ASTWithSource,
        groups: Vec<SwitchBlockCaseGroup>,
        unknown_blocks: Vec<UnknownBlock>,
        exhaustive_check: Option<SwitchExhaustiveCheck>,
        source_span: ParseSourceSpan,
        start_source_span: ParseSourceSpan,
        end_source_span: Option<ParseSourceSpan>,
        name_span: ParseSourceSpan,
    ) -> Self {
        Self::from_inner(SwitchBlockInner {
            expression,
            groups,
            unknown_blocks,
            exhaustive_check,
            source_span,
            start_source_span,
            end_source_span,
            name_span,
        })
    }

    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        visitor.visit_switch_block(self)
    }
}

arc_ast_struct! {
    /// `@case` or `@default` clause inside a [`SwitchBlockCaseGroup`].
    pub struct SwitchBlockCase(SwitchBlockCaseInner) {
        pub expression: Option<ASTWithSource>,
        pub source_span: ParseSourceSpan,
        pub start_source_span: ParseSourceSpan,
        pub end_source_span: Option<ParseSourceSpan>,
        pub name_span: ParseSourceSpan,
    }
}

impl SwitchBlockCase {
    pub fn new(
        expression: Option<ASTWithSource>,
        source_span: ParseSourceSpan,
        start_source_span: ParseSourceSpan,
        end_source_span: Option<ParseSourceSpan>,
        name_span: ParseSourceSpan,
    ) -> Self {
        Self::from_inner(SwitchBlockCaseInner {
            expression,
            source_span,
            start_source_span,
            end_source_span,
            name_span,
        })
    }

    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        visitor.visit_switch_block_case(self)
    }
}

arc_ast_struct! {
    /// Group of one or more fallthrough [`SwitchBlockCase`]s sharing a body.
    pub struct SwitchBlockCaseGroup(SwitchBlockCaseGroupInner) {
        pub cases: Vec<SwitchBlockCase>,
        pub children: Vec<Node>,
        pub source_span: ParseSourceSpan,
        pub start_source_span: ParseSourceSpan,
        pub end_source_span: Option<ParseSourceSpan>,
        pub name_span: ParseSourceSpan,
        pub i18n: Option<I18nMeta>,
    }
}

impl SwitchBlockCaseGroup {
    pub fn new(
        cases: Vec<SwitchBlockCase>,
        children: Vec<Node>,
        source_span: ParseSourceSpan,
        start_source_span: ParseSourceSpan,
        end_source_span: Option<ParseSourceSpan>,
        name_span: ParseSourceSpan,
        i18n: Option<I18nMeta>,
    ) -> Self {
        Self::from_inner(SwitchBlockCaseGroupInner {
            cases,
            children,
            source_span,
            start_source_span,
            end_source_span,
            name_span,
            i18n,
        })
    }

    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        visitor.visit_switch_block_case_group(self)
    }
}

arc_ast_struct! {
    /// `@default never` exhaustive check inside a [`SwitchBlock`].
    pub struct SwitchExhaustiveCheck(SwitchExhaustiveCheckInner) {
        pub expression: Option<ASTWithSource>,
        pub source_span: ParseSourceSpan,
        pub start_source_span: ParseSourceSpan,
        pub end_source_span: Option<ParseSourceSpan>,
        pub name_span: ParseSourceSpan,
    }
}

impl SwitchExhaustiveCheck {
    pub fn new(
        expression: Option<ASTWithSource>,
        source_span: ParseSourceSpan,
        start_source_span: ParseSourceSpan,
        end_source_span: Option<ParseSourceSpan>,
        name_span: ParseSourceSpan,
    ) -> Self {
        Self::from_inner(SwitchExhaustiveCheckInner {
            expression,
            source_span,
            start_source_span,
            end_source_span,
            name_span,
        })
    }

    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        visitor.visit_switch_exhaustive_check(self)
    }
}

arc_ast_struct! {
    /// `@for` loop block node.
    pub struct ForLoopBlock(ForLoopBlockInner) {
        pub item: Variable,
        pub expression: ASTWithSource,
        pub track_by: Option<ASTWithSource>,
        pub track_keyword_span: Option<ParseSourceSpan>,
        pub context_variables: Vec<Variable>,
        pub children: Vec<Node>,
        pub empty: Option<ForLoopBlockEmpty>,
        pub source_span: ParseSourceSpan,
        pub main_block_span: ParseSourceSpan,
        pub start_source_span: ParseSourceSpan,
        pub end_source_span: Option<ParseSourceSpan>,
        pub name_span: ParseSourceSpan,
        pub i18n: Option<I18nMeta>,
    }
}

impl ForLoopBlock {
    pub fn new(
        item: Variable,
        expression: ASTWithSource,
        track_by: Option<ASTWithSource>,
        track_keyword_span: Option<ParseSourceSpan>,
        context_variables: Vec<Variable>,
        children: Vec<Node>,
        empty: Option<ForLoopBlockEmpty>,
        source_span: ParseSourceSpan,
        main_block_span: ParseSourceSpan,
        start_source_span: ParseSourceSpan,
        end_source_span: Option<ParseSourceSpan>,
        name_span: ParseSourceSpan,
        i18n: Option<I18nMeta>,
    ) -> Self {
        Self::from_inner(ForLoopBlockInner {
            item,
            expression,
            track_by,
            track_keyword_span,
            context_variables,
            children,
            empty,
            source_span,
            main_block_span,
            start_source_span,
            end_source_span,
            name_span,
            i18n,
        })
    }

    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        visitor.visit_for_loop_block(self)
    }
}

arc_ast_struct! {
    /// `@empty` block connected to a [`ForLoopBlock`].
    pub struct ForLoopBlockEmpty(ForLoopBlockEmptyInner) {
        pub children: Vec<Node>,
        pub source_span: ParseSourceSpan,
        pub start_source_span: ParseSourceSpan,
        pub end_source_span: Option<ParseSourceSpan>,
        pub name_span: ParseSourceSpan,
        pub i18n: Option<I18nMeta>,
    }
}

impl ForLoopBlockEmpty {
    pub fn new(
        children: Vec<Node>,
        source_span: ParseSourceSpan,
        start_source_span: ParseSourceSpan,
        end_source_span: Option<ParseSourceSpan>,
        name_span: ParseSourceSpan,
        i18n: Option<I18nMeta>,
    ) -> Self {
        Self::from_inner(ForLoopBlockEmptyInner {
            children,
            source_span,
            start_source_span,
            end_source_span,
            name_span,
            i18n,
        })
    }

    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        visitor.visit_for_loop_block_empty(self)
    }
}

arc_ast_struct! {
    /// `@if` block node containing one or more [`IfBlockBranch`]es.
    pub struct IfBlock(IfBlockInner) {
        pub branches: Vec<IfBlockBranch>,
        pub source_span: ParseSourceSpan,
        pub start_source_span: ParseSourceSpan,
        pub end_source_span: Option<ParseSourceSpan>,
        pub name_span: ParseSourceSpan,
    }
}

impl IfBlock {
    pub fn new(
        branches: Vec<IfBlockBranch>,
        source_span: ParseSourceSpan,
        start_source_span: ParseSourceSpan,
        end_source_span: Option<ParseSourceSpan>,
        name_span: ParseSourceSpan,
    ) -> Self {
        Self::from_inner(IfBlockInner {
            branches,
            source_span,
            start_source_span,
            end_source_span,
            name_span,
        })
    }

    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        visitor.visit_if_block(self)
    }
}

arc_ast_struct! {
    /// Single branch (`@if`, `@else if`, or `@else`) of an [`IfBlock`].
    pub struct IfBlockBranch(IfBlockBranchInner) {
        pub expression: Option<ASTWithSource>,
        pub children: Vec<Node>,
        pub expression_alias: Option<Variable>,
        pub source_span: ParseSourceSpan,
        pub start_source_span: ParseSourceSpan,
        pub end_source_span: Option<ParseSourceSpan>,
        pub name_span: ParseSourceSpan,
        pub i18n: Option<I18nMeta>,
    }
}

impl IfBlockBranch {
    pub fn new(
        expression: Option<ASTWithSource>,
        children: Vec<Node>,
        expression_alias: Option<Variable>,
        source_span: ParseSourceSpan,
        start_source_span: ParseSourceSpan,
        end_source_span: Option<ParseSourceSpan>,
        name_span: ParseSourceSpan,
        i18n: Option<I18nMeta>,
    ) -> Self {
        Self::from_inner(IfBlockBranchInner {
            expression,
            children,
            expression_alias,
            source_span,
            start_source_span,
            end_source_span,
            name_span,
            i18n,
        })
    }

    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        visitor.visit_if_block_branch(self)
    }
}

arc_ast_struct! {
    @eq
    /// Unrecognized `@block` node preserved for diagnostics and IDE completion.
    pub struct UnknownBlock(UnknownBlockInner) {
        pub name: String,
        pub source_span: ParseSourceSpan,
        pub name_span: ParseSourceSpan,
    }
}

impl UnknownBlock {
    pub fn new(
        name: impl Into<String>,
        source_span: ParseSourceSpan,
        name_span: ParseSourceSpan,
    ) -> Self {
        Self::from_inner(UnknownBlockInner {
            name: name.into(),
            source_span,
            name_span,
        })
    }

    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        visitor.visit_unknown_block(self)
    }
}

arc_ast_struct! {
    /// `@let name = expr;` declaration node.
    pub struct LetDeclaration(LetDeclarationInner) {
        pub name: String,
        pub value: ASTWithSource,
        pub source_span: ParseSourceSpan,
        pub name_span: ParseSourceSpan,
        pub value_span: ParseSourceSpan,
    }
}

impl LetDeclaration {
    pub fn new(
        name: impl Into<String>,
        value: ASTWithSource,
        source_span: ParseSourceSpan,
        name_span: ParseSourceSpan,
        value_span: ParseSourceSpan,
    ) -> Self {
        Self::from_inner(LetDeclarationInner {
            name: name.into(),
            value,
            source_span,
            name_span,
            value_span,
        })
    }

    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        visitor.visit_let_declaration(self)
    }
}

/// Entry in [`Template::template_attrs`] (`BoundAttribute | TextAttribute` in TypeScript).
#[derive(Debug, Clone, PartialEq)]
pub enum TemplateAttr {
    Text(TextAttribute),
    Bound(BoundAttribute),
}

impl TemplateAttr {
    pub fn name(&self) -> &str {
        match self {
            Self::Text(a) => &a.name,
            Self::Bound(a) => &a.name,
        }
    }

    pub fn source_span(&self) -> &ParseSourceSpan {
        match self {
            Self::Text(a) => &a.source_span,
            Self::Bound(a) => &a.source_span,
        }
    }

    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        match self {
            Self::Text(a) => a.visit(visitor),
            Self::Bound(a) => a.visit(visitor),
        }
    }
}

arc_ast_struct! {
    /// `<ng-template>` or inline structural-directive wrapper template node.
    pub struct Template(TemplateInner) {
        pub tag_name: Option<String>,
        pub attributes: Vec<TextAttribute>,
        pub inputs: Vec<BoundAttribute>,
        pub outputs: Vec<BoundEvent>,
        pub template_attrs: Vec<TemplateAttr>,
        pub children: Vec<Node>,
        pub references: Vec<Reference>,
        pub variables: Vec<Variable>,
        pub is_self_closing: bool,
        pub source_span: ParseSourceSpan,
        pub start_source_span: ParseSourceSpan,
        pub end_source_span: Option<ParseSourceSpan>,
        pub i18n: Option<I18nMeta>,
    }
}

impl Template {
    pub fn new(
        tag_name: Option<String>,
        attributes: Vec<TextAttribute>,
        inputs: Vec<BoundAttribute>,
        outputs: Vec<BoundEvent>,
        template_attrs: Vec<TemplateAttr>,
        children: Vec<Node>,
        references: Vec<Reference>,
        variables: Vec<Variable>,
        is_self_closing: bool,
        source_span: ParseSourceSpan,
        start_source_span: ParseSourceSpan,
        end_source_span: Option<ParseSourceSpan>,
        i18n: Option<I18nMeta>,
    ) -> Self {
        Self::from_inner(TemplateInner {
            tag_name,
            attributes,
            inputs,
            outputs,
            template_attrs,
            children,
            references,
            variables,
            is_self_closing,
            source_span,
            start_source_span,
            end_source_span,
            i18n,
        })
    }

    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        visitor.visit_template(self)
    }
}

arc_ast_struct! {
    /// `<ng-content>` projection node.
    pub struct Content(ContentInner) {
        pub name: String,
        pub selector: String,
        pub attributes: Vec<TextAttribute>,
        pub children: Vec<Node>,
        pub is_self_closing: bool,
        pub source_span: ParseSourceSpan,
        pub start_source_span: ParseSourceSpan,
        pub end_source_span: Option<ParseSourceSpan>,
        pub i18n: Option<I18nMeta>,
    }
}

impl Content {
    pub fn new(
        selector: impl Into<String>,
        attributes: Vec<TextAttribute>,
        children: Vec<Node>,
        is_self_closing: bool,
        source_span: ParseSourceSpan,
        start_source_span: ParseSourceSpan,
        end_source_span: Option<ParseSourceSpan>,
        i18n: Option<I18nMeta>,
    ) -> Self {
        Self::from_inner(ContentInner {
            name: "ng-content".to_string(),
            selector: selector.into(),
            attributes,
            children,
            is_self_closing,
            source_span,
            start_source_span,
            end_source_span,
            i18n,
        })
    }

    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        visitor.visit_content(self)
    }
}

arc_ast_struct! {
    @eq_hash
    /// Template variable (`let-item` or microsyntax/control-flow variable).
    pub struct Variable(VariableInner) {
        pub name: String,
        pub value: String,
        pub source_span: ParseSourceSpan,
        pub key_span: ParseSourceSpan,
        pub value_span: Option<ParseSourceSpan>,
    }
}

impl Variable {
    pub fn new(
        name: impl Into<String>,
        value: impl Into<String>,
        source_span: ParseSourceSpan,
        key_span: ParseSourceSpan,
        value_span: Option<ParseSourceSpan>,
    ) -> Self {
        Self::from_inner(VariableInner {
            name: name.into(),
            value: value.into(),
            source_span,
            key_span,
            value_span,
        })
    }

    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        visitor.visit_variable(self)
    }
}

arc_ast_struct! {
    @eq_hash
    /// Local template reference (`#ref` or `ref-foo`).
    pub struct Reference(ReferenceInner) {
        pub name: String,
        pub value: String,
        pub source_span: ParseSourceSpan,
        pub key_span: ParseSourceSpan,
        pub value_span: Option<ParseSourceSpan>,
    }
}

impl Reference {
    pub fn new(
        name: impl Into<String>,
        value: impl Into<String>,
        source_span: ParseSourceSpan,
        key_span: ParseSourceSpan,
        value_span: Option<ParseSourceSpan>,
    ) -> Self {
        Self::from_inner(ReferenceInner {
            name: name.into(),
            value: value.into(),
            source_span,
            key_span,
            value_span,
        })
    }

    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        visitor.visit_reference(self)
    }
}

/// Value stored in [`Icu::placeholders`] (`Text | BoundText` in TypeScript).
#[derive(Debug, Clone, PartialEq)]
pub enum IcuPlaceholderValue {
    Text(Text),
    BoundText(BoundText),
}

impl IcuPlaceholderValue {
    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        match self {
            Self::Text(t) => t.visit(visitor),
            Self::BoundText(bt) => bt.visit(visitor),
        }
    }
}

arc_ast_struct! {
    /// ICU message expansion node.
    pub struct Icu(IcuInner) {
        pub vars: IndexMap<String, BoundText>,
        pub placeholders: IndexMap<String, IcuPlaceholderValue>,
        pub source_span: ParseSourceSpan,
        pub i18n: Option<I18nMeta>,
    }
}

impl Icu {
    pub fn new(
        vars: IndexMap<String, BoundText>,
        placeholders: IndexMap<String, IcuPlaceholderValue>,
        source_span: ParseSourceSpan,
        i18n: Option<I18nMeta>,
    ) -> Self {
        Self::from_inner(IcuInner {
            vars,
            placeholders,
            source_span,
            i18n,
        })
    }

    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V) -> V::Result {
        visitor.visit_icu(self)
    }
}

arc_ast_struct! {
    /// AST node representing the host element of a directive (used for type checking).
    pub struct HostElement(HostElementInner) {
        pub tag_names: Vec<String>,
        pub bindings: Vec<BoundAttribute>,
        pub listeners: Vec<BoundEvent>,
        pub source_span: ParseSourceSpan,
    }
}

impl HostElement {
    pub fn new(
        tag_names: Vec<String>,
        bindings: Vec<BoundAttribute>,
        listeners: Vec<BoundEvent>,
        source_span: ParseSourceSpan,
    ) -> Self {
        assert!(
            !tag_names.is_empty(),
            "HostElement must have at least one tag name."
        );
        Self::from_inner(HostElementInner {
            tag_names,
            bindings,
            listeners,
            source_span,
        })
    }

    pub fn visit<V: Visitor + ?Sized>(&self, _visitor: &mut V) -> V::Result {
        panic!("HostElement cannot be visited");
    }
}

/// Visitor over Render3 [`Node`]s.
pub trait Visitor {
    type Result;

    /// Optional generic pre-visit hook. If implemented to return `Some(res)`, `visit_all` skips
    /// calling the typed visit method (matching `if (visitor.visit)` in TypeScript).
    fn visit_node(&mut self, _node: &Node) -> Option<Self::Result> {
        None
    }

    fn visit_element(&mut self, element: &Element) -> Self::Result;
    fn visit_template(&mut self, template: &Template) -> Self::Result;
    fn visit_content(&mut self, content: &Content) -> Self::Result;
    fn visit_variable(&mut self, variable: &Variable) -> Self::Result;
    fn visit_reference(&mut self, reference: &Reference) -> Self::Result;
    fn visit_text_attribute(&mut self, attribute: &TextAttribute) -> Self::Result;
    fn visit_bound_attribute(&mut self, attribute: &BoundAttribute) -> Self::Result;
    fn visit_bound_event(&mut self, attribute: &BoundEvent) -> Self::Result;
    fn visit_text(&mut self, text: &Text) -> Self::Result;
    fn visit_bound_text(&mut self, text: &BoundText) -> Self::Result;
    fn visit_icu(&mut self, icu: &Icu) -> Self::Result;
    fn visit_deferred_block(&mut self, deferred: &DeferredBlock) -> Self::Result;
    fn visit_deferred_block_placeholder(
        &mut self,
        block: &DeferredBlockPlaceholder,
    ) -> Self::Result;
    fn visit_deferred_block_error(&mut self, block: &DeferredBlockError) -> Self::Result;
    fn visit_deferred_block_loading(&mut self, block: &DeferredBlockLoading) -> Self::Result;
    fn visit_deferred_trigger(&mut self, trigger: &DeferredTrigger) -> Self::Result;
    fn visit_switch_block(&mut self, block: &SwitchBlock) -> Self::Result;
    fn visit_switch_block_case(&mut self, block: &SwitchBlockCase) -> Self::Result;
    fn visit_switch_block_case_group(&mut self, block: &SwitchBlockCaseGroup) -> Self::Result;
    fn visit_switch_exhaustive_check(&mut self, block: &SwitchExhaustiveCheck) -> Self::Result;
    fn visit_for_loop_block(&mut self, block: &ForLoopBlock) -> Self::Result;
    fn visit_for_loop_block_empty(&mut self, block: &ForLoopBlockEmpty) -> Self::Result;
    fn visit_if_block(&mut self, block: &IfBlock) -> Self::Result;
    fn visit_if_block_branch(&mut self, block: &IfBlockBranch) -> Self::Result;
    fn visit_boundary_block(&mut self, block: &BoundaryBlock) -> Self::Result;
    fn visit_boundary_error_block(&mut self, block: &BoundaryErrorBlock) -> Self::Result;
    fn visit_unknown_block(&mut self, block: &UnknownBlock) -> Self::Result;
    fn visit_let_declaration(&mut self, decl: &LetDeclaration) -> Self::Result;
    fn visit_content_block(&mut self, block: &ContentBlock) -> Self::Result;
}

/// Visits every node in `nodes` and returns collected results.
pub fn visit_all<V: Visitor + ?Sized>(visitor: &mut V, nodes: &[Node]) -> Vec<V::Result> {
    let mut result = Vec::with_capacity(nodes.len());
    for node in nodes {
        if let Some(res) = visitor.visit_node(node) {
            result.push(res);
        } else {
            result.push(node.visit(visitor));
        }
    }
    result
}

/// Trait with default recursive traversal over Render3 AST nodes (port of `RecursiveVisitor`).
pub trait RecursiveVisitor {
    fn visit_element(&mut self, element: &Element) {
        walk_element(self, element);
    }

    fn visit_template(&mut self, template: &Template) {
        walk_template(self, template);
    }

    fn visit_deferred_block(&mut self, deferred: &DeferredBlock) {
        walk_deferred_block(self, deferred);
    }

    fn visit_deferred_block_placeholder(&mut self, block: &DeferredBlockPlaceholder) {
        walk_nodes(self, &block.children);
    }

    fn visit_deferred_block_error(&mut self, block: &DeferredBlockError) {
        walk_nodes(self, &block.children);
    }

    fn visit_deferred_block_loading(&mut self, block: &DeferredBlockLoading) {
        walk_nodes(self, &block.children);
    }

    fn visit_switch_block(&mut self, block: &SwitchBlock) {
        for group in &block.groups {
            self.visit_switch_block_case_group(group);
        }
    }

    fn visit_switch_block_case(&mut self, _block: &SwitchBlockCase) {}

    fn visit_switch_block_case_group(&mut self, block: &SwitchBlockCaseGroup) {
        for case_node in &block.cases {
            self.visit_switch_block_case(case_node);
        }
        walk_nodes(self, &block.children);
    }

    fn visit_switch_exhaustive_check(&mut self, _block: &SwitchExhaustiveCheck) {}

    fn visit_for_loop_block(&mut self, block: &ForLoopBlock) {
        self.visit_variable(&block.item);
        for var in &block.context_variables {
            self.visit_variable(var);
        }
        walk_nodes(self, &block.children);
        if let Some(empty) = &block.empty {
            self.visit_for_loop_block_empty(empty);
        }
    }

    fn visit_for_loop_block_empty(&mut self, block: &ForLoopBlockEmpty) {
        walk_nodes(self, &block.children);
    }

    fn visit_if_block(&mut self, block: &IfBlock) {
        for branch in &block.branches {
            self.visit_if_block_branch(branch);
        }
    }

    fn visit_if_block_branch(&mut self, block: &IfBlockBranch) {
        walk_nodes(self, &block.children);
        if let Some(alias) = &block.expression_alias {
            self.visit_variable(alias);
        }
    }

    fn visit_boundary_block(&mut self, block: &BoundaryBlock) {
        walk_nodes(self, &block.children);
        for err in &block.error_blocks {
            self.visit_boundary_error_block(err);
        }
    }

    fn visit_boundary_error_block(&mut self, block: &BoundaryErrorBlock) {
        for var in &block.context_variables {
            self.visit_variable(var);
        }
        walk_nodes(self, &block.children);
    }

    fn visit_content(&mut self, content: &Content) {
        walk_nodes(self, &content.children);
    }

    fn visit_variable(&mut self, _variable: &Variable) {}
    fn visit_reference(&mut self, _reference: &Reference) {}
    fn visit_text_attribute(&mut self, _attribute: &TextAttribute) {}
    fn visit_bound_attribute(&mut self, _attribute: &BoundAttribute) {}
    fn visit_bound_event(&mut self, _attribute: &BoundEvent) {}
    fn visit_text(&mut self, _text: &Text) {}
    fn visit_bound_text(&mut self, _text: &BoundText) {}
    fn visit_icu(&mut self, _icu: &Icu) {}
    fn visit_deferred_trigger(&mut self, _trigger: &DeferredTrigger) {}
    fn visit_unknown_block(&mut self, _block: &UnknownBlock) {}
    fn visit_let_declaration(&mut self, _decl: &LetDeclaration) {}

    fn visit_content_block(&mut self, block: &ContentBlock) {
        walk_nodes(self, &block.children);
    }
}

pub fn walk_nodes<V: RecursiveVisitor + ?Sized>(visitor: &mut V, nodes: &[Node]) {
    for node in nodes {
        walk_node(visitor, node);
    }
}

pub fn walk_node<V: RecursiveVisitor + ?Sized>(visitor: &mut V, node: &Node) {
    match node {
        Node::Comment(_) => panic!("visit() not implemented for Comment"),
        Node::Text(n) => visitor.visit_text(n),
        Node::BoundText(n) => visitor.visit_bound_text(n),
        Node::TextAttribute(n) => visitor.visit_text_attribute(n),
        Node::BoundAttribute(n) => visitor.visit_bound_attribute(n),
        Node::BoundEvent(n) => visitor.visit_bound_event(n),
        Node::Element(n) => visitor.visit_element(n),
        Node::Template(n) => visitor.visit_template(n),
        Node::Content(n) => visitor.visit_content(n),
        Node::Variable(n) => visitor.visit_variable(n),
        Node::Reference(n) => visitor.visit_reference(n),
        Node::Icu(n) => visitor.visit_icu(n),
        Node::DeferredBlock(n) => visitor.visit_deferred_block(n),
        Node::DeferredBlockPlaceholder(n) => visitor.visit_deferred_block_placeholder(n),
        Node::DeferredBlockLoading(n) => visitor.visit_deferred_block_loading(n),
        Node::DeferredBlockError(n) => visitor.visit_deferred_block_error(n),
        Node::DeferredTrigger(n) => visitor.visit_deferred_trigger(n),
        Node::SwitchBlock(n) => visitor.visit_switch_block(n),
        Node::SwitchBlockCase(n) => visitor.visit_switch_block_case(n),
        Node::SwitchBlockCaseGroup(n) => visitor.visit_switch_block_case_group(n),
        Node::SwitchExhaustiveCheck(n) => visitor.visit_switch_exhaustive_check(n),
        Node::ForLoopBlock(n) => visitor.visit_for_loop_block(n),
        Node::ForLoopBlockEmpty(n) => visitor.visit_for_loop_block_empty(n),
        Node::IfBlock(n) => visitor.visit_if_block(n),
        Node::IfBlockBranch(n) => visitor.visit_if_block_branch(n),
        Node::UnknownBlock(n) => visitor.visit_unknown_block(n),
        Node::LetDeclaration(n) => visitor.visit_let_declaration(n),
        Node::ContentBlock(n) => visitor.visit_content_block(n),
        Node::BoundaryBlock(n) => visitor.visit_boundary_block(n),
        Node::BoundaryErrorBlock(n) => visitor.visit_boundary_error_block(n),
        Node::HostElement(_) => panic!("HostElement cannot be visited"),
    }
}

pub fn walk_element<V: RecursiveVisitor + ?Sized>(visitor: &mut V, element: &Element) {
    for attr in &element.attributes {
        visitor.visit_text_attribute(attr);
    }
    for input in &element.inputs {
        visitor.visit_bound_attribute(input);
    }
    for output in &element.outputs {
        visitor.visit_bound_event(output);
    }
    walk_nodes(visitor, &element.children);
    for reference in &element.references {
        visitor.visit_reference(reference);
    }
}

pub fn walk_template<V: RecursiveVisitor + ?Sized>(visitor: &mut V, template: &Template) {
    for attr in &template.attributes {
        visitor.visit_text_attribute(attr);
    }
    for input in &template.inputs {
        visitor.visit_bound_attribute(input);
    }
    for output in &template.outputs {
        visitor.visit_bound_event(output);
    }
    walk_nodes(visitor, &template.children);
    for reference in &template.references {
        visitor.visit_reference(reference);
    }
    for var in &template.variables {
        visitor.visit_variable(var);
    }
}

pub fn walk_deferred_block<V: RecursiveVisitor + ?Sized>(
    visitor: &mut V,
    deferred: &DeferredBlock,
) {
    for t in deferred.hydrate_triggers.ordered_triggers() {
        visitor.visit_deferred_trigger(&t);
    }
    for t in deferred.triggers.ordered_triggers() {
        visitor.visit_deferred_trigger(&t);
    }
    for t in deferred.prefetch_triggers.ordered_triggers() {
        visitor.visit_deferred_trigger(&t);
    }
    walk_nodes(visitor, &deferred.children);
    if let Some(p) = &deferred.placeholder {
        visitor.visit_deferred_block_placeholder(p);
    }
    if let Some(l) = &deferred.loading {
        visitor.visit_deferred_block_loading(l);
    }
    if let Some(e) = &deferred.error {
        visitor.visit_deferred_block_error(e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::{ParseLocation, ParseSourceFile};

    #[test]
    fn node_is_compact_and_clones_share_subtrees_via_arc() {
        assert!(
            std::mem::size_of::<Node>() <= 24,
            "expected compact Arc-backed Node (<= 24 bytes), got {} bytes",
            std::mem::size_of::<Node>()
        );

        let file = Arc::new(ParseSourceFile::new("<div>hello</div>", "comp.html"));
        let start = ParseLocation::new(Arc::clone(&file), 0, 0, 0);
        let end = ParseLocation::new(file, 16, 0, 16);
        let span = ParseSourceSpan::new(start, end);

        let child = Node::Text(Text::new("hello", span.clone()));
        let el = Element::new(
            "div",
            Vec::new(),
            Vec::new(),
            Vec::new(),
            vec![child],
            Vec::new(),
            false,
            span.clone(),
            span,
            None,
            false,
            None,
        );
        let cloned = el.clone();
        assert!(Arc::ptr_eq(&el.0, &cloned.0));
        assert_eq!(el, cloned);
    }
}
