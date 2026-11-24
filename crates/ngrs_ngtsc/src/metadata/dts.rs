//! `.d.ts` Ivy static metadata reader (`DtsMetadataReader`).
//!
//! Extracts [`DirectiveMeta`], [`PipeMeta`], and [`NgModuleMeta`] from static Ivy declarations
//! (`static ɵcmp`, `static ɵdir`, `static ɵpipe`, `static ɵmod`) using [`ReflectionHost`] and
//! `tsrs_ast` type argument inspection.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/metadata/src/dts.ts`.

use indexmap::IndexMap;
use ngrs_compiler::property_mapping::ClassPropertyMapping;
use ngrs_compiler::render3::view::t2_api::MatchSource;
use rustc_hash::FxHashSet;
use tsrs_ast::{
    Kind, Node, NodeId, get_node_id, is_function_declaration, is_identifier, is_literal_type_node,
    is_method_declaration, is_qualified_name, is_string_literal, is_tuple_type_node,
    is_type_alias_declaration, is_type_literal_node, is_type_query_node, is_type_reference_node,
    is_variable_declaration,
};
use tsrs_core::P;

use crate::imports::{OwningModule, Reference};
use crate::reflection::{ClassDeclaration, ReflectionHost, TypeValueReference};
use crate::util::typescript::get_source_file;

use super::api::{
    DirectiveMeta, HostDirectiveMeta, HostDirectiveTarget, InputMapping, MetaKind, MetadataReader,
    NgModuleMeta, PipeMeta,
};
use super::util::{
    ExtractedReferences, build_dts_class_reference, entity_name_identifier,
    extra_reference_from_type_query, extract_directive_type_check_meta, read_base_class,
    read_boolean_type, read_map_type, read_string_array_type, read_string_type,
    unwrap_type_element,
};

/// A [`MetadataReader`] that reads Angular metadata from `.d.ts` files (or pre-compiled classes)
/// carrying static Ivy property declarations (`ɵcmp`, `ɵdir`, `ɵpipe`, `ɵmod`).
///
/// Mirrors `DtsMetadataReader` in `@angular/compiler-cli/src/ngtsc/metadata/src/dts.ts`.
pub struct DtsMetadataReader<R> {
    reflector: R,
}

impl<R: ReflectionHost> DtsMetadataReader<R> {
    /// Creates a new [`DtsMetadataReader`] backed by `reflector`.
    pub fn new(reflector: R) -> Self {
        Self { reflector }
    }

    /// Borrows the underlying [`ReflectionHost`].
    #[inline]
    pub fn reflector(&self) -> &R {
        &self.reflector
    }
}

impl<R: ReflectionHost> MetadataReader for DtsMetadataReader<R> {
    fn get_ng_module_metadata(&self, ref_: &Reference<ClassDeclaration>) -> Option<NgModuleMeta> {
        let clazz = &ref_.node;
        let ng_module_def = self
            .reflector
            .get_members_of_class(clazz)
            .into_iter()
            .find(|member| member.is_static && member.name == "ɵmod")?;

        let def_type = ng_module_def.type_node?;
        if !is_type_reference_node(def_type) {
            return None;
        }
        let type_args = def_type.type_arguments();
        if type_args.len() != 4 {
            return None;
        }

        let declaration_metadata = type_args[1];
        let import_metadata = type_args[2];
        let export_metadata = type_args[3];

        let owning = ref_.best_guess_owning_module.as_ref();
        let declarations = evaluate_ng_module_type_arg(declaration_metadata, &self.reflector, owning);
        let exports = evaluate_ng_module_type_arg(export_metadata, &self.reflector, owning);
        let imports = evaluate_ng_module_type_arg(import_metadata, &self.reflector, owning);

        let is_poisoned = exports.is_incomplete;

        Some(NgModuleMeta {
            kind: MetaKind::NgModule,
            r#ref: ref_.clone(),
            declarations: declarations.result,
            imports: imports.result,
            exports: exports.result,
            schemas: Vec::new(),
            is_poisoned,
            raw_declarations: None,
            raw_imports: None,
            raw_exports: None,
            decorator: None,
            may_declare_providers: true,
        })
    }

