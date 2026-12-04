//! TypeScript `tsrs_ast` implementation of [`AstFactory`] (`TypeScriptAstFactory`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/translator/src/typescript_ast_factory.ts` and
//! `ts_util.ts`.

use std::cell::RefCell;
use std::sync::Arc;

use ngrs_compiler::expression_parser::ast::format_js_number;
use ngrs_compiler::output::output_ast::{LeadingComment, LiteralValue, WrappedNode};
use rustc_hash::FxHashMap;
use tsrs_ast::{
    Kind, Node, NodeFactory, NodeFlags, TokenFlags, is_block, is_identifier,
    is_property_access_expression, is_qualified_name, is_statement, is_type_node,
};
use tsrs_core::{
    P, TextRange, compute_ecma_line_starts, position_to_line_and_byte_offset,
};
use tsrs_printer::{EmitContext, EmitFlags, new_emit_context};
use tsrs_sourcemap::Source as SourceMapSourceTrait;

use super::ast_factory::{
    ArrowFunctionBodyNode, AstBinaryOperator, AstFactory, AstUnaryOperator, BuiltInType,
    DynamicImportTarget, ObjectLiteralProperty, Parameter, SourceMapRange, TemplateLiteral,
    VariableDeclarationType,
};
use crate::imports::{OwningModule, Reference};
use crate::reflection::ClassDeclaration;

pub(crate) type RecordedSyntheticComments = FxHashMap<P<Node>, Vec<(Kind, String, bool)>>;
pub(crate) type RecordedExternalSources = FxHashMap<P<Node>, Arc<ExternalSourceMapSource>>;

thread_local! {
    static DEFAULT_EMIT_CONTEXT: RefCell<Option<P<EmitContext>>> = const { RefCell::new(None) };
    static RAW_TEMPLATE_OVERRIDES: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
    static RECORDED_SYNTHETIC_COMMENTS: RefCell<RecordedSyntheticComments> =
        RefCell::new(FxHashMap::default());
    static RECORDED_EXTERNAL_SOURCES: RefCell<RecordedExternalSources> =
        RefCell::new(FxHashMap::default());
}

/// Records a synthetic leading comment attached to `node` so downstream JS printing can restore
/// `/*@__PURE__*/`, `/** @pureOrBreakMyCode */`, `/** @nocollapse */`, and `/* @ts-ignore */` in
/// $O(1)$ without re-printing subtrees via a probe printer.
#[inline]
pub(crate) fn record_synthetic_leading_comment(
    node: P<Node>,
    kind: Kind,
    text: &str,
    has_trailing_new_line: bool,
) {
    RECORDED_SYNTHETIC_COMMENTS.with(|slot| {
        slot.borrow_mut().entry(node).or_default().push((
            kind,
            text.to_owned(),
            has_trailing_new_line,
        ));
    });
}

/// Drains and returns all synthetic leading comments recorded on the current thread since the last drain/clear.
pub(crate) fn take_recorded_synthetic_comments() -> RecordedSyntheticComments {
    RECORDED_SYNTHETIC_COMMENTS.with(|slot| std::mem::take(&mut *slot.borrow_mut()))
}

/// Clears any pending recorded synthetic leading comments (and external source ranges) on the current thread.
pub(crate) fn clear_recorded_synthetic_comments() {
    RECORDED_SYNTHETIC_COMMENTS.with(|slot| slot.borrow_mut().clear());
    RECORDED_EXTERNAL_SOURCES.with(|slot| slot.borrow_mut().clear());
}

/// Drains and returns all external source-map files recorded on the current thread during AST translation.
pub(crate) fn take_recorded_external_sources() -> RecordedExternalSources {
    RECORDED_EXTERNAL_SOURCES.with(|slot| std::mem::take(&mut *slot.borrow_mut()))
}

/// Drains and returns any pending raw template-literal text overrides recorded on the current
/// thread during AST translation.
pub(crate) fn take_raw_template_overrides() -> Vec<(String, String)> {
    RAW_TEMPLATE_OVERRIDES.with(|slot| std::mem::take(&mut *slot.borrow_mut()))
}

/// Applies an explicit list of `(printed_cooked, expected_raw)` template-literal overrides to `js`.
pub(crate) fn apply_raw_template_overrides_list(
    mut js: String,
    overrides: &[(String, String)],
) -> String {
    if overrides.is_empty() || !js.contains('`') {
        return js;
    }
    for (printed_cooked, expected_raw) in overrides {
        if printed_cooked != expected_raw && js.contains(printed_cooked) {
            js = js.replace(printed_cooked, expected_raw);
        }
    }
    js
}

/// Applies any pending raw template-literal text overrides (for `NoSubstitutionTemplateLiteral`
/// nodes whose `raw` text differs from `tsrs_printer`'s default backtick escaping of `cooked`,
/// such as `$localize` metadata `:` -> `\:` and `${` -> `$\{`).
pub(crate) fn apply_raw_template_overrides(js: String) -> String {
    let overrides = take_raw_template_overrides();
    if overrides.is_empty() {
        return js;
    }
    apply_raw_template_overrides_list(js, &overrides)
}

/// Returns the thread-local default [`EmitContext`] used by standalone translator calls when an
/// explicit `EmitContext` is not supplied.
pub fn default_translator_emit_context() -> P<EmitContext> {
    DEFAULT_EMIT_CONTEXT.with(|slot| {
        let mut borrow = slot.borrow_mut();
        *borrow.get_or_insert_with(|| {
            let _arena_guard = tsrs_core::arena::enter_thread_arena();
            new_emit_context()
        })
    })
}

