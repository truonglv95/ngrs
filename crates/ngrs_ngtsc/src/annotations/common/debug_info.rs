//! Extraction of dev-mode class debug info (`ɵsetClassDebugInfo` / `extract_class_debug_info`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/common/src/debug_info.ts`.

use ngrs_compiler::output::output_ast::{Expression, WrappedNodeExpr, literal};
pub use ngrs_compiler::render3::{R3ClassDebugInfo, compile_class_debug_info};
use tsrs_core::position_to_line_and_byte_offset;

use crate::reflection::{DeclarationNode, ReflectionHost};
use crate::util::path::get_project_relative_path;
use crate::util::typescript::{get_source_file, node_start};

/// Extracts [`R3ClassDebugInfo`] (`type`, `className`, project-relative `filePath`, 1-based
/// `lineNumber`, and `forbidOrphanRendering`) for `clazz`, or `None` if `clazz` is not a class.
///
/// Mirrors `extractClassDebugInfo` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/debug_info.ts`.
pub fn extract_class_debug_info<F>(
    clazz: DeclarationNode,
    reflection: &dyn ReflectionHost,
    root_dirs: &[String],
    get_canonical_file_name: F,
    forbid_orphan_rendering: bool,
) -> Option<R3ClassDebugInfo>
where
    F: Fn(&str) -> String,
{
    let cls_decl = reflection.as_class_declaration(clazz)?;
    let src_file = get_source_file(cls_decl.node)?;
    let rel_path =
        get_project_relative_path(src_file.file_name(), root_dirs, get_canonical_file_name);

    // Match Angular's `srcFile.getLineAndCharacterOfPosition(clazz.name.pos).line + 1`:
    // `clazz.name_node.pos()` is the raw token start (including leading trivia on `name`, which on
    // `class Foo` immediately follows `class`); fall back to `node_start` if synthetic.
    let raw_pos = cls_decl
        .name_node
        .pos()
        .source_offset()
        .or_else(|| node_start(cls_decl.name_node, Some(src_file)))
        .unwrap_or(0);
    let clamped = raw_pos.min(src_file.text().len() as u32);
    let (line_zero_based, _) = position_to_line_and_byte_offset(clamped, src_file.ecma_line_map());
    let line_one_based = (line_zero_based + 1) as i64;

    Some(R3ClassDebugInfo {
        r#type: Expression::WrappedNode(WrappedNodeExpr::new(cls_decl.name_node)),
        class_name: literal(cls_decl.name.clone()),
        file_path: rel_path.map(literal),
        line_number: literal(line_one_based),
        forbid_orphan_rendering,
    })
}
