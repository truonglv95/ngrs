//! Exported symbol lookup helper for module source files.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/imports/src/find_export.ts`.

use tsrs_ast::{Node, SourceFile};
use tsrs_core::P;

use crate::reflection::ReflectionHost;
use crate::util::typescript::{identifier_of_node, is_named_declaration};

/// Finds the name, if any, by which `target` is exported from `file`, preferring a non-aliased
/// export whose name matches `target`'s declared name when multiple exports exist.
///
/// Mirrors `findExportedNameOfNode` in `@angular/compiler-cli/src/ngtsc/imports/src/find_export.ts`.
pub fn find_exported_name_of_node(
    target: P<Node>,
    file: P<SourceFile>,
    reflector: &(impl ReflectionHost + ?Sized),
) -> Option<String> {
    let exports = reflector.get_exports_of_module(file.as_node())?;

    let declared_name = if is_named_declaration(target) {
        identifier_of_node(target).map(|id| id.text())
    } else {
        None
    };

    let mut found_export_name: Option<String> = None;
    for (export_name, declaration) in exports {
        if declaration.node != target {
            continue;
        }

        if Some(export_name.as_str()) == declared_name {
            // A non-alias export exists which is always preferred.
            return Some(export_name);
        }

        found_export_name = Some(export_name);
    }

    found_export_name
}