    fn get_directive_metadata(&self, ref_: &Reference<ClassDeclaration>) -> Option<DirectiveMeta> {
        let clazz = &ref_.node;
        let def = self
            .reflector
            .get_members_of_class(clazz)
            .into_iter()
            .find(|field| field.is_static && (field.name == "ɵcmp" || field.name == "ɵdir"))?;

        let def_type = def.type_node?;
        if !is_type_reference_node(def_type) {
            return None;
        }
        let type_args = def_type.type_arguments();
        if type_args.len() < 2 {
            return None;
        }

        let is_component = def.name == "ɵcmp";
        let ctor_params = self.reflector.get_constructor_parameters(clazz);

        let is_structural = !is_component
            && ctor_params.is_some_and(|params| {
                params.iter().any(|param| {
                    matches!(
                        &param.type_value_reference,
                        TypeValueReference::Imported {
                            module_name,
                            imported_name,
                            ..
                        } if module_name == "@angular/core" && imported_name == "TemplateRef"
                    )
                })
            });

        let selector = read_string_type(type_args[1]);
        let export_as = type_args.get(2).and_then(|&t| {
            let unwrapped = unwrap_type_element(t);
            is_tuple_type_node(unwrapped).then(|| read_string_array_type(unwrapped))
        });

        let inputs = type_args
            .get(3)
            .map_or_else(ClassPropertyMapping::empty, |&t| {
                ClassPropertyMapping::from_entries(read_inputs_type(t))
            });

        let outputs = type_args
            .get(4)
            .map_or_else(ClassPropertyMapping::empty, |&t| {
                ClassPropertyMapping::from_mapped_object(read_map_type(t, read_string_type))
            });

        let queries = type_args
            .get(5)
            .map_or_else(Vec::new, |&t| read_string_array_type(t));

        let ng_content_selectors = type_args.get(6).and_then(|&t| {
            let unwrapped = unwrap_type_element(t);
            if unwrapped.kind() == Kind::NeverKeyword {
                None
            } else {
                Some(read_string_array_type(unwrapped))
            }
        });

        let is_standalone = type_args
            .get(7)
            .and_then(|&t| read_boolean_type(t))
            .unwrap_or(false);

        let (host_directives, host_directives_incomplete) = match type_args.get(8) {
            Some(&t) => read_host_directives_type(
                &self.reflector,
                t,
                ref_.best_guess_owning_module.as_ref(),
            ),
            None => (None, false),
        };

        let is_poisoned = host_directives_incomplete;
        let type_check_meta = extract_directive_type_check_meta(clazz, &inputs, &self.reflector);
        let base_class = read_base_class(clazz, &self.reflector);

        let mut meta = DirectiveMeta::new(ref_.clone()).with_type_check_meta(type_check_meta);
        meta.match_source = MatchSource::Selector;
        meta.is_component = is_component;
        meta.selector = selector;
        meta.export_as = export_as;
        meta.inputs = inputs;
        meta.outputs = outputs;
        meta.host_directives = host_directives;
        meta.queries = queries;
        meta.base_class = base_class;
        meta.is_poisoned = is_poisoned;
        meta.is_structural = is_structural;
        meta.ng_content_selectors = ng_content_selectors;
        meta.is_standalone = is_standalone;
        meta.assumed_to_export_providers = is_component && is_standalone;
        Some(meta)
    }

    fn get_pipe_metadata(&self, ref_: &Reference<ClassDeclaration>) -> Option<PipeMeta> {
        let def = self
            .reflector
            .get_members_of_class(&ref_.node)
            .into_iter()
            .find(|field| field.is_static && field.name == "ɵpipe")?;

        let def_type = def.type_node?;
        if !is_type_reference_node(def_type) {
            return None;
        }
        let type_args = def_type.type_arguments();
        if type_args.len() < 2 {
            return None;
        }

        let name_type = unwrap_type_element(type_args[1]);
        let name = if name_type.kind() == Kind::NullKeyword {
            None
        } else if is_literal_type_node(name_type) {
            let lit = name_type.as_literal_type_node().literal();
            if is_string_literal(lit) {
                Some(lit.text().to_owned())
            } else if lit.kind() == Kind::NullKeyword {
                None
            } else {
                return None;
            }
        } else {
            return None;
        };

        let is_standalone = type_args
            .get(2)
            .and_then(|&t| read_boolean_type(t))
            .unwrap_or(false);

        Some(PipeMeta {
            kind: MetaKind::Pipe,
            r#ref: ref_.clone(),
            name,
            name_expr: None,
            is_standalone,
            is_pure: true,
            decorator: None,
            is_explicitly_deferred: false,
            deferred_blocks: None,
        })
    }
}

fn evaluate_ng_module_type_arg(
    metadata_node: P<Node>,
    reflector: &dyn ReflectionHost,
    best_guess_owning_module: Option<&OwningModule>,
) -> ExtractedReferences {
    let mut visited = FxHashSet::default();
    evaluate_type_for_references(
        metadata_node,
        reflector,
        best_guess_owning_module,
        &mut visited,
    )
}

