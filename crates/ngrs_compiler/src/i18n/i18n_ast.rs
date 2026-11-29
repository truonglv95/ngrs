//! Port of `@angular/compiler/src/i18n/i18n_ast.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/i18n/i18n_ast.ts`

use indexmap::IndexMap;

use crate::util::ParseSourceSpan;

/// Describes the text contents of a placeholder as it appears in an ICU expression, including its
/// source span information.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessagePlaceholder {
    /// The text contents of the placeholder.
    pub text: String,
    /// The source span of the placeholder.
    pub source_span: ParseSourceSpan,
}

impl MessagePlaceholder {
    pub fn new(text: impl Into<String>, source_span: ParseSourceSpan) -> Self {
        Self {
            text: text.into(),
            source_span,
        }
    }
}

/// Source location span of a message (1-based line and column indices).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageSpan {
    pub file_path: String,
    pub start_line: usize,
    pub start_col: usize,
    pub end_line: usize,
    pub end_col: usize,
}

/// Translatable i18n message extracted from an Angular template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub sources: Vec<MessageSpan>,
    pub id: String,
    /// The ids to use if there are no custom id and if `i18nLegacyMessageIdFormat` is not empty.
    pub legacy_ids: Vec<String>,
    pub message_string: String,
    pub nodes: Vec<Node>,
    pub placeholders: IndexMap<String, MessagePlaceholder>,
    pub placeholder_to_message: IndexMap<String, Message>,
    pub meaning: String,
    pub description: String,
    pub custom_id: String,
}

impl Message {
    /// Creates a new i18n [`Message`].
    pub fn new(
        nodes: Vec<Node>,
        placeholders: IndexMap<String, MessagePlaceholder>,
        placeholder_to_message: IndexMap<String, Message>,
        meaning: impl Into<String>,
        description: impl Into<String>,
        custom_id: impl Into<String>,
    ) -> Self {
        let meaning = meaning.into();
        let description = description.into();
        let custom_id = custom_id.into();
        let id = custom_id.clone();
        let message_string = serialize_message(&nodes);

        let sources = if let (Some(first), Some(last)) = (nodes.first(), nodes.last()) {
            let first_span = first.source_span();
            let last_span = last.source_span();
            vec![MessageSpan {
                file_path: first_span.start.file.url.clone(),
                start_line: first_span.start.line as usize + 1,
                start_col: first_span.start.col as usize + 1,
                end_line: last_span.end.line as usize + 1,
                end_col: first_span.start.col as usize + 1,
            }]
        } else {
            Vec::new()
        };

        Self {
            sources,
            id,
            legacy_ids: Vec::new(),
            message_string,
            nodes,
            placeholders,
            placeholder_to_message,
            meaning,
            description,
            custom_id,
        }
    }
}

/// Plain text node inside an i18n message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    pub value: String,
    pub source_span: ParseSourceSpan,
}

impl Text {
    pub fn new(value: impl Into<String>, source_span: ParseSourceSpan) -> Self {
        Self {
            value: value.into(),
            source_span,
        }
    }
}

/// Container grouping child i18n AST nodes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Container {
    pub children: Vec<Node>,
    pub source_span: ParseSourceSpan,
}

impl Container {
    pub fn new(children: Vec<Node>, source_span: ParseSourceSpan) -> Self {
        Self {
            children,
            source_span,
        }
    }
}

/// ICU message node (e.g. `plural`, `select`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Icu {
    pub expression: String,
    pub r#type: String,
    pub cases: IndexMap<String, Node>,
    pub source_span: ParseSourceSpan,
    pub expression_placeholder: Option<String>,
    /// Placeholder name assigned when this ICU is extracted as a sub-message (e.g. `"ICU"` or `"ICU_1"`).
    pub name: String,
}

impl Icu {
    pub fn new(
        expression: impl Into<String>,
        r#type: impl Into<String>,
        cases: IndexMap<String, Node>,
        source_span: ParseSourceSpan,
        expression_placeholder: Option<String>,
    ) -> Self {
        Self {
            expression: expression.into(),
            r#type: r#type.into(),
            cases,
            source_span,
            expression_placeholder,
            name: String::new(),
        }
    }
}

/// Placeholder representing an HTML tag inside an i18n message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagPlaceholder {
    pub tag: String,
    pub attrs: IndexMap<String, String>,
    pub start_name: String,
    pub close_name: String,
    pub children: Vec<Node>,
    pub is_void: bool,
    pub source_span: ParseSourceSpan,
    pub start_source_span: Option<ParseSourceSpan>,
    pub end_source_span: Option<ParseSourceSpan>,
}

