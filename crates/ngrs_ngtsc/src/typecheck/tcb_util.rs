//! TCB lookup, source-location mapping, inlining checks, and printing helpers.
//!
//! Port of:
//! - `@angular/compiler-cli/src/ngtsc/typecheck/src/tcb_util.ts`
//! - `@angular/compiler-cli/src/ngtsc/typecheck/src/tcb_print.ts`

use ngrs_compiler::render3::r3_identifiers::Identifiers as R3Identifiers;
use ngrs_compiler::typecheck::api::TcbTypeParameter;
use ngrs_compiler::typecheck::host_bindings::HOST_BINDING_GUARD_COMMENT_TEXT;
use tsrs_ast::{
    Kind, Node, SourceFile, get_source_file_of_node, is_function_declaration, is_if_statement,
    is_parenthesized_expression,
};
use tsrs_core::P;

use crate::imports::Reference;
use crate::reflection::{ClassDeclaration, ReflectionHost};
use crate::translator::print_node_with_context;
use crate::util::get_token_at_position;

use super::api::{FullTemplateMapping, SourceLocation, TemplateId};
use super::comments::{
    ScannedCommentKind, for_each_leading_comment_range, for_each_trailing_comment_range,
    has_ignore_for_diagnostics_marker, read_span_comment,
};
use super::reference_emit_environment::ReferenceEmitEnvironment;
use super::source::TypeCheckSourceResolver;
use super::type_parameter_emitter::TypeParameterEmitter;

/// Prints a TypeScript AST `node` as a string, optionally resolving positions against `source_file`.
///
/// Mirrors `tempPrint` in `@angular/compiler-cli/src/ngtsc/typecheck/src/tcb_print.ts`.
pub fn temp_print(node: P<Node>, source_file: Option<P<SourceFile>>) -> String {
    print_node_with_context(node, source_file, None)
}

/// Indicates whether a component's TCB must or should be inlined into the user's `.ts` file.
///
/// Mirrors `TcbInliningRequirement` in `@angular/compiler-cli/src/ngtsc/typecheck/src/tcb_util.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TcbInliningRequirement {
    /// Component or one of its used dependencies is unexported and cannot be checked out-of-line.
    MustInline,
    /// Component has constrained generic bounds that cannot be emitted out-of-line, though a
    /// non-inline fallback (`any`) is possible when inlining is disabled.
    ShouldInlineForGenericBounds,
    /// Component and all used dependencies can be checked in an out-of-line `.ngtypecheck.ts` shim.
    None,
}

/// Computes the [`TcbInliningRequirement`] for `ref_` and its `used_dependencies`.
pub fn requires_inline_type_check_block(
    ref_: &Reference<ClassDeclaration>,
    env: &ReferenceEmitEnvironment<'_>,
    used_dependencies: &[Reference<ClassDeclaration>],
    reflector: &dyn ReflectionHost,
) -> TcbInliningRequirement {
    if !env.can_reference_type(ref_) {
        TcbInliningRequirement::MustInline
    } else if !check_if_generic_type_bounds_can_be_emitted(&ref_.node, reflector, |r| {
        env.can_reference_type(r)
    }) {
        TcbInliningRequirement::ShouldInlineForGenericBounds
    } else if used_dependencies.iter().any(|dep| !env.can_reference_type(dep)) {
        TcbInliningRequirement::MustInline
    } else {
        TcbInliningRequirement::None
    }
}

/// Cached variant of [`requires_inline_type_check_block`] reusing `(dep.node.id, shim_dir_id)`
/// reachability across components (and globally across the whole program for external module
/// symbols).
pub fn requires_inline_type_check_block_cached(
    ref_: &Reference<ClassDeclaration>,
    env: &ReferenceEmitEnvironment<'_>,
    used_dependencies: &[Reference<ClassDeclaration>],
    reflector: &dyn ReflectionHost,
    shim_dir_id: u32,
    can_ref_cache: &mut rustc_hash::FxHashMap<(tsrs_ast::NodeId, u32), bool>,
    fast_exported_ts_ok: bool,
) -> TcbInliningRequirement {
    let mut check_dep = |dep: &Reference<ClassDeclaration>| -> bool {
        if fast_exported_ts_ok
            && dep.owned_by_module_guess().is_none()
            && dep.node.node.parent().is_some_and(tsrs_ast::is_source_file)
            && tsrs_ast::has_syntactic_modifier(dep.node.node, tsrs_ast::ModifierFlags::Export)
            && !tsrs_ast::has_syntactic_modifier(dep.node.node, tsrs_ast::ModifierFlags::Default)
            && get_source_file_of_node(dep.node.node).is_some_and(|sf| !sf.is_declaration_file())
        {
            return true;
        }
        let key = super::tcb_adapter::SharedTcbAdapterCache::key_for_ref(dep, shim_dir_id);
        if let Some(&cached) = can_ref_cache.get(&key) {
            return cached;
        }
        let ok = env.can_reference_type(dep);
        can_ref_cache.insert(key, ok);
        ok
    };
    if !check_dep(ref_) {
        TcbInliningRequirement::MustInline
    } else if !check_if_generic_type_bounds_can_be_emitted(&ref_.node, reflector, |r| {
        env.can_reference_type(r)
    }) {
        TcbInliningRequirement::ShouldInlineForGenericBounds
    } else if used_dependencies.iter().any(|dep| !check_dep(dep)) {
        TcbInliningRequirement::MustInline
    } else {
        TcbInliningRequirement::None
    }
}

