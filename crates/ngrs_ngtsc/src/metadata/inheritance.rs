//! Directive inheritance flattening (`flatten_inherited_directive_metadata`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/metadata/src/inheritance.ts`.

use indexmap::IndexSet;
use ngrs_compiler::property_mapping::{ClassPropertyMapping, ClassPropertyName};
use rustc_hash::FxHashSet;

use crate::imports::Reference;
use crate::reflection::ClassDeclaration;

use super::api::{
    BaseClass, BaseInputsCache, DirectiveMeta, HostDirectiveMeta, InputMapping, MetadataReader,
};

/// Given a reference to a directive, returns a flattened [`DirectiveMeta`] incorporating metadata
/// from its entire inheritance chain.
///
/// The returned [`DirectiveMeta`] has `base_class: None` if the inheritance chain was completely
/// resolved, or `base_class: Some(BaseClass::Dynamic)` if any ancestor could not be resolved.
///
/// Mirrors `flattenInheritedDirectiveMetadata` in
/// `@angular/compiler-cli/src/ngtsc/metadata/src/inheritance.ts`.
pub fn flatten_inherited_directive_metadata(
    reader: &dyn MetadataReader,
    dir: &Reference<ClassDeclaration>,
) -> Option<DirectiveMeta> {
    let top_meta = reader.get_directive_metadata(dir)?;
    if top_meta.base_class.is_none() {
        return Some(top_meta);
    }

    let mut state = FlattenState {
        coerced_input_fields: IndexSet::new(),
        undeclared_input_fields: IndexSet::new(),
        restricted_input_fields: IndexSet::new(),
        string_literal_input_fields: IndexSet::new(),
        public_methods: IndexSet::new(),
        host_directives: None,
        is_dynamic: false,
        inputs: ClassPropertyMapping::empty(),
        outputs: ClassPropertyMapping::empty(),
        is_structural: false,
        queries: Vec::new(),
        visited: FxHashSet::default(),
    };

    state.add_metadata(reader, &top_meta);

    let mut out = top_meta;
    out.inputs = state.inputs;
    out.outputs = state.outputs;
    out.queries = state.queries;
    out.coerced_input_fields = state.coerced_input_fields;
    out.undeclared_input_fields = state.undeclared_input_fields;
    out.restricted_input_fields = state.restricted_input_fields;
    out.string_literal_input_fields = state.string_literal_input_fields;
    out.public_methods = state.public_methods;
    out.base_class = state.is_dynamic.then_some(BaseClass::Dynamic);
    out.is_structural = state.is_structural;
    out.host_directives = state.host_directives;
    out.base_inputs_cache = BaseInputsCache::new();
    Some(out)
}

struct FlattenState {
    coerced_input_fields: IndexSet<ClassPropertyName>,
    undeclared_input_fields: IndexSet<ClassPropertyName>,
    restricted_input_fields: IndexSet<ClassPropertyName>,
    string_literal_input_fields: IndexSet<ClassPropertyName>,
    public_methods: IndexSet<String>,
    host_directives: Option<Vec<HostDirectiveMeta>>,
    is_dynamic: bool,
    inputs: ClassPropertyMapping<InputMapping>,
    outputs: ClassPropertyMapping,
    is_structural: bool,
    queries: Vec<String>,
    visited: FxHashSet<ClassDeclaration>,
}

impl FlattenState {
    fn add_metadata(&mut self, reader: &dyn MetadataReader, meta: &DirectiveMeta) {
        if !self.visited.insert(meta.r#ref.node.clone()) {
            self.is_dynamic = true;
            return;
        }

        match &meta.base_class {
            Some(BaseClass::Dynamic) => {
                self.is_dynamic = true;
            }
            Some(BaseClass::Reference(base_ref)) => {
                if let Some(base_meta) = reader.get_directive_metadata(base_ref) {
                    self.add_metadata(reader, &base_meta);
                } else {
                    self.is_dynamic = true;
                }
            }
            None => {}
        }

        self.is_structural = self.is_structural || meta.is_structural;
        self.inputs = ClassPropertyMapping::merge(&self.inputs, &meta.inputs);
        self.outputs = ClassPropertyMapping::merge(&self.outputs, &meta.outputs);

        for query in &meta.queries {
            if !self.queries.contains(query) {
                self.queries.push(query.clone());
            }
        }
        for field in &meta.coerced_input_fields {
            self.coerced_input_fields.insert(field.clone());
        }
        for field in &meta.undeclared_input_fields {
            self.undeclared_input_fields.insert(field.clone());
        }
        for field in &meta.restricted_input_fields {
            self.restricted_input_fields.insert(field.clone());
        }
        for field in &meta.string_literal_input_fields {
            self.string_literal_input_fields.insert(field.clone());
        }
        for method in &meta.public_methods {
            self.public_methods.insert(method.clone());
        }
        if let Some(host_dirs) = &meta.host_directives
            && !host_dirs.is_empty()
        {
            self.host_directives
                .get_or_insert_with(Vec::new)
                .extend(host_dirs.iter().cloned());
        }
    }
}