impl TagPlaceholder {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        tag: impl Into<String>,
        attrs: IndexMap<String, String>,
        start_name: impl Into<String>,
        close_name: impl Into<String>,
        children: Vec<Node>,
        is_void: bool,
        source_span: ParseSourceSpan,
        start_source_span: Option<ParseSourceSpan>,
        end_source_span: Option<ParseSourceSpan>,
    ) -> Self {
        Self {
            tag: tag.into(),
            attrs,
            start_name: start_name.into(),
            close_name: close_name.into(),
            children,
            is_void,
            source_span,
            start_source_span,
            end_source_span,
        }
    }
}

/// Placeholder representing an interpolated expression inside an i18n message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placeholder {
    pub value: String,
    pub name: String,
    pub source_span: ParseSourceSpan,
}

impl Placeholder {
    pub fn new(
        value: impl Into<String>,
        name: impl Into<String>,
        source_span: ParseSourceSpan,
    ) -> Self {
        Self {
            value: value.into(),
            name: name.into(),
            source_span,
        }
    }
}

/// Placeholder representing a nested/referenced ICU expression inside an i18n message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IcuPlaceholder {
    /// Used to capture a message computed from a previous processing pass (see `setI18nRefs()`).
    pub previous_message: Option<Box<Message>>,
    pub value: Icu,
    pub name: String,
    pub source_span: ParseSourceSpan,
}

impl IcuPlaceholder {
    pub fn new(value: Icu, name: impl Into<String>, source_span: ParseSourceSpan) -> Self {
        Self {
            previous_message: None,
            value,
            name: name.into(),
            source_span,
        }
    }
}

/// Placeholder representing a control-flow `@block` inside an i18n message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockPlaceholder {
    pub name: String,
    pub parameters: Vec<String>,
    pub start_name: String,
    pub close_name: String,
    pub children: Vec<Node>,
    pub source_span: ParseSourceSpan,
    pub start_source_span: Option<ParseSourceSpan>,
    pub end_source_span: Option<ParseSourceSpan>,
}

impl BlockPlaceholder {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        name: impl Into<String>,
        parameters: Vec<String>,
        start_name: impl Into<String>,
        close_name: impl Into<String>,
        children: Vec<Node>,
        source_span: ParseSourceSpan,
        start_source_span: Option<ParseSourceSpan>,
        end_source_span: Option<ParseSourceSpan>,
    ) -> Self {
        Self {
            name: name.into(),
            parameters,
            start_name: start_name.into(),
            close_name: close_name.into(),
            children,
            source_span,
            start_source_span,
            end_source_span,
        }
    }
}

/// Any node in an i18n message AST.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Text(Text),
    Container(Container),
    Icu(Icu),
    TagPlaceholder(TagPlaceholder),
    Placeholder(Placeholder),
    IcuPlaceholder(IcuPlaceholder),
    BlockPlaceholder(BlockPlaceholder),
}

impl Node {
    /// Returns the source span of this node.
    pub fn source_span(&self) -> &ParseSourceSpan {
        match self {
            Self::Text(n) => &n.source_span,
            Self::Container(n) => &n.source_span,
            Self::Icu(n) => &n.source_span,
            Self::TagPlaceholder(n) => &n.source_span,
            Self::Placeholder(n) => &n.source_span,
            Self::IcuPlaceholder(n) => &n.source_span,
            Self::BlockPlaceholder(n) => &n.source_span,
        }
    }

    /// Returns a mutable reference to the source span of this node.
    pub fn source_span_mut(&mut self) -> &mut ParseSourceSpan {
        match self {
            Self::Text(n) => &mut n.source_span,
            Self::Container(n) => &mut n.source_span,
            Self::Icu(n) => &mut n.source_span,
            Self::TagPlaceholder(n) => &mut n.source_span,
            Self::Placeholder(n) => &mut n.source_span,
            Self::IcuPlaceholder(n) => &mut n.source_span,
            Self::BlockPlaceholder(n) => &mut n.source_span,
        }
    }

    /// Dispatches this node to a [`Visitor`].
    pub fn visit<C, V: Visitor<C> + ?Sized>(&self, visitor: &mut V, context: C) -> V::Result {
        match self {
            Self::Text(n) => visitor.visit_text(n, context),
            Self::Container(n) => visitor.visit_container(n, context),
            Self::Icu(n) => visitor.visit_icu(n, context),
            Self::TagPlaceholder(n) => visitor.visit_tag_placeholder(n, context),
            Self::Placeholder(n) => visitor.visit_placeholder(n, context),
            Self::IcuPlaceholder(n) => visitor.visit_icu_placeholder(n, context),
            Self::BlockPlaceholder(n) => visitor.visit_block_placeholder(n, context),
        }
    }
}

