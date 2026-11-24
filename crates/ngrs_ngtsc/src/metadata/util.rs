//! Type-node metadata extraction utilities, directive type-check metadata reflection, and base
//! class helpers.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/metadata/src/util.ts`.

use std::collections::HashMap;

use indexmap::{IndexMap, IndexSet};
use ngrs_compiler::directive_matching::SelectorlessMatcher;
use ngrs_compiler::property_mapping::{ClassPropertyMapping, ClassPropertyName};
use ngrs_compiler::render3::view::t2_api::ForeignComponentMeta as T2ForeignComponentMeta;
use ngrs_compiler::typecheck::api::{TemplateGuardMeta, TemplateGuardType};
use rustc_hash::FxHashSet;
use tsrs_ast::{
    Kind, Node, NodeId, get_node_id, is_identifier, is_intersection_type_node,
    is_literal_type_node, is_named_tuple_member, is_optional_type_node,
    is_parenthesized_expression, is_parenthesized_type_node, is_property_access_expression,
    is_qualified_name, is_rest_type_node, is_string_literal, is_tuple_type_node,
    is_type_alias_declaration, is_type_literal_node, is_type_query_node, is_type_reference_node,
    is_variable_declaration,
};
use tsrs_core::P;

use crate::imports::{OwningModule, Reference};
use crate::reflection::{
    ClassDeclaration, ClassMember, ClassMemberAccessLevel, ClassMemberKind, Declaration,
    ReflectionHost,
};
use crate::util::typescript::get_source_file;

use super::api::{
    BaseClass, DirectiveTypeCheckMeta, ForeignComponentMeta, HostDirectiveMeta, InputMapping,
};
pub use super::registry::CompoundMetadataReader;

/// Result of extracting class [`Reference`]s from a `.d.ts` tuple/type node.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtractedReferences {
    pub result: Vec<Reference<ClassDeclaration>>,
    pub is_incomplete: bool,
}

/// Unwraps tuple member wrappers (`NamedTupleMember`, `OptionalType`, `RestType`, `ParenthesizedType`, `TypeOperator`).
pub(crate) fn unwrap_type_element(mut node: P<Node>) -> P<Node> {
    loop {
        if is_named_tuple_member(node) {
            node = node.as_named_tuple_member().type_();
        } else if is_optional_type_node(node) {
            node = node.as_optional_type_node().type_();
        } else if is_rest_type_node(node) {
            node = node.as_rest_type_node().type_();
        } else if is_parenthesized_type_node(node) {
            node = node.as_parenthesized_type_node().type_();
        } else if node.kind() == Kind::TypeOperator {
            node = node.as_type_operator_node().type_();
        } else {
            return node;
        }
    }
}

/// Extracts `Reference<ClassDeclaration>` items from a tuple of `typeof Class` (`TypeQueryNode`)
/// elements using `reflector`.
///
/// Mirrors `extractReferencesFromType` in `util.ts`.
pub fn extract_references_from_type(
    reflector: &dyn ReflectionHost,
    def: P<Node>,
    best_guess_owning_module: Option<&OwningModule>,
) -> ExtractedReferences {
    let def = unwrap_type_element(def);
    if !is_tuple_type_node(def) {
        return ExtractedReferences {
            result: Vec::new(),
            is_incomplete: false,
        };
    }

    let mut result = Vec::new();
    let mut is_incomplete = false;

    for &raw_element in def.as_tuple_type_node().elements().nodes() {
        let element = unwrap_type_element(raw_element);
        if !is_type_query_node(element) {
            is_incomplete = true;
            continue;
        }

        if let Some(ref_) =
            extra_reference_from_type_query(reflector, element, def, best_guess_owning_module)
        {
            result.push(ref_);
        } else {
            is_incomplete = true;
        }
    }

    ExtractedReferences {
        result,
        is_incomplete,
    }
}