/// RAII guard that temporarily binds [`DEFAULT_EMIT_CONTEXT`] on the current thread to a fresh
/// [`EmitContext`] allocated in the active arena/scratch scope, restoring the previous context on
/// drop (before an enclosing [`tsrs_core::arena::ScratchScope`] is exited and freed).
pub struct ScopedTranslatorEmitContextGuard {
    prev: Option<P<EmitContext>>,
    _not_send: std::marker::PhantomData<*const ()>,
}

impl ScopedTranslatorEmitContextGuard {
    #[inline]
    pub fn enter() -> Self {
        let fresh = new_emit_context();
        let prev = DEFAULT_EMIT_CONTEXT.with(|slot| slot.borrow_mut().replace(fresh));
        Self {
            prev,
            _not_send: std::marker::PhantomData,
        }
    }
}

impl Drop for ScopedTranslatorEmitContextGuard {
    #[inline]
    fn drop(&mut self) {
        let prev = self.prev.take();
        let _ = DEFAULT_EMIT_CONTEXT.try_with(|slot| {
            *slot.borrow_mut() = prev;
        });
    }
}

fn parse_p_node_token(s: &str) -> Option<P<Node>> {
    if let Some(hex) = s.strip_prefix("P(#0x").and_then(|r| r.strip_suffix(')')) {
        let handle = u64::from_str_radix(hex, 16).ok()?;
        if handle == 0 {
            return None;
        }
        // SAFETY: `P(#0x...)` was formatted by `impl Debug for P<Node>` from a live arena `Node`.
        return Some(unsafe { P::<Node>::unpack(handle) });
    }
    if let Some(hex) = s.strip_prefix("P(0x").and_then(|r| r.strip_suffix(')')) {
        let bits = usize::from_str_radix(hex, 16).ok()?;
        if bits == 0 {
            return None;
        }
        // SAFETY: `P(0x...)` was formatted by `impl Debug for P<Node>` from a live arena `Node`.
        return Some(unsafe { P::<Node>::from_bits(bits) });
    }
    None
}

fn extract_first_p_after(haystack: &str, prefix: &str) -> Option<P<Node>> {
    let rest = haystack.split_once(prefix)?.1.trim_start();
    let end = rest.find(')')?;
    parse_p_node_token(&rest[..=end])
}

fn extract_quoted_field(haystack: &str, field_prefix: &str) -> Option<String> {
    let rest = haystack.split_once(field_prefix)?.1.trim_start();
    let after_quote = rest.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = after_quote.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(escaped) = chars.next() {
                out.push(escaped);
            }
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

/// Extracts a `tsrs_ast::P<Node>` (or `ClassDeclaration::name_node`) from an Output AST
/// [`WrappedNode`], working around `WrappedNode::downcast_ref` if `Arc::as_any` shadows deref.
pub(crate) fn unwrap_node_from_wrapped(wrapped: &WrappedNode) -> Option<P<Node>> {
    if let Some(&node) = wrapped.downcast_ref::<P<Node>>() {
        return Some(node);
    }
    if let Some(cls) = wrapped.downcast_ref::<ClassDeclaration>() {
        return Some(cls.name_node);
    }
    if let Some(ref_) = wrapped.downcast_ref::<Reference<P<Node>>>() {
        return Some(ref_.node);
    }
    if let Some(ref_) = wrapped.downcast_ref::<Reference<ClassDeclaration>>() {
        return Some(ref_.node.name_node);
    }

    let dbg = format!("{wrapped:?}");
    if let Some(direct) = parse_p_node_token(dbg.trim()) {
        return Some(direct);
    }
    if dbg.starts_with("ClassDeclaration {") {
        return extract_first_p_after(&dbg, "name_node:");
    }
    if dbg.starts_with("Reference {") {
        return extract_first_p_after(&dbg, "node:");
    }
    None
}

/// Extracts `(P<Node>, Option<OwningModule>)` from a [`TransplantedType`]'s [`WrappedNode`].
pub(crate) fn unwrap_transplanted_type_payload(
    wrapped: &WrappedNode,
) -> Option<(P<Node>, Option<OwningModule>)> {
    if let Some(&node) = wrapped.downcast_ref::<P<Node>>() {
        return Some((node, None));
    }
    if let Some(ref_) = wrapped.downcast_ref::<Reference<P<Node>>>() {
        return Some((ref_.node, ref_.best_guess_owning_module.clone()));
    }
    if let Some(ref_) = wrapped.downcast_ref::<Reference<ClassDeclaration>>() {
        return Some((ref_.node.node, ref_.best_guess_owning_module.clone()));
    }

    let dbg = format!("{wrapped:?}");
    if let Some(direct) = parse_p_node_token(dbg.trim()) {
        return Some((direct, None));
    }
    if dbg.starts_with("Reference {") {
        let node = extract_first_p_after(&dbg, "node:")?;
        let via_module = if dbg.contains("best_guess_owning_module: Some(OwningModule") {
            let spec = extract_quoted_field(&dbg, "specifier:")?;
            let res_ctx = extract_quoted_field(&dbg, "resolution_context:")?;
            Some(OwningModule::new(spec, res_ctx))
        } else {
            None
        };
        return Some((node, via_module));
    }
    None
}

/// Purity comment text for Closure Compiler vs Terser/Rollup/esbuild.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PureAnnotation {
    /// Closure Compiler `JSDoc` purity comment (`/** @pureOrBreakMyCode */`).
    Closure,
    /// Terser/esbuild/Rollup purity comment (`/*@__PURE__*/`).
    Terser,
}

impl PureAnnotation {
    #[inline]
    pub const fn as_comment_text(self) -> &'static str {
        match self {
            Self::Closure => "* @pureOrBreakMyCode ",
            Self::Terser => "@__PURE__",
        }
    }
}

