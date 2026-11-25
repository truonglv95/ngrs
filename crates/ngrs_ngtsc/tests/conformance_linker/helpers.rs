//! Shared AST parsing and printing helpers mirroring
//! `_submodules/angular/packages/compiler-cli/linker/test/file_linker/helpers.ts`.

#![allow(dead_code)]

use std::sync::Arc;

use ngrs_ngtsc::file_system::ReadonlyFileSystem;
use ngrs_ngtsc::file_system::testing::MockFileSystemPosix;
use ngrs_ngtsc::linker::LinkerPluginOptions;
use ngrs_ngtsc::logging::{Logger, MockLogger};
use ngrs_ngtsc::translator::{print_node, print_node_with_context};
use tsrs_ast::{
    Node, SourceFile, SourceFileParseOptions, is_binary_expression, is_expression_statement,
};
use tsrs_core::{P, ScriptKind};
use tsrs_parser::parse_source_file;
use tsrs_printer::EmitContext;

/// Renders a `tsrs_ast` [`Node`] as a string using LF newlines, mirroring `generate(node)` in
/// `@angular/compiler-cli/linker/test/file_linker/helpers.ts`.
pub fn generate(node: P<Node>) -> String {
    print_node(node)
}

/// Renders a `tsrs_ast` [`Node`] with an explicit [`SourceFile`] and/or [`EmitContext`].
pub fn generate_with_context(
    node: P<Node>,
    sf: Option<P<SourceFile>>,
    emit_context: Option<P<EmitContext>>,
) -> String {
    print_node_with_context(node, sf, emit_context)
}

fn ensure_abs(file_name: &str) -> String {
    if file_name.starts_with('/') {
        file_name.to_owned()
    } else {
        format!("/{file_name}")
    }
}

/// Parses TypeScript source text into a [`SourceFile`].
pub fn parse_ts(file_name: &str, code: &str) -> P<SourceFile> {
    let abs = ensure_abs(file_name);
    let opts = SourceFileParseOptions {
        file_name: abs.clone(),
        path: tsrs_core::tspath::Path::new(&abs),
        ..SourceFileParseOptions::default()
    };
    parse_source_file(opts, code, ScriptKind::TS)
}

/// Parses JavaScript/ESM source text into a [`SourceFile`].
pub fn parse_js(file_name: &str, code: &str) -> P<SourceFile> {
    let abs = ensure_abs(file_name);
    let opts = SourceFileParseOptions {
        file_name: abs.clone(),
        path: tsrs_core::tspath::Path::new(&abs),
        ..SourceFileParseOptions::default()
    };
    parse_source_file(opts, code, ScriptKind::JS)
}

/// Extracts the first statement from `code` parsed as TypeScript.
pub fn ts_stmt(code: &str) -> (P<SourceFile>, P<Node>) {
    let sf = parse_ts("test.ts", code);
    let stmt = sf.statements().nodes()[0];
    (sf, stmt)
}

/// Extracts the expression of the first `ExpressionStatement` from `code` parsed as TypeScript.
pub fn ts_expr(code: &str) -> P<Node> {
    let (_sf, stmt) = ts_stmt(code);
    assert!(
        is_expression_statement(stmt),
        "Expected ExpressionStatement for `{code}`, got {:?}",
        stmt.kind()
    );
    stmt.as_expression_statement().expression()
}

/// Extracts the right-hand side of a binary assignment `x = ...` parsed as TypeScript.
pub fn ts_rhs(code: &str) -> P<Node> {
    let e = ts_expr(code);
    assert!(
        is_binary_expression(e),
        "Bad test - expected a binary expression for `{code}`"
    );
    e.as_binary_expression().right.get()
}

/// Extracts the first statement from `code` parsed as JavaScript.
pub fn js_stmt(code: &str) -> (P<SourceFile>, P<Node>) {
    let sf = parse_js("test.js", code);
    let stmt = sf.statements().nodes()[0];
    (sf, stmt)
}

/// Extracts the expression of the first `ExpressionStatement` from `code` parsed as JavaScript.
pub fn js_expr(code: &str) -> P<Node> {
    let (_sf, stmt) = js_stmt(code);
    assert!(
        is_expression_statement(stmt),
        "Expected ExpressionStatement for `{code}`, got {:?}",
        stmt.kind()
    );
    stmt.as_expression_statement().expression()
}

/// Extracts the right-hand side of a binary assignment `x = ...` parsed as JavaScript.
pub fn js_rhs(code: &str) -> P<Node> {
    let e = js_expr(code);
    assert!(
        is_binary_expression(e),
        "Bad test - expected an assignment expression for `{code}`"
    );
    e.as_binary_expression().right.get()
}

/// Creates a mock POSIX file system, mock logger, and [`LinkerPluginOptions`].
pub fn create_mock_plugin_options() -> (
    Arc<MockFileSystemPosix>,
    Arc<MockLogger>,
    LinkerPluginOptions,
) {
    let fs = Arc::new(MockFileSystemPosix::new(true));
    let logger = Arc::new(MockLogger::new());
    let opts = LinkerPluginOptions::new(
        Arc::clone(&fs) as Arc<dyn ReadonlyFileSystem>,
        Arc::clone(&logger) as Arc<dyn Logger>,
    );
    (fs, logger, opts)
}