/// Extracts the right-most `Identifier` of a `ts.EntityName` (`Identifier` or `QualifiedName`).
pub(crate) fn entity_name_identifier(entity_name: P<Node>) -> Option<P<Node>> {
    if is_identifier(entity_name) {
        Some(entity_name)
    } else if is_qualified_name(entity_name) {
        Some(entity_name.as_qualified_name().right())
    } else {
        None
    }
}

/// Constructs a [`Reference<ClassDeclaration>`] with owning-module propagation matching Angular's
/// `.d.ts` `extraReferenceFromTypeQuery`:
/// - Absolute import specifier (`!from.starts_with('.')`) -> overrides with `OwningModule(from, origin_sf)`
/// - Local or relative import -> retains `best_guess_owning_module`
pub(crate) fn build_dts_class_reference(
    cls: ClassDeclaration,
    decl: &Declaration,
    import_from: Option<&str>,
    origin: P<Node>,
    best_guess_owning_module: Option<&OwningModule>,
) -> Reference<ClassDeclaration> {
    let abs_from = decl
        .via_module_name()
        .or_else(|| import_from.filter(|spec| !spec.is_empty() && !spec.starts_with('.')));

    if let Some(specifier) = abs_from {
        let resolution_context = get_source_file(origin)
            .map_or_else(|| cls.source_file_path.clone(), |sf| sf.file_name().to_owned());
        Reference::with_owning_module(cls, Some(OwningModule::new(specifier, resolution_context)))
    } else {
        Reference::with_owning_module(cls, best_guess_owning_module.cloned())
    }
}

/// Resolves a `TypeQueryNode` (`typeof Dir` or `typeof ns.Dir`) to a [`Reference<ClassDeclaration>`].
///
/// Mirrors `extraReferenceFromTypeQuery` in `util.ts`.
pub fn extra_reference_from_type_query(
    reflector: &dyn ReflectionHost,
    type_node: P<Node>,
    origin: P<Node>,
    best_guess_owning_module: Option<&OwningModule>,
) -> Option<Reference<ClassDeclaration>> {
    if !is_type_query_node(type_node) {
        return None;
    }
    let expr_name = type_node.as_type_query_node().expr_name();
    let target_id = entity_name_identifier(expr_name)?;
    let decl = reflector.get_declaration_of_identifier(target_id)?;
    let cls = reflector.as_class_declaration(decl.node)?;
    let imp = reflector.get_import_of_identifier(target_id);
    Some(build_dts_class_reference(
        cls,
        &decl,
        imp.as_ref().map(|i| i.from.as_str()),
        origin,
        best_guess_owning_module,
    ))
}

/// Reads a boolean literal type (`true` or `false`), returning `None` for any other type node.
pub fn read_boolean_type(type_node: P<Node>) -> Option<bool> {
    let type_node = unwrap_type_element(type_node);
    if !is_literal_type_node(type_node) {
        return None;
    }
    match type_node.as_literal_type_node().literal().kind() {
        Kind::TrueKeyword => Some(true),
        Kind::FalseKeyword => Some(false),
        _ => None,
    }
}

/// Reads a string literal type (`"foo"`), returning `None` for any other type node.
pub fn read_string_type(type_node: P<Node>) -> Option<String> {
    let type_node = unwrap_type_element(type_node);
    if !is_literal_type_node(type_node) {
        return None;
    }
    let literal = type_node.as_literal_type_node().literal();
    is_string_literal(literal).then(|| literal.text().to_owned())
}

/// Reads a `TypeLiteralNode` (`{ key: ValueType; ... }`) into an ordered [`IndexMap`] by applying
/// `value_transform` to each property signature's type node.
pub fn read_map_type<T, F>(type_node: P<Node>, mut value_transform: F) -> IndexMap<String, T>
where
    F: FnMut(P<Node>) -> Option<T>,
{
    let type_node = unwrap_type_element(type_node);
    let mut obj = IndexMap::new();
    if !is_type_literal_node(type_node) {
        return obj;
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
        if let Some(value) = value_transform(member_type) {
            obj.insert(name_node.text().to_owned(), value);
        }
    }

    obj
}