/// Each HTML node that is affected by an i18n tag will also have an `i18n` property that is of
/// type `I18nMeta`.
///
/// This information is either a [`Message`], which indicates it is the root of an i18n message,
/// or a [`Node`], which indicates it is part of a containing [`Message`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum I18nMeta {
    Message(std::sync::Arc<Message>),
    Node(std::sync::Arc<Node>),
}

/// Visitor over i18n AST [`Node`]s.
pub trait Visitor<C = ()> {
    type Result;

    fn visit_text(&mut self, text: &Text, context: C) -> Self::Result;
    fn visit_container(&mut self, container: &Container, context: C) -> Self::Result;
    fn visit_icu(&mut self, icu: &Icu, context: C) -> Self::Result;
    fn visit_tag_placeholder(&mut self, ph: &TagPlaceholder, context: C) -> Self::Result;
    fn visit_placeholder(&mut self, ph: &Placeholder, context: C) -> Self::Result;
    fn visit_icu_placeholder(&mut self, ph: &IcuPlaceholder, context: C) -> Self::Result;
    fn visit_block_placeholder(&mut self, ph: &BlockPlaceholder, context: C) -> Self::Result;
}

/// Visitor that deep-clones an i18n AST.
#[derive(Debug, Clone, Copy, Default)]
pub struct CloneVisitor;

impl CloneVisitor {
    pub fn new() -> Self {
        Self
    }
}

impl<C: Copy> Visitor<C> for CloneVisitor {
    type Result = Node;

    fn visit_text(&mut self, text: &Text, _context: C) -> Node {
        Node::Text(Text::new(text.value.clone(), text.source_span.clone()))
    }

    fn visit_container(&mut self, container: &Container, context: C) -> Node {
        let children = container
            .children
            .iter()
            .map(|n| n.visit(self, context))
            .collect();
        Node::Container(Container::new(children, container.source_span.clone()))
    }

    fn visit_icu(&mut self, icu: &Icu, context: C) -> Node {
        let mut cases = IndexMap::with_capacity(icu.cases.len());
        for (key, case_node) in &icu.cases {
            cases.insert(key.clone(), case_node.visit(self, context));
        }
        let mut cloned = Icu::new(
            icu.expression.clone(),
            icu.r#type.clone(),
            cases,
            icu.source_span.clone(),
            icu.expression_placeholder.clone(),
        );
        cloned.name.clone_from(&icu.name);
        Node::Icu(cloned)
    }

    fn visit_tag_placeholder(&mut self, ph: &TagPlaceholder, context: C) -> Node {
        let children = ph.children.iter().map(|n| n.visit(self, context)).collect();
        Node::TagPlaceholder(TagPlaceholder::new(
            ph.tag.clone(),
            ph.attrs.clone(),
            ph.start_name.clone(),
            ph.close_name.clone(),
            children,
            ph.is_void,
            ph.source_span.clone(),
            ph.start_source_span.clone(),
            ph.end_source_span.clone(),
        ))
    }

    fn visit_placeholder(&mut self, ph: &Placeholder, _context: C) -> Node {
        Node::Placeholder(Placeholder::new(
            ph.value.clone(),
            ph.name.clone(),
            ph.source_span.clone(),
        ))
    }

    fn visit_icu_placeholder(&mut self, ph: &IcuPlaceholder, _context: C) -> Node {
        Node::IcuPlaceholder(IcuPlaceholder::new(
            ph.value.clone(),
            ph.name.clone(),
            ph.source_span.clone(),
        ))
    }

    fn visit_block_placeholder(&mut self, ph: &BlockPlaceholder, context: C) -> Node {
        let children = ph.children.iter().map(|n| n.visit(self, context)).collect();
        Node::BlockPlaceholder(BlockPlaceholder::new(
            ph.name.clone(),
            ph.parameters.clone(),
            ph.start_name.clone(),
            ph.close_name.clone(),
            children,
            ph.source_span.clone(),
            ph.start_source_span.clone(),
            ph.end_source_span.clone(),
        ))
    }
}

/// Visitor that recursively walks all child nodes in an i18n AST.
#[derive(Debug, Clone, Copy, Default)]
pub struct RecurseVisitor;