/// Maps a byte `position` in `shim_sf` back to its [`FullTemplateMapping`] (`SourceLocation` +
/// `TemplateSourceMapping` + `ParseSourceSpan`).
///
/// Mirrors `getSourceMapping` in `@angular/compiler-cli/src/ngtsc/typecheck/src/tcb_util.ts`.
pub fn get_source_mapping(
    shim_sf: P<SourceFile>,
    position: u32,
    resolver: &dyn TypeCheckSourceResolver,
    is_diagnostic_request: bool,
) -> Option<FullTemplateMapping> {
    let node = get_token_at_position(shim_sf, position);
    let mut source_location = find_source_location(node, shim_sf, is_diagnostic_request)?;

    // Normalize optional `/*T:id*/` prefix if `resolver` registered bare `id`.
    if !resolver.has_template_or_host_id(&source_location.id)
        && source_location
            .id
            .strip_prefix("T:")
            .is_some_and(|stripped| resolver.has_template_or_host_id(stripped))
    {
        source_location.id.drain(..2);
    }

    if is_in_host_binding_tcb(node) {
        let host_source_mapping = resolver.get_host_bindings_mapping(&source_location.id)?;
        let span = resolver.to_host_parse_source_span(&source_location.id, source_location.span)?;
        return Some(FullTemplateMapping {
            source_location,
            source_mapping: host_source_mapping,
            span,
        });
    }

    let span = resolver.to_template_parse_source_span(&source_location.id, source_location.span)?;
    let source_mapping = resolver.get_template_source_mapping(&source_location.id)?;
    Some(FullTemplateMapping {
        source_location,
        source_mapping,
        span,
    })
}

/// Returns `true` if `node` resides inside an `if ((true /*hostBindingsBlockGuard*/))` block.
pub fn is_in_host_binding_tcb(node: P<Node>) -> bool {
    let mut current = Some(node);
    while let Some(cur) = current {
        if is_function_declaration(cur) {
            break;
        }
        if is_host_bindings_block_guard(cur) {
            return true;
        }
        current = cur.parent();
    }
    false
}

/// Locates the `FunctionDeclaration` AST node in `file` whose leading TCB comment matches `id`
/// (`/*id*/` or `/*T:id*/`).
///
/// Mirrors `findTypeCheckBlock` in `@angular/compiler-cli/src/ngtsc/typecheck/src/tcb_util.ts`.
pub fn find_type_check_block(
    file: P<SourceFile>,
    id: &str,
    is_diagnostic_request: bool,
) -> Option<P<Node>> {
    for &stmt in file.statements().nodes() {
        if is_function_declaration(stmt)
            && matches_tcb_id(
                get_type_check_id_from_tcb(stmt, file, is_diagnostic_request).as_deref(),
                id,
            )
        {
            return Some(stmt);
        }
    }

    find_node_in_file(file, |node| {
        is_function_declaration(node)
            && matches_tcb_id(
                get_type_check_id_from_tcb(node, file, is_diagnostic_request).as_deref(),
                id,
            )
    })
}

fn matches_tcb_id(found: Option<&str>, target: &str) -> bool {
    let Some(found) = found else {
        return false;
    };
    found == target || found.strip_prefix("T:") == Some(target)
}

/// Walks up the AST from `node` to extract the [`SourceLocation`] (`TemplateId` +
/// `AbsoluteSourceSpan`) from TCB comments, returning `None` if outside a TCB or suppressed by
/// `/*D:ignore*/` / `/*ignore*/` when `is_diagnostics_request` is `true`.
///
/// Mirrors `findSourceLocation` in `@angular/compiler-cli/src/ngtsc/typecheck/src/tcb_util.ts`.
pub fn find_source_location(
    node: P<Node>,
    source_file: P<SourceFile>,
    is_diagnostics_request: bool,
) -> Option<SourceLocation> {
    let mut current = Some(node);
    while let Some(cur) = current {
        if is_function_declaration(cur) {
            break;
        }
        if is_diagnostics_request && has_ignore_for_diagnostics_marker(cur, source_file) {
            return None;
        }
        if let Some(span) = read_span_comment(cur, Some(source_file)) {
            let id = get_type_check_id_from_tcb(cur, source_file, is_diagnostics_request)?;
            return Some(SourceLocation { id, span });
        }
        current = cur.parent();
    }
    None
}

