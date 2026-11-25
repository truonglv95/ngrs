//! `PartialClassMetadataAsyncLinkerVersion1` for `ɵɵngDeclareClassMetadataAsync()`.
//!
//! 1:1 port of
//! `@angular/compiler-cli/linker/src/file_linker/partial_linkers/partial_class_metadata_async_linker_1.ts`.

use ngrs_compiler::ConstantPool;
use ngrs_compiler::render3::r3_class_metadata_compiler::{
    R3ClassMetadata, R3CtorParameters, compile_opaque_async_class_metadata,
};
use tsrs_ast::Node;
use tsrs_core::P;

use super::super::super::ast::AstObject;
use super::super::super::fatal_linker_error::FatalLinkerError;
use super::partial_linker::{LinkedDefinition, PartialLinker};

/// Processes `ɵɵngDeclareClassMetadataAsync()` call expressions.
///
/// Mirrors `PartialClassMetadataAsyncLinkerVersion1` in `partial_class_metadata_async_linker_1.ts`.
#[derive(Debug, Clone, Copy, Default)]
pub struct PartialClassMetadataAsyncLinkerVersion1;

impl PartialClassMetadataAsyncLinkerVersion1 {
    pub const fn new() -> Self {
        Self
    }
}

impl PartialLinker<P<Node>> for PartialClassMetadataAsyncLinkerVersion1 {
    fn link_partial_declaration(
        &self,
        _constant_pool: &mut ConstantPool,
        meta_obj: &AstObject<'_, P<Node>>,
        _version: &str,
    ) -> Result<LinkedDefinition, FatalLinkerError> {
        let resolve_metadata_key = "resolveMetadata";
        let resolve_metadata = meta_obj.get_value(resolve_metadata_key)?;

        if !resolve_metadata.is_function() {
            return Err(FatalLinkerError::with_node(
                resolve_metadata.expression,
                format!("Unsupported `{resolve_metadata_key}` value. Expected a function."),
            ));
        }

        let dependency_resolver_function = meta_obj.get_opaque("resolveDeferredDeps")?;
        let params = resolve_metadata.get_function_parameters()?;
        let mut deferred_symbol_names = Vec::with_capacity(params.len());
        for param in params {
            let sym_name = param.get_symbol_name().ok_or_else(|| {
                FatalLinkerError::with_node(
                    param.expression,
                    "Unsupported syntax, expected an identifier.",
                )
            })?;
            deferred_symbol_names.push(sym_name);
        }

        let return_value = resolve_metadata.get_function_return_value()?.get_object()?;
        let ctor_val = return_value.get_value("ctorParameters")?;
        let prop_val = return_value.get_value("propDecorators")?;

        let metadata = R3ClassMetadata {
            r#type: meta_obj.get_opaque("type")?,
            decorators: return_value.get_opaque("decorators")?,
            ctor_parameters: (!ctor_val.is_null())
                .then(|| R3CtorParameters::Expr(ctor_val.get_opaque())),
            prop_decorators: (!prop_val.is_null()).then(|| prop_val.get_opaque()),
        };

        Ok(LinkedDefinition::from_expression(
            compile_opaque_async_class_metadata(
                &metadata,
                dependency_resolver_function,
                &deferred_symbol_names,
            ),
        ))
    }
}
