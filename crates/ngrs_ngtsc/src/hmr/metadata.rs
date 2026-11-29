//! Extracts [`R3HmrMetadata`] for Angular component classes.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/hmr/src/metadata.ts`.

use ngrs_compiler::output::output_ast::{Expression, Statement, WrappedNodeExpr, variable};
use ngrs_compiler::render3::r3_hmr_compiler::R3HmrMetadata;
use ngrs_compiler::render3::r3_hmr_dependencies::HmrFactoryOutput;
use ngrs_compiler::render3::util::R3CompiledExpression;
use ngrs_compiler::render3::view::api::R3ComponentDeferMetadata;
use tsrs_ast::{get_source_file_of_node, is_identifier};

use super::extract_dependencies::extract_hmr_dependencies;
use crate::partial_evaluator::PartialEvaluator;
use crate::reflection::{ClassDeclaration, DeclarationNode, ReflectionHost};
use crate::util::path::get_project_relative_path;

/// Input descriptor for batch HMR metadata extraction via [`extract_hmr_metadatas`].
pub struct HmrMetadataInput<'a> {
    pub clazz: DeclarationNode,
    pub definition: &'a R3CompiledExpression,
    pub factory: &'a HmrFactoryOutput,
    pub defer_block_metadata: &'a R3ComponentDeferMetadata,
    pub class_metadata: Option<&'a Statement>,
    pub debug_info: Option<&'a Statement>,
}

/// Extracts [`R3HmrMetadata`] for a component class declaration `clazz`.
///
/// Mirrors `extractHmrMetatadata` (spelled with typo in upstream Angular; exposed here under both
/// `extract_hmr_metadata` and `extract_hmr_metadatas`) in
/// `@angular/compiler-cli/src/ngtsc/hmr/src/metadata.ts`.
pub fn extract_hmr_metadata<H, F>(
    clazz: DeclarationNode,
    reflection: &H,
    evaluator: &PartialEvaluator<'_, H>,
    get_canonical_file_name: F,
    root_dirs: &[String],
    definition: &R3CompiledExpression,
    factory: &HmrFactoryOutput,
    defer_block_metadata: &R3ComponentDeferMetadata,
    class_metadata: Option<&Statement>,
    debug_info: Option<&Statement>,
    wrap_class_type_node: bool,
) -> Option<R3HmrMetadata>
where
    H: ReflectionHost + ?Sized,
    F: Fn(&str) -> String,
{
    if !reflection.is_class(clazz) {
        return None;
    }

    let class_decl = ClassDeclaration::try_from_node(clazz)?;
    if !is_identifier(class_decl.name_node) {
        return None;
    }

    let source_file = get_source_file_of_node(clazz)?;
    let root_dir_refs: Vec<&str> = root_dirs.iter().map(String::as_str).collect();
    let file_path =
        get_project_relative_path(source_file.file_name(), &root_dir_refs, &get_canonical_file_name)
            .unwrap_or_else(|| get_canonical_file_name(source_file.file_name()));

    let dependencies = extract_hmr_dependencies(
        clazz,
        definition,
        factory,
        defer_block_metadata,
        class_metadata,
        debug_info,
        reflection,
        evaluator,
    )?;

    let type_expr = if wrap_class_type_node {
        Expression::WrappedNode(WrappedNodeExpr::new(class_decl.name_node))
    } else {
        variable(&class_decl.name)
    };

    Some(R3HmrMetadata {
        r#type: type_expr,
        class_name: class_decl.name.clone(),
        file_path,
        namespace_dependencies: dependencies.external,
        local_dependencies: dependencies.local,
    })
}

/// Batch helper extracting [`R3HmrMetadata`] across multiple component classes in a file or build.
pub fn extract_hmr_metadatas<H, F>(
    inputs: &[HmrMetadataInput<'_>],
    reflection: &H,
    evaluator: &PartialEvaluator<'_, H>,
    get_canonical_file_name: F,
    root_dirs: &[String],
    wrap_class_type_node: bool,
) -> Vec<Option<R3HmrMetadata>>
where
    H: ReflectionHost + ?Sized,
    F: Fn(&str) -> String,
{
    inputs
        .iter()
        .map(|input| {
            extract_hmr_metadata(
                input.clazz,
                reflection,
                evaluator,
                &get_canonical_file_name,
                root_dirs,
                input.definition,
                input.factory,
                input.defer_block_metadata,
                input.class_metadata,
                input.debug_info,
                wrap_class_type_node,
            )
        })
        .collect()
}
