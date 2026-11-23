//! Port of `@angular/compiler/src/ml_parser/ast.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/ml_parser/ast.ts`

use crate::ml_parser::tokens::{InterpolatedAttributeToken, InterpolatedTextToken};
use crate::util::ParseSourceSpan;

// Placeholder for I18nMeta until the i18n module is fully implemented.
pub type I18nMeta = String;

// ---------------------------------------------------------------------------
// AST Node types
// ---------------------------------------------------------------------------

/// A text node in the HTML AST.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    pub value: String,
    pub source_span: ParseSourceSpan,
    pub tokens: Vec<InterpolatedTextToken>,
    pub i18n: Option<I18nMeta>,
}

/// An ICU expansion node (e.g. `{count, plural, =0 {none} other {some}}`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expansion {
    pub switch_value: String,
    pub r#type: String,
    pub cases: Vec<ExpansionCase>,
    pub source_span: ParseSourceSpan,
    pub switch_value_source_span: ParseSourceSpan,
    pub i18n: Option<I18nMeta>,
}

/// A single case in an ICU expansion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpansionCase {
    pub value: String,
    pub expression: Vec<Node>,
    pub source_span: ParseSourceSpan,
    pub value_source_span: ParseSourceSpan,
    pub exp_source_span: ParseSourceSpan,
}

/// An HTML/template attribute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attribute {
    pub name: String,
    pub value: String,
    pub source_span: ParseSourceSpan,
    pub key_span: Option<ParseSourceSpan>,
    pub value_span: Option<ParseSourceSpan>,
    pub value_tokens: Option<Vec<InterpolatedAttributeToken>>,
    pub i18n: Option<I18nMeta>,
}

/// A comment that appears inside a start tag, e.g. `<!-- ... -->` within an element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartTagComment {
    pub value: String,
    /// Either `"single"` or `"multi"`.
    pub comment_type: StartTagCommentType,
    pub source_span: ParseSourceSpan,
}

/// Type of a start-tag comment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StartTagCommentType {
    Single,
    Multi,
}

/// An HTML element node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    pub name: String,
    pub attrs: Vec<Attribute>,
    pub children: Vec<Node>,
    pub is_self_closing: bool,
    pub source_span: ParseSourceSpan,
    pub start_source_span: ParseSourceSpan,
    pub end_source_span: Option<ParseSourceSpan>,
    pub is_void: bool,
    pub i18n: Option<I18nMeta>,
    pub comments: Vec<StartTagComment>,
}

/// An HTML comment node (`<!-- ... -->`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
    pub value: Option<String>,
    pub source_span: ParseSourceSpan,
}

/// An Angular template block (e.g. `@if`, `@for`, `@switch`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub name: String,
    pub parameters: Vec<BlockParameter>,
    pub children: Vec<Node>,
    pub source_span: ParseSourceSpan,
    pub name_span: ParseSourceSpan,
    pub start_source_span: ParseSourceSpan,
    pub end_source_span: Option<ParseSourceSpan>,
    pub i18n: Option<I18nMeta>,
}

/// A parameter within an Angular template block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockParameter {
    pub expression: String,
    pub source_span: ParseSourceSpan,
}

/// A `@let` declaration in an Angular template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LetDeclaration {
    pub name: String,
    pub value: String,
    pub source_span: ParseSourceSpan,
    pub name_span: ParseSourceSpan,
    pub value_span: ParseSourceSpan,
}

// ---------------------------------------------------------------------------
// Node enum
// ---------------------------------------------------------------------------

/// Any node in the HTML/template AST.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Text(Text),
    Element(Element),
    Comment(Comment),
    Expansion(Expansion),
    ExpansionCase(ExpansionCase),
    Attribute(Attribute),
    Block(Block),
    BlockParameter(BlockParameter),
    LetDeclaration(LetDeclaration),
    StartTagComment(StartTagComment),
}

impl Node {
    /// Returns the source span of this node.
    pub fn source_span(&self) -> &ParseSourceSpan {
        match self {
            Self::Text(n) => &n.source_span,
            Self::Element(n) => &n.source_span,
            Self::Comment(n) => &n.source_span,
            Self::Expansion(n) => &n.source_span,
            Self::ExpansionCase(n) => &n.source_span,
            Self::Attribute(n) => &n.source_span,
            Self::Block(n) => &n.source_span,
            Self::BlockParameter(n) => &n.source_span,
            Self::LetDeclaration(n) => &n.source_span,
            Self::StartTagComment(n) => &n.source_span,
        }
    }

    /// Dispatches to the appropriate visitor method.
    pub fn visit<V: Visitor + ?Sized>(&self, visitor: &mut V, context: &mut dyn std::any::Any) -> Option<Node> {
        match self {
            Self::Text(n) => visitor.visit_text(n, context),
            Self::Element(n) => visitor.visit_element(n, context),
            Self::Comment(n) => visitor.visit_comment(n, context),
            Self::Expansion(n) => visitor.visit_expansion(n, context),
            Self::ExpansionCase(n) => visitor.visit_expansion_case(n, context),
            Self::Attribute(n) => visitor.visit_attribute(n, context),
            Self::Block(n) => visitor.visit_block(n, context),
            Self::BlockParameter(n) => visitor.visit_block_parameter(n, context),
            Self::LetDeclaration(n) => visitor.visit_let_declaration(n, context),
            Self::StartTagComment(n) => visitor.visit_start_tag_comment(n, context),
        }
    }
}

