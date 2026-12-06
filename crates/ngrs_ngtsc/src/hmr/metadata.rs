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
            .or_else(|| {
                resolve_nearest_package_relative_hmr_path(
                    source_file.file_name(),
                    &get_canonical_file_name,
                )
            })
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

/// Fallback when `source_file` lives outside `root_dirs` and `workspace_root` (for example, an
/// external sibling `file:../ui-lib` source package). Walks upward from `dirname(file_name)` to the
/// nearest directory containing `package.json`, `angular.json`, `nx.json`, or `tsconfig.json`
/// (stopping strictly before the OS root or user home directory) so HMR IDs stay clean
/// `<pkg-dir>/<rel-path>` instead of leaking OS user paths like `/Users/<user>/...`.
fn resolve_nearest_package_relative_hmr_path<F>(
    file_name: &str,
    get_canonical_file_name: F,
) -> Option<String>
where
    F: Fn(&str) -> String,
{
    if !crate::file_system::is_file_system_configured() {
        return None;
    }
    let fs = crate::file_system::get_file_system();
    let mut cur = fs.dirname_str(file_name);
    for _ in 0..16 {
        if cur.is_empty() || is_os_or_user_home_dir(&cur) {
            break;
        }
        let has_marker = ["package.json", "angular.json", "nx.json", "tsconfig.json"]
            .iter()
            .any(|marker| {
                let p = crate::file_system::AbsoluteFsPath::new_unchecked(
                    fs.join_str(&cur, &[marker]),
                );
                fs.exists(&p)
            });
        if has_marker {
            let rel = get_project_relative_path(file_name, &[cur.as_str()], &get_canonical_file_name)?;
            let dir_name = cur
                .trim_end_matches(['/', '\\'])
                .rsplit(['/', '\\'])
                .next()
                .filter(|s| !s.is_empty() && !s.starts_with('.'));
            return Some(match dir_name {
                Some(pkg_dir) => format!("{}/{rel}", get_canonical_file_name(pkg_dir)),
                None => rel,
            });
        }
        let parent = fs.dirname_str(&cur);
        if parent == cur {
            break;
        }
        cur = parent;
    }
    None
}

fn is_os_or_user_home_dir(path: &str) -> bool {
    let norm = path.replace('\\', "/");
    let trimmed = norm.trim_end_matches('/');
    if trimmed.is_empty() || (trimmed.len() == 2 && trimmed.as_bytes()[1] == b':') {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "/users" | "/home" | "/var" | "/private" | "/tmp" | "/private/tmp" | "/private/var"
    ) {
        return true;
    }
    // `/Users/<username>` or `/home/<username>` (depth == 2)
    for prefix in ["/users/", "/home/"] {
        if let Some(rest) = lower.strip_prefix(prefix)
            && !rest.is_empty()
            && !rest.contains('/')
        {
            return true;
        }
    }
    for env_key in ["HOME", "USERPROFILE"] {
        if let Ok(home) = std::env::var(env_key) {
            let home_norm = home.replace('\\', "/");
            let home_trimmed = home_norm.trim_end_matches('/');
            if !home_trimmed.is_empty() && trimmed.eq_ignore_ascii_case(home_trimmed) {
                return true;
            }
        }
    }
    false
}
