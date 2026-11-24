//! Generates [`IndexedComponent`] analysis maps from a populated [`IndexingContext`].
//!
//! Port of `@angular/compiler/src/indexer/transform.ts`.
//!
//! Reference: `_submodules/angular/packages/compiler/src/indexer/transform.ts`

use std::hash::Hash;

use indexmap::IndexMap;

use super::api::{IndexedComponent, IndexedComponentTemplate, NodeAdapter};
use super::context::IndexingContext;
use super::template::get_indexer_template_identifiers;

/// Generates [`IndexedComponent`] entries from a populated [`IndexingContext`] using `adapter` to
/// extract component names and source file paths.
///
/// Mirrors `generateIndexerAnalysis` in `@angular/compiler/src/indexer/transform.ts`.
pub fn generate_indexer_analysis<T, A>(
    context: &IndexingContext<T>,
    adapter: A,
) -> IndexMap<T, IndexedComponent<T>>
where
    T: Clone + Eq + Hash,
    A: NodeAdapter<T>,
{
    let mut analysis = IndexMap::with_capacity(context.components.len());

    for info in &context.components {
        let name = adapter.get_name(&info.declaration);
        let file_name = adapter.get_file_name(&info.declaration);

        let template_file_url = if info.template_meta.is_inline {
            file_name.clone()
        } else {
            info.template_meta.file.url.clone()
        };

        let result = get_indexer_template_identifiers(&*info.bound_template);
        analysis.insert(
            info.declaration.clone(),
            IndexedComponent {
                name,
                selector: info.selector.clone(),
                file_url: file_name,
                template: IndexedComponentTemplate {
                    identifiers: result.identifiers,
                    file_url: template_file_url,
                },
                errors: result.errors,
            },
        );
    }

    analysis
}

/// Alias of [`generate_indexer_analysis`] matching `@angular/compiler-cli/src/ngtsc/indexer`'s
/// `generateAnalysis`.
pub fn generate_analysis<T, A>(
    context: &IndexingContext<T>,
    adapter: A,
) -> IndexMap<T, IndexedComponent<T>>
where
    T: Clone + Eq + Hash,
    A: NodeAdapter<T>,
{
    generate_indexer_analysis(context, adapter)
}