/// Extracts the [`TemplateId`] from the leading multiline comment (`/*tcb1*/` or `/*T:id*/`) on
/// the enclosing TCB `FunctionDeclaration` of `node`.
pub fn get_type_check_id_from_tcb(
    node: P<Node>,
    source_file: P<SourceFile>,
    is_diagnostic_request: bool,
) -> Option<TemplateId> {
    let mut current = node;
    while !is_function_declaration(current) {
        if is_diagnostic_request && has_ignore_for_diagnostics_marker(current, source_file) {
            return None;
        }
        current = current.parent()?;
    }

    let start = current.pos().source_offset()? as usize;
    let text = source_file.text();
    for_each_leading_comment_range(text, start, |c_start, c_end, kind, _| {
        if kind != ScannedCommentKind::MultiLine || c_end < c_start + 4 {
            return None;
        }
        let body = text[c_start + 2..c_end - 2].trim();
        if body.is_empty() {
            None
        } else {
            Some(body.to_owned())
        }
    })
}

/// Ensures `@angular/core` preparation imports exist in `env` so incremental TypeScript program
/// reuse sees a stable module import graph even when signal inputs are added or removed.
pub fn ensure_type_check_file_preparation_imports(env: &mut ReferenceEmitEnvironment<'_>) {
    let ident = R3Identifiers::input_signal_brand_write_type();
    if let (Some(module_name), Some(name)) = (ident.module_name.as_deref(), ident.name.as_deref()) {
        let _ = env.reference_external_symbol(module_name, name);
    }
}

/// Returns `true` if all generic type parameter bounds/defaults on `node` can be emitted into an
/// out-of-line `.ngtypecheck.ts` context.
pub fn check_if_generic_type_bounds_can_be_emitted(
    node: &ClassDeclaration,
    reflector: &dyn ReflectionHost,
    can_reference_type: impl FnMut(&Reference<P<Node>>) -> bool,
) -> bool {
    let class_like = node.class_like_node().unwrap_or(node.node);
    let emitter = TypeParameterEmitter::from_class_node(class_like, reflector);
    emitter.can_emit(can_reference_type)
}

/// Searches `file` depth-first for the first AST node satisfying `predicate`.
pub fn find_node_in_file(
    file: P<SourceFile>,
    mut predicate: impl FnMut(P<Node>) -> bool,
) -> Option<P<Node>> {
    find_node_recursive(file.as_node(), &mut predicate)
}

fn find_node_recursive(
    root: P<Node>,
    predicate: &mut impl FnMut(P<Node>) -> bool,
) -> Option<P<Node>> {
    let mut found = None;
    root.for_each_child(&mut |child| {
        if predicate(child) {
            found = Some(child);
            return true;
        }
        if let Some(nested) = find_node_recursive(child, predicate) {
            found = Some(nested);
            return true;
        }
        false
    });
    found
}

/// Converts TypeScript `TypeParameterDeclaration` AST nodes into [`TcbTypeParameter`]s.
pub fn generate_tcb_type_parameters(
    type_parameters: &[P<Node>],
    source_file: Option<P<SourceFile>>,
) -> Vec<TcbTypeParameter> {
    type_parameters
        .iter()
        .copied()
        .map(|p| {
            let tp = p.as_type_parameter_declaration();
            let name = tp.name().text().to_owned();
            let representation = temp_print(p, source_file);
            let representation_with_default = if tp.default_type().is_some() {
                representation.clone()
            } else {
                format!("{representation} = any")
            };
            TcbTypeParameter::new(name, representation, representation_with_default)
        })
        .collect()
}

fn is_host_bindings_block_guard(node: P<Node>) -> bool {
    if !is_if_statement(node) {
        return false;
    }
    let Some(expr) = node.expression() else {
        return false;
    };
    if !is_parenthesized_expression(expr) {
        return false;
    }
    let Some(inner) = expr.expression() else {
        return false;
    };
    if inner.kind() != Kind::TrueKeyword {
        return false;
    }
    let Some(sf) = get_source_file_of_node(expr) else {
        return false;
    };
    let Some(end) = inner.end().source_offset() else {
        return false;
    };
    let text = sf.text();
    for_each_trailing_comment_range(text, end as usize, |c_start, c_end, kind, _| {
        if kind == ScannedCommentKind::MultiLine
            && c_end >= c_start + 4
            && &text[c_start + 2..c_end - 2] == HOST_BINDING_GUARD_COMMENT_TEXT
        {
            Some(true)
        } else {
            None
        }
    })
    .unwrap_or(false)
}