/// Creates a TypeScript expression node representing a floating-point `f64` number.
///
/// Negative values (including `-0.0`) are represented as `-<abs>` (`PrefixUnaryExpression`),
/// matching TypeScript 5.3+ and Angular's `tsNumericExpression` (`ts_util.ts`).
pub fn ts_numeric_expression(factory: &NodeFactory, value: f64) -> P<Node> {
    if value < 0.0 || (value == 0.0 && value.is_sign_negative()) {
        let formatted = format_js_number(value.abs());
        let operand = factory.new_numeric_literal(factory.alloc_text(&formatted), TokenFlags::None);
        factory.new_prefix_unary_expression(Kind::MinusToken, operand)
    } else {
        let formatted = format_js_number(value);
        factory.new_numeric_literal(factory.alloc_text(&formatted), TokenFlags::None)
    }
}

/// Creates a TypeScript expression node representing a 64-bit integer `i64`.
pub fn ts_int_expression(factory: &NodeFactory, value: i64) -> P<Node> {
    if value < 0 {
        let abs_str = value.unsigned_abs().to_string();
        let operand = factory.new_numeric_literal(factory.alloc_text(&abs_str), TokenFlags::None);
        factory.new_prefix_unary_expression(Kind::MinusToken, operand)
    } else {
        let text = value.to_string();
        factory.new_numeric_literal(factory.alloc_text(&text), TokenFlags::None)
    }
}

/// Creates a `TemplateMiddle` node (`}...${`).
pub fn create_template_middle(factory: &NodeFactory, cooked: &str, raw: &str) -> P<Node> {
    factory.new_template_middle(
        factory.alloc_text(cooked),
        factory.alloc_text(raw),
        TokenFlags::None,
    )
}

/// Creates a `TemplateTail` node (`}...`).
pub fn create_template_tail(factory: &NodeFactory, cooked: &str, raw: &str) -> P<Node> {
    factory.new_template_tail(
        factory.alloc_text(cooked),
        factory.alloc_text(raw),
        TokenFlags::None,
    )
}

/// Attaches Output AST [`LeadingComment`]s to `node` inside `emit_context`.
///
/// Mirrors `attachComments` in `typescript_ast_factory.ts`.
pub fn attach_comments(
    emit_context: &EmitContext,
    node: P<Node>,
    leading_comments: &[LeadingComment],
) {
    for comment in leading_comments {
        let comment_kind = if comment.multiline {
            Kind::MultiLineCommentTrivia
        } else {
            Kind::SingleLineCommentTrivia
        };
        let rendered = comment.to_string();
        if comment.multiline {
            record_synthetic_leading_comment(
                node,
                comment_kind,
                &rendered,
                comment.trailing_newline,
            );
            emit_context.add_synthetic_leading_comment(
                node,
                comment_kind,
                &rendered,
                comment.trailing_newline,
            );
        } else {
            for line in rendered.split('\n') {
                record_synthetic_leading_comment(
                    node,
                    comment_kind,
                    line,
                    comment.trailing_newline,
                );
                emit_context.add_synthetic_leading_comment(
                    node,
                    comment_kind,
                    line,
                    comment.trailing_newline,
                );
            }
        }
    }
}

fn unary_operator_kind(op: AstUnaryOperator) -> Kind {
    match op {
        AstUnaryOperator::Plus => Kind::PlusToken,
        AstUnaryOperator::Minus => Kind::MinusToken,
        AstUnaryOperator::Not => Kind::ExclamationToken,
        AstUnaryOperator::Increment => Kind::PlusPlusToken,
        AstUnaryOperator::Decrement => Kind::MinusMinusToken,
    }
}

fn binary_operator_kind(op: AstBinaryOperator) -> Kind {
    match op {
        AstBinaryOperator::And => Kind::AmpersandAmpersandToken,
        AstBinaryOperator::Bigger => Kind::GreaterThanToken,
        AstBinaryOperator::BiggerEquals => Kind::GreaterThanEqualsToken,
        AstBinaryOperator::BitwiseAnd => Kind::AmpersandToken,
        AstBinaryOperator::BitwiseOr => Kind::BarToken,
        AstBinaryOperator::Divide => Kind::SlashToken,
        AstBinaryOperator::Equals => Kind::EqualsEqualsToken,
        AstBinaryOperator::Identical => Kind::EqualsEqualsEqualsToken,
        AstBinaryOperator::Lower => Kind::LessThanToken,
        AstBinaryOperator::LowerEquals => Kind::LessThanEqualsToken,
        AstBinaryOperator::Minus => Kind::MinusToken,
        AstBinaryOperator::Modulo => Kind::PercentToken,
        AstBinaryOperator::Multiply => Kind::AsteriskToken,
        AstBinaryOperator::Exponentiation => Kind::AsteriskAsteriskToken,
        AstBinaryOperator::NotEquals => Kind::ExclamationEqualsToken,
        AstBinaryOperator::NotIdentical => Kind::ExclamationEqualsEqualsToken,
        AstBinaryOperator::Or => Kind::BarBarToken,
        AstBinaryOperator::Plus => Kind::PlusToken,
        AstBinaryOperator::NullishCoalesce => Kind::QuestionQuestionToken,
        AstBinaryOperator::In => Kind::InKeyword,
        AstBinaryOperator::InstanceOf => Kind::InstanceOfKeyword,
        AstBinaryOperator::Comma => Kind::CommaToken,
        AstBinaryOperator::Assign => Kind::EqualsToken,
        AstBinaryOperator::AdditionAssignment => Kind::PlusEqualsToken,
        AstBinaryOperator::SubtractionAssignment => Kind::MinusEqualsToken,
        AstBinaryOperator::MultiplicationAssignment => Kind::AsteriskEqualsToken,
        AstBinaryOperator::DivisionAssignment => Kind::SlashEqualsToken,
        AstBinaryOperator::RemainderAssignment => Kind::PercentEqualsToken,
        AstBinaryOperator::ExponentiationAssignment => Kind::AsteriskAsteriskEqualsToken,
        AstBinaryOperator::AndAssignment => Kind::AmpersandAmpersandEqualsToken,
        AstBinaryOperator::OrAssignment => Kind::BarBarEqualsToken,
        AstBinaryOperator::NullishCoalesceAssignment => Kind::QuestionQuestionEqualsToken,
        AstBinaryOperator::BitwiseAndAssignment => Kind::AmpersandEqualsToken,
        AstBinaryOperator::BitwiseOrAssignment => Kind::BarEqualsToken,
        AstBinaryOperator::RightShiftAssignment => Kind::GreaterThanGreaterThanEqualsToken,
        AstBinaryOperator::UnsignedRightShiftAssignment => {
            Kind::GreaterThanGreaterThanGreaterThanEqualsToken
        }
        AstBinaryOperator::LeftShiftAssignment => Kind::LessThanLessThanEqualsToken,
        AstBinaryOperator::BitwiseXorAssignment => Kind::CaretEqualsToken,
    }
}

