//! `PartialClassMetadataLinkerVersion1` for `ɵɵngDeclareClassMetadata()`.
//!
//! 1:1 port of
//! `@angular/compiler-cli/linker/src/file_linker/partial_linkers/partial_class_metadata_linker_1.ts`.

use ngrs_compiler::ConstantPool;
use ngrs_compiler::render3::r3_class_metadata_compiler::{
    R3ClassMetadata, R3CtorParameters, compile_class_metadata,
};
use tsrs_ast::Node;
use tsrs_core::P;

use super::super::super::ast::AstObject;
use super::super::super::fatal_linker_error::FatalLinkerError;
use super::partial_linker::{LinkedDefinition, PartialLinker};

/// Processes `ɵɵngDeclareClassMetadata()` call expressions.
///
/// Mirrors `PartialClassMetadataLinkerVersion1` in `partial_class_metadata_linker_1.ts`.
#[derive(Debug, Clone, Copy, Default)]
pub struct PartialClassMetadataLinkerVersion1;

impl PartialClassMetadataLinkerVersion1 {
    pub const fn new() -> Self {
        Self
    }
}

impl PartialLinker<P<Node>> for PartialClassMetadataLinkerVersion1 {
    fn link_partial_declaration(
        &self,
        _constant_pool: &mut ConstantPool,
        meta_obj: &AstObject<'_, P<Node>>,
        _version: &str,
    ) -> Result<LinkedDefinition, FatalLinkerError> {
        let meta = to_r3_class_metadata(meta_obj)?;
        Ok(LinkedDefinition::from_expression(compile_class_metadata(
            &meta,
        )))
    }
}

/// Derives [`R3ClassMetadata`] from a `ɵɵngDeclareClassMetadata` AST object.
///
/// Mirrors `toR3ClassMetadata` in `partial_class_metadata_linker_1.ts`.
pub fn to_r3_class_metadata(
    meta_obj: &AstObject<'_, P<Node>>,
) -> Result<R3ClassMetadata, FatalLinkerError> {
    let ctor_parameters = if meta_obj.has("ctorParameters") {
        let val = meta_obj.get_value("ctorParameters")?;
        if val.is_null() {
            None
        } else {
            Some(R3CtorParameters::Expr(val.get_opaque()))
        }
    } else {
        None
    };
    let prop_decorators = if meta_obj.has("propDecorators") {
        let val = meta_obj.get_value("propDecorators")?;
        if val.is_null() {
            None
        } else {
            Some(val.get_opaque())
        }
    } else {
        None
    };

    Ok(R3ClassMetadata {
        r#type: meta_obj.get_opaque("type")?,
        decorators: meta_obj.get_opaque("decorators")?,
        ctor_parameters,
        prop_decorators,
    })
}
