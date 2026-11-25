//! `PartialNgModuleLinkerVersion1` for `ɵɵngDeclareNgModule()`.
//!
//! 1:1 port of
//! `@angular/compiler-cli/linker/src/file_linker/partial_linkers/partial_ng_module_linker_1.ts`.

use ngrs_compiler::ConstantPool;
use ngrs_compiler::render3::r3_module_compiler::{
    R3NgModuleMetadata, R3NgModuleMetadataCommon, R3NgModuleMetadataGlobal, R3SelectorScopeMode,
    compile_ng_module,
};
use ngrs_compiler::render3::util::R3Reference;
use tsrs_ast::Node;
use tsrs_core::P;

use super::super::super::ast::{AstObject, AstValue};
use super::super::super::fatal_linker_error::FatalLinkerError;
use super::partial_linker::{LinkedDefinition, PartialLinker};
use super::util::wrap_reference;

/// Processes `ɵɵngDeclareNgModule()` call expressions.
///
/// Mirrors `PartialNgModuleLinkerVersion1` in `partial_ng_module_linker_1.ts`.
#[derive(Debug, Clone, Copy, Default)]
pub struct PartialNgModuleLinkerVersion1 {
    emit_inline: bool,
}

impl PartialNgModuleLinkerVersion1 {
    pub const fn new(emit_inline: bool) -> Self {
        Self { emit_inline }
    }
}

impl PartialLinker<P<Node>> for PartialNgModuleLinkerVersion1 {
    fn link_partial_declaration(
        &self,
        _constant_pool: &mut ConstantPool,
        meta_obj: &AstObject<'_, P<Node>>,
        _version: &str,
    ) -> Result<LinkedDefinition, FatalLinkerError> {
        let meta = to_r3_ng_module_meta(meta_obj, self.emit_inline)?;
        Ok(compile_ng_module(&meta).into())
    }
}

/// Derives [`R3NgModuleMetadata`] from a `ɵɵngDeclareNgModule` AST object.
///
/// Mirrors `toR3NgModuleMeta` in `partial_ng_module_linker_1.ts`.
pub fn to_r3_ng_module_meta(
    meta_obj: &AstObject<'_, P<Node>>,
    support_jit: bool,
) -> Result<R3NgModuleMetadata, FatalLinkerError> {
    let wrapped_type = meta_obj.get_opaque("type")?;
    let id = if meta_obj.has("id") {
        Some(meta_obj.get_opaque("id")?)
    } else {
        None
    };

    let mut contains_forward_decls = false;

    let bootstrap = if meta_obj.has("bootstrap") {
        extract_module_ref_list(&meta_obj.get_value("bootstrap")?, &mut contains_forward_decls)?
    } else {
        Vec::new()
    };

    let declarations = if meta_obj.has("declarations") {
        extract_module_ref_list(
            &meta_obj.get_value("declarations")?,
            &mut contains_forward_decls,
        )?
    } else {
        Vec::new()
    };

    let imports = if meta_obj.has("imports") {
        extract_module_ref_list(&meta_obj.get_value("imports")?, &mut contains_forward_decls)?
    } else {
        Vec::new()
    };

    let exports = if meta_obj.has("exports") {
        extract_module_ref_list(&meta_obj.get_value("exports")?, &mut contains_forward_decls)?
    } else {
        Vec::new()
    };

    let schemas = if meta_obj.has("schemas") {
        Some(wrap_references(&meta_obj.get_value("schemas")?)?)
    } else {
        Some(Vec::new())
    };

    Ok(R3NgModuleMetadata::Global(R3NgModuleMetadataGlobal {
        common: R3NgModuleMetadataCommon {
            r#type: wrap_reference(wrapped_type),
            selector_scope_mode: if support_jit {
                R3SelectorScopeMode::Inline
            } else {
                R3SelectorScopeMode::Omit
            },
            schemas,
            id,
        },
        bootstrap,
        declarations,
        public_declaration_types: None,
        include_import_types: true,
        imports,
        exports,
        contains_forward_decls,
    }))
}

fn extract_module_ref_list(
    field: &AstValue<'_, P<Node>>,
    contains_forward_decls: &mut bool,
) -> Result<Vec<R3Reference>, FatalLinkerError> {
    if field.is_function() {
        *contains_forward_decls = true;
        let unwrapped = field.get_function_return_value()?;
        wrap_references(&unwrapped)
    } else {
        wrap_references(field)
    }
}

fn wrap_references(values: &AstValue<'_, P<Node>>) -> Result<Vec<R3Reference>, FatalLinkerError> {
    Ok(values
        .get_array()?
        .into_iter()
        .map(|i| wrap_reference(i.get_opaque()))
        .collect())
}