fn var_declaration_flags(var_type: VariableDeclarationType) -> NodeFlags {
    match var_type {
        VariableDeclarationType::Const => NodeFlags::Const,
        VariableDeclarationType::Let => NodeFlags::Let,
        VariableDeclarationType::Var => NodeFlags::None,
    }
}

fn get_entity_type_from_expression(factory: &NodeFactory, expression: P<Node>) -> P<Node> {
    if is_identifier(expression) || is_qualified_name(expression) {
        return expression;
    }
    if is_property_access_expression(expression) {
        let pa = expression.as_property_access_expression();
        let left = get_entity_type_from_expression(factory, pa.expression());
        let name = pa.name();
        assert!(
            is_identifier(name),
            "Unsupported property access for type reference: {}",
            name.text()
        );
        return factory.new_qualified_name(left, name);
    }
    panic!(
        "Unsupported expression for type reference: {:?}",
        expression.kind()
    );
}

/// External source-map file descriptor cached per URL on [`TypeScriptAstFactory`].
///
/// Mirrors `ts.SourceMapSource` created by `ts.createSourceMapSource(url, content, pos => pos)` in
/// `@angular/compiler-cli/src/ngtsc/translator/src/typescript_ast_factory.ts`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalSourceMapSource {
    file_name: String,
    text: String,
    line_map: Vec<u32>,
}

/// 0-based line and character position returned by
/// [`ExternalSourceMapSource::get_line_and_character_of_position`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceMapLineAndCharacter {
    pub line: usize,
    pub character: usize,
}

impl ExternalSourceMapSource {
    /// Creates a new [`ExternalSourceMapSource`] with precomputed ECMA line starts.
    pub fn new(file_name: impl Into<String>, text: impl Into<String>) -> Self {
        let text = text.into();
        let line_map = compute_ecma_line_starts(&text);
        Self {
            file_name: file_name.into(),
            text,
            line_map,
        }
    }

    /// Computes 0-based `(line, character)` for `position` within this source's text.
    ///
    /// Mirrors `ts.SourceMapSource.getLineAndCharacterOfPosition(pos)`.
    pub fn get_line_and_character_of_position(&self, position: usize) -> SourceMapLineAndCharacter {
        let (line, col) = position_to_line_and_byte_offset(position as u32, &self.line_map);
        SourceMapLineAndCharacter {
            line,
            character: col as usize,
        }
    }
}

impl SourceMapSourceTrait for ExternalSourceMapSource {
    fn file_name(&self) -> &str {
        &self.file_name
    }

    fn text(&self) -> &str {
        &self.text
    }

    fn ecma_line_map(&self) -> &[u32] {
        &self.line_map
    }
}

/// Source-map range attached to an AST node by [`TypeScriptAstFactory::set_source_map_range`].
///
/// Mirrors `ts.SourceMapRange` returned by `ts.getSourceMapRange(node)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachedSourceMapRange {
    pub pos: usize,
    pub end: usize,
    pub source: Option<Arc<ExternalSourceMapSource>>,
}

/// TypeScript-backed [`AstFactory`] producing `tsrs_ast` [`P<Node>`] expressions, statements, and
/// type nodes, recording synthetic leading comments and source-map ranges in an [`EmitContext`].
///
/// Mirrors `TypeScriptAstFactory` in
/// `@angular/compiler-cli/src/ngtsc/translator/src/typescript_ast_factory.ts`.
pub struct TypeScriptAstFactory {
    annotate_for_closure_compiler: bool,
    record_source_maps: bool,
    emit_context: P<EmitContext>,
    external_source_ranges: FxHashMap<P<Node>, SourceMapRange>,
    external_source_files: FxHashMap<String, Arc<ExternalSourceMapSource>>,
    attached_source_map_ranges: FxHashMap<P<Node>, AttachedSourceMapRange>,
}

impl Default for TypeScriptAstFactory {
    fn default() -> Self {
        Self::new(false)
    }
}

impl TypeScriptAstFactory {
    /// Creates a [`TypeScriptAstFactory`] backed by [`default_translator_emit_context`].
    pub fn new(annotate_for_closure_compiler: bool) -> Self {
        Self::with_emit_context(
            annotate_for_closure_compiler,
            default_translator_emit_context(),
        )
    }

