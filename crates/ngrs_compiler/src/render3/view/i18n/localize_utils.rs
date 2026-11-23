//! Port of `@angular/compiler/src/render3/view/i18n/localize_utils.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/view/i18n/localize_utils.ts`

use indexmap::IndexMap;

use crate::i18n::i18n_ast as i18n;
use crate::output::output_ast::{
    Expression, ExpressionStmt, I18nMetaBlock, LiteralPiece, MessagePiece, PlaceholderPiece,
    ReadVarExpr, Statement, localized_string,
};
use crate::render3::util::ts_ignore_comment;
use crate::render3::view::i18n::icu_serializer::serialize_icu_node;
use crate::render3::view::i18n::util::format_i18n_placeholder_name;
use crate::util::{ParseLocation, ParseSourceSpan};

/// Serialized message parts and placeholders for `$localize` tagged template generation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SerializedLocalizeMessage {
    pub message_parts: Vec<LiteralPiece>,
    pub place_holders: Vec<PlaceholderPiece>,
}

/// Generates `$localize` initialization statements (`variable = $localize...`) for `message`.
pub fn create_localize_statements(
    variable: &ReadVarExpr,
    message: &i18n::Message,
    params: &IndexMap<String, Expression>,
) -> Vec<Statement> {
    let SerializedLocalizeMessage {
        message_parts,
        place_holders,
    } = serialize_i18n_message_for_localize(message);
    let source_span = get_source_span(message);
    let expressions: Vec<Expression> = place_holders
        .iter()
        .map(|ph| {
            params
                .get(&ph.text)
                .cloned()
                .unwrap_or_else(|| panic!("Missing i18n parameter for placeholder {}", ph.text))
        })
        .collect();
    let localized = localized_string(
        I18nMetaBlock::from(message),
        message_parts,
        place_holders,
        expressions,
        source_span,
    );
    let variable_init = Expression::BinaryOperator(variable.set(localized));
    vec![Statement::Expression(ExpressionStmt::new(
        variable_init,
        None,
        vec![ts_ignore_comment()],
    ))]
}

struct LocalizeSerializerVisitor<'a> {
    placeholder_to_message: &'a IndexMap<String, i18n::Message>,
    pieces: Vec<MessagePiece>,
}

impl<'a> LocalizeSerializerVisitor<'a> {
    fn new(placeholder_to_message: &'a IndexMap<String, i18n::Message>) -> Self {
        Self {
            placeholder_to_message,
            pieces: Vec::new(),
        }
    }

    fn create_placeholder_piece(
        name: &str,
        source_span: ParseSourceSpan,
        associated_message: Option<i18n::Message>,
    ) -> MessagePiece {
        MessagePiece::Placeholder(PlaceholderPiece::new(
            format_i18n_placeholder_name(name, false),
            Some(source_span),
            associated_message,
        ))
    }
}

