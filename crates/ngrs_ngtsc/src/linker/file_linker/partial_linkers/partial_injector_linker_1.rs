//! `PartialInjectorLinkerVersion1` for `ɵɵngDeclareInjector()`.
//!
//! 1:1 port of
//! `@angular/compiler-cli/linker/src/file_linker/partial_linkers/partial_injector_linker_1.ts`.

use ngrs_compiler::ConstantPool;
use ngrs_compiler::render3::r3_injector_compiler::{R3InjectorMetadata, compile_injector};
use tsrs_ast::Node;
use tsrs_core::P;

use super::super::super::ast::AstObject;
use super::super::super::fatal_linker_error::FatalLinkerError;
use super::partial_linker::{LinkedDefinition, PartialLinker};
use super::util::wrap_reference;

/// Processes `ɵɵngDeclareInjector()` call expressions.
///
/// Mirrors `PartialInjectorLinkerVersion1` in `partial_injector_linker_1.ts`.
#[derive(Debug, Clone, Copy, Default)]
pub struct PartialInjectorLinkerVersion1;

impl PartialInjectorLinkerVersion1 {
    pub const fn new() -> Self {
        Self
    }
}

impl PartialLinker<P<Node>> for PartialInjectorLinkerVersion1 {
    fn link_partial_declaration(
        &self,
        _constant_pool: &mut ConstantPool,
        meta_obj: &AstObject<'_, P<Node>>,
        _version: &str,
    ) -> Result<LinkedDefinition, FatalLinkerError> {
        let meta = to_r3_injector_meta(meta_obj)?;
        Ok(compile_injector(&meta).into())
    }
}

/// Derives [`R3InjectorMetadata`] from a `ɵɵngDeclareInjector` AST object.
///
/// Mirrors `toR3InjectorMeta` in `partial_injector_linker_1.ts`.
pub fn to_r3_injector_meta(
    meta_obj: &AstObject<'_, P<Node>>,
) -> Result<R3InjectorMetadata, FatalLinkerError> {
    let type_expr = meta_obj.get_value("type")?;
    let type_name = type_expr.get_symbol_name().ok_or_else(|| {
        FatalLinkerError::with_node(
            type_expr.expression,
            "Unsupported type, its name could not be determined",
        )
    })?;

    let providers = if meta_obj.has("providers") {
        Some(meta_obj.get_opaque("providers")?)
    } else {
        None
    };

    let imports = if meta_obj.has("imports") {
        meta_obj
            .get_array("imports")?
            .into_iter()
            .map(|i| i.get_opaque())
            .collect()
    } else {
        Vec::new()
    };

    Ok(R3InjectorMetadata {
        name: type_name,
        r#type: wrap_reference(type_expr.get_opaque()),
        providers,
        imports,
    })
}