    /// Creates a [`TypeScriptAstFactory`] backed by an explicit [`EmitContext`].
    pub fn with_emit_context(
        annotate_for_closure_compiler: bool,
        emit_context: P<EmitContext>,
    ) -> Self {
        Self {
            annotate_for_closure_compiler,
            record_source_maps: true,
            emit_context,
            external_source_ranges: FxHashMap::default(),
            external_source_files: FxHashMap::default(),
            attached_source_map_ranges: FxHashMap::default(),
        }
    }

    /// Controls whether `set_source_map_range` records per-node source-map metadata (can be
    /// disabled when `sourceMapping: false` to avoid unnecessary map allocations).
    #[must_use]
    pub const fn with_record_source_maps(mut self, enabled: bool) -> Self {
        self.record_source_maps = enabled;
        self
    }

    /// Returns the [`EmitContext`] used by this factory.
    #[inline]
    pub fn emit_context(&self) -> P<EmitContext> {
        self.emit_context
    }

    /// Returns the [`NodeFactory`] associated with this factory's [`EmitContext`].
    #[inline]
    pub fn node_factory(&self) -> &NodeFactory {
        self.emit_context.factory.as_node_factory()
    }

    /// Returns recorded external [`SourceMapRange`] metadata keyed by synthesized [`P<Node>`].
    #[inline]
    pub fn external_source_ranges(&self) -> &FxHashMap<P<Node>, SourceMapRange> {
        &self.external_source_ranges
    }

    /// Returns the [`AttachedSourceMapRange`] (`pos`, `end`, and `source`) attached to `node`,
    /// mirroring `ts.getSourceMapRange(node)`.
    #[inline]
    pub fn get_source_map_range(&self, node: P<Node>) -> Option<&AttachedSourceMapRange> {
        self.attached_source_map_ranges.get(&node)
    }

    fn mark_as_pure(&self, node: P<Node>) -> P<Node> {
        let annotation = if self.annotate_for_closure_compiler {
            PureAnnotation::Closure
        } else {
            PureAnnotation::Terser
        };
        let comment_text = annotation.as_comment_text();
        record_synthetic_leading_comment(node, Kind::MultiLineCommentTrivia, comment_text, false);
        self.emit_context.add_synthetic_leading_comment(
            node,
            Kind::MultiLineCommentTrivia,
            comment_text,
            false,
        )
    }

    fn create_parameter(&self, param: &Parameter<P<Node>>) -> P<Node> {
        let f = self.node_factory();
        let name = f.new_identifier(f.alloc_text(&param.name));
        f.new_parameter_declaration(None, None, name, None, param.r#type, None)
    }

    fn record_source_map_range(
        &mut self,
        node: P<Node>,
        source_map_range: Option<SourceMapRange>,
    ) -> P<Node> {
        if !self.record_source_maps {
            return node;
        }
        let Some(range) = source_map_range else {
            return node;
        };
        let url = range.url();
        let source = if let Some(existing) = self.external_source_files.get(url) {
            Arc::clone(existing)
        } else {
            let created = Arc::new(ExternalSourceMapSource::new(
                url.to_owned(),
                range.content().to_owned(),
            ));
            self.external_source_files
                .insert(url.to_owned(), Arc::clone(&created));
            created
        };
        if !url.is_empty() {
            let ext_clone = Arc::clone(&source);
            RECORDED_EXTERNAL_SOURCES.with(|slot| {
                slot.borrow_mut().insert(node, ext_clone);
            });
        }
        self.attached_source_map_ranges.insert(
            node,
            AttachedSourceMapRange {
                pos: range.start.offset,
                end: range.end.offset,
                source: Some(source),
            },
        );
        if let (Ok(start), Ok(end)) = (
            u32::try_from(range.start.offset),
            u32::try_from(range.end.offset),
        ) {
            self.emit_context
                .set_source_map_range(node, TextRange::new(start, end));
        }
        self.external_source_ranges.insert(node, range);
        node
    }
}

impl AstFactory for TypeScriptAstFactory {
    type Statement = P<Node>;
    type Expression = P<Node>;
    type Type = P<Node>;

    fn attach_comments(
        &mut self,
        expression: &Self::Expression,
        leading_comments: &[LeadingComment],
    ) {
        attach_comments(&self.emit_context, *expression, leading_comments);
    }

    fn attach_statement_comments(
        &mut self,
        statement: &Self::Statement,
        leading_comments: &[LeadingComment],
    ) {
        attach_comments(&self.emit_context, *statement, leading_comments);
    }

    fn create_array_literal(&mut self, elements: Vec<Self::Expression>) -> Self::Expression {
        let f = self.node_factory();
        f.new_array_literal_expression(f.new_node_list(elements), false)
    }

    fn create_assignment(
        &mut self,
        target: Self::Expression,
        operator: AstBinaryOperator,
        value: Self::Expression,
    ) -> Self::Expression {
        let f = self.node_factory();
        f.new_binary_expression(
            None,
            target,
            None,
            f.new_token(binary_operator_kind(operator)),
            value,
        )
    }

    fn create_binary_expression(
        &mut self,
        left_operand: Self::Expression,
        operator: AstBinaryOperator,
        right_operand: Self::Expression,
    ) -> Self::Expression {
        let f = self.node_factory();
        f.new_binary_expression(
            None,
            left_operand,
            None,
            f.new_token(binary_operator_kind(operator)),
            right_operand,
        )
    }

    fn create_block(&mut self, body: Vec<Self::Statement>) -> Self::Statement {
        let f = self.node_factory();
        f.new_block(f.new_node_list(body), false)
    }

