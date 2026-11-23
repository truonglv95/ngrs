//! Port of `@angular/compiler/src/render3/r3_class_debug_info_compiler.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/r3_class_debug_info_compiler.ts`

use crate::output::map_util::map_literal;
use crate::output::output_ast::{
    ArrowFunctionExpr, DYNAMIC_TYPE, Expression, import_expr, literal,
};
use crate::render3::r3_identifiers::Identifiers;
use crate::render3::util::dev_only_guarded_expression;

/// Info needed for runtime errors related to a class, such as the source location in which the
/// class is defined.
#[derive(Debug, Clone, PartialEq)]
pub struct R3ClassDebugInfo {
    /// The class identifier expression.
    pub r#type: Expression,

    /// A string literal containing the original class name as it appears in its definition.
    pub class_name: Expression,

    /// A string literal containing the relative path of the file in which the class is defined, or
    /// `None` if the relative project path could not be computed.
    pub file_path: Option<Expression>,

    /// A number literal containing the line number in which this class is defined.
    pub line_number: Expression,

    /// Whether to check in dev mode if this component is rendered without its `NgModule` loaded.
    pub forbid_orphan_rendering: bool,
}

/// Generates an `ngDevMode`-guarded IIFE call to `ɵsetClassDebugInfo` with debug info about the
/// class.
pub fn compile_class_debug_info(debug_info: &R3ClassDebugInfo) -> Expression {
    let mut debug_info_entries: Vec<(&str, Expression)> =
        vec![("className", debug_info.class_name.clone())];

    // Include filePath and lineNumber only if the relative file path was calculated.
    if let Some(file_path) = &debug_info.file_path {
        debug_info_entries.push(("filePath", file_path.clone()));
        debug_info_entries.push(("lineNumber", debug_info.line_number.clone()));
    }

    // Include forbidOrphanRendering only when set to true to reduce generated code size.
    if debug_info.forbid_orphan_rendering {
        debug_info_entries.push(("forbidOrphanRendering", literal(true)));
    }

    let fn_call = import_expr(Identifiers::set_class_debug_info()).call_fn(vec![
        debug_info.r#type.clone(),
        map_literal(debug_info_entries, false),
    ]);
    let iife = Expression::ArrowFunction(ArrowFunctionExpr::new(
        Vec::new(),
        vec![dev_only_guarded_expression(fn_call).to_stmt()],
        Some(DYNAMIC_TYPE),
        None,
    ));
    iife.call_fn(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::JsEmitter;
    use crate::output::output_ast::variable;

    #[test]
    fn compiles_debug_info_with_file_path_and_orphan_check() {
        let info = R3ClassDebugInfo {
            r#type: variable("MyComp"),
            class_name: literal("MyComp"),
            file_path: Some(literal("src/app/my.component.ts")),
            line_number: literal(14),
            forbid_orphan_rendering: true,
        };
        let expr = compile_class_debug_info(&info);
        let js = JsEmitter::new().emit_statements(&[expr.to_stmt()]);
        assert_eq!(
            js,
            "import * as i0 from '@angular/core';\n(() => {\n  (((typeof ngDevMode === 'undefined') || ngDevMode) && i0.ɵsetClassDebugInfo(MyComp,{className: 'MyComp', filePath: 'src/app/my.component.ts', lineNumber: 14, forbidOrphanRendering: true}));\n})();"
        );
    }

    #[test]
    fn omits_file_path_line_number_and_orphan_flag_when_unset() {
        let info = R3ClassDebugInfo {
            r#type: variable("MyComp"),
            class_name: literal("MyComp"),
            file_path: None,
            line_number: literal(99),
            forbid_orphan_rendering: false,
        };
        let expr = compile_class_debug_info(&info);
        let js = JsEmitter::new().emit_statements(&[expr.to_stmt()]);
        assert_eq!(
            js,
            "import * as i0 from '@angular/core';\n(() => {\n  (((typeof ngDevMode === 'undefined') || ngDevMode) && i0.ɵsetClassDebugInfo(MyComp,{className: 'MyComp'}));\n})();"
        );
    }
}
