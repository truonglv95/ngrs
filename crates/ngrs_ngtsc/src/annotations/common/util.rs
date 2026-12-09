//! Shared decorator, reference, `forwardRef`, provider, source-span, and compilation utilities.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/common/src/util.ts`.

use std::rc::Rc;
use std::sync::Arc;

use indexmap::IndexSet;
use ngrs_compiler::output::output_ast::{
    Expression, ExternalReference, ReadPropExpr, Statement, WrappedNodeExpr, import_expr,
};
use ngrs_compiler::render3::{
    FactoryTarget, R3CompiledExpression, R3ConstructorFactoryMetadata, R3FactoryDeps,
    R3FactoryMetadata, R3Reference,
};
use ngrs_compiler::util::{ParseLocation, ParseSourceFile, ParseSourceSpan};
use rustc_hash::FxHashSet;
use tsrs_ast::{
    ModifierFlags, Node, NodeFactory, NodeVisitorHooks, SourceFile, has_syntactic_modifier,
    is_arrow_function, is_function_expression, is_object_literal_expression, new_node_visitor,
};
use tsrs_core::{P, position_to_line_and_byte_offset};

use crate::diagnostics::FatalDiagnosticError;
pub use crate::imports::CORE_MODULE;
use crate::imports::{
    ImportFlags, ImportedFile, ModuleResolver, Reference, ReferenceEmitter, ReferenceNode,
    assert_successful_reference_emit, attach_default_import_declaration,
};
pub use crate::metadata::read_base_class;
pub use crate::partial_evaluator::{
    CombinedForeignFunctionResolver, ForwardRefResolver, combine_resolvers,
    create_forward_ref_resolver, expand_forward_ref, try_unwrap_forward_ref, unwrap_expression,
};
use crate::partial_evaluator::{PartialEvaluator, ResolvedValue};
use crate::reflection::{
    ClassDeclaration, Decorator, ReflectionHost, TypeValueReference, reflect_object_literal,
};
use crate::transform::CompileResult;
use crate::util::typescript::{get_source_file, is_from_dts_file, node_start_and_width};

/// Converts a reflected [`TypeValueReference`] into an Output AST [`Expression`] referencing the
/// type as a runtime value (or `None` when unresolved).
///
/// Mirrors `valueReferenceToExpression` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/util.ts`.
pub fn value_reference_to_expression(value_ref: &TypeValueReference) -> Option<Expression> {
    match value_ref {
        TypeValueReference::Unresolved { .. } => None,
        TypeValueReference::Local {
            expression,
            default_import_statement,
            ..
        } => {
            let wrapped = WrappedNodeExpr::new(*expression);
            if let Some(import_decl) = default_import_statement {
                attach_default_import_declaration(&wrapped, *import_decl);
            }
            Some(Expression::WrappedNode(wrapped))
        }
        TypeValueReference::Imported {
            module_name,
            imported_name,
            nested_path,
            reusable_import,
            ..
        } => {
            let mut expr = if let Some(alias_decl) = reusable_import {
                let name_node = if tsrs_ast::is_namespace_import(*alias_decl) {
                    alias_decl.as_namespace_import().name()
                } else if tsrs_ast::is_import_specifier(*alias_decl) {
                    alias_decl.as_import_specifier().name()
                } else {
                    alias_decl
                        .as_import_clause()
                        .name()
                        .unwrap_or(*alias_decl)
                };
                let wrapped = WrappedNodeExpr::new(name_node);
                crate::imports::attach_alias_import_declaration(&wrapped, *alias_decl);
                let local = Expression::WrappedNode(wrapped);
                if tsrs_ast::is_namespace_import(*alias_decl) {
                    Expression::ReadProp(ReadPropExpr::new(
                        local,
                        imported_name.clone(),
                        None,
                        None,
                    ))
                } else {
                    local
                }
            } else {
                import_expr(ExternalReference::new(
                    Some(module_name.clone()),
                    Some(imported_name.clone()),
                ))
            };
            if let Some(path) = nested_path {
                for prop in path {
                    expr = Expression::ReadProp(ReadPropExpr::new(expr, prop.clone(), None, None));
                }
            }
            Some(expr)
        }
    }
}