    fn create_call_expression(
        &mut self,
        callee: Self::Expression,
        args: Vec<Self::Expression>,
        pure: bool,
    ) -> Self::Expression {
        let f = self.node_factory();
        let call = f.new_call_expression(callee, None, None, f.new_node_list(args), NodeFlags::None);
        if pure {
            self.mark_as_pure(call);
        }
        call
    }

    fn create_call_chain(
        &mut self,
        callee: Self::Expression,
        args: Vec<Self::Expression>,
        pure: bool,
        is_optional: bool,
    ) -> Self::Expression {
        let f = self.node_factory();
        let question_dot = is_optional.then(|| f.new_token(Kind::QuestionDotToken));
        let call = f.new_call_expression(
            callee,
            question_dot,
            None,
            f.new_node_list(args),
            NodeFlags::OptionalChain,
        );
        if pure {
            self.mark_as_pure(call);
        }
        call
    }

    fn create_conditional(
        &mut self,
        condition: Self::Expression,
        then_expression: Self::Expression,
        else_expression: Self::Expression,
    ) -> Self::Expression {
        let f = self.node_factory();
        f.new_conditional_expression(
            condition,
            f.new_token(Kind::QuestionToken),
            then_expression,
            f.new_token(Kind::ColonToken),
            else_expression,
        )
    }

    fn create_element_access(
        &mut self,
        expression: Self::Expression,
        element: Self::Expression,
    ) -> Self::Expression {
        let f = self.node_factory();
        f.new_element_access_expression(expression, None, element, NodeFlags::None)
    }

    fn create_element_access_chain(
        &mut self,
        expression: Self::Expression,
        element: Self::Expression,
        is_optional: bool,
    ) -> Self::Expression {
        let f = self.node_factory();
        let question_dot = is_optional.then(|| f.new_token(Kind::QuestionDotToken));
        f.new_element_access_expression(
            expression,
            question_dot,
            element,
            NodeFlags::OptionalChain,
        )
    }

    fn create_expression_statement(&mut self, expression: Self::Expression) -> Self::Statement {
        self.node_factory().new_expression_statement(expression)
    }

    fn create_function_declaration(
        &mut self,
        function_name: &str,
        parameters: Vec<Parameter<Self::Type>>,
        body: Self::Statement,
        return_type: Option<Self::Type>,
    ) -> Self::Statement {
        assert!(
            is_block(body),
            "Invalid syntax, expected a block, but got {:?}.",
            body.kind()
        );
        let params: Vec<P<Node>> = parameters
            .iter()
            .map(|p| self.create_parameter(p))
            .collect();
        let f = self.node_factory();
        let name = f.new_identifier(f.alloc_text(function_name));
        f.new_function_declaration(
            None,
            None,
            Some(name),
            None,
            Some(f.new_node_list(params)),
            return_type,
            None,
            Some(body),
        )
    }

    fn create_function_expression(
        &mut self,
        function_name: Option<&str>,
        parameters: Vec<Parameter<Self::Type>>,
        body: Self::Statement,
        return_type: Option<Self::Type>,
    ) -> Self::Expression {
        assert!(
            is_block(body),
            "Invalid syntax, expected a block, but got {:?}.",
            body.kind()
        );
        let params: Vec<P<Node>> = parameters
            .iter()
            .map(|p| self.create_parameter(p))
            .collect();
        let f = self.node_factory();
        let name = function_name.map(|n| f.new_identifier(f.alloc_text(n)));
        f.new_function_expression(
            None,
            None,
            name,
            None,
            Some(f.new_node_list(params)),
            return_type,
            None,
            Some(body),
        )
    }

    fn create_arrow_function_expression(
        &mut self,
        parameters: Vec<Parameter<Self::Type>>,
        body: ArrowFunctionBodyNode<Self::Statement, Self::Expression>,
        return_type: Option<Self::Type>,
    ) -> Self::Expression {
        let body_node = match body {
            ArrowFunctionBodyNode::Statement(stmt) => {
                assert!(
                    is_block(stmt),
                    "Invalid syntax, expected a block, but got {:?}.",
                    stmt.kind()
                );
                stmt
            }
            ArrowFunctionBodyNode::Expression(expr) => {
                assert!(
                    !is_statement(expr) || is_block(expr),
                    "Invalid syntax, expected a block or expression, but got {:?}.",
                    expr.kind()
                );
                expr
            }
        };
        let params: Vec<P<Node>> = parameters
            .iter()
            .map(|p| self.create_parameter(p))
            .collect();
        let f = self.node_factory();
        f.new_arrow_function(
            None,
            None,
            Some(f.new_node_list(params)),
            return_type,
            None,
            Some(f.new_token(Kind::EqualsGreaterThanToken)),
            Some(body_node),
        )
    }

    fn create_dynamic_import(
        &mut self,
        url: DynamicImportTarget<Self::Expression>,
    ) -> Self::Expression {
        let f = self.node_factory();
        let arg = match url {
            DynamicImportTarget::Url(s) => f.new_string_literal(f.alloc_text(&s), TokenFlags::None),
            DynamicImportTarget::Expression(expr) => expr,
        };
        f.new_call_expression(
            f.new_keyword_expression(Kind::ImportKeyword),
            None,
            None,
            f.new_node_list(vec![arg]),
            NodeFlags::None,
        )
    }

    fn create_identifier(&mut self, name: &str) -> Self::Expression {
        let f = self.node_factory();
        f.new_identifier(f.alloc_text(name))
    }

    fn create_if_statement(
        &mut self,
        condition: Self::Expression,
        then_statement: Self::Statement,
        else_statement: Option<Self::Statement>,
    ) -> Self::Statement {
        self.node_factory()
            .new_if_statement(condition, then_statement, else_statement)
    }

