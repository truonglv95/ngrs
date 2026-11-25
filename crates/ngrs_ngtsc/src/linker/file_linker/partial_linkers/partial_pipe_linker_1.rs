//! `PartialPipeLinkerVersion1` for `ɵɵngDeclarePipe()`.
//!
//! 1:1 port of
//! `@angular/compiler-cli/linker/src/file_linker/partial_linkers/partial_pipe_linker_1.ts`.

use ngrs_compiler::ConstantPool;
use ngrs_compiler::render3::r3_pipe_compiler::{R3PipeMetadata, compile_pipe_from_metadata};
use tsrs_ast::Node;
use tsrs_core::P;

use super::super::super::ast::AstObject;
use super::super::super::fatal_linker_error::FatalLinkerError;
use super::partial_linker::{LinkedDefinition, PartialLinker};
use super::util::{get_default_standalone_value, wrap_reference};

/// Processes `ɵɵngDeclarePipe()` call expressions.
///
/// Mirrors `PartialPipeLinkerVersion1` in `partial_pipe_linker_1.ts`.
#[derive(Debug, Clone, Copy, Default)]
pub struct PartialPipeLinkerVersion1;

impl PartialPipeLinkerVersion1 {
    pub const fn new() -> Self {
        Self
    }
}

impl PartialLinker<P<Node>> for PartialPipeLinkerVersion1 {
    fn link_partial_declaration(
        &self,
        _constant_pool: &mut ConstantPool,
        meta_obj: &AstObject<'_, P<Node>>,
        version: &str,
    ) -> Result<LinkedDefinition, FatalLinkerError> {
        let meta = to_r3_pipe_meta(meta_obj, version)?;
        Ok(compile_pipe_from_metadata(&meta).into())
    }
}

/// Derives [`R3PipeMetadata`] from a `ɵɵngDeclarePipe` AST object.
///
/// Mirrors `toR3PipeMeta` in `partial_pipe_linker_1.ts`.
pub fn to_r3_pipe_meta(
    meta_obj: &AstObject<'_, P<Node>>,
    version: &str,
) -> Result<R3PipeMetadata, FatalLinkerError> {
    let type_expr = meta_obj.get_value("type")?;
    let type_name = type_expr.get_symbol_name().ok_or_else(|| {
        FatalLinkerError::with_node(
            type_expr.expression,
            "Unsupported type, its name could not be determined",
        )
    })?;

    let pure = if meta_obj.has("pure") {
        meta_obj.get_boolean("pure")?
    } else {
        true
    };

    let is_standalone = if meta_obj.has("isStandalone") {
        meta_obj.get_boolean("isStandalone")?
    } else {
        get_default_standalone_value(version)
    };

    Ok(R3PipeMetadata {
        name: type_name,
        r#type: wrap_reference(type_expr.get_opaque()),
        type_argument_count: 0,
        deps: None,
        pipe_name: Some(meta_obj.get_string("name")?),
        pure,
        is_standalone,
    })
}