/// Emits both `value` and `.d.ts` `type_` expressions for `ref_` within `context`, returning an
/// [`R3Reference`] or a [`FatalDiagnosticError`] (`ErrorCode::ImportGenerationFailure`).
///
/// Mirrors `toR3Reference` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/util.ts`.
pub fn to_r3_reference<T: ReferenceNode>(
    origin: P<Node>,
    ref_: &Reference<T>,
    context: P<SourceFile>,
    ref_emitter: &ReferenceEmitter<'_>,
) -> Result<R3Reference, FatalDiagnosticError> {
    let erased = erase_reference(ref_);
    let emitted_value = assert_successful_reference_emit(
        ref_emitter.emit(&erased, context, ImportFlags::NONE),
        origin,
        "class",
    )?;
    let emitted_type = assert_successful_reference_emit(
        ref_emitter.emit(
            &erased,
            context,
            ImportFlags::FORCE_NEW_IMPORT | ImportFlags::ALLOW_TYPE_IMPORTS,
        ),
        origin,
        "class",
    )?;

    Ok(R3Reference {
        value: emitted_value.expression,
        r#type: emitted_type.expression,
    })
}

fn erase_reference<T: ReferenceNode>(ref_: &Reference<T>) -> Reference<P<Node>> {
    let ts_node = ref_.node.as_ts_node();
    let mut erased = if ref_.is_ambient {
        Reference::ambient(ts_node)
    } else {
        Reference::with_owning_module(ts_node, ref_.best_guess_owning_module.clone())
    };
    erased.synthetic = ref_.synthetic;
    erased.alias.clone_from(&ref_.alias);
    for &id in ref_.identifiers() {
        if !erased.identifiers().contains(&id) {
            erased.add_identifier(id);
        }
    }
    for &expr in ref_.expressions() {
        if !erased.expressions().contains(&expr) {
            erased.add_expression(expr);
        }
    }
    erased
}

/// Returns `true` if `decorator` was imported from `@angular/core`.
///
/// Mirrors `isAngularCore` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/util.ts`.
#[inline]
pub fn is_angular_core(decorator: &Decorator) -> bool {
    decorator
        .import
        .as_ref()
        .is_some_and(|imp| imp.from == CORE_MODULE)
}

/// Verifies that `reference` originates from `@angular/core` (or `is_core` is true) and matches
/// `symbol_name`, accounting for `.d.ts` bundler `$1`/`$2` suffix aliasing (e.g.
/// `ViewEncapsulation$1`).
///
/// Mirrors `isAngularCoreReferenceWithPotentialAliasing` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/util.ts`.
pub fn is_angular_core_reference_with_potential_aliasing<T: ReferenceNode>(
    reference: &Reference<T>,
    symbol_name: &str,
    is_core: bool,
) -> bool {
    if !is_core && reference.owned_by_module_guess() != Some(CORE_MODULE) {
        return false;
    }
    let Some(debug_name) = reference.debug_name() else {
        return false;
    };
    strip_dts_bundler_alias_suffix(debug_name) == symbol_name
}

fn strip_dts_bundler_alias_suffix(name: &str) -> &str {
    if let Some((prefix, digits)) = name.rsplit_once('$')
        && !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
    {
        prefix
    } else {
        name
    }
}

/// Finds the first Angular decorator named `name` in `decorators`.
///
/// Mirrors `findAngularDecorator` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/util.ts`.
pub fn find_angular_decorator<'a>(
    decorators: &'a [Decorator],
    name: &str,
    is_core: bool,
) -> Option<&'a Decorator> {
    decorators
        .iter()
        .find(|dec| is_angular_decorator(dec, name, is_core))
}

/// Returns `true` if `decorator` is the `@angular/core` decorator `name` (or local `name` when
/// `is_core` is `true`).
///
/// Mirrors `isAngularDecorator` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/util.ts`.
pub fn is_angular_decorator(decorator: &Decorator, name: &str, is_core: bool) -> bool {
    if is_core {
        decorator.name == name
    } else {
        decorator
            .import
            .as_ref()
            .is_some_and(|imp| imp.from == CORE_MODULE && imp.name == name)
    }
}