    fn create_literal(&mut self, value: &LiteralValue) -> Self::Expression {
        let f = self.node_factory();
        match value {
            LiteralValue::Undefined => f.new_identifier("undefined"),
            LiteralValue::Null => f.new_keyword_expression(Kind::NullKeyword),
            LiteralValue::Bool(true) => f.new_keyword_expression(Kind::TrueKeyword),
            LiteralValue::Bool(false) => f.new_keyword_expression(Kind::FalseKeyword),
            LiteralValue::Int(i) => ts_int_expression(f, *i),
            LiteralValue::Number(n) => ts_numeric_expression(f, *n),
            LiteralValue::String(s) => {
                let lit = f.new_string_literal(f.alloc_text(s), TokenFlags::None);
                self.emit_context
                    .add_emit_flags(lit, EmitFlags::NoAsciiEscaping);
                lit
            }
        }
    }

    fn create_new_expression(
        &mut self,
        expression: Self::Expression,
        args: Vec<Self::Expression>,
    ) -> Self::Expression {
        let f = self.node_factory();
        f.new_new_expression(expression, None, Some(f.new_node_list(args)))
    }

    fn create_object_literal(
        &mut self,
        properties: Vec<ObjectLiteralProperty<Self::Expression>>,
    ) -> Self::Expression {
        let mut prop_nodes = Vec::with_capacity(properties.len());
        for prop in properties {
            match prop {
                ObjectLiteralProperty::Spread(spread) => {
                    prop_nodes.push(self.node_factory().new_spread_assignment(spread.expression));
                }
                ObjectLiteralProperty::Property(assign) => {
                    let prop_node = {
                        let f = self.node_factory();
                        let name = if assign.quoted {
                            let s = f.new_string_literal(
                                f.alloc_text(&assign.property_name),
                                TokenFlags::None,
                            );
                            self.emit_context
                                .add_emit_flags(s, EmitFlags::NoAsciiEscaping);
                            s
                        } else {
                            f.new_identifier(f.alloc_text(&assign.property_name))
                        };
                        f.new_property_assignment(None, name, None, None, assign.value)
                    };
                    if !assign.leading_comments.is_empty() {
                        attach_comments(&self.emit_context, prop_node, &assign.leading_comments);
                    }
                    prop_nodes.push(prop_node);
                }
            }
        }
        let f = self.node_factory();
        f.new_object_literal_expression(f.new_node_list(prop_nodes), false)
    }

    fn create_parenthesized_expression(
        &mut self,
        expression: Self::Expression,
    ) -> Self::Expression {
        self.node_factory().new_parenthesized_expression(expression)
    }

    fn create_property_access(
        &mut self,
        expression: Self::Expression,
        property_name: &str,
    ) -> Self::Expression {
        let f = self.node_factory();
        let prop = f.new_identifier(f.alloc_text(property_name));
        f.new_property_access_expression(expression, None, prop, NodeFlags::None)
    }

    fn create_property_access_chain(
        &mut self,
        expression: Self::Expression,
        property_name: &str,
        is_optional: bool,
    ) -> Self::Expression {
        let f = self.node_factory();
        let question_dot = is_optional.then(|| f.new_token(Kind::QuestionDotToken));
        let prop = f.new_identifier(f.alloc_text(property_name));
        f.new_property_access_expression(expression, question_dot, prop, NodeFlags::OptionalChain)
    }

    fn create_return_statement(&mut self, expression: Option<Self::Expression>) -> Self::Statement {
        self.node_factory().new_return_statement(expression)
    }

    fn create_tagged_template(
        &mut self,
        tag: Self::Expression,
        template: TemplateLiteral<Self::Expression>,
    ) -> Self::Expression {
        let tpl = self.create_template_literal(template);
        self.node_factory()
            .new_tagged_template_expression(tag, None, None, tpl, NodeFlags::None)
    }

    fn create_template_literal(
        &mut self,
        template: TemplateLiteral<Self::Expression>,
    ) -> Self::Expression {
        let length = template.elements.len();
        assert!(
            length >= 1,
            "TemplateLiteral must contain at least one element"
        );
        let head_elem = &template.elements[0];
        let head_range = head_elem.range.clone();

        let template_literal = if length == 1 {
            let f = self.node_factory();
            let node = f.new_no_substitution_template_literal(
                f.alloc_text(&head_elem.cooked),
                TokenFlags::None,
            );
            self.emit_context
                .add_emit_flags(node, EmitFlags::NoAsciiEscaping);
            if head_elem.raw != head_elem.cooked {
                let mut probe = tsrs_printer::new_printer(
                    tsrs_printer::PrinterOptions {
                        never_ascii_escape: true,
                        terminate_unterminated_literals: true,
                        ..tsrs_printer::PrinterOptions::default()
                    },
                    tsrs_printer::PrintHandlers::default(),
                    Some(self.emit_context),
                );
                let printed = probe.emit(node, None);
                let expected = format!("`{}`", head_elem.raw);
                if printed != expected {
                    RAW_TEMPLATE_OVERRIDES.with(|slot| {
                        slot.borrow_mut().push((printed, expected));
                    });
                }
            }
            node
        } else {
            let mut spans = Vec::with_capacity(length - 1);
            for i in 1..(length - 1) {
                let part = &template.elements[i];
                let middle = {
                    let f = self.node_factory();
                    create_template_middle(f, &part.cooked, &part.raw)
                };
                self.emit_context
                    .add_emit_flags(middle, EmitFlags::NoAsciiEscaping);
                if let Some(range) = part.range.clone() {
                    self.record_source_map_range(middle, Some(range));
                }
                spans.push(
                    self.node_factory()
                        .new_template_span(template.expressions[i - 1], middle),
                );
            }

            let resolved_expr = template.expressions[length - 2];
            let tail_part = &template.elements[length - 1];
            let tail = {
                let f = self.node_factory();
                create_template_tail(f, &tail_part.cooked, &tail_part.raw)
            };
            self.emit_context
                .add_emit_flags(tail, EmitFlags::NoAsciiEscaping);
            if let Some(range) = tail_part.range.clone() {
                self.record_source_map_range(tail, Some(range));
            }
            spans.push(self.node_factory().new_template_span(resolved_expr, tail));

            let f = self.node_factory();
            let head = f.new_template_head(
                f.alloc_text(&template.elements[0].cooked),
                f.alloc_text(&template.elements[0].raw),
                TokenFlags::None,
            );
            self.emit_context
                .add_emit_flags(head, EmitFlags::NoAsciiEscaping);
            f.new_template_expression(head, f.new_node_list(spans))
        };

        if head_range.is_some() {
            self.record_source_map_range(template_literal, head_range);
        }
        template_literal
    }