impl i18n::Visitor<()> for LocalizeSerializerVisitor<'_> {
    type Result = ();

    fn visit_text(&mut self, text: &i18n::Text, _context: ()) {
        if let Some(MessagePiece::Literal(last_lit)) = self.pieces.last_mut() {
            last_lit.text.push_str(&text.value);
        } else {
            let source_span = ParseSourceSpan::with_full_start(
                text.source_span.full_start.clone(),
                text.source_span.end.clone(),
                text.source_span.full_start.clone(),
                text.source_span.details.clone(),
            );
            self.pieces.push(MessagePiece::Literal(LiteralPiece::new(
                text.value.clone(),
                Some(source_span),
            )));
        }
    }

    fn visit_container(&mut self, container: &i18n::Container, _context: ()) {
        for child in &container.children {
            child.visit(self, ());
        }
    }

    fn visit_icu(&mut self, icu: &i18n::Icu, _context: ()) {
        self.pieces.push(MessagePiece::Literal(LiteralPiece::new(
            serialize_icu_node(icu),
            Some(icu.source_span.clone()),
        )));
    }

    fn visit_tag_placeholder(&mut self, ph: &i18n::TagPlaceholder, _context: ()) {
        let start_span = ph
            .start_source_span
            .clone()
            .unwrap_or_else(|| ph.source_span.clone());
        self.pieces
            .push(Self::create_placeholder_piece(&ph.start_name, start_span, None));
        if !ph.is_void {
            for child in &ph.children {
                child.visit(self, ());
            }
            let end_span = ph
                .end_source_span
                .clone()
                .unwrap_or_else(|| ph.source_span.clone());
            self.pieces
                .push(Self::create_placeholder_piece(&ph.close_name, end_span, None));
        }
    }

    fn visit_placeholder(&mut self, ph: &i18n::Placeholder, _context: ()) {
        self.pieces.push(Self::create_placeholder_piece(
            &ph.name,
            ph.source_span.clone(),
            None,
        ));
    }

    fn visit_block_placeholder(&mut self, ph: &i18n::BlockPlaceholder, _context: ()) {
        let start_span = ph
            .start_source_span
            .clone()
            .unwrap_or_else(|| ph.source_span.clone());
        self.pieces
            .push(Self::create_placeholder_piece(&ph.start_name, start_span, None));
        for child in &ph.children {
            child.visit(self, ());
        }
        let end_span = ph
            .end_source_span
            .clone()
            .unwrap_or_else(|| ph.source_span.clone());
        self.pieces
            .push(Self::create_placeholder_piece(&ph.close_name, end_span, None));
    }

    fn visit_icu_placeholder(&mut self, ph: &i18n::IcuPlaceholder, _context: ()) {
        let assoc = self.placeholder_to_message.get(&ph.name).cloned();
        self.pieces.push(Self::create_placeholder_piece(
            &ph.name,
            ph.source_span.clone(),
            assoc,
        ));
    }
}

/// Serializes an [`i18n::Message`] into literal message parts and placeholder pieces for
/// `$localize`.
pub fn serialize_i18n_message_for_localize(message: &i18n::Message) -> SerializedLocalizeMessage {
    let mut visitor = LocalizeSerializerVisitor::new(&message.placeholder_to_message);
    for node in &message.nodes {
        node.visit(&mut visitor, ());
    }
    process_message_pieces(&visitor.pieces)
}

fn get_source_span(message: &i18n::Message) -> Option<ParseSourceSpan> {
    let start_node = message.nodes.first()?;
    let end_node = message.nodes.last()?;
    let start_span = start_node.source_span();
    let end_span = end_node.source_span();
    Some(ParseSourceSpan::with_full_start(
        start_span.full_start.clone(),
        end_span.end.clone(),
        start_span.full_start.clone(),
        start_span.details.clone(),
    ))
}

fn process_message_pieces(pieces: &[MessagePiece]) -> SerializedLocalizeMessage {
    let mut message_parts: Vec<LiteralPiece> = Vec::new();
    let mut place_holders: Vec<PlaceholderPiece> = Vec::new();

    if let Some(MessagePiece::Placeholder(first_ph)) = pieces.first() {
        let loc = first_ph.source_span.as_ref().map(|s| s.start.clone());
        message_parts.push(create_empty_message_part(loc));
    }

    for i in 0..pieces.len() {
        match &pieces[i] {
            MessagePiece::Literal(lit) => {
                message_parts.push(lit.clone());
            }
            MessagePiece::Placeholder(ph) => {
                if i > 0
                    && let MessagePiece::Placeholder(prev_ph) = &pieces[i - 1]
                {
                    let loc = prev_ph.source_span.as_ref().map(|s| s.end.clone());
                    message_parts.push(create_empty_message_part(loc));
                }
                place_holders.push(ph.clone());
            }
        }
    }

    if let Some(MessagePiece::Placeholder(last_ph)) = pieces.last() {
        let loc = last_ph.source_span.as_ref().map(|s| s.end.clone());
        message_parts.push(create_empty_message_part(loc));
    }

    SerializedLocalizeMessage {
        message_parts,
        place_holders,
    }
}

fn create_empty_message_part(location: Option<ParseLocation>) -> LiteralPiece {
    let span = location.map(|loc| ParseSourceSpan::new(loc.clone(), loc));
    LiteralPiece::new("", span)
}