// ---------------------------------------------------------------------------
// Visitor trait
// ---------------------------------------------------------------------------

/// Visitor pattern for traversing the HTML/template AST.
///
/// Returning a truthy value from `visit()` will prevent `visit_all()` from calling
/// the typed method and the returned result will become the result included in
/// `visit_all()`'s result vector.
pub trait Visitor {
    /// Generic pre-visit hook. If this returns `Some`, the typed visit method is skipped.
    fn visit(&mut self, _node: &Node, _context: &mut dyn std::any::Any) -> Option<Node> {
        None
    }

    fn visit_element(&mut self, element: &Element, context: &mut dyn std::any::Any) -> Option<Node>;
    fn visit_attribute(&mut self, attribute: &Attribute, context: &mut dyn std::any::Any) -> Option<Node>;
    fn visit_text(&mut self, text: &Text, context: &mut dyn std::any::Any) -> Option<Node>;
    fn visit_comment(&mut self, comment: &Comment, context: &mut dyn std::any::Any) -> Option<Node>;
    fn visit_expansion(&mut self, expansion: &Expansion, context: &mut dyn std::any::Any) -> Option<Node>;
    fn visit_expansion_case(&mut self, expansion_case: &ExpansionCase, context: &mut dyn std::any::Any) -> Option<Node>;
    fn visit_block(&mut self, block: &Block, context: &mut dyn std::any::Any) -> Option<Node>;
    fn visit_block_parameter(&mut self, parameter: &BlockParameter, context: &mut dyn std::any::Any) -> Option<Node>;
    fn visit_let_declaration(&mut self, decl: &LetDeclaration, context: &mut dyn std::any::Any) -> Option<Node>;

    fn visit_start_tag_comment(&mut self, _comment: &StartTagComment, _context: &mut dyn std::any::Any) -> Option<Node> {
        None
    }
}

// ---------------------------------------------------------------------------
// visit_all
// ---------------------------------------------------------------------------

/// Visits all nodes and collects non-None results.
pub fn visit_all(visitor: &mut dyn Visitor, nodes: &[Node], context: &mut dyn std::any::Any) -> Vec<Node> {
    let mut result = Vec::new();
    for node in nodes {
        let ast_result = {
            let pre = visitor.visit(node, context);
            if pre.is_some() {
                pre
            } else {
                node.visit(visitor, context)
            }
        };
        if let Some(r) = ast_result {
            result.push(r);
        }
    }
    result
}

// ---------------------------------------------------------------------------
// RecursiveVisitor
// ---------------------------------------------------------------------------

/// A visitor that recursively walks all children of elements, expansions, and blocks.
pub struct RecursiveVisitor;

impl RecursiveVisitor {
    pub fn new() -> Self {
        Self
    }
}

impl Default for RecursiveVisitor {
    fn default() -> Self {
        Self::new()
    }
}

impl Visitor for RecursiveVisitor {
    fn visit_element(&mut self, ast: &Element, context: &mut dyn std::any::Any) -> Option<Node> {
        let attr_nodes: Vec<Node> = ast.attrs.iter().map(|a| Node::Attribute(a.clone())).collect();
        let comment_nodes: Vec<Node> = ast.comments.iter().map(|c| Node::StartTagComment(c.clone())).collect();
        visit_all(self, &attr_nodes, context);
        visit_all(self, &comment_nodes, context);
        visit_all(self, &ast.children, context);
        None
    }

    fn visit_attribute(&mut self, _ast: &Attribute, _context: &mut dyn std::any::Any) -> Option<Node> {
        None
    }

    fn visit_text(&mut self, _ast: &Text, _context: &mut dyn std::any::Any) -> Option<Node> {
        None
    }

    fn visit_comment(&mut self, _ast: &Comment, _context: &mut dyn std::any::Any) -> Option<Node> {
        None
    }

    fn visit_expansion(&mut self, ast: &Expansion, context: &mut dyn std::any::Any) -> Option<Node> {
        let case_nodes: Vec<Node> = ast.cases.iter().map(|c| Node::ExpansionCase(c.clone())).collect();
        visit_all(self, &case_nodes, context);
        None
    }

    fn visit_expansion_case(&mut self, _ast: &ExpansionCase, _context: &mut dyn std::any::Any) -> Option<Node> {
        None
    }

    fn visit_block(&mut self, block: &Block, context: &mut dyn std::any::Any) -> Option<Node> {
        let param_nodes: Vec<Node> = block.parameters.iter().map(|p| Node::BlockParameter(p.clone())).collect();
        visit_all(self, &param_nodes, context);
        visit_all(self, &block.children, context);
        None
    }

    fn visit_block_parameter(&mut self, _ast: &BlockParameter, _context: &mut dyn std::any::Any) -> Option<Node> {
        None
    }

    fn visit_let_declaration(&mut self, _decl: &LetDeclaration, _context: &mut dyn std::any::Any) -> Option<Node> {
        None
    }

    fn visit_start_tag_comment(&mut self, _ast: &StartTagComment, _context: &mut dyn std::any::Any) -> Option<Node> {
        None
    }
}