/// Returns all `@angular/core` decorators in `decorators` whose exported name is in `names`.
///
/// Mirrors `getAngularDecorators` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/util.ts`.
pub fn get_angular_decorators<'a>(
    decorators: &'a [Decorator],
    names: &[&str],
    is_core: bool,
) -> Vec<&'a Decorator> {
    decorators
        .iter()
        .filter(|dec| {
            let effective_name = if is_core {
                Some(dec.name.as_str())
            } else {
                dec.import.as_ref().map(|i| i.name.as_str())
            };
            effective_name.is_some_and(|n| names.contains(&n)) && (is_core || is_angular_core(dec))
        })
        .collect()
}

/// Extracts the underlying `tsrs_ast` [`P<Node>`] if `expr` is an `Expression::WrappedNode`.
///
/// Mirrors `isWrappedTsNodeExpr` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/util.ts`.
pub fn is_wrapped_ts_node_expr(expr: &Expression) -> Option<P<Node>> {
    let Expression::WrappedNode(wrapped) = expr else {
        return None;
    };
    if let Some(&node) = wrapped.node.downcast_ref::<P<Node>>() {
        return Some(node);
    }
    if let Some(cls) = wrapped.node.downcast_ref::<ClassDeclaration>() {
        return Some(cls.name_node);
    }
    None
}

/// Returns `true` if `expr` is a local `WrappedNodeExpr` declared later in `context_source` than
/// `context` (requiring `forwardRef` / closure deferral at runtime).
///
/// Mirrors `isExpressionForwardReference` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/util.ts`.
pub fn is_expression_forward_reference(
    expr: &Expression,
    context: P<Node>,
    context_source: P<SourceFile>,
) -> bool {
    let Some(target_node) = is_wrapped_ts_node_expr(expr) else {
        return false;
    };
    if get_source_file(target_node) != Some(context_source) {
        return false;
    }
    let Some(ctx_pos) = context.pos().source_offset() else {
        return false;
    };
    let Some(target_pos) = target_node.pos().source_offset() else {
        return false;
    };
    ctx_pos < target_pos
}

/// Wraps any descendant `ArrowFunction` or `FunctionExpression` nodes inside `expression` in
/// `ParenthesizedExpression`s (for Closure Compiler `JSDoc` safety).
///
/// Mirrors `wrapFunctionExpressionsInParens` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/util.ts`.
pub fn wrap_function_expressions_in_parens(expression: P<Node>, factory: &NodeFactory) -> P<Node> {
    let factory_cb = factory.clone();
    let visit_fn: tsrs_ast::VisitFn = Rc::new(move |ts_visitor, node| {
        let visited = ts_visitor.visit_each_child(Some(node))?;
        if is_arrow_function(visited) || is_function_expression(visited) {
            Some(factory_cb.new_parenthesized_expression(visited))
        } else {
            Some(visited)
        }
    });

    let mut node_visitor =
        new_node_visitor(Some(visit_fn), Some(factory.clone()), NodeVisitorHooks::default());
    node_visitor
        .visit_each_child(Some(expression))
        .unwrap_or(expression)
}

/// Evaluates a `providers` / `viewProviders` array expression and collects local (non-`.d.ts`)
/// class [`Reference<ClassDeclaration>`]s with non-empty constructors that require an Angular
/// factory definition.
///
/// Mirrors `resolveProvidersRequiringFactory` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/util.ts`.
pub fn resolve_providers_requiring_factory<H: ReflectionHost + ?Sized>(
    raw_providers: P<Node>,
    reflector: &dyn ReflectionHost,
    evaluator: &PartialEvaluator<'_, H>,
) -> Vec<Reference<ClassDeclaration>> {
    let resolved = evaluator.evaluate(raw_providers);
    let ResolvedValue::Array(items) = &resolved else {
        return Vec::new();
    };

    let mut providers = Vec::new();
    let mut seen_classes: IndexSet<ClassDeclaration> = IndexSet::new();
    collect_providers_from_slice(items, reflector, &mut seen_classes, &mut providers);
    providers
}