fn evaluate_type_for_references(
    raw_node: P<Node>,
    reflector: &dyn ReflectionHost,
    best_guess_owning_module: Option<&OwningModule>,
    visited: &mut FxHashSet<NodeId>,
) -> ExtractedReferences {
    let type_node = unwrap_type_element(raw_node);

    if type_node.kind() == Kind::NeverKeyword {
        return ExtractedReferences {
            result: Vec::new(),
            is_incomplete: false,
        };
    }

    if is_tuple_type_node(type_node) {
        let mut result = Vec::new();
        let mut is_incomplete = false;
        for &elem in type_node.as_tuple_type_node().elements().nodes() {
            let sub =
                evaluate_type_for_references(elem, reflector, best_guess_owning_module, visited);
            result.extend(sub.result);
            is_incomplete |= sub.is_incomplete;
        }
        return ExtractedReferences {
            result,
            is_incomplete,
        };
    }

    if is_type_query_node(type_node) {
        let expr_name = type_node.as_type_query_node().expr_name();
        let Some(target_id) = entity_name_identifier(expr_name) else {
            return ExtractedReferences {
                result: Vec::new(),
                is_incomplete: true,
            };
        };
        let Some(decl) = reflector.get_declaration_of_identifier(target_id) else {
            return ExtractedReferences {
                result: Vec::new(),
                is_incomplete: true,
            };
        };
        let imp = reflector.get_import_of_identifier(target_id);
        let next_owning = compute_next_owning(
            &decl,
            imp.as_ref().map(|i| i.from.as_str()),
            type_node,
            best_guess_owning_module,
        );

        if let Some(cls) = reflector.as_class_declaration(decl.node) {
            let ref_ = build_dts_class_reference(
                cls,
                &decl,
                imp.as_ref().map(|i| i.from.as_str()),
                type_node,
                best_guess_owning_module,
            );
            return ExtractedReferences {
                result: vec![ref_],
                is_incomplete: false,
            };
        }

        let decl_id = get_node_id(decl.node);
        if visited.insert(decl_id) {
            if (is_function_declaration(decl.node)
                || is_method_declaration(decl.node)
                || decl.node.kind() == Kind::MethodSignature)
                && let Some(ret_type) = decl.node.type_node()
            {
                return evaluate_type_for_references(
                    ret_type,
                    reflector,
                    next_owning.as_ref(),
                    visited,
                );
            }
            if is_variable_declaration(decl.node)
                && let Some(var_type) = decl.node.type_node()
            {
                return evaluate_type_for_references(
                    var_type,
                    reflector,
                    next_owning.as_ref(),
                    visited,
                );
            }
        }

        return ExtractedReferences {
            result: Vec::new(),
            is_incomplete: true,
        };
    }

    if is_type_reference_node(type_node) {
        if let Some(mwp_arg) = module_with_providers_type_argument(Some(type_node), reflector) {
            return evaluate_type_for_references(
                mwp_arg,
                reflector,
                best_guess_owning_module,
                visited,
            );
        }

        let type_name = type_node.as_type_reference_node().type_name();
        let Some(target_id) = entity_name_identifier(type_name) else {
            return ExtractedReferences {
                result: Vec::new(),
                is_incomplete: true,
            };
        };
        let Some(decl) = reflector.get_declaration_of_identifier(target_id) else {
            return ExtractedReferences {
                result: Vec::new(),
                is_incomplete: true,
            };
        };
        let imp = reflector.get_import_of_identifier(target_id);
        let next_owning = compute_next_owning(
            &decl,
            imp.as_ref().map(|i| i.from.as_str()),
            type_node,
            best_guess_owning_module,
        );

        if let Some(cls) = reflector.as_class_declaration(decl.node) {
            let ref_ = build_dts_class_reference(
                cls,
                &decl,
                imp.as_ref().map(|i| i.from.as_str()),
                type_node,
                best_guess_owning_module,
            );
            return ExtractedReferences {
                result: vec![ref_],
                is_incomplete: false,
            };
        }

        let decl_id = get_node_id(decl.node);
        if is_type_alias_declaration(decl.node)
            && visited.insert(decl_id)
            && let Some(aliased) = decl.node.as_type_alias_declaration().type_()
        {
            return evaluate_type_for_references(
                aliased,
                reflector,
                next_owning.as_ref(),
                visited,
            );
        }
    }

    ExtractedReferences {
        result: Vec::new(),
        is_incomplete: true,
    }
}

fn compute_next_owning(
    decl: &crate::reflection::Declaration,
    import_from: Option<&str>,
    origin: P<Node>,
    best_guess_owning_module: Option<&OwningModule>,
) -> Option<OwningModule> {
    let abs_from = decl
        .via_module_name()
        .or_else(|| import_from.filter(|spec| !spec.is_empty() && !spec.starts_with('.')));
    if let Some(specifier) = abs_from {
        let resolution_context = get_source_file(origin)
            .map_or_else(String::new, |sf| sf.file_name().to_owned());
        Some(OwningModule::new(specifier, resolution_context))
    } else {
        best_guess_owning_module.cloned()
    }
}