    fn create_throw_statement(&mut self, expression: Self::Expression) -> Self::Statement {
        self.node_factory().new_throw_statement(expression)
    }

    fn create_type_of_expression(&mut self, expression: Self::Expression) -> Self::Expression {
        self.node_factory().new_type_of_expression(expression)
    }

    fn create_void_expression(&mut self, expression: Self::Expression) -> Self::Expression {
        self.node_factory().new_void_expression(expression)
    }

    fn create_unary_expression(
        &mut self,
        operator: AstUnaryOperator,
        operand: Self::Expression,
        is_prefix: bool,
    ) -> Self::Expression {
        let token = unary_operator_kind(operator);
        let f = self.node_factory();
        if is_prefix {
            f.new_prefix_unary_expression(token, operand)
        } else {
            f.new_postfix_unary_expression(operand, token)
        }
    }

    fn create_variable_declaration(
        &mut self,
        variable_name: &str,
        initializer: Option<Self::Expression>,
        variable_type: VariableDeclarationType,
        r#type: Option<Self::Type>,
    ) -> Self::Statement {
        let f = self.node_factory();
        let name = f.new_identifier(f.alloc_text(variable_name));
        let decl = f.new_variable_declaration(name, None, r#type, initializer);
        let list = f.new_variable_declaration_list(
            f.new_node_list(vec![decl]),
            var_declaration_flags(variable_type),
        );
        f.new_variable_statement(None, list)
    }

    fn create_regular_expression_literal(
        &mut self,
        body: &str,
        flags: Option<&str>,
    ) -> Self::Expression {
        let f = self.node_factory();
        let full = format!("/{body}/{}", flags.unwrap_or(""));
        f.new_regular_expression_literal(f.alloc_text(&full), TokenFlags::None)
    }

    fn create_spread_element(&mut self, expression: Self::Expression) -> Self::Expression {
        self.node_factory().new_spread_element(expression)
    }

    fn create_built_in_type(&mut self, r#type: BuiltInType) -> Self::Type {
        let f = self.node_factory();
        match r#type {
            BuiltInType::Any => f.new_keyword_type_node(Kind::AnyKeyword),
            BuiltInType::Boolean => f.new_keyword_type_node(Kind::BooleanKeyword),
            BuiltInType::Number => f.new_keyword_type_node(Kind::NumberKeyword),
            BuiltInType::String => f.new_keyword_type_node(Kind::StringKeyword),
            BuiltInType::Function => f.new_type_reference_node(f.new_identifier("Function"), None),
            BuiltInType::Never => f.new_keyword_type_node(Kind::NeverKeyword),
            BuiltInType::Unknown => f.new_keyword_type_node(Kind::UnknownKeyword),
        }
    }

    fn create_expression_type(
        &mut self,
        expression: Self::Expression,
        type_params: Option<Vec<Self::Type>>,
    ) -> Self::Type {
        let f = self.node_factory();
        let type_name = get_entity_type_from_expression(f, expression);
        let type_args = type_params
            .filter(|params| !params.is_empty())
            .map(|params| f.new_node_list(params));
        f.new_type_reference_node(type_name, type_args)
    }

    fn create_array_type(&mut self, element_type: Self::Type) -> Self::Type {
        self.node_factory().new_array_type_node(element_type)
    }

    fn create_map_type(&mut self, value_type: Self::Type) -> Self::Type {
        let f = self.node_factory();
        let key_param = f.new_parameter_declaration(
            None,
            None,
            f.new_identifier("key"),
            None,
            Some(f.new_keyword_type_node(Kind::StringKeyword)),
            None,
        );
        let index_sig = f.new_index_signature_declaration(
            None,
            Some(f.new_node_list(vec![key_param])),
            Some(value_type),
        );
        f.new_type_literal_node(f.new_node_list(vec![index_sig]))
    }

    fn transplant_type(&mut self, r#type: Self::Type) -> Self::Type {
        assert!(
            is_type_node(r#type),
            "Attempting to transplant a type node from a non-TypeScript TypeNode: {:?}",
            r#type.kind()
        );
        r#type
    }

    fn set_source_map_range(
        &mut self,
        node: Self::Expression,
        source_map_range: Option<SourceMapRange>,
    ) -> Self::Expression {
        self.record_source_map_range(node, source_map_range)
    }

    fn set_statement_source_map_range(
        &mut self,
        node: Self::Statement,
        source_map_range: Option<SourceMapRange>,
    ) -> Self::Statement {
        self.record_source_map_range(node, source_map_range)
    }
}