fn collect_providers_from_slice(
    items: &[ResolvedValue],
    reflector: &dyn ReflectionHost,
    seen: &mut IndexSet<ClassDeclaration>,
    out: &mut Vec<Reference<ClassDeclaration>>,
) {
    for provider in items {
        let token_ref = match provider {
            ResolvedValue::Array(nested) => {
                collect_providers_from_slice(nested, reflector, seen, out);
                None
            }
            ResolvedValue::Reference(r) => Some(r),
            ResolvedValue::Map(map) if map.contains_key("useClass") && !map.contains_key("deps") => {
                match map.get("useClass") {
                    Some(ResolvedValue::Reference(r)) => Some(r),
                    _ => None,
                }
            }
            _ => None,
        };

        if let Some(r) = token_ref
            && !is_from_dts_file(r.node)
            && let Some(cls) = reflector.as_class_declaration(r.node)
            && reflector
                .get_constructor_parameters(&cls)
                .is_some_and(|params| !params.is_empty())
            && seen.insert(cls.clone())
        {
            let mut cls_ref = if r.is_ambient {
                Reference::ambient(cls)
            } else {
                Reference::with_owning_module(cls, r.best_guess_owning_module.clone())
            };
            cls_ref.synthetic = r.synthetic;
            cls_ref.alias.clone_from(&r.alias);
            for &id in r.identifiers() {
                if !cls_ref.identifiers().contains(&id) {
                    cls_ref.add_identifier(id);
                }
            }
            out.push(cls_ref);
        }
    }
}

/// Creates a local [`R3Reference`] whose `value` and `type_` both wrap `clazz.name_node`.
///
/// Mirrors `wrapTypeReference` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/util.ts`.
pub fn wrap_type_reference(clazz: &ClassDeclaration) -> R3Reference {
    let value = Expression::WrappedNode(WrappedNodeExpr::new(clazz.name_node));
    R3Reference {
        r#type: value.clone(),
        value,
    }
}

/// Builds an `ngrs_compiler` [`ParseSourceSpan`] covering `node` within its `SourceFile`.
///
/// Mirrors `createSourceSpan` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/util.ts`.
pub fn create_source_span(node: P<Node>) -> ParseSourceSpan {
    let Some(sf) = get_source_file(node) else {
        let empty_file = Arc::new(ParseSourceFile::new("", ""));
        let loc = ParseLocation::new(empty_file, 0, 1, 1);
        return ParseSourceSpan::new(loc.clone(), loc);
    };

    let (start_offset, width) = node_start_and_width(node, Some(sf)).unwrap_or((0, 0));
    let end_offset = start_offset.saturating_add(width);
    let text = sf.text();
    let clamped_start = start_offset.min(text.len() as u32);
    let clamped_end = end_offset.min(text.len() as u32);

    let line_map = sf.ecma_line_map();
    let (start_line, start_col) = position_to_line_and_byte_offset(clamped_start, line_map);
    let (end_line, end_col) = position_to_line_and_byte_offset(clamped_end, line_map);

    let parse_sf = Arc::new(ParseSourceFile::new(text.to_owned(), sf.file_name().to_owned()));
    ParseSourceSpan::new(
        ParseLocation::new(
            Arc::clone(&parse_sf),
            clamped_start as usize,
            start_line + 1,
            start_col as usize + 1,
        ),
        ParseLocation::new(
            parse_sf,
            clamped_end as usize,
            end_line + 1,
            end_col as usize + 1,
        ),
    )
}