fn read_inputs_type(type_node: P<Node>) -> IndexMap<String, InputMapping> {
    let type_node = unwrap_type_element(type_node);
    let mut inputs_map = IndexMap::new();
    if !is_type_literal_node(type_node) {
        return inputs_map;
    }

    for &member in type_node.as_type_literal_node().members().nodes() {
        if member.kind() != Kind::PropertySignature {
            continue;
        }
        let Some(name_node) = member.name() else {
            continue;
        };
        if !is_string_literal(name_node) && !is_identifier(name_node) {
            continue;
        }
        let Some(member_type) = member.type_node() else {
            continue;
        };

        let class_property_name = name_node.text().to_owned();

        if let Some(string_value) = read_string_type(member_type) {
            inputs_map.insert(
                class_property_name.clone(),
                InputMapping {
                    class_property_name,
                    binding_property_name: string_value,
                    required: false,
                    is_signal: false,
                    transform: None,
                },
            );
        } else {
            let mut alias: Option<String> = None;
            let mut required = false;
            let mut is_signal = false;

            let inner = unwrap_type_element(member_type);
            if is_type_literal_node(inner) {
                for &prop in inner.as_type_literal_node().members().nodes() {
                    if prop.kind() != Kind::PropertySignature {
                        continue;
                    }
                    let Some(prop_name) = prop.name() else {
                        continue;
                    };
                    if !is_string_literal(prop_name) && !is_identifier(prop_name) {
                        continue;
                    }
                    let Some(prop_type) = prop.type_node() else {
                        continue;
                    };
                    match prop_name.text() {
                        "alias" => alias = read_string_type(prop_type),
                        "required" => required = read_boolean_type(prop_type).unwrap_or(false),
                        "isSignal" => is_signal = read_boolean_type(prop_type).unwrap_or(false),
                        _ => {}
                    }
                }
            }

            let binding_property_name = alias.unwrap_or_else(|| class_property_name.clone());
            inputs_map.insert(
                class_property_name.clone(),
                InputMapping {
                    class_property_name,
                    binding_property_name,
                    required,
                    is_signal,
                    transform: None,
                },
            );
        }
    }

    inputs_map
}

fn read_host_directives_type(
    reflector: &dyn ReflectionHost,
    type_node: P<Node>,
    best_guess_owning_module: Option<&OwningModule>,
) -> (Option<Vec<HostDirectiveMeta>>, bool) {
    let type_node = unwrap_type_element(type_node);
    if !is_tuple_type_node(type_node) {
        return (None, false);
    }
    let elements = type_node.as_tuple_type_node().elements().nodes();
    if elements.is_empty() {
        return (None, false);
    }

    let mut result = Vec::new();
    let mut is_incomplete = false;

    for &raw_host_dir_type in elements {
        let props = read_map_type(raw_host_dir_type, Some);
        if let Some(&directive_node) = props.get("directive") {
            let directive_node = unwrap_type_element(directive_node);
            if !is_type_query_node(directive_node) {
                is_incomplete = true;
                continue;
            }
            let Some(dir_ref) = extra_reference_from_type_query(
                reflector,
                directive_node,
                type_node,
                best_guess_owning_module,
            ) else {
                is_incomplete = true;
                continue;
            };

            let inputs = Some(
                props
                    .get("inputs")
                    .map_or_else(IndexMap::new, |&t| read_map_type(t, read_string_type)),
            );
            let outputs = Some(
                props
                    .get("outputs")
                    .map_or_else(IndexMap::new, |&t| read_map_type(t, read_string_type)),
            );

            result.push(HostDirectiveMeta {
                directive: HostDirectiveTarget::Reference(dir_ref),
                is_forward_reference: false,
                inputs,
                outputs,
            });
        }
    }

    let list = (!result.is_empty()).then_some(result);
    (list, is_incomplete)
}

/// If `type_node` is `ModuleWithProviders<T>` (imported from `@angular/core` when traceable),
/// returns `Some(T)`.
///
/// Mirrors `moduleWithProvidersTypeArgument` in `dts.ts`.
pub fn module_with_providers_type_argument(
    type_node: Option<P<Node>>,
    host: &dyn ReflectionHost,
) -> Option<P<Node>> {
    let type_node = type_node?;
    if !is_type_reference_node(type_node) {
        return None;
    }
    let type_name = type_node.as_type_reference_node().type_name();
    let name = if is_qualified_name(type_name) {
        type_name.as_qualified_name().right()
    } else if is_identifier(type_name) {
        type_name
    } else {
        return None;
    };

    if name.text() != "ModuleWithProviders" {
        return None;
    }

    if let Some(imp) = host.get_import_of_identifier(name)
        && (imp.name != "ModuleWithProviders" || imp.from != "@angular/core")
    {
        return None;
    }

    let args = type_node.type_arguments();
    (args.len() == 1).then(|| args[0])
}
