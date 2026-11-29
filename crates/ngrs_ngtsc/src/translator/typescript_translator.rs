//! Convenience functions translating Output AST expressions/statements into `tsrs_ast` nodes and
//! printing them via `tsrs_printer`.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/translator/src/typescript_translator.ts`.

use std::cell::RefCell;

use ngrs_compiler::output::output_ast::{Expression, Statement};
use tsrs_ast::{Node, SourceFile, SourceFileParseOptions, get_source_file_of_node};
use tsrs_core::{P, ScriptKind};
use tsrs_parser::parse_source_file;
use tsrs_printer::{EmitContext, PrintHandlers, PrinterOptions, new_printer};

use super::context::Context;
use super::import_generator::ImportGenerator;
use super::translator::{ExpressionTranslatorVisitor, TranslatorOptions};
use super::typescript_ast_factory::{TypeScriptAstFactory, default_translator_emit_context};

thread_local! {
    static SYNTHETIC_PRINT_SOURCE_FILE: RefCell<Option<P<SourceFile>>> = const { RefCell::new(None) };
}

fn synthetic_print_source_file() -> P<SourceFile> {
    SYNTHETIC_PRINT_SOURCE_FILE.with(|slot| {
        let mut borrow = slot.borrow_mut();
        *borrow.get_or_insert_with(|| {
            let _arena_guard = tsrs_core::arena::enter_thread_arena();
            let opts = SourceFileParseOptions {
                file_name: "/__ngtsc_synthetic__.ts".to_owned(),
                path: tsrs_core::tspath::Path::new("/__ngtsc_synthetic__.ts"),
                ..Default::default()
            };
            parse_source_file(opts, "", ScriptKind::TS)
        })
    })
}

fn find_containing_source_file_in_subtree(node: P<Node>) -> Option<P<SourceFile>> {
    if let Some(sf) = get_source_file_of_node(node) {
        return Some(sf);
    }
    let mut found = None;
    node.for_each_child(&mut |child| {
        found = find_containing_source_file_in_subtree(child);
        found.is_some()
    });
    found
}

/// Translates an Output AST [`Expression`] into a TypeScript `tsrs_ast` [`P<Node>`] expression.
///
/// Mirrors `translateExpression` in `typescript_translator.ts`.
pub fn translate_expression(
    context_file: P<SourceFile>,
    expression: &Expression,
    imports: impl ImportGenerator,
    options: TranslatorOptions<'_>,
) -> P<Node> {
    let emit_context = options
        .emit_context
        .unwrap_or_else(default_translator_emit_context);
    let factory =
        TypeScriptAstFactory::with_emit_context(options.annotate_for_closure_compiler, emit_context);
    let mut visitor = ExpressionTranslatorVisitor::new(factory, imports, context_file, options);
    let mut ctx = Context::expression();
    expression.visit_expression(&mut visitor, &mut ctx)
}

/// Translates an Output AST [`Statement`] into a TypeScript `tsrs_ast` [`P<Node>`] statement.
///
/// Mirrors `translateStatement` in `typescript_translator.ts`.
pub fn translate_statement(
    context_file: P<SourceFile>,
    statement: &Statement,
    imports: impl ImportGenerator,
    options: TranslatorOptions<'_>,
) -> P<Node> {
    let emit_context = options
        .emit_context
        .unwrap_or_else(default_translator_emit_context);
    let factory =
        TypeScriptAstFactory::with_emit_context(options.annotate_for_closure_compiler, emit_context);
    let mut visitor = ExpressionTranslatorVisitor::new(factory, imports, context_file, options);
    let mut ctx = Context::statement();
    statement.visit_statement(&mut visitor, &mut ctx)
}

/// Translates a slice of Output AST [`Statement`]s into TypeScript `tsrs_ast` [`P<Node>`]
/// statements using a single shared [`ExpressionTranslatorVisitor`].
pub fn translate_statements(
    context_file: P<SourceFile>,
    statements: &[Statement],
    imports: impl ImportGenerator,
    options: TranslatorOptions<'_>,
) -> Vec<P<Node>> {
    let emit_context = options
        .emit_context
        .unwrap_or_else(default_translator_emit_context);
    let factory =
        TypeScriptAstFactory::with_emit_context(options.annotate_for_closure_compiler, emit_context);
    let mut visitor = ExpressionTranslatorVisitor::new(factory, imports, context_file, options);
    let mut ctx = Context::statement();
    statements
        .iter()
        .map(|stmt| stmt.visit_statement(&mut visitor, &mut ctx))
        .collect()
}

/// Prints a translated `tsrs_ast` [`P<Node>`] (expression, statement, or type node) to a JS/TS
/// string using [`tsrs_printer::new_printer`] and [`default_translator_emit_context`].
pub fn print_node(node: P<Node>) -> String {
    print_node_with_context(node, None, None)
}

/// Prints a `tsrs_ast` [`P<Node>`] with an optional [`SourceFile`] and optional [`EmitContext`]
/// (defaulting to [`default_translator_emit_context`] so attached `/*@__PURE__*/` and `JSDoc`
/// comments are preserved).
pub fn print_node_with_context(
    node: P<Node>,
    source_file: Option<P<SourceFile>>,
    emit_context: Option<P<EmitContext>>,
) -> String {
    let ctx = emit_context.unwrap_or_else(default_translator_emit_context);
    // `tsrs_printer` only emits leading synthetic comments (`/*@__PURE__*/`, JSDoc, etc.) when
    // `current_source_file()` is `Some(...)`. Fall back to any source file referenced in `node`'s
    // subtree or an empty synthetic `SourceFile`.
    let effective_sf = source_file
        .or_else(|| find_containing_source_file_in_subtree(node))
        .or_else(|| Some(synthetic_print_source_file()));
    let opts = PrinterOptions {
        never_ascii_escape: true,
        terminate_unterminated_literals: true,
        ..PrinterOptions::default()
    };
    let mut printer = new_printer(opts, PrintHandlers::default(), Some(ctx));
    printer.emit(node, effective_sf)
}

/// Prints an entire `tsrs_ast` [`SourceFile`] to a JS/TS string via [`tsrs_printer::new_printer`].
pub fn print_source_file(
    source_file: P<SourceFile>,
    emit_context: Option<P<EmitContext>>,
) -> String {
    let ctx = emit_context.unwrap_or_else(default_translator_emit_context);
    let opts = PrinterOptions {
        never_ascii_escape: true,
        terminate_unterminated_literals: true,
        ..PrinterOptions::default()
    };
    let mut printer = new_printer(opts, PrintHandlers::default(), Some(ctx));
    printer.emit_source_file(source_file)
}