/// Reads a tuple of string literal types (`["a", "b"]`) into a `Vec<String>`.
pub fn read_string_array_type(type_node: P<Node>) -> Vec<String> {
    let type_node = unwrap_type_element(type_node);
    if !is_tuple_type_node(type_node) {
        return Vec::new();
    }
    let mut res = Vec::new();
    for &raw_el in type_node.as_tuple_type_node().elements().nodes() {
        if let Some(s) = read_string_type(raw_el) {
            res.push(s);
        }
    }
    res
}

/// Inspects a directive class's own members and extracts [`DirectiveTypeCheckMeta`].
///
/// Does not include base-class members, keeping per-class metadata invariant to changes in
/// inherited classes.
///
/// Mirrors `extractDirectiveTypeCheckMeta` in `util.ts`.
pub fn extract_directive_type_check_meta(
    node: &ClassDeclaration,
    inputs: &ClassPropertyMapping<InputMapping>,
    reflector: &dyn ReflectionHost,
) -> DirectiveTypeCheckMeta {
    let members = reflector.get_members_of_class(node);
    let mut public_methods = IndexSet::new();
    let mut static_members: Vec<&ClassMember> = Vec::new();

    for member in &members {
        if member.is_static {
            static_members.push(member);
        } else if member.kind == ClassMemberKind::Method
            && matches!(
                member.access_level,
                ClassMemberAccessLevel::PublicReadonly | ClassMemberAccessLevel::PublicWritable
            )
        {
            public_methods.insert(member.name.clone());
        }
    }

    let ng_template_guards: Vec<TemplateGuardMeta> = static_members
        .iter()
        .filter_map(|m| extract_template_guard(m))
        .collect();

    let has_ng_template_context_guard = static_members
        .iter()
        .any(|m| m.kind == ClassMemberKind::Method && m.name == "ngTemplateContextGuard");

    let mut coerced_input_fields: IndexSet<ClassPropertyName> = static_members
        .iter()
        .filter_map(|m| extract_coerced_input(m))
        .filter(|input_name| {
            !inputs
                .get_by_class_property_name(input_name)
                .is_some_and(|inp| inp.is_signal)
        })
        .collect();

    let mut restricted_input_fields = IndexSet::new();
    let mut string_literal_input_fields = IndexSet::new();
    let mut undeclared_input_fields = IndexSet::new();

    for input in inputs {
        let class_property_name = &input.class_property_name;
        let field = members.iter().find(|m| m.name == *class_property_name);
        let Some(field) = field else {
            undeclared_input_fields.insert(class_property_name.clone());
            continue;
        };
        let Some(field_node) = field.node else {
            undeclared_input_fields.insert(class_property_name.clone());
            continue;
        };

        if is_restricted(field_node) {
            restricted_input_fields.insert(class_property_name.clone());
        }
        if field.name_node.is_some_and(is_string_literal) {
            string_literal_input_fields.insert(class_property_name.clone());
        }
        if input.transform.is_some() {
            coerced_input_fields.insert(class_property_name.clone());
        }
    }

    let is_generic = reflector
        .get_generic_arity_of_class(node)
        .is_some_and(|arity| arity > 0);

    DirectiveTypeCheckMeta {
        ng_template_guards,
        has_ng_template_context_guard,
        coerced_input_fields,
        restricted_input_fields,
        string_literal_input_fields,
        undeclared_input_fields,
        public_methods,
        is_generic,
    }
}

fn is_restricted(node: P<Node>) -> bool {
    node.modifier_nodes().iter().any(|modifier| {
        matches!(
            modifier.kind(),
            Kind::PrivateKeyword | Kind::ProtectedKeyword | Kind::ReadonlyKeyword
        )
    })
}

