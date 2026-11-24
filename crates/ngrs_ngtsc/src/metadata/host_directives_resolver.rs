//! Transitive `hostDirectives` resolution and input/output alias filtering
//! (`HostDirectivesResolver`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/metadata/src/host_directives_resolver.ts`.

use std::cell::RefCell;

use indexmap::IndexMap;
use ngrs_compiler::property_mapping::{ClassPropertyMapping, InputOrOutput, PropertyMappingEntry};
use ngrs_compiler::render3::view::t2_api::MatchSource;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::reflection::ClassDeclaration;

use super::api::{
    BaseInputsCache, DirectiveMeta, HostDirectiveMeta, HostDirectiveTarget, InputMapping,
    MetadataReader,
};
use super::inheritance::flatten_inherited_directive_metadata;

/// Resolves the transitive `hostDirectives` chain of a directive or component into a flat list of
/// [`DirectiveMeta`] matches with filtered/aliased inputs and outputs.
///
/// Mirrors `HostDirectivesResolver` in
/// `@angular/compiler-cli/src/ngtsc/metadata/src/host_directives_resolver.ts`.
pub struct HostDirectivesResolver<R> {
    meta_reader: R,
    cache: RefCell<FxHashMap<ClassDeclaration, Vec<DirectiveMeta>>>,
}

impl<R: MetadataReader> HostDirectivesResolver<R> {
    /// Creates a new [`HostDirectivesResolver`] backed by `meta_reader`.
    pub fn new(meta_reader: R) -> Self {
        Self {
            meta_reader,
            cache: RefCell::new(FxHashMap::default()),
        }
    }

    /// Resolves all transitive host directives that apply to `metadata`.
    pub fn resolve(&self, metadata: &DirectiveMeta) -> Vec<DirectiveMeta> {
        if let Some(cached) = self.cache.borrow().get(&metadata.r#ref.node) {
            return cached.clone();
        }

        let mut results = Vec::new();
        if let Some(host_directives) = &metadata.host_directives
            && !host_directives.is_empty()
        {
            let mut active = FxHashSet::default();
            active.insert(metadata.r#ref.node.clone());
            self.walk_host_directives(host_directives, &mut results, &mut active);
        }

        self.cache
            .borrow_mut()
            .insert(metadata.r#ref.node.clone(), results.clone());
        results
    }

    fn walk_host_directives(
        &self,
        directives: &[HostDirectiveMeta],
        results: &mut Vec<DirectiveMeta>,
        active: &mut FxHashSet<ClassDeclaration>,
    ) {
        for current in directives {
            let HostDirectiveTarget::Reference(dir_ref) = &current.directive else {
                panic!("Impossible state: resolving host directives in local compilation mode");
            };

            if !active.insert(dir_ref.node.clone()) {
                continue;
            }

            let Some(host_meta) = flatten_inherited_directive_metadata(&self.meta_reader, dir_ref)
            else {
                active.remove(&dir_ref.node);
                continue;
            };

            if let Some(nested) = &host_meta.host_directives
                && !nested.is_empty()
            {
                self.walk_host_directives(nested, results, active);
            }

            active.remove(&dir_ref.node);

            let filtered_inputs = filter_mappings(
                &host_meta.inputs,
                current.inputs.as_ref(),
                resolve_input,
            );
            let filtered_outputs = filter_mappings(
                &host_meta.outputs,
                current.outputs.as_ref(),
                resolve_output,
            );

            let mut resolved = host_meta;
            resolved.match_source = MatchSource::HostDirective;
            resolved.inputs = ClassPropertyMapping::from_entries(filtered_inputs);
            resolved.outputs = ClassPropertyMapping::from_entries(filtered_outputs);
            resolved.base_inputs_cache = BaseInputsCache::new();
            results.push(resolved);
        }
    }
}

fn filter_mappings<M, T, F>(
    source: &ClassPropertyMapping<M>,
    allowed_properties: Option<&IndexMap<String, String>>,
    mut value_resolver: F,
) -> IndexMap<String, T>
where
    M: PropertyMappingEntry,
    F: FnMut(&str, &M) -> T,
{
    let mut result = IndexMap::new();
    let Some(allowed) = allowed_properties else {
        return result;
    };

    for (public_name, exposed_alias) in allowed {
        if let Some(bindings) = source.get_by_binding_property_name(public_name) {
            for binding in bindings {
                result.insert(
                    binding.class_property_name().to_owned(),
                    value_resolver(exposed_alias, binding),
                );
            }
        }
    }

    result
}

fn resolve_input(binding_name: &str, binding: &InputMapping) -> InputMapping {
    InputMapping {
        binding_property_name: binding_name.to_owned(),
        class_property_name: binding.class_property_name.clone(),
        required: binding.required,
        transform: binding.transform.clone(),
        is_signal: binding.is_signal,
    }
}

fn resolve_output(binding_name: &str, binding: &InputOrOutput) -> InputOrOutput {
    InputOrOutput {
        binding_property_name: binding_name.to_owned(),
        class_property_name: binding.class_property_name.clone(),
        is_signal: binding.is_signal,
    }
}
