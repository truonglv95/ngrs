//! Extraction of `@angular/*` imported symbols from a `SourceFile`.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/docs/src/import_extractor.ts`.

use indexmap::IndexMap;
use tsrs_ast::{Node, SourceFile, is_import_declaration, is_named_imports, is_string_literal};
use tsrs_core::P;

use super::filters::node_text;

/// Extracts all named symbols imported from `@angular/*` packages in `source_file`.
///
/// Returns an ordered map `SymbolName => ModuleSpecifier` (e.g., `"ApplicationRef" => "@angular/core"`).
pub fn get_imported_symbols(source_file: P<SourceFile>) -> IndexMap<String, String> {
    let mut import_specifiers = IndexMap::new();
    visit_node(source_file.as_node(), &mut import_specifiers);
    import_specifiers
}

fn visit_node(node: P<Node>, import_specifiers: &mut IndexMap<String, String>) {
    if is_import_declaration(node) {
        let import_decl = node.as_import_declaration();
        let spec_node = import_decl.module_specifier();
        let module_specifier = if is_string_literal(spec_node) {
            spec_node.text().to_owned()
        } else {
            node_text(spec_node).replace(['\'', '"'], "")
        };

        if module_specifier.starts_with("@angular/")
            && let Some(clause) = import_decl.import_clause()
            && let Some(named_bindings) = clause.as_import_clause().named_bindings()
            && is_named_imports(named_bindings)
        {
            for &elem in named_bindings.as_named_imports().elements.nodes() {
                let spec = elem.as_import_specifier();
                let import_name = spec.name().text();
                let exported_name = spec
                    .property_name()
                    .map_or(import_name, |prop| prop.text());
                import_specifiers.insert(exported_name.to_owned(), module_specifier.clone());
            }
        }
    }

    node.for_each_child(&mut |child| {
        visit_node(child, import_specifiers);
        false
    });
}
