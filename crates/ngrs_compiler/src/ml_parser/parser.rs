//! Port of `@angular/compiler/src/ml_parser/parser.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/ml_parser/parser.ts`
//!
//! Converts a stream of lexer tokens into an HTML/template AST.

use crate::ml_parser::ast;
use crate::ml_parser::entities::decode_entity;
use crate::ml_parser::tags::{get_ns_prefix, merge_ns_and_name, split_ns_name, TagDefinition};
use crate::ml_parser::tokens::{Token, TokenType};
use crate::util::{ParseError, ParseLocation, ParseSourceSpan};

// ============================================================================
// TreeError
// ============================================================================

/// A parse error with an optional element name context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeError {
    pub element_name: Option<String>,
    pub error: ParseError,
}

impl TreeError {
    pub fn create(element_name: Option<&str>, span: ParseSourceSpan, msg: String) -> Self {
        Self {
            element_name: element_name.map(String::from),
            error: ParseError::new(span, msg),
        }
    }

    /// Reconstructs a [`TreeError`] if `error` originated from the HTML/ML tree builder
    /// (as opposed to the tokenizer), matching Angular's `e instanceof TreeError`.
    pub fn from_parse_error(error: &ParseError) -> Option<Self> {
        let msg = error.msg.as_str();
        let element_name: Option<&str> = if let Some(name) = msg
            .strip_prefix("Unclosed block \"")
            .and_then(|s| s.strip_suffix('"'))
        {
            Some(name)
        } else if msg == "Invalid ICU message. Missing '}'."
            || msg == "Invalid ICU message. Missing '{'."
            || msg.starts_with("Unexpected closing block. ")
        {
            None
        } else if let Some(name) = msg
            .strip_prefix("Only void, custom and foreign elements can be self closed \"")
            .and_then(|s| s.strip_suffix('"'))
        {
            Some(name)
        } else if let Some(name) = msg
            .strip_prefix("Opening tag \"")
            .and_then(|s| s.strip_suffix("\" not terminated."))
        {
            Some(name)
        } else if let Some(name) = msg
            .strip_prefix("Invalid attribute name '")
            .and_then(|s| s.strip_suffix("'. Attribute names cannot start with a colon."))
        {
            Some(name)
        } else if let Some(name) = msg
            .strip_prefix("Incomplete block \"")
            .and_then(|s| {
                s.strip_suffix(
                    "\". If you meant to write the @ character, you should use the \"&#64;\" HTML entity instead.",
                )
            })
        {
            Some(name)
        } else if let Some(name) = msg
            .strip_prefix("Invalid @let declaration \"")
            .and_then(|s| s.strip_suffix("\". Declaration must have a value."))
        {
            Some(name)
        } else if let Some(name) = msg
            .strip_prefix("Unterminated @let declaration \"")
            .and_then(|s| s.strip_suffix("\". Declaration must be terminated with a semicolon."))
        {
            Some(name)
        } else if msg
            == "Incomplete @let declaration. @let declarations must be written as `@let <name> = <value>;`"
        {
            Some("")
        } else if let Some(name) = msg
            .strip_prefix("Incomplete @let declaration \"")
            .and_then(|s| {
                s.strip_suffix(
                    "\". @let declarations must be written as `@let <name> = <value>;`",
                )
            })
        {
            Some(name)
        } else if let Some(name) = msg
            .strip_prefix("Void elements do not have end tags \"")
            .and_then(|s| s.strip_suffix('"'))
        {
            Some(name)
        } else {
            let name = msg
                .strip_prefix("Unexpected closing tag \"")
                .and_then(|s| {
                    s.strip_suffix(
                        "\". It may happen when the tag has already been closed by another tag. For more info see https://www.w3.org/TR/html5/syntax.html#closing-elements-that-have-implied-end-tags",
                    )
                })?;
            Some(name)
        };

        Some(Self {
            element_name: element_name.map(String::from),
            error: error.clone(),
        })
    }
}

impl std::fmt::Display for TreeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.error.fmt(f)
    }
}

impl std::error::Error for TreeError {}

// ============================================================================
// ParseTreeResult
// ============================================================================

/// Result of parsing tokens into an AST tree.
#[derive(Debug, Clone)]
pub struct ParseTreeResult {
    pub root_nodes: Vec<ast::Node>,
    pub errors: Vec<ParseError>,
}

impl ParseTreeResult {
    pub fn new(root_nodes: Vec<ast::Node>, errors: Vec<ParseError>) -> Self {
        Self { root_nodes, errors }
    }
}

// ============================================================================
// NodeContainer — the stack items during parsing
// ============================================================================

/// Nodes that can contain other nodes: Elements and Blocks.
#[derive(Debug, Clone)]
enum NodeContainer {
    Element(ast::Element),
    Block(ast::Block),
}

impl NodeContainer {
    fn name(&self) -> &str {
        match self {
            NodeContainer::Element(el) => &el.name,
            NodeContainer::Block(bl) => &bl.name,
        }
    }

    fn children_mut(&mut self) -> &mut Vec<ast::Node> {
        match self {
            NodeContainer::Element(el) => &mut el.children,
            NodeContainer::Block(bl) => &mut bl.children,
        }
    }

