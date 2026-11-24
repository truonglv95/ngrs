//! Generates the `export default function <Class>_UpdateMetadata(...)` HMR replacement module
//! declaration and rewrites external module references to passed-in `ɵɵnamespaces` parameters.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/hmr/src/update_declaration.ts`.

use indexmap::IndexMap;
use ngrs_compiler::output::output_ast::{
    AstTransformer, DeclareFunctionStmt, Expression, ExternalExpr, Statement, WrappedNodeExpr,
    variable,
};
use ngrs_compiler::render3::r3_hmr_compiler::{
    R3HmrDefinition, R3HmrMetadata, compile_hmr_update_callback,
};
use tsrs_ast::{Kind, Node, SourceFileParseOptions, get_source_file_of_node};
use tsrs_core::{P, ScriptKind, tspath::Path};
use tsrs_parser::parse_source_file;
use tsrs_printer::{PrintHandlers, PrinterOptions, new_printer};

use super::extract_dependencies::unwrap_ts_node_from_wrapped;
use crate::reflection::ClassDeclaration;

/// Rewrites generated namespace import identifiers inside HMR update modules to the assigned
/// parameter-backed local variables (`const ɵhmr0 = ɵɵnamespaces[0];`).
///
/// Mirrors `HmrModuleImportRewriter` in
/// `@angular/compiler-cli/src/ngtsc/hmr/src/update_declaration.ts`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HmrModuleImportRewriter {
    lookup: IndexMap<String, String>,
}

impl HmrModuleImportRewriter {
    /// Creates an [`HmrModuleImportRewriter`] from a map of `module_name -> assigned_name`.
    pub fn new(lookup: IndexMap<String, String>) -> Self {
        Self { lookup }
    }

    /// Creates an [`HmrModuleImportRewriter`] from [`R3HmrMetadata::namespace_dependencies`].
    pub fn from_metadata(meta: &R3HmrMetadata) -> Self {
        let mut lookup = IndexMap::with_capacity(meta.namespace_dependencies.len());
        for dep in &meta.namespace_dependencies {
            lookup.insert(dep.module_name.clone(), dep.assigned_name.clone());
        }
        Self { lookup }
    }

    /// Returns the assigned HMR namespace variable name for `module_name` if registered, or
    /// `specifier` otherwise.
    pub fn rewrite_namespace_import_identifier<'a>(
        &'a self,
        specifier: &'a str,
        module_name: &str,
    ) -> &'a str {
        self.lookup
            .get(module_name)
            .map_or(specifier, String::as_str)
    }

    /// Symbol rewriter hook (identity in HMR).
    #[inline]
    pub fn rewrite_symbol<'a>(&self, symbol: &'a str) -> &'a str {
        symbol
    }

    /// Specifier rewriter hook (identity in HMR).
    #[inline]
    pub fn rewrite_specifier<'a>(&self, specifier: &'a str) -> &'a str {
        specifier
    }

    /// Looks up the assigned namespace variable name for `module_name`.
    #[inline]
    pub fn assigned_namespace(&self, module_name: &str) -> Option<&str> {
        self.lookup.get(module_name).map(String::as_str)
    }
}

/// Compiled HMR update function declaration (`export default function <Class>_UpdateMetadata(...)`),
/// holding both the rewritten Output AST [`DeclareFunctionStmt`] and the TypeScript AST
/// `FunctionDeclaration` (`P<Node>`) carrying `export default` modifiers.
#[derive(Debug, Clone)]
pub struct HmrUpdateDeclaration {
    /// Name of the generated update function (`"<ClassName>_UpdateMetadata"`).
    pub function_name: String,
    /// Rewritten Output AST function declaration (with `ExternalExpr`s bound to `ɵhmrN` locals).
    pub statement: DeclareFunctionStmt,
    /// TypeScript `FunctionDeclaration` AST node (`Kind::FunctionDeclaration`) with `export` and
    /// `default` modifiers.
    pub ts_node: P<Node>,
    /// Emitted JavaScript/TypeScript source string (`export default function ...`).
    pub source_text: String,
}

impl HmrUpdateDeclaration {
    /// Prints `self.ts_node` via `tsrs_printer`.
    pub fn print_ts(&self) -> String {
        if let Some(sf) = get_source_file_of_node(self.ts_node) {
            let mut printer = new_printer(PrinterOptions::default(), PrintHandlers::default(), None);
            printer.emit_source_file(sf)
        } else {
            self.source_text.clone()
        }
    }
}

