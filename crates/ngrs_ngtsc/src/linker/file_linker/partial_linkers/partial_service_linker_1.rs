//! `PartialServiceLinkerVersion1` for `ɵɵngDeclareService()`.
//!
//! 1:1 port of
//! `@angular/compiler-cli/linker/src/file_linker/partial_linkers/partial_service_linker_1.ts`.

use ngrs_compiler::ConstantPool;
use ngrs_compiler::service_compiler::{R3ServiceMetadata, compile_service};
use tsrs_ast::Node;
use tsrs_core::P;

use super::super::super::ast::AstObject;
use super::super::super::fatal_linker_error::FatalLinkerError;
use super::partial_linker::{LinkedDefinition, PartialLinker};
use super::util::wrap_reference;

/// Processes `ɵɵngDeclareService()` call expressions.
///
/// Mirrors `PartialServiceLinkerVersion1` in `partial_service_linker_1.ts`.
#[derive(Debug, Clone, Copy, Default)]
pub struct PartialServiceLinkerVersion1;

impl PartialServiceLinkerVersion1 {
    pub const fn new() -> Self {
        Self
    }
}

impl PartialLinker<P<Node>> for PartialServiceLinkerVersion1 {
    fn link_partial_declaration(
        &self,
        _constant_pool: &mut ConstantPool,
        meta_obj: &AstObject<'_, P<Node>>,
        _version: &str,
    ) -> Result<LinkedDefinition, FatalLinkerError> {
        let meta = to_r3_service_meta(meta_obj)?;
        Ok(compile_service(&meta, false).into())
    }
}

/// Derives [`R3ServiceMetadata`] from a `ɵɵngDeclareService` AST object.
///
/// Mirrors `toR3ServiceMeta` in `partial_service_linker_1.ts`.
pub fn to_r3_service_meta(
    meta_obj: &AstObject<'_, P<Node>>,
) -> Result<R3ServiceMetadata, FatalLinkerError> {
    let type_expr = meta_obj.get_value("type")?;
    let type_name = type_expr.get_symbol_name().ok_or_else(|| {
        FatalLinkerError::with_node(
            type_expr.expression,
            "Unsupported type, its name could not be determined",
        )
    })?;

    let auto_provided = if meta_obj.has("autoProvided") {
        Some(meta_obj.get_boolean("autoProvided")?)
    } else {
        None
    };

    let factory = if meta_obj.has("factory") {
        Some(meta_obj.get_opaque("factory")?)
    } else {
        None
    };

    Ok(R3ServiceMetadata {
        name: type_name,
        r#type: wrap_reference(type_expr.get_opaque()),
        type_argument_count: 0,
        auto_provided,
        factory,
    })
}
