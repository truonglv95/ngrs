//! Extraction and compilation of `ɵsetClassMetadata` / `ɵsetClassMetadataAsync` (`extract_class_metadata`
//! and `compile_ng_class_metadata`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/common/src/metadata.ts`.

use std::collections::HashSet;
use std::hash::BuildHasher;
use std::rc::Rc;

use ngrs_compiler::output::output_ast::{
    Expression, LiteralArrayExpr, LiteralMapEntry, LiteralMapExpr, Statement, WrappedNodeExpr,
    literal_map,
};
pub use ngrs_compiler::render3::r3_class_metadata_compiler::{
    CompileClassMetadataFn, R3ClassMetadata, R3ClassMetadataCtorParameter, R3CtorParameters,
    compile_class_metadata, compile_component_class_metadata,
};
pub use ngrs_compiler::render3::{
    compile_component_declare_class_metadata, compile_declare_class_metadata,
};
use ngrs_compiler::render3::view::api::R3DeferPerComponentDependency;
use rustc_hash::FxHashSet;
use tsrs_ast::{
    Node, NodeFactory, NodeVisitorHooks, is_identifier, is_no_substitution_template_literal,
    is_string_literal, new_node_visitor,
};
use tsrs_core::P;

use crate::diagnostics::{ErrorCode, FatalDiagnosticError};
use crate::reflection::{
    ClassMember, ClassMemberAccessLevel, CtorParameter, DeclarationNode, Decorator, ReflectionHost,
    TypeValueReference,
};

use super::util::{value_reference_to_expression, wrap_function_expressions_in_parens};

/// Callback extracting metadata array expressions from undecorated class members (e.g. signal
/// inputs/outputs/queries).
///
/// Mirrors `UndecoratedMetadataExtractor` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/metadata.ts`.
pub type UndecoratedMetadataExtractor<'a> = dyn Fn(&ClassMember) -> Option<LiteralArrayExpr> + 'a;

/// Extracts [`R3ClassMetadata`] from `clazz` (class decorators, constructor parameter types &
/// decorators, and member decorators) for `ɵsetClassMetadata` emission, returning `Ok(None)` if
/// `clazz` is not a class or has no Angular class decorators.
///
/// Mirrors `extractClassMetadata` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/metadata.ts`.
pub fn extract_class_metadata(
    clazz: DeclarationNode,
    reflection: &dyn ReflectionHost,
    is_core: bool,
    annotate_for_closure_compiler: bool,
) -> Result<Option<R3ClassMetadata>, FatalDiagnosticError> {
    extract_class_metadata_with_extractors(
        clazz,
        reflection,
        is_core,
        annotate_for_closure_compiler,
        None,
        None,
    )
}

