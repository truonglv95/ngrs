//! `PartialFactoryLinkerVersion1` for `ɵɵngDeclareFactory()`.
//!
//! 1:1 port of
//! `@angular/compiler-cli/linker/src/file_linker/partial_linkers/partial_factory_linker_1.ts`.

use ngrs_compiler::ConstantPool;
use ngrs_compiler::render3::r3_factory::{
    FactoryTarget, R3ConstructorFactoryMetadata, R3FactoryDeps, R3FactoryMetadata,
    compile_factory_function,
};
use tsrs_ast::Node;
use tsrs_core::P;

use super::super::super::ast::AstObject;
use super::super::super::fatal_linker_error::FatalLinkerError;
use super::partial_linker::{LinkedDefinition, PartialLinker};
use super::util::{get_dependency, parse_enum, wrap_reference};

/// Processes `ɵɵngDeclareFactory()` call expressions.
///
/// Mirrors `PartialFactoryLinkerVersion1` in `partial_factory_linker_1.ts`.
#[derive(Debug, Clone, Copy, Default)]
pub struct PartialFactoryLinkerVersion1;

impl PartialFactoryLinkerVersion1 {
    pub const fn new() -> Self {
        Self
    }
}

impl PartialLinker<P<Node>> for PartialFactoryLinkerVersion1 {
    fn link_partial_declaration(
        &self,
        _constant_pool: &mut ConstantPool,
        meta_obj: &AstObject<'_, P<Node>>,
        _version: &str,
    ) -> Result<LinkedDefinition, FatalLinkerError> {
        let meta = to_r3_factory_meta(meta_obj)?;
        Ok(compile_factory_function(&meta).into())
    }
}

/// Derives [`R3FactoryMetadata`] from a `ɵɵngDeclareFactory` AST object.
///
/// Mirrors `toR3FactoryMeta` in `partial_factory_linker_1.ts`.
pub fn to_r3_factory_meta(
    meta_obj: &AstObject<'_, P<Node>>,
) -> Result<R3FactoryMetadata, FatalLinkerError> {
    let type_expr = meta_obj.get_value("type")?;
    let type_name = type_expr.get_symbol_name().ok_or_else(|| {
        FatalLinkerError::with_node(
            type_expr.expression,
            "Unsupported type, its name could not be determined",
        )
    })?;

    let target: FactoryTarget = parse_enum(&meta_obj.get_value("target")?)?;
    let deps = get_dependencies(meta_obj, "deps")?;

    Ok(R3FactoryMetadata::Constructor(R3ConstructorFactoryMetadata {
        name: type_name,
        r#type: wrap_reference(type_expr.get_opaque()),
        type_argument_count: 0,
        target,
        deps,
    }))
}

fn get_dependencies(
    meta_obj: &AstObject<'_, P<Node>>,
    prop_name: &str,
) -> Result<R3FactoryDeps, FatalLinkerError> {
    if !meta_obj.has(prop_name) {
        return Ok(R3FactoryDeps::None);
    }
    let deps = meta_obj.get_value(prop_name)?;
    if deps.is_array() {
        let parsed = deps
            .get_array()?
            .into_iter()
            .map(|dep| get_dependency(&dep.get_object()?))
            .collect::<Result<Vec<_>, _>>()?;
        return Ok(R3FactoryDeps::Valid(parsed));
    }
    if deps.is_string() {
        return Ok(R3FactoryDeps::Invalid);
    }
    Ok(R3FactoryDeps::None)
}