/// Collates factory (`ɵfac`), primary definition (`ɵcmp` / `ɵdir` / `ɵpipe` / `ɵprov` / `ɵmod`),
/// trailing `setClassMetadata` / `setClassDebugInfo` / HMR statements, and optional additional
/// fields (`ngAcceptInputType_*`) into a `Vec<CompileResult>`.
///
/// Mirrors `compileResults` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/util.ts`.
#[allow(clippy::implicit_hasher)]
pub fn compile_results(
    fac: CompileResult,
    mut def: R3CompiledExpression,
    metadata_stmt: Option<Statement>,
    prop_name: impl Into<String>,
    additional_fields: Option<Vec<CompileResult>>,
    deferrable_imports: Option<FxHashSet<P<Node>>>,
    debug_info: Option<Statement>,
    hmr_initializer: Option<Statement>,
) -> Vec<CompileResult> {
    if let Some(stmt) = metadata_stmt {
        def.statements.push(stmt);
    }
    if let Some(stmt) = debug_info {
        def.statements.push(stmt);
    }
    if let Some(stmt) = hmr_initializer {
        def.statements.push(stmt);
    }

    let mut results = vec![
        fac,
        CompileResult::new(prop_name, Some(def.expression), def.statements, def.r#type)
            .with_deferrable_imports(deferrable_imports),
    ];

    if let Some(extra) = additional_fields {
        results.extend(extra);
    }

    results
}

/// Constructs an [`R3FactoryMetadata::Constructor`] from its base fields and `target`.
///
/// Mirrors `toFactoryMetadata` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/util.ts`.
pub fn to_factory_metadata(
    name: impl Into<String>,
    r#type: R3Reference,
    type_argument_count: usize,
    deps: R3FactoryDeps,
    target: FactoryTarget,
) -> R3FactoryMetadata {
    R3FactoryMetadata::Constructor(R3ConstructorFactoryMetadata {
        name: name.into(),
        r#type,
        type_argument_count,
        deps,
        target,
    })
}

/// Resolves the [`SourceFile`] imported by an emitted reference expression `expr`, consulting
/// `module_resolver` when `imported_file` is [`ImportedFile::Unknown`].
///
/// Mirrors `resolveImportedFile` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/util.ts`.
pub fn resolve_imported_file(
    module_resolver: &ModuleResolver,
    imported_file: ImportedFile,
    expr: &Expression,
    origin: P<SourceFile>,
) -> Option<P<SourceFile>> {
    match imported_file {
        ImportedFile::SourceFile(sf) => Some(sf),
        ImportedFile::None => None,
        ImportedFile::Unknown => {
            let Expression::External(ext) = expr else {
                return None;
            };
            let module_name = ext.value.module_name.as_deref()?;
            module_resolver.resolve_module(module_name, origin.file_name())
        }
    }
}

/// Returns `expr` if `expr` lies within the span of `container` in the same `SourceFile`, or
/// `container` otherwise.
///
/// Mirrors `getOriginNodeForDiagnostics` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/util.ts`.
pub fn get_origin_node_for_diagnostics(expr: P<Node>, container: P<Node>) -> P<Node> {
    let expr_sf = get_source_file(expr);
    let container_sf = get_source_file(container);
    if expr_sf.is_some()
        && expr_sf == container_sf
        && let (Some(ep), Some(ee), Some(cp), Some(ce)) = (
            expr.pos().source_offset(),
            expr.end().source_offset(),
            container.pos().source_offset(),
            container.end().source_offset(),
        )
        && ep >= cp
        && ee <= ce
    {
        expr
    } else {
        container
    }
}

/// Returns `true` if `clazz` has the `abstract` syntactic modifier.
///
/// Mirrors `isAbstractClassDeclaration` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/util.ts`.
pub fn is_abstract_class_declaration(clazz: &ClassDeclaration) -> bool {
    has_syntactic_modifier(clazz.node, ModifierFlags::Abstract)
}

/// Parses the `standalone` boolean property on a `@Component`, `@Directive`, or `@Pipe` decorator,
/// defaulting to `implicit_standalone_value` when omitted (and `true` if `standalone` is present
/// with a non-boolean value so main analysis reports the type error).
///
/// Mirrors `parseStandaloneOption` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/util.ts`.
pub fn parse_standalone_option<H: ReflectionHost + ?Sized>(
    decorator: Option<&Decorator>,
    evaluator: &PartialEvaluator<'_, H>,
    implicit_standalone_value: bool,
) -> bool {
    let Some(dec) = decorator else {
        return implicit_standalone_value;
    };
    let Some(args) = dec.args.as_ref().filter(|a| a.len() == 1) else {
        return implicit_standalone_value;
    };
    let meta = unwrap_expression(args[0]);
    if !is_object_literal_expression(meta) {
        return implicit_standalone_value;
    }
    let obj = reflect_object_literal(meta);
    let Some(&standalone_expr) = obj.get("standalone") else {
        return implicit_standalone_value;
    };
    match evaluator.evaluate(standalone_expr) {
        ResolvedValue::Boolean(b) => b,
        _ => true,
    }
}
