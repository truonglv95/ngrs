//! Alias re-export statement transformer (`alias_transform`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/transform/src/alias.ts`.

use indexmap::IndexMap;
use tsrs_ast::{NodeFactory, SourceFile, TokenFlags};
use tsrs_core::P;
use tsrs_printer::EmitContext;

/// Appends `export { <symbol_name> as <alias_name> } from "<module_name>";` declarations recorded
/// in `export_statements` (`file_name -> (alias_name -> (module_name, symbol_name))`) to `file`.
///
/// Mirrors `aliasTransformFactory` in `@angular/compiler-cli/src/ngtsc/transform/src/alias.ts`.
pub fn alias_transform(
    file: P<SourceFile>,
    export_statements: &IndexMap<String, IndexMap<String, (String, String)>>,
    emit_context: Option<P<EmitContext>>,
) -> P<SourceFile> {
    let Some(file_exports) = export_statements.get(file.file_name()) else {
        return file;
    };
    if file_exports.is_empty() {
        return file;
    }

    let factory = match emit_context {
        Some(ctx) => ctx.factory.as_node_factory().clone(),
        None => NodeFactory::default(),
    };

    let mut statements = file.statements().nodes().to_vec();
    for (alias_name, (module_name, symbol_name)) in file_exports {
        let property_name = (symbol_name != alias_name)
            .then(|| factory.new_identifier(factory.alloc_text(symbol_name)));
        let alias_ident = factory.new_identifier(factory.alloc_text(alias_name));
        let spec = factory.new_export_specifier(false, property_name, alias_ident);
        let named_exports = factory.new_named_exports(factory.new_node_list(vec![spec]));
        let module_specifier =
            factory.new_string_literal(factory.alloc_text(module_name), TokenFlags::None);
        let stmt = factory.new_export_declaration(
            None,
            false,
            Some(named_exports),
            Some(module_specifier),
            None,
        );
        statements.push(stmt);
    }

    factory
        .update_source_file(
            file.as_node(),
            factory.new_node_list(statements),
            file.end_of_file_token,
        )
        .as_source_file_p()
}