impl RecurseVisitor {
    pub fn new() -> Self {
        Self
    }

    /// Recursively visits all children of `container` using `visitor`.
    pub fn visit_container_with<C: Copy, V: Visitor<C, Result = ()> + ?Sized>(
        visitor: &mut V,
        container: &Container,
        context: C,
    ) {
        for child in &container.children {
            child.visit(visitor, context);
        }
    }

    /// Recursively visits all cases of `icu` using `visitor`.
    pub fn visit_icu_with<C: Copy, V: Visitor<C, Result = ()> + ?Sized>(
        visitor: &mut V,
        icu: &Icu,
        context: C,
    ) {
        for case_node in icu.cases.values() {
            case_node.visit(visitor, context);
        }
    }

    /// Recursively visits all children of `ph` using `visitor`.
    pub fn visit_tag_placeholder_with<C: Copy, V: Visitor<C, Result = ()> + ?Sized>(
        visitor: &mut V,
        ph: &TagPlaceholder,
        context: C,
    ) {
        for child in &ph.children {
            child.visit(visitor, context);
        }
    }

    /// Recursively visits all children of `ph` using `visitor`.
    pub fn visit_block_placeholder_with<C: Copy, V: Visitor<C, Result = ()> + ?Sized>(
        visitor: &mut V,
        ph: &BlockPlaceholder,
        context: C,
    ) {
        for child in &ph.children {
            child.visit(visitor, context);
        }
    }
}

impl Visitor<()> for RecurseVisitor {
    type Result = ();

    fn visit_text(&mut self, _text: &Text, _context: ()) {}

    fn visit_container(&mut self, container: &Container, context: ()) {
        Self::visit_container_with(self, container, context);
    }

    fn visit_icu(&mut self, icu: &Icu, context: ()) {
        Self::visit_icu_with(self, icu, context);
    }

    fn visit_tag_placeholder(&mut self, ph: &TagPlaceholder, context: ()) {
        Self::visit_tag_placeholder_with(self, ph, context);
    }

    fn visit_placeholder(&mut self, _ph: &Placeholder, _context: ()) {}

    fn visit_icu_placeholder(&mut self, _ph: &IcuPlaceholder, _context: ()) {}

    fn visit_block_placeholder(&mut self, ph: &BlockPlaceholder, context: ()) {
        Self::visit_block_placeholder_with(self, ph, context);
    }
}

/// Serialize the message to the `$localize` backtick string format that would appear in compiled
/// code.
fn serialize_message(message_nodes: &[Node]) -> String {
    let mut visitor = LocalizeMessageStringVisitor;
    message_nodes
        .iter()
        .map(|n| n.visit(&mut visitor, ()))
        .collect::<String>()
}

struct LocalizeMessageStringVisitor;

impl Visitor<()> for LocalizeMessageStringVisitor {
    type Result = String;

    fn visit_text(&mut self, text: &Text, _context: ()) -> String {
        text.value.clone()
    }

    fn visit_container(&mut self, container: &Container, _context: ()) -> String {
        container
            .children
            .iter()
            .map(|child| child.visit(self, ()))
            .collect::<String>()
    }

    fn visit_icu(&mut self, icu: &Icu, _context: ()) -> String {
        let str_cases: Vec<String> = icu
            .cases
            .iter()
            .map(|(k, v)| format!("{k} {{{}}}", v.visit(self, ())))
            .collect();
        let exp_ph = icu
            .expression_placeholder
            .as_deref()
            .unwrap_or("undefined");
        format!("{{{exp_ph}, {}, {}}}", icu.r#type, str_cases.join(" "))
    }

    fn visit_tag_placeholder(&mut self, ph: &TagPlaceholder, _context: ()) -> String {
        let children: String = ph
            .children
            .iter()
            .map(|child| child.visit(self, ()))
            .collect();
        format!("{{${}}}{children}{{${}}}", ph.start_name, ph.close_name)
    }

    fn visit_placeholder(&mut self, ph: &Placeholder, _context: ()) -> String {
        format!("{{${}}}", ph.name)
    }

    fn visit_icu_placeholder(&mut self, ph: &IcuPlaceholder, _context: ()) -> String {
        format!("{{${}}}", ph.name)
    }

    fn visit_block_placeholder(&mut self, ph: &BlockPlaceholder, _context: ()) -> String {
        let children: String = ph
            .children
            .iter()
            .map(|child| child.visit(self, ()))
            .collect();
        format!("{{${}}}{children}{{${}}}", ph.start_name, ph.close_name)
    }
}