fn extract_template_guard(member: &ClassMember) -> Option<TemplateGuardMeta> {
    if !member.name.starts_with("ngTemplateGuard_") {
        return None;
    }
    let input_name = after_underscore(&member.name)?;
    match member.kind {
        ClassMemberKind::Property => {
            let guard_type = member.type_node.and_then(read_string_type)?;
            (guard_type == "binding").then_some(TemplateGuardMeta {
                input_name,
                r#type: TemplateGuardType::Binding,
            })
        }
        ClassMemberKind::Method => Some(TemplateGuardMeta {
            input_name,
            r#type: TemplateGuardType::Invocation,
        }),
        _ => None,
    }
}

fn extract_coerced_input(member: &ClassMember) -> Option<String> {
    if member.kind != ClassMemberKind::Property || !member.name.starts_with("ngAcceptInputType_") {
        return None;
    }
    after_underscore(&member.name)
}

fn after_underscore(s: &str) -> Option<String> {
    let pos = s.find('_')?;
    Some(s[pos + 1..].to_owned())
}

/// Returns whether a class declaration has static Ivy injectable fields (`ɵprov` or `ɵfac`).
pub fn has_injectable_fields(clazz: &ClassDeclaration, host: &dyn ReflectionHost) -> bool {
    host.get_members_of_class(clazz)
        .iter()
        .any(|m| m.is_static && (m.name == "ɵprov" || m.name == "ɵfac"))
}

/// Returns `true` if `host_directive_meta` holds a resolved [`Reference<ClassDeclaration>`].
#[inline]
pub fn is_host_directive_meta_for_global_mode(host_directive_meta: &HostDirectiveMeta) -> bool {
    host_directive_meta.directive.is_global_mode()
}

/// Resolves the `extends` base class of `node` using `reflector` and type-query / mixin
/// intersection unwrapping (for `.d.ts` patterns like `declare const Foo_base: typeof Foo` and
/// `typeof Foo & Constructor<Mixin>`).
///
/// Mirrors `readBaseClass` in `util.ts`.
pub fn read_base_class(
    node: &ClassDeclaration,
    reflector: &dyn ReflectionHost,
) -> Option<BaseClass> {
    let base_expr = reflector.get_base_class_expression(node)?;
    let mut visited = FxHashSet::default();
    match resolve_base_expression(base_expr, reflector, &mut visited) {
        Some(ref_) => Some(BaseClass::Reference(ref_)),
        None => Some(BaseClass::Dynamic),
    }
}

fn resolve_base_expression(
    mut expr: P<Node>,
    reflector: &dyn ReflectionHost,
    visited: &mut FxHashSet<NodeId>,
) -> Option<Reference<ClassDeclaration>> {
    while is_parenthesized_expression(expr)
        || expr.kind() == Kind::AsExpression
        || expr.kind() == Kind::TypeAssertionExpression
    {
        expr = expr.expression()?;
    }

    let id = if is_identifier(expr) {
        expr
    } else if is_property_access_expression(expr) {
        expr.as_property_access_expression().name()
    } else {
        return None;
    };

    let decl = reflector.get_declaration_of_identifier(id)?;
    let decl_id = get_node_id(decl.node);
    if !visited.insert(decl_id) {
        return None;
    }

    let resolution_context = get_source_file(id)
        .map_or_else(String::new, |sf| sf.file_name().to_owned());

    if let Some(cls) = reflector.as_class_declaration(decl.node) {
        return Some(Reference::with_via_module(
            cls,
            decl.via_module.as_ref(),
            resolution_context,
        ));
    }

    if is_variable_declaration(decl.node) {
        if let Some(init) = reflector.get_variable_value(decl.node)
            && let Some(resolved) = resolve_base_expression(init, reflector, visited)
        {
            return Some(resolved);
        }

        let incoming_owning = decl.via_module_name().map(|spec| {
            OwningModule::new(spec, resolution_context)
        });
        if let Some(tn) = decl.node.type_node() {
            return resolve_class_from_type_node(
                tn,
                reflector,
                incoming_owning.as_ref(),
                visited,
            );
        }
    }

    None
}

