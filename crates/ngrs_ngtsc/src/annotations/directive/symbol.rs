//! Semantic graph symbol for Angular `@Directive` declarations (`DirectiveSymbol`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/directive/src/symbol.ts`.

use ngrs_compiler::property_mapping::{ClassPropertyMapping, InputOrOutput};

pub use crate::incremental::semantic_graph::{DirectiveSymbol, DirectiveSymbolData};
use crate::incremental::semantic_graph::extract_semantic_type_parameters;
use crate::metadata::{DirectiveTypeCheckMeta, InputMapping};
use crate::reflection::ClassDeclaration;

/// Creates a [`DirectiveSymbol`] for `decl`, extracting generic [`SemanticTypeParameter`]s from
/// `decl.node`.
///
/// Mirrors `DirectiveDecoratorHandler.symbol` in
/// `@angular/compiler-cli/src/ngtsc/annotations/directive/src/handler.ts`.
pub fn create_directive_symbol(
    decl: ClassDeclaration,
    selector: Option<String>,
    inputs: ClassPropertyMapping<InputMapping>,
    outputs: ClassPropertyMapping<InputOrOutput>,
    export_as: Option<Vec<String>>,
    type_check_meta: DirectiveTypeCheckMeta,
) -> DirectiveSymbol {
    let type_parameters = extract_semantic_type_parameters(decl.node);
    DirectiveSymbol::new(
        decl,
        selector,
        inputs,
        outputs,
        export_as,
        type_check_meta,
        type_parameters,
    )
}
