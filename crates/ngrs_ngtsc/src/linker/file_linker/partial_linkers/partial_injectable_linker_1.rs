//! `PartialInjectableLinkerVersion1` for `ɵɵngDeclareInjectable()`.
//!
//! 1:1 port of
//! `@angular/compiler-cli/linker/src/file_linker/partial_linkers/partial_injectable_linker_1.ts`.

use ngrs_compiler::ConstantPool;
use ngrs_compiler::injectable_compiler_2::{R3InjectableMetadata, compile_injectable};
use ngrs_compiler::output::output_ast::NULL_EXPR;
use ngrs_compiler::render3::util::{
    ForwardRefHandling, create_may_be_forward_ref_expression,
};
use tsrs_ast::Node;
use tsrs_core::P;

use super::super::super::ast::AstObject;
use super::super::super::fatal_linker_error::FatalLinkerError;
use super::partial_linker::{LinkedDefinition, PartialLinker};
use super::util::{extract_forward_ref, get_dependency, wrap_reference};

/// Processes `ɵɵngDeclareInjectable()` call expressions.
///
/// Mirrors `PartialInjectableLinkerVersion1` in `partial_injectable_linker_1.ts`.
#[derive(Debug, Clone, Copy, Default)]
pub struct PartialInjectableLinkerVersion1;

impl PartialInjectableLinkerVersion1 {
    pub const fn new() -> Self {
        Self
    }
}

impl PartialLinker<P<Node>> for PartialInjectableLinkerVersion1 {
    fn link_partial_declaration(
        &self,
        _constant_pool: &mut ConstantPool,
        meta_obj: &AstObject<'_, P<Node>>,
        _version: &str,
    ) -> Result<LinkedDefinition, FatalLinkerError> {
        let meta = to_r3_injectable_meta(meta_obj)?;
        Ok(compile_injectable(&meta, false).into())
    }
}

/// Derives [`R3InjectableMetadata`] from a `ɵɵngDeclareInjectable` AST object.
///
/// Mirrors `toR3InjectableMeta` in `partial_injectable_linker_1.ts`.
pub fn to_r3_injectable_meta(
    meta_obj: &AstObject<'_, P<Node>>,
) -> Result<R3InjectableMetadata, FatalLinkerError> {
    let type_expr = meta_obj.get_value("type")?;
    let type_name = type_expr.get_symbol_name().ok_or_else(|| {
        FatalLinkerError::with_node(
            type_expr.expression,
            "Unsupported type, its name could not be determined",
        )
    })?;

    let provided_in = if meta_obj.has("providedIn") {
        let val = meta_obj.get_value("providedIn")?;
        if val.is_null() {
            create_may_be_forward_ref_expression(NULL_EXPR, ForwardRefHandling::None)
        } else {
            extract_forward_ref(&val)?
        }
    } else {
        create_may_be_forward_ref_expression(NULL_EXPR, ForwardRefHandling::None)
    };

    let use_class = if meta_obj.has("useClass") {
        Some(extract_forward_ref(&meta_obj.get_value("useClass")?)?)
    } else {
        None
    };

    let use_factory = if meta_obj.has("useFactory") {
        Some(meta_obj.get_opaque("useFactory")?)
    } else {
        None
    };

    let use_existing = if meta_obj.has("useExisting") {
        Some(extract_forward_ref(&meta_obj.get_value("useExisting")?)?)
    } else {
        None
    };

    let use_value = if meta_obj.has("useValue") {
        Some(extract_forward_ref(&meta_obj.get_value("useValue")?)?)
    } else {
        None
    };

    let deps = if meta_obj.has("deps") {
        Some(
            meta_obj
                .get_array("deps")?
                .into_iter()
                .map(|dep| get_dependency(&dep.get_object()?))
                .collect::<Result<Vec<_>, _>>()?,
        )
    } else {
        None
    };

    Ok(R3InjectableMetadata {
        name: type_name,
        r#type: wrap_reference(type_expr.get_opaque()),
        type_argument_count: 0,
        provided_in,
        use_class,
        use_factory,
        use_existing,
        use_value,
        deps,
    })
}