fn resolve_class_from_type_node(
    type_node: P<Node>,
    reflector: &dyn ReflectionHost,
    best_guess_owning_module: Option<&OwningModule>,
    visited: &mut FxHashSet<NodeId>,
) -> Option<Reference<ClassDeclaration>> {
    let type_node = unwrap_type_element(type_node);

    if is_type_query_node(type_node) {
        return extra_reference_from_type_query(
            reflector,
            type_node,
            type_node,
            best_guess_owning_module,
        );
    }

    if is_intersection_type_node(type_node) {
        for &branch in type_node.as_intersection_type_node().types().nodes() {
            if let Some(found) =
                resolve_class_from_type_node(branch, reflector, best_guess_owning_module, visited)
            {
                return Some(found);
            }
        }
        return None;
    }

    if is_type_reference_node(type_node) {
        let type_name = type_node.as_type_reference_node().type_name();
        let target_id = entity_name_identifier(type_name)?;
        let decl = reflector.get_declaration_of_identifier(target_id)?;
        let decl_id = get_node_id(decl.node);
        if !visited.insert(decl_id) {
            return None;
        }
        let imp = reflector.get_import_of_identifier(target_id);
        if let Some(cls) = reflector.as_class_declaration(decl.node) {
            return Some(build_dts_class_reference(
                cls,
                &decl,
                imp.as_ref().map(|i| i.from.as_str()),
                type_node,
                best_guess_owning_module,
            ));
        }
        if is_type_alias_declaration(decl.node)
            && let Some(aliased_type) = decl.node.as_type_alias_declaration().type_()
        {
            let next_owning = decl
                .via_module_name()
                .or_else(|| {
                    imp.as_ref()
                        .map(|i| i.from.as_str())
                        .filter(|s| !s.is_empty() && !s.starts_with('.'))
                })
                .map(|spec| {
                    let ctx = get_source_file(type_node)
                        .map_or_else(String::new, |sf| sf.file_name().to_owned());
                    OwningModule::new(spec, ctx)
                })
                .or_else(|| best_guess_owning_module.cloned());
            return resolve_class_from_type_node(
                aliased_type,
                reflector,
                next_owning.as_ref(),
                visited,
            );
        }
    }

    None
}

/// Extracts foreign component names from `foreign_imports` and creates a [`SelectorlessMatcher`].
///
/// Mirrors `createForeignComponentMatcher` in `util.ts`.
pub fn create_foreign_component_matcher(
    foreign_imports: Option<&[ForeignComponentMeta]>,
) -> Option<SelectorlessMatcher<ForeignComponentMeta>> {
    let imports = foreign_imports.filter(|list| !list.is_empty())?;
    let mut registry: HashMap<String, Vec<ForeignComponentMeta>> =
        HashMap::with_capacity(imports.len());
    for meta in imports {
        registry.insert(meta.name.clone(), vec![meta.clone()]);
    }
    Some(SelectorlessMatcher::new(registry))
}

/// Creates a [`SelectorlessMatcher`] over `ngrs_compiler`'s [`T2ForeignComponentMeta`] for direct
/// use with `R3TargetBinder`.
pub fn create_t2_foreign_component_matcher(
    foreign_imports: Option<&[ForeignComponentMeta]>,
) -> Option<SelectorlessMatcher<T2ForeignComponentMeta>> {
    let imports = foreign_imports.filter(|list| !list.is_empty())?;
    let mut registry: HashMap<String, Vec<T2ForeignComponentMeta>> =
        HashMap::with_capacity(imports.len());
    for meta in imports {
        registry.insert(meta.name.clone(), vec![meta.to_t2_foreign_component_meta()]);
    }
    Some(SelectorlessMatcher::new(registry))
}