/// Full variant of [`extract_class_metadata`] accepting optional `angular_decorator_transform`
/// (used by `@Component` to strip `template`/`styles` or external URLs) and
/// `undecorated_metadata_extractor` callbacks.
pub fn extract_class_metadata_with_extractors(
    clazz: DeclarationNode,
    reflection: &dyn ReflectionHost,
    is_core: bool,
    annotate_for_closure_compiler: bool,
    angular_decorator_transform: Option<&dyn Fn(&Decorator) -> Decorator>,
    undecorated_metadata_extractor: Option<&UndecoratedMetadataExtractor<'_>>,
) -> Result<Option<R3ClassMetadata>, FatalDiagnosticError> {
    let Some(cls_decl) = reflection.as_class_declaration(clazz) else {
        return Ok(None);
    };
    let Some(class_decorators) = reflection.get_decorators_of_declaration(cls_decl.node) else {
        return Ok(None);
    };

    let factory = NodeFactory::default();
    let mut names_to_detach = FxHashSet::default();
    names_to_detach.insert(cls_decl.name.clone());

    let ng_class_decorators: Vec<Expression> = class_decorators
        .iter()
        .filter(|dec| is_angular_decorator_in_meta(dec, is_core))
        .map(|dec| {
            let transformed = match angular_decorator_transform {
                Some(tf) => tf(dec),
                None => dec.clone(),
            };
            decorator_to_metadata_expr(
                &transformed,
                annotate_for_closure_compiler,
                Some(&names_to_detach),
                &factory,
            )
        })
        .collect();

    if ng_class_decorators.is_empty() {
        return Ok(None);
    }

    let meta_decorators = Expression::LiteralArray(LiteralArrayExpr::new(
        ng_class_decorators,
        None,
        None,
    ));

    let meta_ctor_parameters = reflection
        .get_constructor_parameters(&cls_decl)
        .map(|params| {
            R3CtorParameters::Params(
                params
                    .iter()
                    .map(|p| ctor_parameter_to_metadata(p, is_core, &factory))
                    .collect(),
            )
        });

    let class_members = reflection.get_members_of_class(&cls_decl);
    let mut decorated_members: Vec<(String, Expression, bool)> = Vec::new();
    let mut seen_member_names: FxHashSet<String> = FxHashSet::default();
    let mut duplicate_decorated_members: Vec<ClassMember> = Vec::new();

    for member in class_members.into_iter().filter(|m| {
        !m.is_static && m.access_level != ClassMemberAccessLevel::EcmaScriptPrivate
    }) {
        let should_quote = member.name_node.is_some_and(|n| {
            is_string_literal(n) || is_no_substitution_template_literal(n)
        });

        if let Some(decorators) = member.decorators.as_ref().filter(|d| !d.is_empty()) {
            let value = Expression::LiteralArray(decorated_class_member_to_metadata(
                decorators,
                is_core,
                &factory,
            ));
            decorated_members.push((member.name.clone(), value, should_quote));
            if !seen_member_names.insert(member.name.clone()) {
                duplicate_decorated_members.push(member);
            }
        } else if let Some(extractor) = undecorated_metadata_extractor
            && let Some(undecorated_meta) = extractor(&member)
        {
            decorated_members.push((
                member.name,
                Expression::LiteralArray(undecorated_meta),
                should_quote,
            ));
        }
    }

    if !duplicate_decorated_members.is_empty() {
        let err_node = duplicate_decorated_members[0]
            .name_node
            .unwrap_or(cls_decl.node);
        let names = duplicate_decorated_members
            .iter()
            .map(|m| m.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        return Err(FatalDiagnosticError::new(
            ErrorCode::DuplicateDecoratedProperties,
            err_node,
            format!(
                "Duplicate decorated properties found on class '{}': {names}",
                cls_decl.name
            ),
        ));
    }

    let meta_prop_decorators = (!decorated_members.is_empty()).then(|| literal_map(decorated_members));

    Ok(Some(R3ClassMetadata {
        r#type: Expression::WrappedNode(WrappedNodeExpr::new(cls_decl.name_node)),
        decorators: meta_decorators,
        ctor_parameters: meta_ctor_parameters,
        prop_decorators: meta_prop_decorators,
    }))
}

/// Compiles [`R3ClassMetadata`] into a trailing `ɵsetClassMetadata` IIFE statement (or
/// `ɵsetClassMetadataAsync` when non-empty `@defer` `dependencies` are provided).
pub fn compile_ng_class_metadata(
    metadata: &R3ClassMetadata,
    dependencies: Option<&[R3DeferPerComponentDependency]>,
) -> Statement {
    match dependencies.filter(|deps| !deps.is_empty()) {
        Some(deps) => compile_component_class_metadata(metadata, Some(deps)).to_stmt(),
        None => compile_class_metadata(metadata).to_stmt(),
    }
}

fn ctor_parameter_to_metadata(
    param: &CtorParameter,
    is_core: bool,
    factory: &NodeFactory,
) -> R3ClassMetadataCtorParameter {
    let (r#type, suppress_type_errors) = match &param.type_value_reference {
        TypeValueReference::Local {
            value_unverified, ..
        }
        | TypeValueReference::Imported {
            value_unverified, ..
        } => (
            value_reference_to_expression(&param.type_value_reference),
            *value_unverified,
        ),
        TypeValueReference::Unresolved { .. } => (None, false),
    };

    let decorators = param.decorators.as_ref().map(|decs| {
        let ng_decs: Vec<Expression> = decs
            .iter()
            .filter(|dec| is_angular_decorator_in_meta(dec, is_core))
            .map(|dec| decorator_to_metadata_expr(dec, false, None, factory))
            .collect();
        Expression::LiteralArray(LiteralArrayExpr::new(ng_decs, None, None))
    });

    R3ClassMetadataCtorParameter {
        r#type,
        decorators,
        suppress_type_errors,
    }
}

fn decorated_class_member_to_metadata(
    decorators: &[Decorator],
    is_core: bool,
    factory: &NodeFactory,
) -> LiteralArrayExpr {
    let ng_decs: Vec<Expression> = decorators
        .iter()
        .filter(|dec| is_angular_decorator_in_meta(dec, is_core))
        .map(|dec| decorator_to_metadata_expr(dec, false, None, factory))
        .collect();
    LiteralArrayExpr::new(ng_decs, None, None)
}

fn decorator_to_metadata_expr(
    decorator: &Decorator,
    wrap_functions_in_parens: bool,
    detach_names: Option<&FxHashSet<String>>,
    factory: &NodeFactory,
) -> Expression {
    let ident_node = match detach_names {
        Some(names) => remove_identifier_references(decorator.identifier, names, factory),
        None => decorator.identifier,
    };

    let mut entries = vec![LiteralMapEntry::property(
        "type",
        Expression::WrappedNode(WrappedNodeExpr::new(ident_node)),
        false,
    )];

    if let Some(args) = decorator.args.as_ref().filter(|a| !a.is_empty()) {
        let arg_exprs: Vec<Expression> = args
            .iter()
            .map(|&arg| {
                let mut node = if wrap_functions_in_parens {
                    wrap_function_expressions_in_parens(arg, factory)
                } else {
                    arg
                };
                if let Some(names) = detach_names {
                    node = remove_identifier_references(node, names, factory);
                }
                Expression::WrappedNode(WrappedNodeExpr::new(node))
            })
            .collect();
        entries.push(LiteralMapEntry::property(
            "args",
            Expression::LiteralArray(LiteralArrayExpr::new(arg_exprs, None, None)),
            false,
        ));
    }

    Expression::LiteralMap(LiteralMapExpr::new(entries, None, None))
}

fn is_angular_decorator_in_meta(decorator: &Decorator, is_core: bool) -> bool {
    is_core
        || decorator
            .import
            .as_ref()
            .is_some_and(|imp| imp.from == "@angular/core")
}

/// Recursively recreates all `Identifier` descendant nodes whose text is in `names`, detaching
/// symbol links to the class identifier when emitting `setClassMetadata` after the class.
///
/// Mirrors `removeIdentifierReferences` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/metadata.ts`.
pub fn remove_identifier_references<S: BuildHasher + 'static>(
    node: P<Node>,
    names: &HashSet<String, S>,
    factory: &NodeFactory,
) -> P<Node> {
    if names.is_empty() {
        return node;
    }
    if is_identifier(node) {
        return if names.contains(node.text()) {
            factory.new_identifier(node.text())
        } else {
            node
        };
    }
    if let (Some(pos), Some(end)) = (node.pos().source_offset(), node.end().source_offset())
        && let Some(sf) = tsrs_ast::get_source_file_of_node(node)
        && let Some(slice) = sf.text().get(pos as usize..end as usize)
        && !names.iter().any(|n| slice.contains(n.as_str()))
    {
        return node;
    }

    let factory_cb = factory.clone();
    // SAFETY: `node_visitor` is dropped before returning from this function.
    let names_static: &'static HashSet<String, S> = unsafe {
        std::mem::transmute::<&HashSet<String, S>, &'static HashSet<String, S>>(names)
    };
    let visit_fn: tsrs_ast::VisitFn = Rc::new(move |ts_visitor, current| {
        if is_identifier(current) && names_static.contains(current.text()) {
            Some(factory_cb.new_identifier(current.text()))
        } else {
            ts_visitor.visit_each_child(Some(current))
        }
    });

    let mut node_visitor =
        new_node_visitor(Some(visit_fn), Some(factory.clone()), NodeVisitorHooks::default());
    node_visitor.visit_node(Some(node)).unwrap_or(node)
}

/// Single-name convenience wrapper around [`remove_identifier_references`].
pub fn remove_identifier_reference(node: P<Node>, name: &str, factory: &NodeFactory) -> P<Node> {
    let mut set = FxHashSet::default();
    set.insert(name.to_owned());
    remove_identifier_references(node, &set, factory)
}