    fn children(&self) -> &[ast::Node] {
        match self {
            NodeContainer::Element(el) => &el.children,
            NodeContainer::Block(bl) => &bl.children,
        }
    }

    fn set_end_source_span(&mut self, span: Option<ParseSourceSpan>) {
        match self {
            NodeContainer::Element(el) => el.end_source_span = span,
            NodeContainer::Block(bl) => bl.end_source_span = span,
        }
    }

    fn source_span_mut(&mut self) -> &mut ParseSourceSpan {
        match self {
            NodeContainer::Element(el) => &mut el.source_span,
            NodeContainer::Block(bl) => &mut bl.source_span,
        }
    }

    fn source_span_ref(&self) -> &ParseSourceSpan {
        match self {
            NodeContainer::Element(el) => &el.source_span,
            NodeContainer::Block(bl) => &bl.source_span,
        }
    }

    fn is_element(&self) -> bool {
        matches!(self, NodeContainer::Element(_))
    }

    fn is_block(&self) -> bool {
        matches!(self, NodeContainer::Block(_))
    }

    fn into_node(self) -> ast::Node {
        match self {
            NodeContainer::Element(el) => ast::Node::Element(el),
            NodeContainer::Block(bl) => ast::Node::Block(bl),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ContainerType {
    Element,
    Block,
}

// ============================================================================
// TreeBuilder — internal parser (owns its tokens)
// ============================================================================

/// Builds an AST tree from a sequence of lexer tokens.
///
/// This struct owns the tokens to allow sub-parsers (for expansion cases)
/// to be created from locally-constructed token vectors.
struct TreeBuilder {
    tokens: Vec<Token>,
    eof_span: ParseSourceSpan,
    index: usize,
    container_stack: Vec<NodeContainer>,
    root_nodes: Vec<ast::Node>,
    errors: Vec<TreeError>,
}

impl TreeBuilder {
    fn new(tokens: Vec<Token>) -> Self {
        assert!(!tokens.is_empty(), "Token list must not be empty");
        let eof_span = tokens.last().expect("non-empty tokens").source_span.clone();
        Self {
            tokens,
            eof_span,
            index: 0,
            container_stack: Vec::new(),
            root_nodes: Vec::new(),
            errors: Vec::new(),
        }
    }

    #[inline]
    fn peek(&self) -> &Token {
        &self.tokens[self.index]
    }

    fn build(&mut self, get_tag_definition: &dyn Fn(&str) -> &dyn TagDefinition) {
        while self.peek().token_type != TokenType::Eof {
            match self.peek().token_type {
                TokenType::TagOpenStart | TokenType::IncompleteTagOpen => {
                    let token = self.advance();
                    self.consume_element_start_tag(&token, get_tag_definition);
                }
                TokenType::TagClose => {
                    let token = self.advance();
                    self.consume_element_end_tag(token, get_tag_definition);
                }
                TokenType::CdataStart => {
                    self.close_void_element(get_tag_definition);
                    let _token = self.advance();
                    let text_token = self.advance();
                    self.consume_text(text_token, get_tag_definition);
                    self.advance_if(TokenType::CdataEnd);
                }
                TokenType::CommentStart => {
                    self.close_void_element(get_tag_definition);
                    let token = self.advance();
                    self.consume_comment(&token);
                }
                TokenType::Text | TokenType::RawText | TokenType::EscapableRawText => {
                    self.close_void_element(get_tag_definition);
                    let token = self.advance();
                    self.consume_text(token, get_tag_definition);
                }
                TokenType::ExpansionFormStart => {
                    let token = self.advance();
                    self.consume_expansion(&token, get_tag_definition);
                }
                TokenType::BlockOpenStart => {
                    self.close_void_element(get_tag_definition);
                    let token = self.advance();
                    self.consume_block_open(&token);
                }
                TokenType::BlockClose => {
                    self.close_void_element(get_tag_definition);
                    let token = self.advance();
                    self.consume_block_close(token, get_tag_definition);
                }
                TokenType::IncompleteBlockOpen => {
                    self.close_void_element(get_tag_definition);
                    let token = self.advance();
                    self.consume_incomplete_block(token, get_tag_definition);
                }
                TokenType::LetStart => {
                    self.close_void_element(get_tag_definition);
                    let token = self.advance();
                    self.consume_let(&token);
                }
                TokenType::IncompleteLet => {
                    self.close_void_element(get_tag_definition);
                    let token = self.advance();
                    self.consume_incomplete_let(token);
                }
                _ => {
                    self.advance();
                }
            }
        }

        // Check for unclosed blocks
        for container in &self.container_stack {
            if container.is_block() {
                self.errors.push(TreeError::create(
                    Some(container.name()),
                    container.source_span_ref().clone(),
                    format!("Unclosed block \"{}\"", container.name()),
                ));
            }
        }

        // Flush any remaining open containers on the stack back into the tree
        while !self.container_stack.is_empty() {
            self.pop_top_and_sync();
        }
    }

    #[inline]
    fn advance(&mut self) -> Token {
        if self.index < self.tokens.len() - 1 {
            let idx = self.index;
            self.index += 1;
            std::mem::replace(
                &mut self.tokens[idx],
                Token::new(TokenType::Eof, Vec::new(), self.eof_span.clone()),
            )
        } else {
            self.tokens[self.index].clone()
        }
    }

    fn advance_if(&mut self, token_type: TokenType) -> Option<Token> {
        if self.peek().token_type == token_type {
            Some(self.advance())
        } else {
            None
        }
    }

    fn consume_comment(&mut self, token: &Token) {
        let text = self.advance_if(TokenType::RawText);
        let end_token = self.advance_if(TokenType::CommentEnd);

        let value = text.as_ref().map(|t| t.parts[0].trim().to_string());
        let source_span = match &end_token {
            Some(end) => ParseSourceSpan::with_full_start(
                token.source_span.start.clone(),
                end.source_span.end.clone(),
                token.source_span.full_start.clone(),
                None,
            ),
            None => token.source_span.clone(),
        };

        self.add_to_parent(ast::Node::Comment(ast::Comment {
            value,
            source_span,
        }));
    }

    fn consume_expansion(
        &mut self,
        token: &Token,
        get_tag_definition: &dyn Fn(&str) -> &dyn TagDefinition,
    ) {
        let switch_value = self.advance();
        let type_token = self.advance();
        let mut cases = Vec::new();

        while self.peek().token_type == TokenType::ExpansionCaseValue {
            match self.parse_expansion_case(get_tag_definition) {
                Some(exp_case) => cases.push(exp_case),
                None => return,
            }
        }

        if self.peek().token_type != TokenType::ExpansionFormEnd {
            self.errors.push(TreeError::create(
                None,
                self.peek().source_span.clone(),
                "Invalid ICU message. Missing '}'.".to_string(),
            ));
            return;
        }

        let source_span = ParseSourceSpan::with_full_start(
            token.source_span.start.clone(),
            self.peek().source_span.end.clone(),
            token.source_span.full_start.clone(),
            None,
        );

        self.add_to_parent(ast::Node::Expansion(ast::Expansion {
            switch_value: switch_value.parts[0].clone(),
            r#type: type_token.parts[0].clone(),
            cases,
            source_span,
            switch_value_source_span: switch_value.source_span,
            i18n: None,
        }));

        self.advance();
    }

    fn parse_expansion_case(
        &mut self,
        get_tag_definition: &dyn Fn(&str) -> &dyn TagDefinition,
    ) -> Option<ast::ExpansionCase> {
        let value = self.advance();

        if self.peek().token_type != TokenType::ExpansionCaseExpStart {
            self.errors.push(TreeError::create(
                None,
                self.peek().source_span.clone(),
                "Invalid ICU message. Missing '{'.".to_string(),
            ));
            return None;
        }

        let start = self.advance();
        let exp = self.collect_expansion_exp_tokens(&start)?;
        let end = self.advance();

        let mut exp_with_eof = exp;
        exp_with_eof.push(Token::new(
            TokenType::Eof,
            vec![],
            end.source_span.clone(),
        ));

        // Parse everything between { and }
        let mut expansion_case_parser = TreeBuilder::new(exp_with_eof);
        expansion_case_parser.build(get_tag_definition);

        if !expansion_case_parser.errors.is_empty() {
            self.errors.extend(expansion_case_parser.errors);
            return None;
        }

        let source_span = ParseSourceSpan::with_full_start(
            value.source_span.start.clone(),
            end.source_span.end.clone(),
            value.source_span.full_start.clone(),
            None,
        );

        let exp_source_span = ParseSourceSpan::with_full_start(
            start.source_span.start.clone(),
            end.source_span.end.clone(),
            start.source_span.full_start.clone(),
            None,
        );

        Some(ast::ExpansionCase {
            value: value.parts[0].clone(),
            expression: expansion_case_parser.root_nodes,
            source_span,
            value_source_span: value.source_span,
            exp_source_span,
        })
    }

    fn collect_expansion_exp_tokens(&mut self, start: &Token) -> Option<Vec<Token>> {
        let mut exp = Vec::new();
        let mut expansion_form_stack = vec![TokenType::ExpansionCaseExpStart];

        loop {
            if self.peek().token_type == TokenType::ExpansionFormStart
                || self.peek().token_type == TokenType::ExpansionCaseExpStart
            {
                expansion_form_stack.push(self.peek().token_type);
            }

            if self.peek().token_type == TokenType::ExpansionCaseExpEnd {
                if last_on_stack(&expansion_form_stack, TokenType::ExpansionCaseExpStart) {
                    expansion_form_stack.pop();
                    if expansion_form_stack.is_empty() {
                        return Some(exp);
                    }
                } else {
                    self.errors.push(TreeError::create(
                        None,
                        start.source_span.clone(),
                        "Invalid ICU message. Missing '}'.".to_string(),
                    ));
                    return None;
                }
            }

            if self.peek().token_type == TokenType::ExpansionFormEnd {
                if last_on_stack(&expansion_form_stack, TokenType::ExpansionFormStart) {
                    expansion_form_stack.pop();
                } else {
                    self.errors.push(TreeError::create(
                        None,
                        start.source_span.clone(),
                        "Invalid ICU message. Missing '}'.".to_string(),
                    ));
                    return None;
                }
            }

            if self.peek().token_type == TokenType::Eof {
                self.errors.push(TreeError::create(
                    None,
                    start.source_span.clone(),
                    "Invalid ICU message. Missing '}'.".to_string(),
                ));
                return None;
            }

            exp.push(self.advance());
        }
    }

    fn consume_text(
        &mut self,
        mut token: Token,
        get_tag_definition: &dyn Fn(&str) -> &dyn TagDefinition,
    ) {
        let start_span = token.source_span.clone();
        let mut text = token.parts[0].clone();

        // Strip leading LF if parent ignores it
        if !text.is_empty()
            && text.starts_with('\n')
            && let Some(parent) = self.get_container()
            && parent.children().is_empty()
        {
            let should_ignore = match parent {
                NodeContainer::Element(el) => get_tag_definition(&el.name).ignore_first_lf(),
                NodeContainer::Block(_) => false,
            };
            if should_ignore {
                text.remove(0);
                token.parts[0].clone_from(&text);
            }
        }

        let mut tokens = vec![token];
        while self.peek().token_type == TokenType::Interpolation
            || self.peek().token_type == TokenType::Text
            || self.peek().token_type == TokenType::EncodedEntity
        {
            let next_token = self.advance();
            if next_token.token_type == TokenType::Interpolation {
                let joined = next_token.parts.join("");
                text += &decode_entity_in_interpolation(&joined);
            } else if next_token.token_type == TokenType::EncodedEntity {
                text += &next_token.parts[0];
            } else {
                for p in &next_token.parts {
                    text.push_str(p);
                }
            }
            tokens.push(next_token);
        }

        if !text.is_empty() {
            let single_span = tokens.len() == 1;
            let source_span = if single_span {
                start_span
            } else {
                let end_span = &tokens.last().expect("non-empty").source_span;
                ParseSourceSpan::with_full_start(
                    start_span.start.clone(),
                    end_span.end.clone(),
                    start_span.full_start.clone(),
                    start_span.details.clone(),
                )
            };
            self.add_to_parent(ast::Node::Text(ast::Text {
                value: text,
                source_span,
                tokens,
                i18n: None,
            }));
        }
    }

    fn close_void_element(
        &mut self,
        get_tag_definition: &dyn Fn(&str) -> &dyn TagDefinition,
    ) {
        let is_void = match self.get_container() {
            Some(NodeContainer::Element(el)) => get_tag_definition(&el.name).is_void(),
            _ => false,
        };

        if is_void {
            self.container_stack.pop();
        }
    }

    fn consume_element_start_tag(
        &mut self,
        start_tag_token: &Token,
        get_tag_definition: &dyn Fn(&str) -> &dyn TagDefinition,
    ) {
        let mut attrs = Vec::new();
        let mut comments = Vec::new();
        self.consume_attributes(&mut attrs, &mut comments);

        let closest_parent = self.get_closest_element_like_parent_name();
        let full_name =
            get_element_full_name(start_tag_token, closest_parent.as_deref(), get_tag_definition);
        let tag_def = get_tag_definition(&full_name);
        let mut self_closing = false;

        if self.peek().token_type == TokenType::TagOpenEndVoid {
            self.advance();
            self_closing = true;
            if !(tag_def.can_self_close()
                || get_ns_prefix(&full_name).is_some()
                || tag_def.is_void())
            {
                self.errors.push(TreeError::create(
                    Some(&full_name),
                    start_tag_token.source_span.clone(),
                    format!(
                        "Only void, custom and foreign elements can be self closed \"{}\"",
                        start_tag_token.parts[1]
                    ),
                ));
            }
        } else if self.peek().token_type == TokenType::TagOpenEnd {
            self.advance();
            self_closing = false;
        }

        let end = self.peek().source_span.full_start.clone();
        let span = ParseSourceSpan::with_full_start(
            start_tag_token.source_span.start.clone(),
            end,
            start_tag_token.source_span.full_start.clone(),
            None,
        );
        let start_span = span.clone();

        let el = ast::Element {
            name: full_name.clone(),
            attrs,
            children: vec![],
            is_self_closing: self_closing,
            source_span: span.clone(),
            start_source_span: start_span,
            end_source_span: None,
            is_void: tag_def.is_void(),
            i18n: None,
            comments,
        };

        // Check if parent is closed by this child
        let is_closed_by_child = match self.get_container() {
            Some(NodeContainer::Element(parent_el)) => {
                get_tag_definition(&parent_el.name).is_closed_by_child(&el.name)
            }
            _ => false,
        };

        self.push_container(NodeContainer::Element(el), is_closed_by_child);

        if self_closing {
            self.pop_container(Some(&full_name), ContainerType::Element, Some(span), get_tag_definition);
        } else if start_tag_token.token_type == TokenType::IncompleteTagOpen {
            self.pop_container(Some(&full_name), ContainerType::Element, None, get_tag_definition);
            self.errors.push(TreeError::create(
                Some(&full_name),
                span,
                format!("Opening tag \"{full_name}\" not terminated."),
            ));
        }
    }

    fn consume_attributes(
        &mut self,
        attrs_result: &mut Vec<ast::Attribute>,
        comments_result: &mut Vec<ast::StartTagComment>,
    ) {
        while self.peek().token_type == TokenType::AttrName
            || self.peek().token_type == TokenType::InElementComment
        {
            if self.peek().token_type == TokenType::AttrName {
                let attr_name_token = self.advance();
                attrs_result.push(self.consume_attr(attr_name_token));
            } else {
                let comment_token = self.advance();
                let comment_type = if comment_token.parts.len() > 1 {
                    &comment_token.parts[1]
                } else {
                    "single"
                };
                let comment_type_enum = if comment_type == "multi" {
                    ast::StartTagCommentType::Multi
                } else {
                    ast::StartTagCommentType::Single
                };
                comments_result.push(ast::StartTagComment {
                    value: comment_token.parts[0].clone(),
                    comment_type: comment_type_enum,
                    source_span: comment_token.source_span,
                });
            }
        }
    }

    fn consume_attr(&mut self, attr_name: Token) -> ast::Attribute {
        let full_name = merge_ns_and_name(&attr_name.parts[0], &attr_name.parts[1]);

        if attr_name.parts[0].is_empty() && attr_name.parts[1].starts_with(':') {
            self.errors.push(TreeError::create(
                Some(&attr_name.parts[1]),
                attr_name.source_span.clone(),
                format!(
                    "Invalid attribute name '{}'. Attribute names cannot start with a colon.",
                    attr_name.parts[1]
                ),
            ));
        }

        let mut attr_end = attr_name.source_span.end.clone();

        // Consume any opening quote
        if self.peek().token_type == TokenType::AttrQuote {
            self.advance();
        }

        // Consume the attribute value
        let mut value = String::new();
        let mut value_tokens: Vec<Token> = Vec::new();
        let mut value_start_span: Option<ParseSourceSpan> = None;
        let mut value_end: Option<ParseLocation> = None;

        let next_token_type = self.peek().token_type;
        if next_token_type == TokenType::AttrValueText {
            value_start_span = Some(self.peek().source_span.clone());
            value_end = Some(self.peek().source_span.end.clone());

            while self.peek().token_type == TokenType::AttrValueText
                || self.peek().token_type == TokenType::AttrValueInterpolation
                || self.peek().token_type == TokenType::EncodedEntity
            {
                let value_token = self.advance();
                if value_token.token_type == TokenType::AttrValueInterpolation {
                    let joined = value_token.parts.join("");
                    value += &decode_entity_in_interpolation(&joined);
                } else if value_token.token_type == TokenType::EncodedEntity {
                    value += &value_token.parts[0];
                } else {
                    for p in &value_token.parts {
                        value.push_str(p);
                    }
                }
                value_end = Some(value_token.source_span.end.clone());
                attr_end = value_token.source_span.end.clone();
                value_tokens.push(value_token);
            }
        }

        // Consume any closing quote
        if self.peek().token_type == TokenType::AttrQuote {
            let quote_token = self.advance();
            attr_end = quote_token.source_span.end.clone();
        }

        let value_span = match (value_start_span, value_end) {
            (Some(start), Some(end)) => Some(ParseSourceSpan::with_full_start(
                start.start.clone(),
                end,
                start.full_start.clone(),
                None,
            )),
            _ => None,
        };

        ast::Attribute {
            name: full_name,
            value,
            source_span: ParseSourceSpan::with_full_start(
                attr_name.source_span.start.clone(),
                attr_end,
                attr_name.source_span.full_start.clone(),
                None,
            ),
            key_span: Some(attr_name.source_span),
            value_span,
            value_tokens: if value_tokens.is_empty() {
                None
            } else {
                Some(value_tokens)
            },
            i18n: None,
        }
    }

    fn consume_block_open(&mut self, token: &Token) {
        let mut parameters = Vec::new();

        while self.peek().token_type == TokenType::BlockParameter {
            let param_token = self.advance();
            parameters.push(ast::BlockParameter {
                expression: param_token.parts[0].clone(),
                source_span: param_token.source_span,
            });
        }

        if self.peek().token_type == TokenType::BlockOpenEnd {
            self.advance();
        }

        let end = self.peek().source_span.full_start.clone();
        let span = ParseSourceSpan::with_full_start(
            token.source_span.start.clone(),
            end.clone(),
            token.source_span.full_start.clone(),
            None,
        );
        let start_span = ParseSourceSpan::with_full_start(
            token.source_span.start.clone(),
            end,
            token.source_span.full_start.clone(),
            None,
        );

        let block = ast::Block {
            name: token.parts[0].clone(),
            parameters,
            children: vec![],
            source_span: span,
            name_span: token.source_span.clone(),
            start_source_span: start_span,
            end_source_span: None,
            i18n: None,
        };

        self.push_container(NodeContainer::Block(block), false);
    }

    fn consume_block_close(
        &mut self,
        token: Token,
        get_tag_definition: &dyn Fn(&str) -> &dyn TagDefinition,
    ) {
        let initial_stack_len = self.container_stack.len();
        let top_name = self.container_stack.last().map(|c| c.name().to_string());

        if !self.pop_container(None, ContainerType::Block, Some(token.source_span.clone()), get_tag_definition) {
            if self.container_stack.len() < initial_stack_len {
                let node_name = top_name.unwrap_or_default();
                self.errors.push(TreeError::create(
                    None,
                    token.source_span,
                    format!(
                        "Unexpected closing block. The block may have been closed earlier. \
                         Did you forget to close the <{node_name}> element? \
                         If you meant to write the `}}` character, you should use the \"&#125;\" \
                         HTML entity instead."
                    ),
                ));
                return;
            }

            self.errors.push(TreeError::create(
                None,
                token.source_span,
                "Unexpected closing block. The block may have been closed earlier. \
                 If you meant to write the `}` character, you should use the \"&#125;\" \
                 HTML entity instead."
                    .to_string(),
            ));
        }
    }

    fn consume_incomplete_block(
        &mut self,
        token: Token,
        get_tag_definition: &dyn Fn(&str) -> &dyn TagDefinition,
    ) {
        let mut parameters = Vec::new();

        while self.peek().token_type == TokenType::BlockParameter {
            let param_token = self.advance();
            parameters.push(ast::BlockParameter {
                expression: param_token.parts[0].clone(),
                source_span: param_token.source_span,
            });
        }

        let end = self.peek().source_span.full_start.clone();
        let span = ParseSourceSpan::with_full_start(
            token.source_span.start.clone(),
            end.clone(),
            token.source_span.full_start.clone(),
            None,
        );
        let start_span = ParseSourceSpan::with_full_start(
            token.source_span.start.clone(),
            end,
            token.source_span.full_start.clone(),
            None,
        );

        let block_name = token.parts[0].clone();
        let block = ast::Block {
            name: block_name.clone(),
            parameters,
            children: vec![],
            source_span: span.clone(),
            name_span: token.source_span,
            start_source_span: start_span,
            end_source_span: None,
            i18n: None,
        };

        self.push_container(NodeContainer::Block(block), false);
        self.pop_container(None, ContainerType::Block, None, get_tag_definition);

        self.errors.push(TreeError::create(
            Some(&block_name),
            span,
            format!(
                "Incomplete block \"{block_name}\". If you meant to write the @ character, \
                 you should use the \"&#64;\" HTML entity instead."
            ),
        ));
    }

    fn consume_let(&mut self, start_token: &Token) {
        let name = start_token.parts[0].clone();

        if self.peek().token_type != TokenType::LetValue {
            self.errors.push(TreeError::create(
                Some(&start_token.parts[0]),
                start_token.source_span.clone(),
                format!(
                    "Invalid @let declaration \"{name}\". Declaration must have a value."
                ),
            ));
            return;
        }
        let value_token = self.advance();

        if self.peek().token_type != TokenType::LetEnd {
            self.errors.push(TreeError::create(
                Some(&start_token.parts[0]),
                start_token.source_span.clone(),
                format!(
                    "Unterminated @let declaration \"{name}\". Declaration must be terminated with a semicolon."
                ),
            ));
            return;
        }
        let end_token = self.advance();

        let end = end_token.source_span.end.clone();
        let span = ParseSourceSpan::with_full_start(
            start_token.source_span.start.clone(),
            end,
            start_token.source_span.full_start.clone(),
            None,
        );

        // Compute name span
        let start_text = start_token.source_span.to_string();
        let start_offset = start_text.rfind(&name).map_or(0, |o| o as isize);
        let name_start = start_token.source_span.start.move_by(start_offset);
        let name_span = ParseSourceSpan::new(name_start, start_token.source_span.end.clone());

        let node = ast::LetDeclaration {
            name,
            value: value_token.parts[0].clone(),
            source_span: span,
            name_span,
            value_span: value_token.source_span,
        };

        self.add_to_parent(ast::Node::LetDeclaration(node));
    }

    fn consume_incomplete_let(&mut self, token: Token) {
        let name = token.parts.first().cloned().unwrap_or_default();
        let name_string = if !name.is_empty() {
            format!(" \"{name}\"")
        } else {
            String::new()
        };

        if !name.is_empty() {
            let start_text = token.source_span.to_string();
            let start_offset = start_text.rfind(&name).map_or(0, |o| o as isize);
            let name_start = token.source_span.start.move_by(start_offset);
            let name_span = ParseSourceSpan::new(name_start, token.source_span.end.clone());
            let value_start = token.source_span.start.move_by(0);
            let value_span = ParseSourceSpan::new(value_start.clone(), value_start);
            let node = ast::LetDeclaration {
                name: name.clone(),
                value: String::new(),
                source_span: token.source_span.clone(),
                name_span,
                value_span,
            };
            self.add_to_parent(ast::Node::LetDeclaration(node));
        }

        self.errors.push(TreeError::create(
            token.parts.first().map(String::as_str),
            token.source_span,
            format!(
                "Incomplete @let declaration{name_string}. \
                 @let declarations must be written as `@let <name> = <value>;`"
            ),
        ));
    }

    fn consume_element_end_tag(
        &mut self,
        end_tag_token: Token,
        get_tag_definition: &dyn Fn(&str) -> &dyn TagDefinition,
    ) {
        let closest_parent = self.get_closest_element_like_parent_name();
        let full_name =
            get_element_full_name(&end_tag_token, closest_parent.as_deref(), get_tag_definition);

        if get_tag_definition(&full_name).is_void() {
            self.errors.push(TreeError::create(
                Some(&full_name),
                end_tag_token.source_span,
                format!(
                    "Void elements do not have end tags \"{}\"",
                    end_tag_token.parts[1]
                ),
            ));
        } else if !self.pop_container(
            Some(&full_name),
            ContainerType::Element,
            Some(end_tag_token.source_span.clone()),
            get_tag_definition,
        ) {
            let err_msg = format!(
                "Unexpected closing tag \"{full_name}\". It may happen when the tag has already been \
                 closed by another tag. For more info see \
                 https://www.w3.org/TR/html5/syntax.html#closing-elements-that-have-implied-end-tags"
            );
            self.errors
                .push(TreeError::create(Some(&full_name), end_tag_token.source_span, err_msg));
        }
    }

    fn push_container(&mut self, node: NodeContainer, is_closed_by_child: bool) {
        if is_closed_by_child {
            self.pop_top_and_sync();
        }

        self.add_to_parent(node.clone().into_node());
        self.container_stack.push(node);
    }

    fn pop_top_and_sync(&mut self) {
        if let Some(removed) = self.container_stack.pop() {
            let idx = self.container_stack.len();
            self.update_node_in_tree(idx, &removed);
        }
    }

    fn pop_container(
        &mut self,
        expected_name: Option<&str>,
        expected_type: ContainerType,
        end_source_span: Option<ParseSourceSpan>,
        get_tag_definition: &dyn Fn(&str) -> &dyn TagDefinition,
    ) -> bool {
        let mut unexpected_close_tag_detected = false;

        for stack_index in (0..self.container_stack.len()).rev() {
            let node = &self.container_stack[stack_index];
            let node_name = node.name().to_string();

            let type_matches = match expected_type {
                ContainerType::Element => node.is_element(),
                ContainerType::Block => node.is_block(),
            };

            if (expected_name.is_none() || expected_name == Some(node_name.as_str()))
                && type_matches
            {
                // Pop and sync any implicitly closed descendant containers first (LIFO)
                while self.container_stack.len() > stack_index + 1 {
                    self.pop_top_and_sync();
                }

                // Set end source span on the matched container, then pop and sync it
                let node = &mut self.container_stack[stack_index];
                if let Some(ref end_span) = end_source_span {
                    node.source_span_mut().end = end_span.end.clone();
                }
                node.set_end_source_span(end_source_span);
                self.pop_top_and_sync();

                return !unexpected_close_tag_detected;
            }

            // Blocks and most elements are not self-closing
            let closed_by_parent = if node.is_element() {
                get_tag_definition(&node_name).closed_by_parent()
            } else {
                false
            };
            if node.is_block() || !closed_by_parent {
                unexpected_close_tag_detected = true;
            }
        }

        false
    }

    /// After popping the container stack, update the corresponding node in the
    /// parent's children or `root_nodes`.
    fn update_node_in_tree(&mut self, stack_index: usize, updated_container: &NodeContainer) {
        let children = if stack_index == 0 {
            &mut self.root_nodes
        } else {
            self.container_stack[stack_index - 1].children_mut()
        };

        if let Some(last_node) = children.last_mut() {
            match (last_node, updated_container) {
                (ast::Node::Element(el), NodeContainer::Element(updated_el)) => {
                    el.end_source_span.clone_from(&updated_el.end_source_span);
                    el.source_span.clone_from(&updated_el.source_span);
                    el.children.clone_from(&updated_el.children);
                }
                (ast::Node::Block(bl), NodeContainer::Block(updated_bl)) => {
                    bl.end_source_span.clone_from(&updated_bl.end_source_span);
                    bl.source_span.clone_from(&updated_bl.source_span);
                    bl.children.clone_from(&updated_bl.children);
                }
                _ => {}
            }
        }
    }

    fn get_container(&self) -> Option<&NodeContainer> {
        self.container_stack.last()
    }

    fn get_closest_element_like_parent_name(&self) -> Option<String> {
        for container in self.container_stack.iter().rev() {
            if let NodeContainer::Element(el) = container {
                return Some(el.name.clone());
            }
        }
        None
    }

    fn add_to_parent(&mut self, node: ast::Node) {
        if let Some(parent) = self.container_stack.last_mut() {
            parent.children_mut().push(node);
        } else {
            self.root_nodes.push(node);
        }
    }
}

// ============================================================================
// Free functions
// ============================================================================

#[allow(dead_code)]
fn get_tag_def_for_container<'a>(
    container: &NodeContainer,
    get_tag_definition: &'a dyn Fn(&str) -> &'a dyn TagDefinition,
) -> Option<&'a dyn TagDefinition> {
    match container {
        NodeContainer::Element(el) => Some(get_tag_definition(&el.name)),
        NodeContainer::Block(_) => None,
    }
}

fn get_element_full_name(
    token: &Token,
    parent_name: Option<&str>,
    get_tag_definition: &dyn Fn(&str) -> &dyn TagDefinition,
) -> String {
    let prefix = get_prefix(token, parent_name, get_tag_definition);
    merge_ns_and_name(&prefix, &token.parts[1])
}

fn get_prefix(
    token: &Token,
    parent_name: Option<&str>,
    get_tag_definition: &dyn Fn(&str) -> &dyn TagDefinition,
) -> String {
    let tag_name = &token.parts[1];
    let mut prefix = if !token.parts[0].is_empty() {
        token.parts[0].clone()
    } else {
        get_tag_definition(tag_name)
            .implicit_namespace_prefix()
            .unwrap_or("")
            .to_string()
    };

    if prefix.is_empty()
        && let Some(parent) = parent_name {
            let (_, parent_tag_name) = split_ns_name(parent, false);
            let parent_tag_def = get_tag_definition(parent_tag_name);
            if !parent_tag_def.prevent_namespace_inheritance()
                && let Some(ns) = get_ns_prefix(parent) {
                    prefix = ns.to_string();
                }
        }

    prefix
}

fn last_on_stack(stack: &[TokenType], element: TokenType) -> bool {
    !stack.is_empty() && stack[stack.len() - 1] == element
}

/// Decode HTML entities within interpolation expressions (`/&([^;]+);/g`).
fn decode_entity_in_interpolation(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut i = 0;
    let bytes = text.as_bytes();

    while i < bytes.len() {
        if bytes[i] == b'&' {
            let start = i + 1;
            let rest = &text[start..];
            if let Some(semi_pos) = rest.find(';')
                && semi_pos > 0
            {
                let entity = &rest[..semi_pos];
                if let Some(decoded) = resolve_entity(entity) {
                    result.push_str(&decoded);
                } else {
                    result.push_str(&text[i..=(start + semi_pos)]);
                }
                i = start + semi_pos + 1;
                continue;
            }
        }
        let ch = text[i..].chars().next().unwrap();
        result.push(ch);
        i += ch.len_utf8();
    }

    result
}

/// Resolve an HTML entity name or numeric reference.
fn resolve_entity(entity: &str) -> Option<String> {
    if let Some(decoded) = decode_entity(entity) {
        return Some(decoded.to_string());
    }

    if let Some(hex) = entity.strip_prefix("#x").or_else(|| entity.strip_prefix("#X")) {
        if !hex.is_empty()
            && hex.bytes().all(|b| b.is_ascii_hexdigit())
            && let Ok(code) = u32::from_str_radix(hex, 16)
            && let Some(ch) = char::from_u32(code)
        {
            return Some(ch.to_string());
        }
    } else if let Some(dec) = entity.strip_prefix('#')
        && !dec.is_empty()
        && dec.bytes().all(|b| b.is_ascii_digit())
        && let Ok(code) = dec.parse::<u32>()
        && let Some(ch) = char::from_u32(code)
    {
        return Some(ch.to_string());
    }

    None
}

// ============================================================================
// Public Parser struct
// ============================================================================

/// The public parser that tokenizes source text and builds an AST.
pub struct Parser {
    get_tag_definition: Box<dyn (Fn(&str) -> &'static dyn TagDefinition) + Send + Sync>,
}

impl Parser {
    /// Creates a new parser with the given tag definition resolver.
    pub fn new(
        get_tag_definition: impl (Fn(&str) -> &'static dyn TagDefinition) + Send + Sync + 'static,
    ) -> Self {
        Self {
            get_tag_definition: Box::new(get_tag_definition),
        }
    }

    /// Parses the source text and returns a tree result.
    pub fn parse(
        &self,
        source: &str,
        url: &str,
        options: &crate::ml_parser::lexer::TokenizeOptions,
    ) -> ParseTreeResult {
        let tokenize_result = crate::ml_parser::lexer::tokenize(
            source,
            url,
            &|tag_name: &str| (self.get_tag_definition)(tag_name),
            options,
        );

        let get_tag_def: &dyn Fn(&str) -> &dyn TagDefinition =
            &|tag_name: &str| (self.get_tag_definition)(tag_name) as &dyn TagDefinition;

        let mut builder = TreeBuilder::new(tokenize_result.tokens);
        builder.build(get_tag_def);

        let mut errors: Vec<ParseError> = tokenize_result.errors;
        errors.extend(builder.errors.into_iter().map(|e| e.error));

        ParseTreeResult::new(builder.root_nodes, errors)
    }

    /// Parse from pre-existing tokens (used for internal sub-parsing like expansion cases).
    pub fn parse_tokens(
        tokens: Vec<Token>,
        get_tag_definition: &dyn Fn(&str) -> &dyn TagDefinition,
    ) -> ParseTreeResult {
        let mut builder = TreeBuilder::new(tokens);
        builder.build(get_tag_definition);

        let errors = builder.errors.into_iter().map(|e| e.error).collect();
        ParseTreeResult::new(builder.root_nodes, errors)
    }
}