/// Generates the `export default function <Class>_UpdateMetadata(...)` declaration for a
/// component class during HMR.
///
/// Mirrors `getHmrUpdateDeclaration` in
/// `@angular/compiler-cli/src/ngtsc/hmr/src/update_declaration.ts`.
pub fn get_hmr_update_declaration(
    compilation_results: &[R3HmrDefinition],
    constant_statements: &[Statement],
    meta: &R3HmrMetadata,
    declaration: &ClassDeclaration,
) -> HmrUpdateDeclaration {
    let rewriter = HmrModuleImportRewriter::from_metadata(meta);
    let raw_callback =
        compile_hmr_update_callback(compilation_results, constant_statements, meta);
    let mut transformer = HmrOutputAstTransformer { rewriter: &rewriter };
    let Statement::DeclareFunction(rewritten_callback) =
        transformer.transform_stmt(Statement::DeclareFunction(raw_callback))
    else {
        unreachable!("DeclareFunctionStmt transforms to DeclareFunctionStmt");
    };

    let mut import_manager = crate::imports::ImportManager::default();
    let context_sf = get_source_file_of_node(declaration.node).unwrap_or_else(|| {
        let fallback_name = if declaration.source_file_path.is_empty() {
            format!("/{}.hmr.ts", meta.class_name)
        } else {
            declaration.source_file_path.clone()
        };
        parse_source_file(
            SourceFileParseOptions {
                file_name: fallback_name.clone(),
                path: Path::new(&fallback_name),
                ..Default::default()
            },
            "",
            ScriptKind::TS,
        )
    });
    let translated_fn = crate::translator::translate_statement(
        context_sf,
        &Statement::DeclareFunction(rewritten_callback.clone()),
        &mut import_manager,
        crate::translator::TranslatorOptions::default(),
    );
    let js_fn = crate::translator::print_node(translated_fn);
    let export_default_source = if let Some(rest) = js_fn.trim_start().strip_prefix("function ") {
        format!("export default function {rest}")
    } else {
        format!("export default {js_fn}")
    };

    let file_name = if declaration.source_file_path.is_empty() {
        format!("/{}.hmr.ts", meta.class_name)
    } else {
        declaration.source_file_path.clone()
    };

    let parse_opts = SourceFileParseOptions {
        file_name: file_name.clone(),
        path: Path::new(&file_name),
        ..Default::default()
    };
    let parsed_sf = parse_source_file(parse_opts, &export_default_source, ScriptKind::TS);
    let ts_node = parsed_sf
        .statements()
        .nodes()
        .iter()
        .copied()
        .find(|n| n.kind() == Kind::FunctionDeclaration)
        .unwrap_or_else(|| parsed_sf.as_node());

    let source_text = crate::transform::emit_ivy_js(parsed_sf, None, None);

    HmrUpdateDeclaration {
        function_name: rewritten_callback.name.clone(),
        statement: rewritten_callback,
        ts_node,
        source_text,
    }
}

struct HmrOutputAstTransformer<'a> {
    rewriter: &'a HmrModuleImportRewriter,
}

impl AstTransformer for HmrOutputAstTransformer<'_> {
    fn transform_external_expr(&mut self, expr: ExternalExpr) -> Expression {
        if let Some(module_name) = expr.value.module_name.as_deref()
            && let Some(ns_var) = self.rewriter.assigned_namespace(module_name)
        {
            let base = variable(ns_var);
            return match expr.value.name.as_deref() {
                Some(sym) => base.prop(self.rewriter.rewrite_symbol(sym)),
                None => base,
            };
        }
        Expression::External(expr)
    }

    fn transform_wrapped_node_expr(&mut self, expr: WrappedNodeExpr) -> Expression {
        if let Some(ts_node) = unwrap_ts_node_from_wrapped(&expr.node) {
            if ts_node.kind() == Kind::Identifier {
                return variable(ts_node.text());
            }
            if let Some(sf) = get_source_file_of_node(ts_node)
                && let (Some(pos), Some(end)) =
                    (ts_node.pos().source_offset(), ts_node.end().source_offset())
            {
                let slice = sf.text()[pos as usize..end as usize].trim();
                if !slice.is_empty() {
                    return variable(slice);
                }
            }
            let printed = crate::translator::print_node(ts_node);
            let trimmed = printed.trim();
            if !trimmed.is_empty() {
                return variable(trimmed);
            }
        }
        Expression::WrappedNode(expr)
    }
}
